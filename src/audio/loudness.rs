//! Loudness and true peak after Recommendation ITU-R BS.1770-4 for [measure_loudness], and WAV
//! files that keep or set the loudness of a sound.
//!
//! Everything runs in order on one thread with exactly rounded operations, so neither the
//! platform nor the number of threads can change a bit.

use std::f64::consts::LN_10;
use std::io;
use std::path::Path;

use super::asmr::Filter;
use super::{check_samples, invalid, pcm_of, write_pcm, AudioMetrics, PCM_MAX, SAMPLE_RATE};
use crate::math::portable::{exp_f64, log10_f64};
use crate::output::replace_file;

/// Length in ms of the window behind [LoudnessMeasure::Brief] and [Loudness::max_brief_lufs].
///
/// BS.1770 has no window shorter than 400 ms. This one is a choice of this library for clicks,
/// knocks and other short effects.
pub const BRIEF_WINDOW_MS: usize = 100;

/// Which loudness of a sound to use, for [Loudness::lufs] and [LoudnessTarget].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoudnessMeasure {
    /// Mean of the whole sound with the two gates of BS.1770, for beds, music and mixes. Needs
    /// at least 400 ms.
    Integrated,
    /// Loudest window of 3 s.
    ShortTerm,
    /// Loudest window of 400 ms.
    Momentary,
    /// Loudest window of 100 ms ([BRIEF_WINDOW_MS]), for effects shorter than 400 ms. It is not
    /// part of BS.1770.
    Brief,
}

/// Loudness and peaks of a stereo sound at 48 kHz, from [measure_loudness].
///
/// All loudness values use the K weighting and the channel sum of BS.1770. 1 LUFS is 1 LKFS.
///
/// The three greatest values come from windows that move in steps of 1 ms, with silence before
/// and after the sound. A sound shorter than the window is thus averaged over the whole window:
/// a knock of 50 ms has the same value whatever silence follows it. `None` means silence.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Loudness {
    /// Gated loudness of the whole sound in LUFS, from blocks of 400 ms every 100 ms. The
    /// rest after the last whole block does not count. `None` if the sound is shorter than one
    /// block or no block is louder than -70 LUFS.
    pub integrated_lufs: Option<f64>,
    /// Greatest loudness in LUFS over 3 s.
    pub max_short_term_lufs: Option<f64>,
    /// Greatest loudness in LUFS over 400 ms.
    pub max_momentary_lufs: Option<f64>,
    /// Greatest loudness in LUFS over 100 ms ([BRIEF_WINDOW_MS]).
    pub max_brief_lufs: Option<f64>,
    /// Peak in dBTP of the wave between the samples, estimated at four times the sample rate
    /// with the filter of BS.1770-4, Annex 2, and never below the greatest sample. According to
    /// that annex, four points per sample can miss up to 0.55 dB of a peak at 21.6 kHz. The
    /// filter also falls off above 20 kHz, by 3 dB at 22 kHz between the samples, so sound that
    /// is strong there reads lower than with a longer filter. The difference was 1.8 dB for one
    /// white noise and 3.3 dB for samples of alternating sign, and there is no general bound.
    pub true_peak_dbtp: Option<f64>,
}

impl Loudness {
    /// The value in LUFS of one measure.
    pub fn lufs(&self, measure: LoudnessMeasure) -> Option<f64> {
        match measure {
            LoudnessMeasure::Integrated => self.integrated_lufs,
            LoudnessMeasure::ShortTerm => self.max_short_term_lufs,
            LoudnessMeasure::Momentary => self.max_momentary_lufs,
            LoudnessMeasure::Brief => self.max_brief_lufs,
        }
    }
}

/// Loudness and limit of the peaks for [save_wav_at_loudness].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoudnessTarget {
    /// The loudness to set.
    pub measure: LoudnessMeasure,
    /// Its value in LUFS, above -70 and at most 0.
    pub lufs: f64,
    /// Greatest true peak of the file in dBTP, from -100 to 0. It takes priority over `lufs`.
    pub max_true_peak_dbtp: f64,
}

