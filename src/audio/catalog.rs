//! A catalog of the effects of [synthesize_sfx] and of the ambiences, with words for choosing
//! one and values measured from the samples of each. They do not tell what a sound is like to
//! hear.
//!
//! The words are fixed, but no measurement is: every one comes from the samples of the WAV file
//! that [Sound::save_wav] writes. Only the time of the event is known from the synthesis. It all
//! runs in a fixed order with exactly rounded operations, so neither the platform nor the number
//! of threads can change a digit.

use std::f64::consts::TAU;
use std::fmt;
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::path::Path;

use rayon::prelude::*;

use super::asmr::write_place;
use super::loudness::loudness_of;
use super::sfx::{CLOTH_SECONDS, CLOTH_SPEEDS, EVENT_FRAME, MAX_STRENGTH, SIZES, WETNESS};
use super::{
    audio_frame_count, invalid, synthesize_sfx, write_ambience, write_pcm, AmbiencePreset,
    AsmrAmbience, AudioProfile, Loudness, Sfx, SfxParams, BRIEF_WINDOW_MS, PCM_MAX, SAMPLE_RATE,
};
use crate::json::Json;
use crate::math::portable::log10_f64;
use crate::math::sin_cos;
use crate::output::replace_file;
use crate::scenes::BuiltinScene;

/// The version of the fields in the JSON of the catalog. Later releases may add fields to a
/// version, and new values to the fields for which `docs/sound-catalog.schema.json` lists the
/// known ones, such as `category`. They do not remove, rename or redefine any.
const SCHEMA_VERSION: u32 = 1;

/// Greatest length in s of an ambience as a [Sound]. All of it is kept in memory for the
/// measurements. [synthesize_wav_with](super::synthesize_wav_with) and
/// [synthesize_asmr](super::synthesize_asmr) write longer ones.
pub const MAX_CATALOG_SECONDS: f32 = 60.0;

/// Lengths in s of an ambience as a [Sound]. One sample is the shortest file.
const DURATIONS: RangeInclusive<f32> = 1.0 / SAMPLE_RATE as f32..=MAX_CATALOG_SECONDS;

/// Length in s of the ambiences in the catalog, which is the default of the `audio` command.
const AMBIENCE_SECONDS: f32 = 5.0;

/// One sound of the catalog with all its settings.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Sound {
    /// The sound of [synthesize_sfx], the same in both channels.
    Effect(Sfx, SfxParams),
    /// The sound of [synthesize_wav_with](super::synthesize_wav_with) with its length in s.
    Ambience(AmbiencePreset, AudioProfile, f32),
    /// The sound of [synthesize_asmr](super::synthesize_asmr) with its length in s.
    Asmr(AsmrAmbience, f32),
}

/// The value of one setting of a [Sound].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum SettingValue {
    Number(f32),
    Integer(u32),
    Choice(&'static str),
}

impl fmt::Display for SettingValue {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Number(value) => value.fmt(f),
            Self::Integer(value) => value.fmt(f),
            Self::Choice(value) => value.fmt(f),
        }
    }
}

impl From<SettingValue> for Json {
    fn from(value: SettingValue) -> Self {
        match value {
            SettingValue::Number(value) => value.into(),
            SettingValue::Integer(value) => value.into(),
            SettingValue::Choice(value) => value.into(),
        }
    }
}

/// The values that a [SoundParameter] accepts.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ParameterValues {
    /// Numbers up to `max`. `min` itself is accepted only if `min_included` is set.
    Number {
        min: f32,
        max: f32,
        min_included: bool,
    },
    /// Whole numbers, with both ends.
    Integer { min: u32, max: u32 },
    /// One of these names.
    Choice(Vec<&'static str>),
}

/// A setting that [Sound::with_setting] can change.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SoundParameter {
    /// Also the name of the option of the `sfx` command, after two dashes.
    pub name: &'static str,
    pub description: &'static str,
    /// `None` for ratios, names and seeds.
    pub unit: Option<&'static str>,
    pub values: ParameterValues,
    /// The value in [SoundEntry::sound].
    pub default: SettingValue,
}

