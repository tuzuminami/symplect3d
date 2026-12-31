//! A timeline of sounds for the events of a scene, mixed for a listener.

use std::cmp::Ordering;
use std::f64::consts::LN_10;
use std::io;

use glam::{DVec3, Vec3};
use rayon::prelude::*;

use super::sfx::{check_sfx, EVENT_FRAME};
use super::{
    ambience, asmr, audio_frame_count, invalid, synthesize_sfx, usual_gain, Samples, SettingValue,
    Sound, PCM_MAX, SAMPLE_RATE,
};
use crate::camera::Camera;

/// Greatest distance in s of an event from the start of the mix.
const MAX_TIME_S: f64 = 1e6;
/// Length in frames of the ramp at an end of the mix that cuts a sound, 5 ms.
const RAMP: f64 = 240.0;
/// Effects synthesized at a time.
const BATCH: usize = 64;

/// An effect at the time and the place of an event.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SoundEvent {
    /// Time of the event in s from the start of the mix, at most 1e6 s from it.
    pub time: f64,
    /// The sound, which must be a [Sound::Effect].
    pub sound: Sound,
    /// Gain in dB, from -100 to 20.
    pub gain_db: f32,
    /// Place in the world in the unit of the scene, usually m. `None` is heard in the middle at
    /// full level, wherever the listener is.
    pub position: Option<Vec3>,
}

impl SoundEvent {
    /// A sound without a place and with a gain of 0 dB.
    pub const fn new(time: f64, sound: Sound) -> Self {
        Self {
            time,
            sound,
            gain_db: 0.0,
            position: None,
        }
    }

    /// The same event at a place in the world.
    pub const fn at(mut self, position: Vec3) -> Self {
        self.position = Some(position);
        self
    }

    /// The same event with another gain in dB.
    pub const fn with_gain(mut self, gain_db: f32) -> Self {
        self.gain_db = gain_db;
        self
    }
}

/// An ambience under the whole mix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundBed {
    /// The sound, which must not be a [Sound::Effect]. It is as long as the mix, whatever length
    /// it has itself, and fades in and out like the file of the ambience.
    pub sound: Sound,
    /// Gain in dB relative to the level of its file, -17 dBFS RMS or less, from -100 to 20. Start
    /// at about -20 dB, so that it stays below most effects.
    pub gain_db: f32,
}

/// The place and the direction of the ears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listener {
    pub position: Vec3,
    /// Where the listener looks, of any length.
    pub forward: Vec3,
    /// Up for the listener, of any length and not along `forward`.
    pub up: Vec3,
}

impl Default for Listener {
    /// At the origin, looking along -Z with +Y up.
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            up: Vec3::Y,
        }
    }
}

impl From<&Camera> for Listener {
    fn from(camera: &Camera) -> Self {
        Self {
            position: camera.position,
            forward: camera.forward,
            up: camera.up,
        }
    }
}

impl Listener {
    /// Gain for the distance of a place, and the gains of both channels for its direction.
    fn hear(&self, place: Vec3, reference: f64) -> io::Result<(f64, [f64; 2])> {
        if !(self.position.is_finite() && self.forward.is_finite() && self.up.is_finite()) {
            return Err(invalid("the listener must be finite"));
        }
        let [forward, up] = [self.forward, self.up].map(|v| v.as_dvec3());
        let right = forward.cross(up);
        let length = right.length();
        // True for a direction of length zero as well.
        if length <= 1e-6 * forward.length() * up.length() {
            return Err(invalid(
                "the listener needs a forward and an up direction that are not parallel",
            ));
        }
        let way: DVec3 = place.as_dvec3() - self.position.as_dvec3();
        let distance = way.length().max(reference);
        let side = (way.dot(right / length) / distance).clamp(-1.0, 1.0);
        Ok((
            reference / distance,
            [(1.0 - side).sqrt(), (1.0 + side).sqrt()],
        ))
    }
}