/// What [save_wav_unscaled] and [save_wav_at_loudness] wrote.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct WavReport {
    /// Format, RMS and sample peak of the samples in the file.
    pub metrics: AudioMetrics,
    /// Loudness and true peak of the samples in the file, after rounding and clipping.
    pub loudness: Loudness,
    /// Gain that was applied to all samples, in dB.
    pub gain_db: f64,
    /// Samples beyond full scale that were cut to it, counted in each channel. Always 0 for
    /// [save_wav_at_loudness].
    pub clipped_samples: usize,
    /// Whether the limit of the true peak kept the sound below the loudness asked for. Always
    /// `false` for [save_wav_unscaled].
    pub peak_limited: bool,
}

/// Measures loudness and true peak of finite stereo samples at 48 kHz, where 1 is full scale.
/// Samples may exceed it.
///
/// Returns an error for an empty sound, one too long for a WAV file, or NaN and infinite samples.
///
/// ```
/// use symplect3d::audio::measure_loudness;
///
/// // A tone of 1 kHz at full scale in one channel reads -3.01 LUFS.
/// let tone = (0..48_000).map(|i| (i % 48) as f64 * std::f64::consts::TAU / 48.0);
/// let samples: Vec<_> = tone.map(|phase| [phase.sin() as f32, 0.0]).collect();
/// let loudness = measure_loudness(&samples)?;
/// assert!((loudness.integrated_lufs.unwrap() + 3.01).abs() < 0.01);
/// assert!(loudness.true_peak_dbtp.unwrap().abs() < 0.05);
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn measure_loudness(samples: &[[f32; 2]]) -> io::Result<Loudness> {
    check_samples(samples)?;
    Ok(Meter::hear(samples).loudness())
}

/// [measure_loudness] for the frames of a file, as `write_pcm` reports them.
pub(super) fn loudness_of(frames: &[[f64; 2]]) -> Loudness {
    let mut meter = Meter::default();
    for frame in frames {
        meter.push(*frame);
    }
    meter.finish().loudness()
}

/// Writes finite stereo samples as a WAV without any normalization, so that several sounds keep
/// their levels relative to each other. [save_wav](super::save_wav) instead brings every sound
/// to the same level.
///
/// A sample of 1 becomes the greatest value of the file. Samples beyond ±1 are cut to it, and
/// [WavReport::clipped_samples] counts them. The report describes the samples in the file. Format,
/// errors and guarantees are those of `save_wav`.
///
/// ```
/// use symplect3d::audio::save_wav_unscaled;
///
/// # let path = std::env::temp_dir().join(format!("symplect3d-unscaled-{}.wav", std::process::id()));
/// let report = save_wav_unscaled(&[[0.5, -0.25], [1.5, 0.0]], &path)?;
/// assert_eq!(report.clipped_samples, 1);
/// assert_eq!(report.metrics.peak_dbfs, 0.0);
/// # std::fs::remove_file(path)?;
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn save_wav_unscaled<P: AsRef<Path>>(
    samples: &[[f32; 2]],
    out_path: P,
) -> io::Result<WavReport> {
    check_samples(samples)?;
    let clipped_samples = samples.iter().flatten().filter(|s| s.abs() > 1.0).count();
    let cut = samples
        .iter()
        .map(|frame| frame.map(|s| s.clamp(-1.0, 1.0)));
    let report = write_measured(cut, samples.len(), 1.0, out_path.as_ref())?;
    Ok(WavReport {
        clipped_samples,
        ..report
    })
}