impl SoundParameter {
    /// The parameter behind one of [Sound::settings].
    fn new((name, default): (&'static str, SettingValue)) -> Self {
        let number = |min, max| ParameterValues::Number {
            min,
            max,
            min_included: true,
        };
        let (description, unit, values) = match name {
            "strength" => (
                "How hard the event is. The peak is proportional to it, and harder is brighter.",
                None,
                ParameterValues::Number {
                    min: 0.0,
                    max: MAX_STRENGTH,
                    min_included: false,
                },
            ),
            "size" => (
                "Size relative to the usual one. Larger things sound lower and louder.",
                None,
                number(*SIZES.start(), *SIZES.end()),
            ),
            "seed" => (
                "Each seed gives a slightly different sound of the same kind.",
                None,
                ParameterValues::Integer {
                    min: 0,
                    max: u32::MAX,
                },
            ),
            "wetness" => (
                "Water on the ground, from dry to a film that splashes. Wet snow is duller.",
                None,
                number(*WETNESS.start(), *WETNESS.end()),
            ),
            "seconds" => (
                "Length of the slide.",
                Some("s"),
                number(*CLOTH_SECONDS.start(), *CLOTH_SECONDS.end()),
            ),
            "speed" => (
                "Greatest speed of the slide. Fast cloth sounds louder and brighter.",
                Some("m/s"),
                number(*CLOTH_SPEEDS.start(), *CLOTH_SPEEDS.end()),
            ),
            "scene" => (
                "The built-in scene that the sound belongs to.",
                None,
                ParameterValues::Choice(BuiltinScene::all().iter().map(|s| s.name()).collect()),
            ),
            "duration" => (
                "Length of the sound. The audio command also writes longer ones.",
                Some("s"),
                number(*DURATIONS.start(), *DURATIONS.end()),
            ),
            _ => unreachable!("a setting without a description"),
        };
        Self {
            name,
            description,
            unit,
            values,
            default,
        }
    }

    fn json(&self) -> Json {
        let mut fields = vec![
            ("name", self.name.into()),
            ("description", self.description.into()),
            ("unit", self.unit.into()),
        ];
        match &self.values {
            &ParameterValues::Number {
                min,
                max,
                min_included,
            } => fields.extend([
                ("kind", "number".into()),
                ("min", min.into()),
                ("max", max.into()),
                ("min_included", min_included.into()),
            ]),
            &ParameterValues::Integer { min, max } => fields.extend([
                ("kind", "integer".into()),
                ("min", min.into()),
                ("max", max.into()),
                ("min_included", true.into()),
            ]),
            ParameterValues::Choice(names) => {
                fields.extend([("kind", "choice".into()), ("choices", texts(names))]);
            }
        }
        fields.push(("default", self.default.into()));
        Json::object(fields)
    }
}

/// What kind of event or place a sound of the catalog belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SoundCategory {
    Impact,
    Footstep,
    Water,
    Cloth,
    Ambience,
}

impl SoundCategory {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Impact => "impact",
            Self::Footstep => "footstep",
            Self::Water => "water",
            Self::Cloth => "cloth",
            Self::Ambience => "ambience",
        }
    }
}

/// A sound of the catalog and the words for choosing it.
///
/// ```
/// use symplect3d::audio::SoundEntry;
///
/// let clink = SoundEntry::from_id("impact_glass").unwrap();
/// let small = clink.sound.with_setting("size", "0.5")?;
/// let measured = small.measure()?;
/// assert!(measured.spectral_centroid_hz > clink.sound.measure()?.spectral_centroid_hz);
/// # Ok::<(), std::io::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SoundEntry {
    /// The name of an effect, as from [Sfx::name], or of a profile of the `audio` command.
    pub id: &'static str,
    pub category: SoundCategory,
    pub summary: &'static str,
    /// Moments that the sound was made for.
    pub good_for: &'static [&'static str],
    /// Moments that another sound or setting suits better.
    pub avoid: &'static [&'static str],
    pub tags: &'static [&'static str],
    /// What happens at [SoundMeasurements::sync_s]. `None` for an ambience, which has no event.
    pub sync_point: Option<&'static str>,
    /// The `id` of sounds that go well with this one at the same time or right after it.
    pub layers: &'static [&'static str],
    /// The sound with its usual settings, which the catalog measures.
    pub sound: Sound,
}

impl SoundEntry {
    /// The effects in the order of [Sfx::PRESETS], then the ambiences.
    pub const fn all() -> &'static [Self] {
        &CATALOG
    }

    pub fn from_id(id: &str) -> Option<&'static Self> {
        CATALOG.iter().find(|entry| entry.id == id)
    }

    /// The settings that [Sound::with_setting] can change, with their ranges.
    pub fn parameters(&self) -> Vec<SoundParameter> {
        let settings = self.sound.settings().into_iter();
        settings.map(SoundParameter::new).collect()
    }
}

const fn effect(sfx: Sfx) -> Sound {
    Sound::Effect(sfx, SfxParams::USUAL)
}

const fn scene(profile: AudioProfile) -> Sound {
    Sound::Ambience(AmbiencePreset::SunsetWind, profile, AMBIENCE_SECONDS)
}

const BLOW: Option<&str> = Some("The two bodies touch.");
const HEEL: Option<&str> = Some("The heel lands. The ball of the foot follows.");