/// Effects at the times of events, over ambiences.
///
/// ```
/// use symplect3d::audio::{
///     save_wav_at_loudness, Listener, LoudnessMeasure, LoudnessTarget, SoundBed, SoundEntry,
///     SoundEvent, SoundTimeline,
/// };
/// use symplect3d::glam::Vec3;
///
/// let sound = |id| SoundEntry::from_id(id).unwrap().sound;
/// let mut timeline = SoundTimeline::new(2.0);
/// timeline.beds.push(SoundBed { sound: sound("asmr-surf"), gain_db: -22.0 });
/// // A stone lands 3 m ahead and 1 m to the right, half a second into the mix.
/// let place = Vec3::new(1.0, 0.0, -3.0);
/// timeline.events.push(SoundEvent::new(0.5, sound("impact_stone")).at(place));
///
/// let mix = timeline.mix(|_| Listener::default())?;
/// assert_eq!(mix.events[0].frame, 24_000);
/// assert!(mix.events[0].gains[1] > mix.events[0].gains[0]);
///
/// let target = LoudnessTarget {
///     measure: LoudnessMeasure::Integrated,
///     lufs: -20.0,
///     max_true_peak_dbtp: -1.0,
/// };
/// # let path = std::env::temp_dir().join(format!("symplect3d-mix-{}.wav", std::process::id()));
/// let report = save_wav_at_loudness(&mix.samples, target, &path)?;
/// assert!(report.loudness.true_peak_dbtp.unwrap() <= -1.0);
/// # std::fs::remove_file(path)?;
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SoundTimeline {
    /// Length of the mix in s, with the limits of [audio_frame_count].
    pub seconds: f32,
    /// Events in any order.
    pub events: Vec<SoundEvent>,
    /// Ambiences in any order.
    pub beds: Vec<SoundBed>,
    /// Distance up to which an event has its full level, above 0. Beyond it the level falls by
    /// 6 dB for each doubling of the distance. 1 for a new timeline.
    pub reference_distance: f32,
    /// Greatest number of effects that sound at the same time, at least 1. 32 for a new
    /// timeline.
    pub max_voices: usize,
}

/// The sound of a [SoundTimeline].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SoundMix {
    /// Stereo samples at 48 kHz, where 1 is full scale. Loud mixes exceed it.
    /// [save_wav_at_loudness](super::save_wav_at_loudness) brings them below a limit.
    pub samples: Vec<[f32; 2]>,
    /// What became of each event, in the order of [SoundTimeline::events].
    pub events: Vec<PlacedSound>,
}

/// An event in a [SoundMix].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct PlacedSound {
    /// The frame closest to the time of the event, where its sound has its sync point.
    pub frame: i64,
    /// Gains of the left and the right channel. Zero if the event is not in the mix.
    pub gains: [f64; 2],
    pub status: EventStatus,
}

/// How much of a sound is in the mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EventStatus {
    /// The sound is complete.
    Whole,
    /// The start or the end of the mix cuts the sound. A ramp of 5 ms avoids a click.
    Cut,
    /// The sound ends before the mix starts, or starts after it ends.
    Outside,
    /// Left out because of [SoundTimeline::max_voices].
    OverLimit,
}

/// A sound on its way into the mix.
struct Voice {
    event: usize,
    start: i64,
    sound: Vec<f32>,
    gains: [f64; 2],
    /// The peak of what the mix gets from it, for the comparison with other voices.
    peak: f64,
}

impl Voice {
    fn end(&self) -> i64 {
        self.start + self.sound.len() as i64
    }

    /// The frames within a mix of `total` frames and their samples, with a ramp at each end of the
    /// mix that cuts the sound, before the gains.
    fn within(&self, total: i64) -> impl Iterator<Item = (usize, f64)> + '_ {
        let (early, late) = self.cuts(total);
        (self.start.max(0)..self.end().min(total)).map(move |frame| {
            let mut edge = 1.0_f64;
            if early {
                edge = edge.min(frame as f64 / RAMP);
            }
            if late {
                edge = edge.min((total - 1 - frame) as f64 / RAMP);
            }
            let sample = f64::from(self.sound[(frame - self.start) as usize]);
            (frame as usize, sample * edge)
        })
    }

    /// Whether the start and the end of the mix cut the sound.
    fn cuts(&self, total: i64) -> (bool, bool) {
        (self.start < 0, self.end() > total)
    }

    fn add_to(&self, mix: &mut [[f64; 2]]) -> PlacedSound {
        let total = mix.len() as i64;
        for (frame, sample) in self.within(total) {
            for (sum, gain) in mix[frame].iter_mut().zip(self.gains) {
                *sum += sample * gain;
            }
        }
        PlacedSound {
            frame: self.start + EVENT_FRAME as i64,
            gains: self.gains,
            status: match self.cuts(total) {
                (false, false) => EventStatus::Whole,
                _ => EventStatus::Cut,
            },
        }
    }
}

impl SoundTimeline {
    /// A timeline without sounds.
    pub const fn new(seconds: f32) -> Self {
        Self {
            seconds,
            events: Vec::new(),
            beds: Vec::new(),
            reference_distance: 1.0,
            max_voices: 32,
        }
    }