/// Writes finite stereo samples as a WAV with one gain that brings them to a loudness, or to
/// less if the true peak would exceed its limit. Nothing is compressed or clipped.
///
/// The true peak of the file, as [measure_loudness] finds it, never exceeds the limit. Meters
/// with a longer filter can read more for sound that is strong above 20 kHz, such as white noise,
/// so lower the limit for it. [Loudness::true_peak_dbtp] gives examples.
///
/// The loudness of the file is within 0.01 LU of the target unless the peaks limit it. For an
/// integrated loudness the gain can differ from the exact one, because rounding to 24 bits can
/// move a block of the sound across a gate of BS.1770. If no gain tried reaches the target,
/// the file gets the closest one. [WavReport::loudness] always has the loudness of the file.
/// Another meter can judge a block so close to a gate differently.
///
/// Silence stays silence with a gain of 0 dB. Returns an error if the target is out of range or
/// if a sound without a whole block of 400 ms is to get an
/// [Integrated](LoudnessMeasure::Integrated) loudness. Other errors, the format and the
/// guarantees are those of [save_wav](super::save_wav).
///
/// ```
/// use symplect3d::audio::{save_wav_at_loudness, LoudnessMeasure, LoudnessTarget};
///
/// // A click of 10 ms.
/// let click: Vec<_> = (0..480).map(|i| [if i % 40 < 20 { 0.1 } else { -0.1 }; 2]).collect();
/// let target = LoudnessTarget {
///     measure: LoudnessMeasure::Brief,
///     lufs: -24.0,
///     max_true_peak_dbtp: -1.0,
/// };
/// # let path = std::env::temp_dir().join(format!("symplect3d-click-{}.wav", std::process::id()));
/// let report = save_wav_at_loudness(&click, target, &path)?;
/// assert!((report.loudness.max_brief_lufs.unwrap() + 24.0).abs() < 0.001);
/// assert!(!report.peak_limited);
/// # std::fs::remove_file(path)?;
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn save_wav_at_loudness<P: AsRef<Path>>(
    samples: &[[f32; 2]],
    target: LoudnessTarget,
    out_path: P,
) -> io::Result<WavReport> {
    // Both comparisons are false for NaN.
    if !(target.lufs > ABSOLUTE_GATE_LUFS && target.lufs <= 0.0) {
        return Err(invalid(
            "target loudness must be above -70 and at most 0 LUFS",
        ));
    }
    if !(-100.0..=0.0).contains(&target.max_true_peak_dbtp) {
        return Err(invalid("true peak limit must be from -100 to 0 dBTP"));
    }
    check_samples(samples)?;
    let write = |gain| {
        let sound = samples.iter().copied();
        write_measured(sound, samples.len(), gain, out_path.as_ref())
    };
    let heard = Meter::hear(samples);
    if heard.peak == 0.0 {
        return write(1.0);
    }
    let wanted_power = power_of(target.lufs);
    let power = heard.power_at(target.measure, wanted_power);
    if power == 0.0 {
        return Err(invalid(
            "no whole block of 400 ms has sound for an integrated loudness, use another measure",
        ));
    }
    let wanted = (wanted_power / power).sqrt();
    let limit = exp_f64(target.max_true_peak_dbtp * (LN_10 / 20.0)) - ROUNDING_PEAK / PCM_MAX;
    let most = limit / heard.peak;
    let gain = match target.measure {
        LoudnessMeasure::Integrated => settle(samples, target.lufs, wanted, most),
        // The greatest value of a window follows the gain smoothly. Rounding moves it by less
        // than 0.004 LU at any loudness above -70 LUFS.
        _ => wanted.min(most),
    };
    let report = write(gain)?;
    Ok(WavReport {
        peak_limited: most < wanted,
        ..report
    })
}

/// Greatest distance in LU from the integrated loudness asked for.
const TOLERANCE: f64 = 0.01;
/// How much farther from the center each gain to try is than the one before.
const SPREAD: f64 = 1.5;
/// Greatest number of gains to search around.
const CENTERS: usize = 4;