static CATALOG: [SoundEntry; 15] = [
    SoundEntry {
        id: "impact_stone",
        category: SoundCategory::Impact,
        summary: "A dry clack of dense stone",
        good_for: &[
            "pebbles and tiles that knock together",
            "a rock that lands on rock",
            "a hard stop of a heavy object",
        ],
        avoid: &[
            "stone that lands on soil, snow or cloth",
            "stone that breaks or crumbles",
        ],
        tags: &["stone", "hard", "dry", "short"],
        sync_point: BLOW,
        layers: &["footstep_limestone", "water_splash"],
        sound: effect(Sfx::PRESETS[0]),
    },
    SoundEntry {
        id: "impact_wood",
        category: SoundCategory::Impact,
        summary: "A short knock of hardwood",
        good_for: &[
            "blocks, boxes and furniture that touch",
            "a knock on a door",
            "a wooden tool that is put down",
        ],
        avoid: &[
            "wood that cracks or creaks",
            "hollow bodies with a long boom",
        ],
        tags: &["wood", "warm", "dry", "short"],
        sync_point: BLOW,
        layers: &["impact_stone", "cloth_rustle"],
        sound: effect(Sfx::PRESETS[1]),
    },
    SoundEntry {
        id: "impact_metal",
        category: SoundCategory::Impact,
        summary: "A steel plate that rings on after the blow",
        good_for: &[
            "metal parts that strike each other",
            "a single accent with a long tail",
        ],
        avoid: &[
            "fast series of blows, whose tails pile up",
            "metal that is held tight or lies on something soft",
        ],
        tags: &["metal", "hard", "ringing", "long"],
        sync_point: BLOW,
        layers: &["impact_stone", "impact_wood"],
        sound: effect(Sfx::PRESETS[2]),
    },
    SoundEntry {
        id: "impact_glass",
        category: SoundCategory::Impact,
        summary: "A clear, high clink of a drinking glass",
        good_for: &["glasses that touch", "small, delicate contacts"],
        avoid: &["glass that breaks", "thick panes and heavy blows"],
        tags: &["glass", "bright", "clear", "ringing"],
        sync_point: BLOW,
        layers: &["water_drop", "impact_wood"],
        sound: effect(Sfx::PRESETS[3]),
    },
    SoundEntry {
        id: "footstep_concrete",
        category: SoundCategory::Footstep,
        summary: "A step in shoes on weathered concrete with some grit",
        good_for: &["streets, stairs and yards", "a person who walks at ease"],
        avoid: &[
            "bare feet and soft floors",
            "a walk that repeats one seed, which sounds mechanical",
        ],
        tags: &["footstep", "concrete", "gritty", "outdoor"],
        sync_point: HEEL,
        layers: &["cloth_rustle", "legacy", "balanced"],
        sound: effect(Sfx::PRESETS[4]),
    },
    SoundEntry {
        id: "footstep_limestone",
        category: SoundCategory::Footstep,
        summary: "A step in shoes on limestone paving with dust and grit",
        good_for: &["old squares, ruins and quarries", "dry, dusty paths"],
        avoid: &[
            "polished indoor floors",
            "a walk that repeats one seed, which sounds mechanical",
        ],
        tags: &["footstep", "stone", "gritty", "dusty"],
        sync_point: HEEL,
        layers: &["cloth_rustle", "balanced"],
        sound: effect(Sfx::PRESETS[5]),
    },
    SoundEntry {
        id: "footstep_basalt",
        category: SoundCategory::Footstep,
        summary: "A step in shoes on hard, dense basalt with little grit",
        good_for: &["rocky shores", "clean, hard stone floors"],
        avoid: &[
            "gravel and loose stones",
            "a walk that repeats one seed, which sounds mechanical",
        ],
        tags: &["footstep", "stone", "hard", "clean"],
        sync_point: HEEL,
        layers: &["water_splash", "cloth_rustle", "asmr-surf"],
        sound: effect(Sfx::PRESETS[6]),
    },
    SoundEntry {
        id: "footstep_snow",
        category: SoundCategory::Footstep,
        summary: "A crunch of fresh snow that is pressed together, without a knock",
        good_for: &["walks through fresh snow", "quiet winter scenes"],
        avoid: &[
            "ice and frozen crust",
            "a walk that repeats one seed, which sounds mechanical",
        ],
        tags: &["footstep", "snow", "soft", "winter"],
        sync_point: HEEL,
        layers: &["cloth_rustle", "asmr-snow"],
        sound: effect(Sfx::PRESETS[7]),
    },
    SoundEntry {
        id: "water_drop",
        category: SoundCategory::Water,
        summary: "A drop that falls into still water",
        good_for: &[
            "drips in caves, basins and gardens",
            "a small, quiet accent",
        ],
        avoid: &[
            "drops on a hard, dry surface",
            "rain, which needs many different drops",
        ],
        tags: &["water", "tonal", "small", "quiet"],
        sync_point: Some("The drop meets the water. The tone of its bubble comes a little later."),
        layers: &["asmr-surf", "asmr-snow"],
        sound: effect(Sfx::PRESETS[8]),
    },
    SoundEntry {
        id: "water_splash",
        category: SoundCategory::Water,
        summary: "A small splash, as from a pebble or a hand",
        good_for: &[
            "an object that falls into water",
            "a hand or foot in a pool",
        ],
        avoid: &["waves and running water", "large bodies that dive in"],
        tags: &["water", "wet", "bubbles"],
        sync_point: Some("The body meets the water."),
        layers: &["water_drop", "impact_stone", "asmr-surf"],
        sound: effect(Sfx::PRESETS[9]),
    },
    SoundEntry {
        id: "cloth_rustle",
        category: SoundCategory::Cloth,
        summary: "Cloth that slides once over cloth",
        good_for: &[
            "a sleeve or a coat in motion",
            "a turn or a reach of a person",
        ],
        avoid: &[
            "cloth that flaps in the wind",
            "leather and stiff rain jackets",
        ],
        tags: &["cloth", "soft", "quiet", "movement"],
        sync_point: Some("The cloth starts to slide."),
        layers: &["footstep_concrete", "footstep_snow"],
        sound: effect(Sfx::PRESETS[10]),
    },
    SoundEntry {
        id: "legacy",
        category: SoundCategory::Ambience,
        summary: "Wind or surf of a built-in scene, mostly below 200 Hz",
        good_for: &[
            "a deep bed on headphones and large speakers",
            "films that already use the sound of v0.3.0",
        ],
        avoid: &["phones and small speakers, which cannot play it"],
        tags: &["bed", "wind", "surf", "low"],
        sync_point: None,
        layers: &["footstep_concrete", "impact_metal"],
        sound: scene(AudioProfile::Legacy),
    },
    SoundEntry {
        id: "balanced",
        category: SoundCategory::Ambience,
        summary: "Wind or surf of a built-in scene with more energy above 200 Hz",
        good_for: &[
            "a bed that small speakers and phones can play",
            "outdoor scenes",
        ],
        avoid: &["quiet scenes with faint details, which it can mask"],
        tags: &["bed", "wind", "surf", "airy"],
        sync_point: None,
        layers: &["footstep_concrete", "footstep_limestone"],
        sound: scene(AudioProfile::Balanced),
    },
    SoundEntry {
        id: "asmr-snow",
        category: SoundCategory::Ambience,
        summary: "Hushed snowfall on leaves, heard from close by",
        good_for: &["quiet winter scenes", "close, calm shots"],
        avoid: &["storms and wide, windy views"],
        tags: &["bed", "snow", "quiet", "close"],
        sync_point: None,
        layers: &["footstep_snow", "cloth_rustle"],
        sound: Sound::Asmr(AsmrAmbience::WinterSnow, AMBIENCE_SECONDS),
    },
    SoundEntry {
        id: "asmr-surf",
        category: SoundCategory::Ambience,
        summary: "Gentle waves on pebbles, heard from close by",
        good_for: &["calm shores", "close shots of water and stones"],
        avoid: &["high waves and storms"],
        tags: &["bed", "surf", "pebbles", "close"],
        sync_point: None,
        layers: &["footstep_basalt", "water_splash"],
        sound: Sound::Asmr(AsmrAmbience::RockyShore, AMBIENCE_SECONDS),
    },
];