    /// Mixes the sounds as `listener` hears them. It gets the time of each event that has a
    /// position, or the closer end of the mix for an event outside of it. For a moving camera
    /// return its [Listener] at that time. A sound keeps the distance and the direction that it
    /// has at its event.
    ///
    /// - The sync point of a sound is at the frame closest to the event, so it is at most half a
    ///   sample away. The time that sound takes through the air is left out.
    /// - Direction is a matter of the levels of the two channels at constant power. Front and back
    ///   sound the same, and a place closer than [Self::reference_distance] moves to the middle.
    /// - If more than [Self::max_voices] effects overlap, one is left out from its start, so that
    ///   no sound breaks off: the one with the lowest peak in the mix, in the louder channel and
    ///   after the cuts at the ends of the mix. Of equal ones the later one goes.
    /// - The order of the events and the beds does not matter.
    ///
    /// The effects are synthesized in parallel and added in a fixed order, so the samples have the
    /// same bits for any number of threads and on any platform. A minute of the mix takes about
    /// 70 MB of memory while it is made.
    ///
    /// Returns an error for a setting outside its range, an ambience as an event, an effect as a
    /// bed, a listener that is not finite or looks along its up direction, or a mix that does not
    /// fit into memory.
    pub fn mix(&self, listener: impl Fn(f64) -> Listener) -> io::Result<SoundMix> {
        let total = audio_frame_count(self.seconds)?;
        self.check()?;
        // Distance and direction of every event.
        let mut heard = Vec::with_capacity(self.events.len());
        for (i, event) in self.events.iter().enumerate() {
            heard.push(match event.position {
                Some(place) => {
                    let time = event.time.clamp(0.0, f64::from(self.seconds));
                    listener(time)
                        .hear(place, f64::from(self.reference_distance))
                        .map_err(|e| invalid(&format!("event {i}: {e}")))?
                }
                None => (1.0, [1.0; 2]),
            });
        }

        let mut mix = Vec::new();
        mix.try_reserve_exact(total).map_err(io::Error::other)?;
        mix.resize(total, [0.0_f64; 2]);
        self.add_beds(&mut mix);

        let start = |i: usize| {
            (self.events[i].time * f64::from(SAMPLE_RATE)).round() as i64 - EVENT_FRAME as i64
        };
        let mut placed: Vec<_> = (0..self.events.len())
            .map(|i| PlacedSound {
                frame: start(i) + EVENT_FRAME as i64,
                gains: [0.0; 2],
                status: EventStatus::Outside,
            })
            .collect();
        let mut order: Vec<_> = (0..self.events.len())
            .filter(|&i| start(i) < total as i64)
            .collect();
        order.sort_by(|&a, &b| {
            let [a, b] = [a, b].map(|i| &self.events[i]);
            let place = |e: &SoundEvent| e.position.map(|p| p.to_array().map(f32::to_bits));
            a.time
                .total_cmp(&b.time)
                .then_with(|| compare((&a.sound, a.gain_db), (&b.sound, b.gain_db)))
                .then_with(|| place(a).cmp(&place(b)))
        });

        // Voices that can still turn out to be over the limit.
        let mut open: Vec<Voice> = Vec::new();
        for batch in order.chunks(BATCH) {
            let sounds = batch.par_iter().map(|&i| match self.events[i].sound {
                Sound::Effect(sfx, params) => synthesize_sfx(sfx, params),
                _ => Err(invalid("an event needs an effect")),
            });
            let sounds: Vec<_> = sounds.collect::<io::Result<_>>()?;
            for (&event, sound) in batch.iter().zip(sounds) {
                let (near, sides) = heard[event];
                let gain = gain_of(self.events[event].gain_db) * near;
                let mut voice = Voice {
                    event,
                    start: start(event),
                    sound,
                    gains: sides.map(|side| gain * side),
                    peak: 0.0,
                };
                let samples = voice.within(total as i64);
                let peak = samples.fold(0.0_f64, |peak, (_, s)| peak.max(s.abs()));
                voice.peak = peak * voice.gains[0].max(voice.gains[1]);
                if voice.end() <= 0 {
                    continue;
                }
                open.retain(|earlier| {
                    let sounds_on = earlier.end() > voice.start;
                    if !sounds_on {
                        placed[earlier.event] = earlier.add_to(&mut mix);
                    }
                    sounds_on
                });
                open.push(voice);
                if open.len() > self.max_voices {
                    let mut quietest = 0;
                    for (i, voice) in open.iter().enumerate() {
                        if voice.peak <= open[quietest].peak {
                            quietest = i;
                        }
                    }
                    placed[open.remove(quietest).event].status = EventStatus::OverLimit;
                }
            }
        }
        for voice in open {
            placed[voice.event] = voice.add_to(&mut mix);
        }

        let mut samples = Vec::new();
        samples.try_reserve_exact(total).map_err(io::Error::other)?;
        samples.extend(mix.into_iter().map(|frame| frame.map(|s| s as f32)));
        Ok(SoundMix {
            samples,
            events: placed,
        })
    }

