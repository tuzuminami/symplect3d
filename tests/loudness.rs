//! Loudness and true peak after ITU-R BS.1770-4, and the WAV files that keep or set them.
#![allow(clippy::disallowed_methods)]
use std::f64::consts::{FRAC_PI_4, TAU};
use std::path::PathBuf;

use rayon::prelude::*;
use symplect3d::audio::{
    measure_loudness, ring, save_wav, save_wav_at_loudness, save_wav_unscaled, Blow, Loudness,
    LoudnessMeasure, LoudnessTarget, Mode, WavReport, BRIEF_WINDOW_MS,
};
use symplect3d::math::hash_u32;

type Sound = Vec<[f32; 2]>;

const MEASURES: [LoudnessMeasure; 4] = [
    LoudnessMeasure::Integrated,
    LoudnessMeasure::ShortTerm,
    LoudnessMeasure::Momentary,
    LoudnessMeasure::Brief,
];

fn factor(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

/// A steady tone in both channels with its peak at `dbfs`.
fn tone(frequency: f64, dbfs: f64, seconds: f64) -> Sound {
    let amplitude = factor(dbfs);
    (0..(seconds * 48_000.0) as usize)
        .map(|i| [(amplitude * (TAU * frequency * i as f64 / 48_000.0).sin()) as f32; 2])
        .collect()
}

/// A quarter of the sample rate, sampled halfway between its peaks and zeros. All samples have
/// the same magnitude, 3 dB below the peak of the wave.
fn between_samples(amplitude: f64, frames: usize) -> Sound {
    (0..frames)
        .map(|i| [(amplitude * (TAU * i as f64 / 4.0 + FRAC_PI_4).sin()) as f32; 2])
        .collect()
}

fn noise(seed: u32, amplitude: f32, frames: usize) -> Sound {
    let random = |i: u32| (hash_u32(seed ^ i) >> 8) as f32 / 8_388_608.0 - 1.0;
    (0..frames as u32)
        .map(|i| [amplitude * random(2 * i), amplitude * random(2 * i + 1)])
        .collect()
}

/// Two knocks on a small body, the second one softer.
fn knock() -> Sound {
    let modes = [(620.0, 0.4, 1.0), (1730.0, 0.2, 0.6), (4100.0, 0.08, 0.4)].map(
        |(frequency, decay, gain)| Mode {
            frequency,
            decay,
            gain,
        },
    );
    let blows = [(0.05, 0.02), (0.4, 0.006)].map(|(time, impulse)| Blow {
        time,
        impulse,
        duration: 4e-4,
    });
    let sound = ring(&modes, &blows, 48_000).unwrap();
    sound.iter().map(|&s| [s, -0.5 * s]).collect()
}

fn scaled(sound: &Sound, gain: f32) -> Sound {
    sound.iter().map(|frame| frame.map(|s| s * gain)).collect()
}

fn joined(parts: &[Sound]) -> Sound {
    parts.concat()
}

fn path(name: &str) -> PathBuf {
    let id = (std::process::id(), std::thread::current().id());
    std::env::temp_dir().join(format!("symplect3d-loudness-{name}-{id:?}.wav"))
}

/// The report and the bytes of a file that `save` writes.
fn written(
    name: &str,
    save: impl FnOnce(&PathBuf) -> std::io::Result<WavReport>,
) -> (WavReport, Vec<u8>) {
    let path = path(name);
    let report = save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    (report, bytes)
}

fn unscaled(sound: &Sound) -> (WavReport, Vec<u8>) {
    written("unscaled", |path| save_wav_unscaled(sound, path))
}

fn at(measure: LoudnessMeasure, lufs: f64, limit: f64, sound: &Sound) -> (WavReport, Vec<u8>) {
    let target = LoudnessTarget {
        measure,
        lufs,
        max_true_peak_dbtp: limit,
    };
    written("target", |path| save_wav_at_loudness(sound, target, path))
}

/// PCM values of a file.
fn pcm(wav: &[u8]) -> Vec<[i32; 2]> {
    let value = |s: &[u8]| i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8;
    wav[44..]
        .chunks_exact(6)
        .map(|frame| [value(&frame[..3]), value(&frame[3..])])
        .collect()
}

/// The samples of a file as other programs read them.
fn read(wav: &[u8]) -> Sound {
    pcm(wav)
        .iter()
        .map(|frame| frame.map(|s| s as f32 / 8_388_608.0))
        .collect()
}

fn near(found: Option<f64>, expected: f64, tolerance: f64) {
    let found = found.expect("a value");
    assert!(
        (found - expected).abs() <= tolerance,
        "{found} is not {expected} ± {tolerance}"
    );
}

/// All values as bits.
fn bits(loudness: &Loudness) -> [Option<u64>; 5] {
    [
        loudness.integrated_lufs,
        loudness.max_short_term_lufs,
        loudness.max_momentary_lufs,
        loudness.max_brief_lufs,
        loudness.true_peak_dbtp,
    ]
    .map(|value| value.map(f64::to_bits))
}

#[test]
fn a_tone_of_997_hz_reads_its_level() {
    for dbfs in [0.0, -23.0] {
        let sound = tone(997.0, dbfs, 3.1);
        let both = measure_loudness(&sound).unwrap();
        let left: Sound = sound.iter().map(|&[l, _]| [l, 0.0]).collect();
        let left = measure_loudness(&left).unwrap();
        for measure in MEASURES {
            // The recommendation asks for -3.01 LKFS from one channel at full scale. The start
            // of the tone and the phase in a short window move the greatest values slightly.
            near(left.lufs(measure), dbfs - 3.0103, 0.02);
            near(both.lufs(measure), dbfs, 0.02);
        }
        near(both.integrated_lufs, dbfs, 0.002);
        near(both.true_peak_dbtp, dbfs, 0.02);
        near(left.true_peak_dbtp, dbfs, 0.02);
    }
}

#[test]
fn the_weighting_turns_down_the_bass_and_turns_up_the_treble() {
    // Responses relative to 997 Hz, computed outside this library from the coefficients in
    // BS.1770-4. A missing stage changes the bass by more than 1 dB or the treble by 4 dB.
    for (frequency, response) in [
        (40.0, -6.258),
        (100.0, -1.825),
        (3_000.0, 3.117),
        (10_000.0, 3.351),
    ] {
        let found = measure_loudness(&tone(frequency, -20.0, 1.5)).unwrap();
        near(found.integrated_lufs, -20.0 + response, 0.02);
    }
}

/// Signals after EBU Tech 3341, tests 3 to 5, with shorter parts.
#[test]
fn quiet_parts_do_not_count_in_the_integrated_loudness() {
    let part = |dbfs, seconds| tone(1_000.0, dbfs, seconds);
    let relative = joined(&[part(-36.0, 1.5), part(-23.0, 12.0), part(-36.0, 1.5)]);
    let found = measure_loudness(&relative).unwrap();
    near(found.integrated_lufs, -23.0, 0.1);
    let absolute = joined(&[part(-72.0, 3.0), relative, part(-72.0, 3.0)]);
    let found = measure_loudness(&absolute).unwrap();
    near(found.integrated_lufs, -23.0, 0.1);
    // Both levels count here, because they are less than 10 LU apart.
    let mixed = joined(&[part(-26.0, 3.0), part(-20.0, 3.01), part(-26.0, 3.0)]);
    let found = measure_loudness(&mixed).unwrap();
    near(found.integrated_lufs, -23.0, 0.1);
    near(found.max_short_term_lufs, -20.0, 0.05);
    // Only the absolute gate can remove the second part, which is 3 LU below the first.
    let faint = joined(&[part(-68.5, 2.0), part(-71.5, 2.0)]);
    near(
        measure_loudness(&faint).unwrap().integrated_lufs,
        -68.5,
        0.1,
    );
}

#[test]
fn the_true_peak_lies_between_the_samples() {
    // The samples stay below 0.85, but the wave between them reaches 1.2.
    let sound = between_samples(1.2, 48_000);
    assert!(sound.iter().flatten().all(|s| s.abs() < 0.85));
    let (report, _) = unscaled(&sound);
    assert_eq!(report.clipped_samples, 0);
    assert!(report.metrics.peak_dbfs < -1.4);
    // EBU Tech 3341 allows +0.2 and -0.4 dB. The onset overshoots a little.
    let peak = report.loudness.true_peak_dbtp.unwrap();
    let wave = 20.0 * 1.2_f64.log10();
    assert!((wave - 0.4..wave + 0.3).contains(&peak), "{peak} {wave}");
    // The peak of the wave is not below that of the samples.
    let mut click = vec![[0.0; 2]; 100];
    click[50] = [0.0, -0.5];
    let found = measure_loudness(&click).unwrap();
    near(found.true_peak_dbtp, 20.0 * 0.5_f64.log10(), 1e-9);
    // A peak in the last sample still shows between it and the silence that follows.
    let ends = vec![[0.5; 2]; 2];
    assert!(measure_loudness(&ends).unwrap().true_peak_dbtp.unwrap() > -5.5);
}

#[test]
fn silence_has_no_loudness_and_stays_silent() {
    for sound in [vec![[0.0; 2]; 1], vec![[0.0, -0.0]; 24_000]] {
        let found = measure_loudness(&sound).unwrap();
        assert_eq!(bits(&found), [None; 5]);
        let (report, wav) = unscaled(&sound);
        assert_eq!(bits(&report.loudness), [None; 5]);
        assert!(wav[44..].iter().all(|&b| b == 0));
        for measure in MEASURES {
            let (report, wav) = at(measure, -20.0, -1.0, &sound);
            assert_eq!((report.gain_db, report.peak_limited), (0.0, false));
            assert!(wav[44..].iter().all(|&b| b == 0));
        }
    }
}

#[test]
fn a_short_sound_has_a_brief_loudness_whatever_follows_it() {
    assert_eq!(BRIEF_WINDOW_MS, 100);
    let burst = tone(997.0, -10.0, 0.05);
    let short = measure_loudness(&burst).unwrap();
    assert_eq!(short.integrated_lufs, None);
    // The energy of 50 ms spread over each window.
    for (measure, window) in [
        (LoudnessMeasure::Brief, 0.1),
        (LoudnessMeasure::Momentary, 0.4),
        (LoudnessMeasure::ShortTerm, 3.0),
    ] {
        let expected = -10.0 + 10.0 * (0.05_f64 / window).log10();
        near(short.lufs(measure), expected, 0.1);
    }
    // Silence around it changes nothing, also if it is not a whole number of ms.
    for (before, after) in [(0, 48_000), (4_800, 0), (12_345, 6_789)] {
        let silence = |frames| vec![[0.0; 2]; frames];
        let found = joined(&[silence(before), burst.clone(), silence(after)]);
        let found = measure_loudness(&found).unwrap();
        near(found.max_brief_lufs, short.max_brief_lufs.unwrap(), 1e-3);
        near(
            found.max_momentary_lufs,
            short.max_momentary_lufs.unwrap(),
            1e-3,
        );
    }
    // A single sample has a value too, and one block is enough for the integrated loudness.
    let click = measure_loudness(&[[1.0; 2]]).unwrap();
    assert!(click.max_brief_lufs.unwrap() > -40.0);
    let block = |frames| measure_loudness(&tone(997.0, -10.0, 1.0)[..frames]).unwrap();
    assert_eq!(block(19_199).integrated_lufs, None);
    near(block(19_200).integrated_lufs, -10.0, 0.02);
}

#[test]
fn bad_samples_and_targets_leave_the_old_file() {
    let path = path("kept");
    std::fs::write(&path, b"kept").unwrap();
    let fair = LoudnessTarget {
        measure: LoudnessMeasure::Brief,
        lufs: -20.0,
        max_true_peak_dbtp: -1.0,
    };
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let sound = [[0.1, 0.2], [0.0, bad]];
        assert!(measure_loudness(&sound).is_err());
        assert!(save_wav_unscaled(&sound, &path).is_err());
        assert!(save_wav_at_loudness(&sound, fair, &path).is_err());
    }
    assert!(measure_loudness(&[]).is_err());
    assert!(save_wav_unscaled(&[], &path).is_err());
    assert!(save_wav_at_loudness(&[], fair, &path).is_err());
    let sound = tone(997.0, -20.0, 0.2);
    for lufs in [-70.0, 0.1, f64::NAN, f64::NEG_INFINITY] {
        assert!(save_wav_at_loudness(&sound, LoudnessTarget { lufs, ..fair }, &path).is_err());
    }
    for max_true_peak_dbtp in [-100.1, 0.1, f64::NAN, f64::NEG_INFINITY] {
        let target = LoudnessTarget {
            max_true_peak_dbtp,
            ..fair
        };
        assert!(save_wav_at_loudness(&sound, target, &path).is_err());
    }
    // 200 ms have no integrated loudness.
    let target = LoudnessTarget {
        measure: LoudnessMeasure::Integrated,
        ..fair
    };
    assert!(save_wav_at_loudness(&sound, target, &path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"kept");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn extreme_but_finite_samples_work() {
    for gain in [f32::MAX, 1e-30, f32::from_bits(1)] {
        let sound: Sound = (0..24_000)
            .map(|i| [[gain, 0.0], [-gain, gain]][i % 2])
            .collect();
        let found = measure_loudness(&sound).unwrap();
        assert!(bits(&found)[1..].iter().all(Option::is_some));
        assert!(found.max_brief_lufs.unwrap().is_finite());
        for measure in MEASURES {
            let (report, _) = at(measure, -30.0, -1.0, &sound);
            near(report.loudness.lufs(measure), -30.0, 1e-3);
        }
    }
    let (report, wav) = unscaled(&vec![[f32::MAX, -f32::MAX]; 10]);
    assert_eq!(report.clipped_samples, 20);
    assert_eq!(pcm(&wav), [[8_388_607, -8_388_607]; 10]);
}

#[test]
fn unscaled_files_keep_the_samples_and_their_relation() {
    // Loud enough that the absolute gate removes no more from the softer sound.
    let loud = scaled(&knock(), 16.0);
    let soft = scaled(&loud, 0.25);
    let [(loud_report, loud_wav), (soft_report, soft_wav)] = [&loud, &soft].map(unscaled);
    for (sound, wav) in [(&loud, &loud_wav), (&soft, &soft_wav)] {
        for (frame, written) in sound.iter().zip(pcm(wav)) {
            let exact = frame.map(|s| (f64::from(s) * 8_388_607.0).round() as i32);
            assert_eq!(written, exact);
        }
    }
    let apart = 20.0 * 0.25_f64.log10();
    for measure in &MEASURES {
        let loud = loud_report.loudness.lufs(*measure).unwrap();
        near(soft_report.loudness.lufs(*measure), loud + apart, 1e-3);
    }
    let peak = loud_report.loudness.true_peak_dbtp.unwrap();
    near(soft_report.loudness.true_peak_dbtp, peak + apart, 1e-3);
    assert_eq!(
        (loud_report.gain_db, loud_report.peak_limited),
        (0.0, false)
    );
    // The older function removes the difference.
    let normalized = [&loud, &soft].map(|sound| {
        let path = path("normalized");
        let metrics = save_wav(sound, &path).unwrap();
        std::fs::remove_file(path).unwrap();
        metrics.peak_dbfs
    });
    assert_eq!(normalized[0], normalized[1]);
}

#[test]
fn clipped_samples_are_counted_and_measured_as_written() {
    let sound = vec![[1.0, -1.0], [1.5, 0.5], [-2.0, 1.000_1]];
    let (report, wav) = unscaled(&sound);
    assert_eq!(report.clipped_samples, 3);
    let full = 8_388_607;
    assert_eq!(pcm(&wav), [[full, -full], [full, 4_194_304], [-full, full]]);
    assert_eq!(report.metrics.peak_dbfs, 0.0);
    // The report describes the file and not the louder input.
    let loud = tone(997.0, 12.0, 1.0);
    let (report, wav) = unscaled(&loud);
    let input = measure_loudness(&loud).unwrap();
    let file = measure_loudness(&read(&wav)).unwrap();
    let reported = report.loudness.integrated_lufs.unwrap();
    near(file.integrated_lufs, reported, 1e-4);
    assert!(input.integrated_lufs.unwrap() > reported + 6.0);
}

#[test]
fn a_target_sets_each_measure() {
    let sounds = [knock(), noise(7, 0.02, 24_000), tone(300.0, -50.0, 0.5)];
    for sound in &sounds {
        let before = measure_loudness(sound).unwrap().true_peak_dbtp.unwrap();
        for measure in MEASURES {
            let (report, wav) = at(measure, -31.5, -1.0, sound);
            assert!(!report.peak_limited);
            near(report.loudness.lufs(measure), -31.5, 1e-3);
            // Another reader of the file agrees with the report.
            let file = measure_loudness(&read(&wav)).unwrap();
            near(file.lufs(measure), -31.5, 1e-3);
            let after = report.loudness.true_peak_dbtp.unwrap();
            near(Some(after - before), report.gain_db, 1e-3);
        }
    }
}

/// The gain lifts blocks over the absolute gate that did not count before it.
#[test]
fn a_faint_sound_reaches_its_integrated_target() {
    let part = |dbfs| tone(997.0, dbfs, 1.0);
    let faint = joined(&[part(-66.0), part(-73.0)]);
    let deaf = joined(&[part(-90.0), part(-97.0)]);
    assert_eq!(measure_loudness(&deaf).unwrap().integrated_lufs, None);
    for sound in [&faint, &deaf] {
        let (report, _) = at(LoudnessMeasure::Integrated, -20.0, 0.0, sound);
        near(report.loudness.integrated_lufs, -20.0, 1e-3);
    }
    // Close to the gate at -70 LUFS, each part lowers the mean enough to let the next one in.
    let steps = joined(&[part(-20.0), part(-25.0), part(-29.0)]);
    let (report, _) = at(LoudnessMeasure::Integrated, -62.0, 0.0, &steps);
    near(report.loudness.integrated_lufs, -62.0, 1e-3);
    assert!(!report.peak_limited);
    // A slightly lower peak is too low, and the report knows it from the gain with all parts.
    let limit = report.loudness.true_peak_dbtp.unwrap() - 0.1;
    let (report, _) = at(LoudnessMeasure::Integrated, -62.0, limit, &steps);
    assert!(report.peak_limited, "{report:?}");
}

/// Bursts of 50 ms at 12 kHz in the left channel, each with its first frame and its amplitude.
fn bursts(frames: usize, bursts: &[(usize, usize, f32)]) -> Sound {
    let mut sound = vec![[0.0; 2]; frames];
    for &(start, length, amplitude) in bursts {
        for (i, frame) in sound[start..start + length].iter_mut().enumerate() {
            frame[0] = if i % 4 < 2 { amplitude } else { -amplitude };
        }
    }
    sound
}

/// Checks a file with an integrated target and the report on it.
fn check_target(lufs: f64, limit: f64, sound: &Sound) {
    let (report, wav) = at(LoudnessMeasure::Integrated, lufs, limit, sound);
    let context = format!("{lufs} {limit}: {report:?}");
    let found = report.loudness.integrated_lufs.unwrap();
    assert!(found <= lufs + 0.01, "{context}");
    assert!(report.peak_limited || found >= lufs - 0.01, "{context}");
    let peak = report.loudness.true_peak_dbtp.unwrap();
    assert!(peak <= limit, "{context}");
    // A sound that its peaks limit is as loud as they allow.
    assert!(!report.peak_limited || peak > limit - 0.011, "{context}");
    let peak_of_file = measure_loudness(&read(&wav)).unwrap().true_peak_dbtp;
    near(peak_of_file, peak, 1e-5);
}

#[test]
fn rounding_to_pcm_cannot_push_a_block_across_a_gate() {
    // The soft burst has a gating block of its own, which lies at the relative gate within 1e-7
    // of its power. Whether it counts moves the loudness by 2.8 LU or more, and the rounding of
    // the samples can decide that.
    for ulps in -4..=4 {
        let soft = f32::from_bits(0.229_415_74_f32.to_bits().wrapping_add_signed(ulps));
        let sound = bursts(24_000, &[(0, 2_400, 1.0), (19_200, 2_400, soft)]);
        for (lufs, limit) in [
            (-24.0, -1.0),
            (-31.7, -1.0),
            (-24.0, -12.45),
            (-24.0, -20.0),
        ] {
            check_target(lufs, limit, &sound);
        }
    }
}

#[test]
fn a_block_far_below_the_peak_cannot_cross_a_gate_either() {
    // The sound at the gate is up to 44 dB below the burst. Gains a few PCM steps of the burst
    // apart all round it in the same way.
    for (loud, soft, lufs, limit) in [
        (48, 6.645_157e-3_f32, -30.579, -0.688_173_059_144_134_6),
        (240, 1.487_103_1e-2, -26.924, -3.529_88),
        (2_400, 4.703_505e-2, -25.462, -16.689_62),
    ] {
        for ulps in (-60..=60).step_by(12) {
            let soft = f32::from_bits(soft.to_bits().wrapping_add_signed(ulps));
            let sound = bursts(48_000, &[(0, loud, 1.0), (24_000, 24_000, soft)]);
            for limit in [limit, limit - 2.0] {
                check_target(lufs, limit, &sound);
            }
        }
    }
}

#[test]
fn several_blocks_at_a_gate_reach_the_target_together() {
    // Three soft bursts at the gate round on their own. No gain near the first one makes all of
    // them count or none, so the search has to go on around another gain.
    let mut parts = Vec::new();
    for i in 0..3 {
        let soft = f32::from_bits(0x3e60_86dd + hash_u32(i as u32) % 5);
        parts.push((48_000 * i + 4_800, 2_400, 1.0));
        parts.push((48_000 * i + 28_800, 2_400, soft));
    }
    check_target(-30.0, 0.0, &bursts(158_400, &parts));
}

#[test]
fn the_true_peak_never_exceeds_its_limit() {
    // One loud sample makes the wave between the samples decide.
    let mut spike = noise(3, 0.01, 4_800);
    spike[2_000] = [0.9, -0.9];
    let sounds = [
        between_samples(1.2, 4_800),
        noise(1, 0.5, 4_800),
        noise(2, 3.0, 4_801),
        knock(),
        spike,
        vec![[1e-6; 2]; 1],
    ];
    for (i, sound) in sounds.iter().enumerate() {
        for limit in [0.0, -0.1, -1.0, -3.0, -9.5, -40.0, -100.0] {
            let (report, wav) = at(LoudnessMeasure::Brief, 0.0, limit, sound);
            let context = format!("{i} {limit}: {report:?}");
            // The first sound is dense enough to reach the target 3.3 dB below full scale.
            assert_eq!(report.peak_limited, i > 0 || limit < -3.3, "{context}");
            assert_eq!(report.clipped_samples, 0);
            let file = measure_loudness(&read(&wav)).unwrap();
            for peak in [report.loudness, file].map(|l| l.true_peak_dbtp.unwrap()) {
                assert!(peak <= limit, "{context}");
                // No more is given away than a few steps of the file.
                let steps = 20.0 * (1.0 + 4.0 / (8_388_607.0 * factor(limit))).log10();
                assert!(!report.peak_limited || peak > limit - steps, "{context}");
            }
            assert!(report.metrics.peak_dbfs <= report.loudness.true_peak_dbtp.unwrap());
        }
    }
}

/// CRC-32 of the file and the levels from the code of v0.5.0. The peak decides the gain of the
/// first sound and the RMS that of the second.
#[test]
fn the_older_function_keeps_its_bytes() {
    let path = path("older");
    for (sound, crc, rms, peak) in [
        (
            knock(),
            0x3ec3_b5f5,
            0xc038_fd1f_70ca_621d,
            0xc008_0000_bcf2_2712,
        ),
        (
            noise(4, 0.3, 9_600),
            0x2223_71aa,
            0xc030_ffff_ff76_5f1d,
            0xc028_7890_b539_6d12,
        ),
    ] {
        let metrics = save_wav(&sound, &path).unwrap();
        let wav = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(crc32fast::hash(&wav), crc);
        assert_eq!(metrics.rms_dbfs.to_bits(), rms);
        assert_eq!(metrics.peak_dbfs.to_bits(), peak);
    }
}

/// Everything that the functions return and write for one sound.
fn everything(sound: &Sound) -> (Vec<Option<u64>>, Vec<u8>) {
    let mut values = bits(&measure_loudness(sound).unwrap()).to_vec();
    let (plain, mut bytes) = unscaled(sound);
    let (limited, wav) = at(LoudnessMeasure::Brief, -14.0, -1.0, sound);
    bytes.extend(wav);
    for report in [plain, limited] {
        values.extend(bits(&report.loudness));
        values.push(Some(report.gain_db.to_bits()));
        values.push(Some(report.metrics.rms_dbfs.to_bits()));
        values.push(Some(report.metrics.peak_dbfs.to_bits()));
    }
    (values, bytes)
}

/// Fixed checksums, so that every platform in the checks gives the same bits.
#[test]
fn threads_and_platforms_do_not_change_a_bit() {
    let mut sounds = vec![knock(), noise(11, 0.4, 30_000)];
    sounds.extend((1..=6).map(|i| noise(i, 0.1 * i as f32, 1_000 * i as usize)));
    let serial: Vec<_> = sounds.iter().map(everything).collect();
    // The first gain for this sound fails after rounding.
    let edge = bursts(24_000, &[(0, 2_400, 1.0), (19_200, 2_400, 0.229_415_74)]);
    let settle = |_| {
        let (report, wav) = at(LoudnessMeasure::Integrated, -24.0, -1.0, &edge);
        (report.gain_db.to_bits(), wav)
    };
    let settled = settle(0);
    for threads in [1, 2, 4, 8] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let parallel: Vec<_> = pool.install(|| sounds.par_iter().map(everything).collect());
        assert!(parallel == serial, "{threads} threads");
        let same = |_| settle(0) == settled;
        assert!(
            pool.install(|| (0..8).into_par_iter().all(same)),
            "{threads} threads"
        );
    }
    let mut values = crc32fast::Hasher::new();
    let mut files = crc32fast::Hasher::new();
    for (numbers, bytes) in &serial {
        for number in numbers {
            values.update(&number.unwrap_or(0).to_le_bytes());
        }
        files.update(bytes);
    }
    let found = [values.finalize(), files.finalize()];
    println!("values {:#010x}, files {:#010x}", found[0], found[1]);
    assert_eq!(found, [0xe1fa_cf03, 0x3312_eb0c], "{found:#010x?}");
    assert_eq!(crc32fast::hash(&settled.1), 0x2bca_05ff, "{:#x}", settled.0);
}