/// Returns a gain of at most `most` with which the sound has the integrated loudness `lufs` after
/// rounding to PCM, or less if `most` is below `wanted`, the gain without rounding. If no gain
/// tried does that, returns the one that comes closest.
///
/// Rounding changes the power of a block by very little, but that can move a block across a gate
/// and the loudness by several LU. The first gain nearly always passes. Otherwise a gain close to
/// it rounds differently: half a PCM step of the greatest sample is enough to change the loud
/// blocks, but a block far below them needs a much longer way. The distances therefore grow until
/// the gain alone would use up the tolerance. If none of these gains passes, the search goes on
/// around those that would make up for the differences found.
fn settle(samples: &[[f32; 2]], lufs: f64, wanted: f64, most: f64) -> f64 {
    // How far the file would be above the target, in LU.
    let excess = |gain: f64| {
        let mut meter = Meter::default();
        for frame in samples {
            meter.weigh(frame.map(|s| f64::from(pcm_of(s, gain * PCM_MAX)) / PCM_MAX));
        }
        let found = lufs_of(integrated(&meter.finish().blocks(), 1.0));
        // Silence counts as far too quiet.
        found.unwrap_or(-300.0) - lufs
    };
    let first = wanted.min(most);
    let greatest = samples
        .iter()
        .flatten()
        .fold(0.0_f64, |most, s| most.max(f64::from(s.abs())));
    let reach = TOLERANCE * (LN_10 / 20.0);
    let mut offsets = vec![0.0];
    let mut offset = 0.5 / (PCM_MAX * greatest * first);
    while offset <= reach {
        offsets.extend([offset, -offset]);
        offset *= SPREAD;
    }
    let mut centers = vec![first];
    let mut best = (f64::INFINITY, first);
    let mut next = 0;
    while let Some(&center) = centers.get(next) {
        next += 1;
        for offset in &offsets {
            let gain = center * (1.0 + offset);
            if gain > most {
                continue;
            }
            let excess = excess(gain);
            if excess.abs() <= TOLERANCE || (excess < 0.0 && most < wanted) {
                return gain;
            }
            if excess.abs() < best.0 {
                best = (excess.abs(), gain);
            }
            let other = (gain * exp_f64(-excess * (LN_10 / 20.0))).min(most);
            let known = |center: &f64| (other / center - 1.0).abs() <= reach;
            if centers.len() < CENTERS && !centers.iter().any(known) {
                centers.push(other);
            }
        }
    }
    best.1
}

/// Writes samples with a gain that keeps them within full scale and measures what is in the
/// file.
fn write_measured(
    samples: impl Iterator<Item = [f32; 2]>,
    total_frames: usize,
    gain: f64,
    out_path: &Path,
) -> io::Result<WavReport> {
    replace_file(out_path, |writer| {
        let mut meter = Meter::default();
        let metrics = write_pcm(writer, total_frames, gain * PCM_MAX, samples, |frame| {
            meter.push(frame);
        })?;
        Ok(WavReport {
            metrics,
            loudness: meter.finish().loudness(),
            gain_db: 20.0 * log10_f64(gain),
            clipped_samples: 0,
            peak_limited: false,
        })
    })
}

/// Offset of the loudness, which makes 1 kHz read the level of the tone.
const OFFSET: f64 = -0.691;
const ABSOLUTE_GATE_LUFS: f64 = -70.0;
/// Power 10 LU below another one.
const RELATIVE_GATE: f64 = 0.1;

/// Bound in PCM steps for how far rounding to PCM can raise the true peak: half a step times
/// the greatest sum of magnitudes in [INTERPOLATION], 2.03, plus the rounding of the gain.
const ROUNDING_PEAK: f64 = 1.25;

/// Samples in 1 ms, the step of all windows.
const STEP: usize = SAMPLE_RATE as usize / 1000;
/// Gating blocks and the distance between them, in ms.
const BLOCK_MS: usize = 400;
const HOP_MS: usize = 100;

/// The two stages of the K weighting at 48 kHz as `(b, a)`, from BS.1770-4, Annex 1: the shelf
/// of the head, then a high-pass filter.
const K_WEIGHTING: [([f64; 3], [f64; 2]); 2] = [
    (
        [1.53512485958697, -2.69169618940638, 1.19839281085285],
        [-1.69065929318241, 0.73248077421585],
    ),
    ([1.0, -2.0, 1.0], [-1.99004745483398, 0.99007225036621]),
];

const TAPS: usize = 12;