    /// Finds every setting outside its range.
    fn check(&self) -> io::Result<()> {
        if !(self.reference_distance > 0.0 && self.reference_distance.is_finite()) {
            return Err(invalid(
                "the reference distance must be finite and above zero",
            ));
        }
        if self.max_voices == 0 {
            return Err(invalid("a mix needs at least one voice"));
        }
        for (i, event) in self.events.iter().enumerate() {
            let wrong = |message: &str| Err(invalid(&format!("event {i}: {message}")));
            if !(-MAX_TIME_S..=MAX_TIME_S).contains(&event.time) {
                return wrong("the time must be finite and within 1e6 seconds");
            }
            if !event.position.is_none_or(Vec3::is_finite) {
                return wrong("the position must be finite");
            }
            check_gain(event.gain_db).or_else(|e| wrong(&e.to_string()))?;
            let Sound::Effect(sfx, params) = event.sound else {
                return wrong("an ambience has no moment to place, use it as a bed");
            };
            check_sfx(sfx, params).or_else(|e| wrong(&e.to_string()))?;
        }
        for (i, bed) in self.beds.iter().enumerate() {
            let wrong = |message: &str| Err(invalid(&format!("bed {i}: {message}")));
            check_gain(bed.gain_db).or_else(|e| wrong(&e.to_string()))?;
            if matches!(bed.sound, Sound::Effect(..)) {
                return wrong("an effect cannot last for a whole mix, use it as an event");
            }
        }
        Ok(())
    }

    fn add_beds(&self, mix: &mut [[f64; 2]]) {
        let mut beds: Vec<_> = self.beds.iter().collect();
        beds.sort_by(|a, b| compare((&a.sound, a.gain_db), (&b.sound, b.gain_db)));
        for bed in beds {
            let total = mix.len();
            let samples = || -> Samples {
                match bed.sound {
                    Sound::Ambience(preset, profile, _) => ambience(preset, profile, total),
                    Sound::Asmr(place, _) => asmr::place(place, total),
                    // Refused by the check.
                    Sound::Effect(..) => Box::new(std::iter::empty()),
                }
            };
            let gain = usual_gain(total, samples()) / PCM_MAX * gain_of(bed.gain_db);
            for (sums, frame) in mix.iter_mut().zip(samples()) {
                for (sum, sample) in sums.iter_mut().zip(frame) {
                    *sum += f64::from(sample) * gain;
                }
            }
        }
    }
}

fn check_gain(gain_db: f32) -> io::Result<()> {
    if (-100.0..=20.0).contains(&gain_db) {
        Ok(())
    } else {
        Err(invalid("the gain must be from -100 to 20 dB"))
    }
}

/// The factor of a gain in dB. 0 dB is exactly 1.
fn gain_of(gain_db: f32) -> f64 {
    crate::math::portable::exp_f64(f64::from(gain_db) * (LN_10 / 20.0))
}

/// An order of sounds that depends on nothing but their settings.
fn compare(a: (&Sound, f32), b: (&Sound, f32)) -> Ordering {
    let key = |(sound, gain_db): (&Sound, f32)| {
        let settings = sound.settings().into_iter().map(|(_, value)| match value {
            SettingValue::Number(x) => (x.to_bits(), ""),
            SettingValue::Integer(x) => (x, ""),
            SettingValue::Choice(name) => (0, name),
        });
        let settings: Vec<_> = settings.collect();
        (sound.entry().id, settings, gain_db.to_bits())
    };
    key(a).cmp(&key(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AmbiencePreset, AsmrAmbience, AudioProfile};

    #[test]
    fn beds_are_added_in_one_order() {
        let wind = Sound::Ambience(AmbiencePreset::SunsetWind, AudioProfile::Balanced, 1.0);
        let snow = Sound::Asmr(AsmrAmbience::WinterSnow, 1.0);
        // The sums before they become f32, where the order of three summands shows.
        let sums = |beds: [(Sound, f32); 3]| {
            let mut timeline = SoundTimeline::new(1.0);
            let bed = |(sound, gain_db)| SoundBed { sound, gain_db };
            timeline.beds.extend(beds.map(bed));
            let mut mix = vec![[0.0; 2]; 4_800];
            timeline.add_beds(&mut mix);
            mix.into_iter()
                .map(|frame| frame.map(f64::to_bits))
                .collect::<Vec<_>>()
        };
        // Different ambiences, and one ambience at different gains.
        for [a, b, c] in [
            [(wind, -1.0), (snow, -2.0), (wind, -3.0)],
            [(snow, -1.0), (snow, -2.0), (snow, -3.0)],
        ] {
            let first = sums([a, b, c]);
            assert!(first.iter().flatten().any(|&bits| bits != 0));
            for other in [[c, b, a], [b, c, a], [c, a, b]] {
                assert!(sums(other) == first);
            }
        }
    }
}