impl Sound {
    /// The entry of the catalog for this kind of sound, whatever its settings are.
    pub fn entry(&self) -> &'static SoundEntry {
        let id = match self {
            Self::Effect(sfx, _) => sfx.name(),
            Self::Ambience(_, AudioProfile::Legacy, _) => "legacy",
            Self::Ambience(_, AudioProfile::Balanced, _) => "balanced",
            Self::Asmr(AsmrAmbience::WinterSnow, _) => "asmr-snow",
            Self::Asmr(AsmrAmbience::RockyShore, _) => "asmr-surf",
        };
        SoundEntry::from_id(id).expect("every sound is in the catalog")
    }

    /// The name and the value of each setting.
    pub fn settings(&self) -> Vec<(&'static str, SettingValue)> {
        use SettingValue::{Choice, Integer, Number};
        match *self {
            Self::Effect(sfx, params) => {
                let mut settings = vec![
                    ("strength", Number(params.strength)),
                    ("size", Number(params.size)),
                    ("seed", Integer(params.seed)),
                ];
                match sfx {
                    Sfx::Footstep { wetness, .. } => settings.push(("wetness", Number(wetness))),
                    Sfx::ClothRustle { seconds, speed } => {
                        settings.extend([("seconds", Number(seconds)), ("speed", Number(speed))]);
                    }
                    Sfx::Impact(_) | Sfx::WaterDrop | Sfx::WaterSplash => {}
                }
                settings
            }
            Self::Ambience(preset, _, seconds) => {
                let scene = BuiltinScene::all().iter().find(|s| s.ambience() == preset);
                let scene = scene.expect("every preset belongs to a scene").name();
                vec![("scene", Choice(scene)), ("duration", Number(seconds))]
            }
            Self::Asmr(_, seconds) => vec![("duration", Number(seconds))],
        }
    }

    /// The same sound with one setting read from text, for command lines and other programs.
    /// Returns an error if the sound has no such setting, or if [SoundParameter::values] does
    /// not contain the value.
    pub fn with_setting(mut self, name: &str, value: &str) -> io::Result<Self> {
        let entry = self.entry();
        let refuse = || invalid(&format!("{} has no setting {name:?}", entry.id));
        let mut parameters = entry.parameters().into_iter();
        let parameter = parameters.find(|p| p.name == name).ok_or_else(refuse)?;
        let bad = |wanted: String| invalid(&format!("{name} expects {wanted}, got {value:?}"));
        match (&mut self, parameter.values) {
            (
                sound,
                ParameterValues::Number {
                    min,
                    max,
                    min_included,
                },
            ) => {
                let number = value.parse::<f32>().ok();
                let number =
                    number.filter(|&x| (x > min || (min_included && x == min)) && x <= max);
                let number = number.ok_or_else(|| {
                    bad(if min_included {
                        format!("a number from {min} to {max}")
                    } else {
                        format!("a number above {min}, up to {max}")
                    })
                })?;
                *sound.number(name).ok_or_else(refuse)? = number;
            }
            (Self::Effect(_, params), ParameterValues::Integer { min, max }) => {
                params.seed = value
                    .parse()
                    .map_err(|_| bad(format!("a whole number from {min} to {max}")))?;
            }
            (Self::Ambience(preset, ..), ParameterValues::Choice(names)) => {
                let scene = BuiltinScene::from_name(value);
                *preset = scene
                    .ok_or_else(|| bad(format!("one of {}", names.join(", "))))?
                    .ambience();
            }
            _ => return Err(refuse()),
        }
        Ok(self)
    }

    /// The setting that is a [SettingValue::Number] with this name.
    fn number(&mut self, name: &str) -> Option<&mut f32> {
        match (self, name) {
            (Self::Effect(_, params), "strength") => Some(&mut params.strength),
            (Self::Effect(_, params), "size") => Some(&mut params.size),
            (Self::Effect(Sfx::Footstep { wetness, .. }, _), "wetness") => Some(wetness),
            (Self::Effect(Sfx::ClothRustle { seconds, .. }, _), "seconds") => Some(seconds),
            (Self::Effect(Sfx::ClothRustle { speed, .. }, _), "speed") => Some(speed),
            (Self::Ambience(_, _, seconds) | Self::Asmr(_, seconds), "duration") => Some(seconds),
            _ => None,
        }
    }

    /// Synthesizes the sound and measures it, without a file. Returns an error for settings
    /// outside their ranges.
    pub fn measure(&self) -> io::Result<SoundMeasurements> {
        self.prepare()?.write(&mut io::sink())
    }

    /// Writes the sound as a WAV file, as the `sfx render` command does, and measures it.
    ///
    /// The file of an effect is that of [save_wav_unscaled](super::save_wav_unscaled) with the
    /// same sound in both channels, so the effects keep their levels relative to each other.
    /// That of an ambience is the one of [synthesize_wav_with](super::synthesize_wav_with) or
    /// [synthesize_asmr](super::synthesize_asmr), which all have the same level. Settings outside
    /// their ranges are an error before the path is touched. Other errors and the guarantees are
    /// those of these functions.
    pub fn save_wav<P: AsRef<Path>>(&self, out_path: P) -> io::Result<SoundMeasurements> {
        // Opening a link or a device already empties it, so nothing but the output may fail then.
        let prepared = self.prepare()?;
        replace_file(out_path.as_ref(), |writer| prepared.write(writer))
    }

    /// Finds every error that the settings can cause.
    fn prepare(&self) -> io::Result<Prepared> {
        Ok(match *self {
            Self::Effect(sfx, params) => Prepared::Effect(synthesize_sfx(sfx, params)?),
            Self::Ambience(preset, profile, length) => {
                Prepared::Ambience(preset, profile, ambience_frames(length)?)
            }
            Self::Asmr(place, length) => Prepared::Asmr(place, ambience_frames(length)?),
        })
    }
}