/// The filter of BS.1770-4, Annex 2, which finds the wave at four times the sample rate. Each
/// row gives one of four points in time.
const INTERPOLATION: [[f64; TAPS]; 4] = [
    [
        0.0017089843750,
        0.0109863281250,
        -0.0196533203125,
        0.0332031250000,
        -0.0594482421875,
        0.1373291015625,
        0.9721679687500,
        -0.1022949218750,
        0.0476074218750,
        -0.0266113281250,
        0.0148925781250,
        -0.0083007812500,
    ],
    [
        -0.0291748046875,
        0.0292968750000,
        -0.0517578125000,
        0.0891113281250,
        -0.1665039062500,
        0.4650878906250,
        0.7797851562500,
        -0.2003173828125,
        0.1015625000000,
        -0.0582275390625,
        0.0330810546875,
        -0.0189208984375,
    ],
    [
        -0.0189208984375,
        0.0330810546875,
        -0.0582275390625,
        0.1015625000000,
        -0.2003173828125,
        0.7797851562500,
        0.4650878906250,
        -0.1665039062500,
        0.0891113281250,
        -0.0517578125000,
        0.0292968750000,
        -0.0291748046875,
    ],
    [
        -0.0083007812500,
        0.0148925781250,
        -0.0266113281250,
        0.0476074218750,
        -0.1022949218750,
        0.9721679687500,
        0.1373291015625,
        -0.0594482421875,
        0.0332031250000,
        -0.0196533203125,
        0.0109863281250,
        0.0017089843750,
    ],
];

/// Mean square of the weighted sound with this loudness.
fn power_of(lufs: f64) -> f64 {
    exp_f64((lufs - OFFSET) * (LN_10 / 10.0))
}

fn lufs_of(power: f64) -> Option<f64> {
    (power > 0.0).then(|| OFFSET + 10.0 * log10_f64(power))
}

/// Measures one channel.
struct Ear {
    weighting: [Filter; 2],
    /// The latest samples, the newest first.
    recent: [f64; TAPS],
}

impl Default for Ear {
    fn default() -> Self {
        Self {
            weighting: K_WEIGHTING.map(|(b, a)| Filter {
                b,
                a,
                state: [0.0; 2],
            }),
            recent: [0.0; TAPS],
        }
    }
}

impl Ear {
    /// The sample after the K weighting.
    fn weigh(&mut self, sample: f64) -> f64 {
        let mut sound = sample;
        for filter in &mut self.weighting {
            sound = filter.next(sound);
            for state in &mut filter.state {
                // Silence becomes zero instead of fading through slow subnormal numbers.
                if state.abs() < 1e-60 {
                    *state = 0.0;
                }
            }
        }
        sound
    }

    /// The greatest magnitude of a sample and of the four points of the wave around it.
    fn peak(&mut self, sample: f64) -> f64 {
        self.recent.copy_within(..TAPS - 1, 1);
        self.recent[0] = sample;
        INTERPOLATION.iter().fold(sample.abs(), |peak, row| {
            let mut sum = 0.0;
            for (weight, s) in row.iter().zip(&self.recent) {
                sum += weight * s;
            }
            peak.max(sum.abs())
        })
    }
}

/// Listens to a sound frame by frame.
#[derive(Default)]
struct Meter {
    ears: [Ear; 2],
    frames: usize,
    /// Energy of the weighted sound in each whole ms, summed over the channels.
    steps: Vec<f64>,
    /// Energy of the ms that has begun.
    step: f64,
    peak: f64,
}

impl Meter {
    fn hear(samples: &[[f32; 2]]) -> Heard {
        let mut meter = Self::default();
        for frame in samples {
            meter.push(frame.map(f64::from));
        }
        meter.finish()
    }

    fn push(&mut self, frame: [f64; 2]) {
        for (ear, sample) in self.ears.iter_mut().zip(frame) {
            self.peak = self.peak.max(ear.peak(sample));
        }
        self.weigh(frame);
    }

    /// Listens to the loudness but not to the true peak, which takes longer.
    fn weigh(&mut self, frame: [f64; 2]) {
        for (ear, sample) in self.ears.iter_mut().zip(frame) {
            let sound = ear.weigh(sample);
            self.step += sound * sound;
        }
        self.frames += 1;
        if self.frames % STEP == 0 {
            self.steps.push(std::mem::take(&mut self.step));
        }
    }

    /// Lets both filters ring out in the silence after the sound.
    fn finish(mut self) -> Heard {
        let whole = self.steps.len();
        let end = self.frames.div_ceil(STEP) + BRIEF_WINDOW_MS;
        while self.steps.len() < end {
            self.push([0.0; 2]);
        }
        Heard {
            steps: self.steps,
            whole,
            peak: self.peak,
        }
    }
}

/// A sound that has ended.
struct Heard {
    /// Energy in each ms, with that of the filters after the end.
    steps: Vec<f64>,
    /// Number of whole ms before the end.
    whole: usize,
    /// True peak as a factor of full scale.
    peak: f64,
}

impl Heard {
    fn loudness(&self) -> Loudness {
        Loudness {
            integrated_lufs: lufs_of(integrated(&self.blocks(), 1.0)),
            max_short_term_lufs: lufs_of(self.loudest(3000)),
            max_momentary_lufs: lufs_of(self.loudest(400)),
            max_brief_lufs: lufs_of(self.loudest(BRIEF_WINDOW_MS)),
            true_peak_dbtp: (self.peak > 0.0).then(|| 20.0 * log10_f64(self.peak)),
        }
    }

    /// Mean square in each gating block.
    fn blocks(&self) -> Vec<f64> {
        self.steps[..self.whole]
            .windows(BLOCK_MS)
            .step_by(HOP_MS)
            .map(|block| block.iter().sum::<f64>() / (BLOCK_MS * STEP) as f64)
            .collect()
    }

    /// Greatest mean square over a window in ms.
    fn loudest(&self, window: usize) -> f64 {
        // Differences of running sums. Their error is far below the greatest window.
        let mut sums = Vec::with_capacity(self.steps.len() + 1);
        let mut sum = 0.0;
        sums.push(sum);
        let mut most = 0.0_f64;
        for (i, step) in self.steps.iter().enumerate() {
            sum += step;
            sums.push(sum);
            most = most.max(sum - sums[(i + 1).saturating_sub(window)]);
        }
        most / (window * STEP) as f64
    }

    /// The mean square to divide by so that the sound has the power `wanted` afterwards, or 0
    /// if there is no value.
    fn power_at(&self, measure: LoudnessMeasure, wanted: f64) -> f64 {
        match measure {
            LoudnessMeasure::Integrated => {}
            LoudnessMeasure::ShortTerm => return self.loudest(3000),
            LoudnessMeasure::Momentary => return self.loudest(400),
            LoudnessMeasure::Brief => return self.loudest(BRIEF_WINDOW_MS),
        }
        // The gain moves quiet blocks across the absolute gate, which changes the mean. Move
        // the gate instead of the sound, starting with the greatest gate possible. Each round
        // lets more blocks in and lowers the mean, until nothing changes.
        let blocks = self.blocks();
        let mut power = blocks.iter().copied().fold(0.0, f64::max);
        loop {
            let next = gated(&blocks, power_of(ABSOLUTE_GATE_LUFS) * (power / wanted));
            if next < power {
                power = next;
            } else {
                return power;
            }
        }
    }
}

/// Integrated loudness as a mean square, after a gain that multiplies the power by `gain`.
fn integrated(blocks: &[f64], gain: f64) -> f64 {
    gain * gated(blocks, power_of(ABSOLUTE_GATE_LUFS) / gain)
}

/// Mean of the blocks above the absolute gate and above the relative gate that follows from
/// them, or 0 if there is none.
fn gated(blocks: &[f64], absolute: f64) -> f64 {
    let mean_above = |gate: f64| {
        let (mut sum, mut count) = (0.0, 0);
        for &block in blocks.iter().filter(|&&block| block > gate) {
            sum += block;
            count += 1;
        }
        if count == 0 {
            0.0
        } else {
            sum / f64::from(count)
        }
    };
    mean_above(absolute.max(RELATIVE_GATE * mean_above(absolute)))
}