/// A [Sound] whose settings are within their ranges: the samples of an effect, or an ambience
/// with its number of frames.
enum Prepared {
    Effect(Vec<f32>),
    Ambience(AmbiencePreset, AudioProfile, usize),
    Asmr(AsmrAmbience, usize),
}

impl Prepared {
    /// Fails only if the output does.
    fn write(&self, w: &mut impl Write) -> io::Result<SoundMeasurements> {
        let mut frames = Vec::new();
        let heard = |frame| frames.push(frame);
        let mut sync_s = None;
        let metrics = match self {
            Self::Effect(sound) => {
                sync_s = Some(seconds(EVENT_FRAME));
                let stereo = sound.iter().map(|&s| [s; 2]);
                write_pcm(w, sound.len(), PCM_MAX, stereo, heard)?
            }
            &Self::Ambience(preset, profile, length) => {
                write_ambience(w, preset, profile, length, heard)?
            }
            &Self::Asmr(place, length) => write_place(w, place, length, heard)?,
        };
        Ok(SoundMeasurements::new(&frames, metrics.rms_dbfs, sync_s))
    }
}

fn ambience_frames(length: f32) -> io::Result<usize> {
    if !DURATIONS.contains(&length) {
        return Err(invalid(&format!(
            "an ambience of the catalog lasts from one sample to {MAX_CATALOG_SECONDS} s"
        )));
    }
    audio_frame_count(length)
}

/// The time in s of a frame.
fn seconds(frame: usize) -> f64 {
    frame as f64 / f64::from(SAMPLE_RATE)
}

/// What is in the WAV file of a [Sound].
///
/// All times are in s from the start of the file. `None` means that the file is silent, which
/// happens to effects of very little strength, unless a field says otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SoundMeasurements {
    /// Samples of each channel at 48 kHz.
    pub frames: usize,
    pub duration_s: f64,
    /// Time of the event that [SoundEntry::sync_point] names, to be put on the frame of the
    /// picture where it happens. It is the time at which [synthesize_sfx] puts the event and is
    /// not detected in the samples: `start_s` shows when the sound itself begins. `None` for an
    /// ambience only.
    pub sync_s: Option<f64>,
    /// First sample that is not zero.
    pub start_s: Option<f64>,
    /// First sample of at least a tenth of the peak.
    pub onset_s: Option<f64>,
    /// First sample at the peak.
    pub peak_s: Option<f64>,
    /// Last sample of at least a thousandth of the peak, which is 60 dB below it.
    pub decay_end_s: Option<f64>,
    pub sample_peak_dbfs: Option<f64>,
    /// Root mean square of all samples in dBFS.
    pub rms_dbfs: Option<f64>,
    /// Loudness and true peak. The integrated loudness needs at least 400 ms.
    pub loudness: Loudness,
    /// Mean frequency in Hz, weighted by the energy. Brighter sounds have a higher one.
    pub spectral_centroid_hz: Option<f64>,
    /// Frequency in Hz below which 95% of the energy lies.
    pub spectral_rolloff_hz: Option<f64>,
    /// Share of the energy below 200 Hz, from 0 to 1, that small speakers barely play.
    pub energy_below_200_hz: Option<f64>,
}

impl SoundMeasurements {
    fn new(frames: &[[f64; 2]], rms_dbfs: f64, sync_s: Option<f64>) -> Self {
        let envelope = Envelope::of(frames);
        let sounds = envelope.is_some();
        let time = |frame: fn(&Envelope) -> usize| envelope.as_ref().map(frame).map(seconds);
        let peak = envelope.as_ref().map(|e| e.peak as f64 / PCM_MAX);
        let spectrum = sounds.then(|| Spectrum::of(frames));
        Self {
            frames: frames.len(),
            duration_s: seconds(frames.len()),
            sync_s,
            start_s: time(|e| e.start),
            onset_s: time(|e| e.onset),
            peak_s: time(|e| e.top),
            decay_end_s: time(|e| e.decay_end),
            sample_peak_dbfs: peak.map(|peak| 20.0 * log10_f64(peak)),
            rms_dbfs: sounds.then_some(rms_dbfs),
            loudness: loudness_of(frames),
            spectral_centroid_hz: spectrum.as_ref().map(Spectrum::centroid),
            spectral_rolloff_hz: spectrum.as_ref().map(|s| s.rolloff(0.95)),
            energy_below_200_hz: spectrum.as_ref().map(|s| s.share_below(200.0)),
        }
    }

    fn json(&self) -> Json {
        let number = |value: Option<f64>, decimals| value.map(|x| Json::number(x, decimals)).into();
        let time = |value| number(value, 6);
        let level = |value| number(value, 3);
        let loudness = &self.loudness;
        Json::object([
            ("frames", self.frames.into()),
            ("duration_s", time(Some(self.duration_s))),
            ("sync_s", time(self.sync_s)),
            ("start_s", time(self.start_s)),
            ("onset_s", time(self.onset_s)),
            ("peak_s", time(self.peak_s)),
            ("decay_end_s", time(self.decay_end_s)),
            ("sample_peak_dbfs", level(self.sample_peak_dbfs)),
            ("true_peak_dbtp", level(loudness.true_peak_dbtp)),
            ("rms_dbfs", level(self.rms_dbfs)),
            ("integrated_lufs", level(loudness.integrated_lufs)),
            ("max_short_term_lufs", level(loudness.max_short_term_lufs)),
            ("max_momentary_lufs", level(loudness.max_momentary_lufs)),
            ("max_brief_lufs", level(loudness.max_brief_lufs)),
            ("spectral_centroid_hz", number(self.spectral_centroid_hz, 1)),
            ("spectral_rolloff_hz", number(self.spectral_rolloff_hz, 1)),
            ("energy_below_200_hz", number(self.energy_below_200_hz, 4)),
        ])
    }
}

/// The peak of a sound in PCM steps and the frames where the times of [SoundMeasurements] lie.
struct Envelope {
    peak: u64,
    start: usize,
    onset: usize,
    top: usize,
    decay_end: usize,
}

impl Envelope {
    /// Returns `None` for silence.
    fn of(frames: &[[f64; 2]]) -> Option<Self> {
        // Rounding gives back the exact steps, so that a sample of just a tenth or a thousandth
        // of the peak counts.
        let steps = |s: f64| (s.abs() * PCM_MAX).round() as u64;
        let levels = frames.iter().map(|&[l, r]| steps(l).max(steps(r)));
        let start = levels.clone().position(|level| level > 0)?;
        let peak = levels.clone().max()?;
        let reaches = |parts: u64| move |level: u64| parts * level >= peak;
        Some(Self {
            peak,
            start,
            onset: levels.clone().position(reaches(10))?,
            top: levels.clone().position(reaches(1))?,
            decay_end: levels.clone().rposition(reaches(1000))?,
        })
    }
}

/// The energy of a sound at each frequency from 0 to 24 kHz, both channels together.
struct Spectrum {
    energy: Vec<f64>,
    /// Distance of the frequencies in Hz.
    spacing: f64,
}

impl Spectrum {
    /// Takes the whole sound at once, with silence after it.
    fn of(frames: &[[f64; 2]]) -> Self {
        let n = frames.len().next_power_of_two().max(2);
        // One transform does both channels, one as the real and one as the imaginary part.
        let mut wave = frames.to_vec();
        wave.resize(n, [0.0; 2]);
        transform(&mut wave);
        let power = |k: usize| wave[k][0] * wave[k][0] + wave[k][1] * wave[k][1];
        // In the sum of a frequency and its negative, the products of the channels cancel.
        let energy = (0..=n / 2).map(|k| match k {
            0 => power(0),
            k if k == n / 2 => power(k),
            k => power(k) + power(n - k),
        });
        Self {
            energy: energy.collect(),
            spacing: f64::from(SAMPLE_RATE) / n as f64,
        }
    }

    fn total(&self) -> f64 {
        self.energy.iter().sum()
    }

    fn lines(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        let energy = self.energy.iter().enumerate();
        energy.map(|(k, &energy)| (k as f64 * self.spacing, energy))
    }

    fn centroid(&self) -> f64 {
        self.lines().map(|(hz, energy)| hz * energy).sum::<f64>() / self.total()
    }

    /// The lowest frequency up to which this share of the energy lies.
    fn rolloff(&self, share: f64) -> f64 {
        let wanted = share * self.total();
        let mut sum = 0.0;
        let mut lines = self.lines();
        let found = lines.find(|(_, energy)| {
            sum += energy;
            sum >= wanted
        });
        found.map_or(f64::from(SAMPLE_RATE) / 2.0, |(hz, _)| hz)
    }

    fn share_below(&self, limit: f64) -> f64 {
        let below = self.lines().take_while(|(hz, _)| *hz < limit);
        below.map(|(_, energy)| energy).sum::<f64>() / self.total()
    }
}

/// The discrete Fourier transform of complex numbers, whose count is a power of two.
fn transform(wave: &mut [[f64; 2]]) {
    let n = wave.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            wave.swap(i, j);
        }
    }
    // Up to half a turn, where the series of sin_cos ends within 3e-14 of the cosine.
    let turns: Vec<_> = (0..n / 2)
        .map(|k| sin_cos(-TAU * k as f64 / n as f64))
        .collect();
    let mut half = 1;
    while half < n {
        let step = n / (2 * half);
        for block in wave.chunks_exact_mut(2 * half) {
            let (low, high) = block.split_at_mut(half);
            let turns = turns.iter().step_by(step);
            for ((a, b), (sin, cos)) in low.iter_mut().zip(high).zip(turns) {
                let turned = [b[0] * cos - b[1] * sin, b[0] * sin + b[1] * cos];
                *b = [a[0] - turned[0], a[1] - turned[1]];
                *a = [a[0] + turned[0], a[1] + turned[1]];
            }
        }
        half *= 2;
    }
}

/// A [Sound] with its measurements.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SoundReport {
    pub sound: Sound,
    pub measured: SoundMeasurements,
}

impl SoundReport {
    /// Reports what [Sound::measure] or [Sound::save_wav] returned for `sound`.
    pub const fn new(sound: Sound, measured: SoundMeasurements) -> Self {
        Self { sound, measured }
    }

    /// The entry of the catalog, the settings and the measurements as JSON. The file
    /// `docs/sound-catalog.schema.json` describes the fields.
    pub fn to_json(&self) -> String {
        document("sound", [("sound", self.json())])
    }

    /// [SoundReport::to_json] with the `path` of the file that [Sound::save_wav] wrote.
    pub fn to_json_with_path(&self, path: &Path) -> String {
        let path = path.display().to_string();
        let fields = [("path", path.as_str().into()), ("sound", self.json())];
        document("sound", fields)
    }

    fn json(&self) -> Json {
        let entry = self.sound.entry();
        let settings = self.sound.settings().into_iter();
        Json::object([
            ("id", entry.id.into()),
            ("category", entry.category.name().into()),
            ("summary", entry.summary.into()),
            ("good_for", texts(entry.good_for)),
            ("avoid", texts(entry.avoid)),
            ("tags", texts(entry.tags)),
            (
                "parameters",
                Json::list(entry.parameters().iter().map(SoundParameter::json)),
            ),
            ("sync_point", entry.sync_point.into()),
            ("layers", texts(entry.layers)),
            (
                "settings",
                Json::object(settings.map(|(name, value)| (name, value.into()))),
            ),
            ("measured", self.measured.json()),
        ])
    }
}

/// Synthesizes and measures every sound of [SoundEntry::all] with its usual settings, in this
/// order. Uses the threads of Rayon, whose number does not change the result.
pub fn measure_catalog() -> io::Result<Vec<SoundReport>> {
    let entries = SoundEntry::all().par_iter();
    entries
        .map(|entry| Ok(SoundReport::new(entry.sound, entry.sound.measure()?)))
        .collect()
}

/// Reports, such as those of [measure_catalog], as one JSON document. The file
/// `docs/sound-catalog.schema.json` describes the fields.
pub fn sound_catalog_json(reports: &[SoundReport]) -> String {
    let sounds = reports.iter().map(SoundReport::json);
    document("sound_catalog", [("sounds", Json::list(sounds))])
}

fn document(kind: &str, content: impl IntoIterator<Item = (&'static str, Json)>) -> String {
    let head = [
        ("schema_version", SCHEMA_VERSION.into()),
        ("type", kind.into()),
        ("sample_rate_hz", SAMPLE_RATE.into()),
        ("brief_window_ms", BRIEF_WINDOW_MS.into()),
    ];
    Json::object(head.into_iter().chain(content)).to_string()
}

fn texts(texts: &[&str]) -> Json {
    Json::list(texts.iter().map(|&text| text.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each channel has a tone, at a line of the spectrum of 32,768 frames.
    // The standard cosine is independent of the one that the transform uses.
    #[allow(clippy::disallowed_methods)]
    fn tones(left: (usize, f64), right: (usize, f64)) -> Spectrum {
        let tone = |i: usize, (line, gain): (usize, f64)| {
            gain * (TAU * (i * line % 32_768) as f64 / 32_768.0).cos()
        };
        let frames: Vec<_> = (0..32_768)
            .map(|i| [tone(i, left), tone(i, right)])
            .collect();
        Spectrum::of(&frames)
    }

    #[test]
    fn shares_of_the_peak_are_exact_in_pcm_steps() {
        let max = PCM_MAX as i32;
        for thousandth in 1..=max / 1000 {
            // A sample of just the share counts and one that is a single step lower does not.
            let peak = 1000 * thousandth;
            let steps = [peak / 10 - 1, peak / 10, peak, thousandth, thousandth - 1];
            let left = steps.map(|step| [f64::from(step) / PCM_MAX, 0.0]);
            let right = left.map(|[level, _]| [0.0, -level]);
            for frames in [left, right] {
                let found = Envelope::of(&frames).unwrap();
                assert_eq!(found.peak, peak as u64);
                let found = [found.onset, found.top, found.decay_end];
                assert_eq!(found, [1, 2, 3], "peak {peak}");
            }
        }
    }

    #[test]
    fn a_spectrum_adds_the_energies_of_both_channels() {
        // The same line in both channels, where a sum of the channels would be silent.
        let spectrum = tones((1_000, 0.5), (1_000, -0.5));
        let hz = 1_000.0 * 48_000.0 / 32_768.0;
        assert!((spectrum.centroid() - hz).abs() < 1e-6);
        assert_eq!(spectrum.rolloff(0.95), hz);
        // The energy of the samples times their number, by Parseval.
        let wanted = 32_768.0 * 32_768.0 * 0.25;
        assert!((spectrum.total() / wanted - 1.0).abs() < 1e-9);

        // Three quarters of the energy at line 100 (146 Hz) and a quarter at line 8,192 (12 kHz).
        let spectrum = tones((100, 0.75_f64.sqrt()), (8_192, 0.5));
        let hz = 100.0 * 48_000.0 / 32_768.0;
        assert!((spectrum.centroid() - (0.75 * hz + 0.25 * 12_000.0)).abs() < 1e-6);
        assert!((spectrum.share_below(200.0) - 0.75).abs() < 1e-9);
        assert_eq!(spectrum.rolloff(0.7), hz);
        assert_eq!(spectrum.rolloff(0.8), 12_000.0);
    }

    #[test]
    fn a_spectrum_counts_its_first_and_last_line_once() {
        let steady = Spectrum::of(&[[0.5, 0.0]; 4]);
        assert_eq!(steady.energy, [4.0, 0.0, 0.0]);
        let fastest = Spectrum::of(&[[0.5, 0.0], [-0.5, 0.0], [0.5, 0.0], [-0.5, 0.0]]);
        assert_eq!(fastest.energy, [0.0, 0.0, 4.0]);
        assert_eq!(fastest.rolloff(0.95), 24_000.0);
    }
}
