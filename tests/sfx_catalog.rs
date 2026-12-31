//! The catalog of sounds: complete, and with values that are those of the WAV files.
#![allow(clippy::disallowed_methods)]
use std::collections::HashSet;
use std::f64::consts::TAU;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;
use symplect3d::audio::{
    measure_catalog, measure_loudness, save_wav_unscaled, sound_catalog_json, synthesize_asmr,
    synthesize_sfx, synthesize_wav_with, AmbiencePreset, AsmrAmbience, AudioProfile,
    FootstepGround, ImpactMaterial, ParameterValues, SettingValue, Sfx, SfxParams, Sound,
    SoundCategory, SoundEntry, SoundMeasurements, SoundReport, MAX_CATALOG_SECONDS,
};

const PCM_MAX: f64 = 8_388_607.0;

/// A path for one file, which is removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("symplect3d-catalog-{}-{id}.wav", std::process::id());
        Self(std::env::temp_dir().join(name))
    }

    fn read(&self) -> Vec<u8> {
        fs::read(&self.0).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn entry(id: &str) -> &'static SoundEntry {
    SoundEntry::from_id(id).unwrap()
}

fn with(sound: Sound, settings: &[(&str, &str)]) -> Sound {
    settings.iter().fold(sound, |sound, (name, value)| {
        sound.with_setting(name, value).unwrap()
    })
}

/// Every sound of the catalog, with ambiences short enough for tests without optimization,
/// and some with other settings.
fn sounds() -> Vec<Sound> {
    let mut sounds: Vec<_> = SoundEntry::all()
        .iter()
        .map(|entry| match entry.category {
            SoundCategory::Ambience => with(entry.sound, &[("duration", "0.7")]),
            _ => entry.sound,
        })
        .collect();
    sounds.extend([
        with(
            entry("footstep_basalt").sound,
            &[("wetness", "1"), ("seed", "9")],
        ),
        with(
            entry("cloth_rustle").sound,
            &[("seconds", "0.1"), ("speed", "3")],
        ),
        with(
            entry("impact_metal").sound,
            &[("strength", "0.05"), ("size", "0.25")],
        ),
        with(
            entry("balanced").sound,
            &[("scene", "shore"), ("duration", "0.3")],
        ),
    ]);
    sounds
}

#[test]
fn every_effect_and_ambience_has_one_entry_with_all_its_words() {
    let all = SoundEntry::all();
    let ids: Vec<_> = all.iter().map(|entry| entry.id).collect();
    let mut wanted: Vec<_> = Sfx::PRESETS.iter().map(|sfx| sfx.name()).collect();
    // The names that the `audio` command takes for --profile.
    wanted.extend(["legacy", "balanced", "asmr-snow", "asmr-surf"]);
    assert_eq!(ids, wanted);
    let sentences = |texts: &[&str]| {
        let different: HashSet<_> = texts.iter().collect();
        !texts.is_empty() && different.len() == texts.len() && texts.iter().all(|t| !t.is_empty())
    };
    for (i, entry) in all.iter().enumerate() {
        let id = entry.id;
        assert_eq!(SoundEntry::from_id(id), Some(entry));
        assert_eq!(entry.sound.entry(), entry);
        assert!(!entry.summary.is_empty(), "{id}");
        for texts in [entry.good_for, entry.avoid, entry.tags, entry.layers] {
            assert!(sentences(texts), "{id}: {texts:?}");
        }
        for layer in entry.layers {
            assert!(ids.contains(layer) && *layer != id, "{id}: {layer}");
        }
        // The effects come first and have an event, the ambiences have none.
        match (Sfx::PRESETS.get(i), entry.sound) {
            (Some(&preset), Sound::Effect(sfx, params)) => {
                assert_eq!((sfx, params), (preset, SfxParams::default()), "{id}");
                assert!(entry.sync_point.is_some_and(|s| !s.is_empty()), "{id}");
                let kind = match sfx {
                    Sfx::Impact(_) => SoundCategory::Impact,
                    Sfx::Footstep { .. } => SoundCategory::Footstep,
                    Sfx::WaterDrop | Sfx::WaterSplash => SoundCategory::Water,
                    Sfx::ClothRustle { .. } => SoundCategory::Cloth,
                    _ => panic!("no category for {id}"),
                };
                assert_eq!(entry.category, kind, "{id}");
            }
            (None, Sound::Ambience(..) | Sound::Asmr(..)) => {
                assert_eq!(entry.sync_point, None, "{id}");
                assert_eq!(entry.category, SoundCategory::Ambience, "{id}");
            }
            _ => panic!("{id} is in the wrong place"),
        }
    }
    for id in ["", "Impact_stone", "impact", "asmr"] {
        assert_eq!(SoundEntry::from_id(id), None);
    }
}

#[test]
fn a_setting_changes_only_itself_and_reaches_the_synthesizer() {
    let params = SfxParams {
        strength: 0.25,
        size: 2.5,
        seed: 7,
    };
    let common = [("strength", "0.25"), ("size", "2.5"), ("seed", "7")];
    let effect = |id: &str, more: &[(&str, &str)]| with(with(entry(id).sound, &common), more);
    let step = Sfx::Footstep {
        ground: FootstepGround::Snow,
        wetness: 0.5,
    };
    let rustle = Sfx::ClothRustle {
        seconds: 1.5,
        speed: 2.0,
    };
    let more = [("seconds", "1.5"), ("speed", "2")];
    assert_eq!(
        effect("footstep_snow", &[("wetness", "0.5")]),
        Sound::Effect(step, params)
    );
    assert_eq!(effect("cloth_rustle", &more), Sound::Effect(rustle, params));
    let stone = Sfx::Impact(ImpactMaterial::Stone);
    assert_eq!(effect("impact_stone", &[]), Sound::Effect(stone, params));
    // The short names of the scenes work as in the other commands.
    for scene in ["shore", "snow_shore_macro"] {
        let surf = with(
            entry("balanced").sound,
            &[("scene", scene), ("duration", "2")],
        );
        let preset = AmbiencePreset::SnowShoreSurf;
        assert_eq!(surf, Sound::Ambience(preset, AudioProfile::Balanced, 2.0));
    }
    let snow = with(entry("asmr-snow").sound, &[("duration", "2")]);
    assert_eq!(snow, Sound::Asmr(AsmrAmbience::WinterSnow, 2.0));

    // Only the settings of its own kind.
    for entry in SoundEntry::all() {
        let names: Vec<_> = entry.parameters().iter().map(|p| p.name).collect();
        let settings: Vec<_> = entry
            .sound
            .settings()
            .iter()
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(names, settings);
        for name in [
            "strength", "size", "seed", "wetness", "seconds", "speed", "scene", "duration", "",
            "id",
        ] {
            let value = if name == "scene" { "pole" } else { "1" };
            let result = entry.sound.with_setting(name, value);
            assert_eq!(result.is_ok(), names.contains(&name), "{} {name}", entry.id);
        }
    }
}

/// The next number that an `f32` can hold, in the direction of `sign`.
fn beyond(x: f32, sign: i32) -> f32 {
    if x == 0.0 {
        return sign as f32 * f32::from_bits(1);
    }
    f32::from_bits(x.to_bits().wrapping_add_signed(sign * x.signum() as i32))
}

#[test]
fn the_ranges_are_those_of_the_synthesizer_to_the_last_bit() {
    for entry in SoundEntry::all() {
        for parameter in entry.parameters() {
            let name = parameter.name;
            let set = |value: &str| entry.sound.with_setting(name, value);
            let context = format!("{} {name}", entry.id);
            assert!(!parameter.description.is_empty(), "{context}");
            let default = set(&parameter.default.to_string()).unwrap();
            assert_eq!(default, entry.sound, "{context}");
            for text in ["", "oops", "NaN", "inf", "-inf", "-1", "1,5"] {
                assert!(set(text).is_err(), "{context} {text}");
            }
            match parameter.values {
                ParameterValues::Number {
                    min,
                    max,
                    min_included,
                } => {
                    let lowest = if min_included { min } else { beyond(min, 1) };
                    for (value, accepted) in [
                        (lowest, true),
                        (beyond(lowest, -1), false),
                        (max, true),
                        (beyond(max, 1), false),
                    ] {
                        let context = format!("{context} {value:?}");
                        assert_eq!(set(&value.to_string()).is_ok(), accepted, "{context}");
                        // Past the check of the catalog, the synthesizer has to agree.
                        let mut sound = entry.sound;
                        match (&mut sound, name) {
                            (Sound::Effect(_, params), "strength") => params.strength = value,
                            (Sound::Effect(_, params), "size") => params.size = value,
                            (Sound::Effect(Sfx::Footstep { wetness, .. }, _), "wetness") => {
                                *wetness = value;
                            }
                            (Sound::Effect(Sfx::ClothRustle { seconds, .. }, _), "seconds") => {
                                *seconds = value;
                            }
                            (Sound::Effect(Sfx::ClothRustle { speed, .. }, _), "speed") => {
                                *speed = value;
                            }
                            // A minute takes long here.
                            (_, "duration") if value == max => continue,
                            (Sound::Ambience(_, _, length) | Sound::Asmr(_, length), _) => {
                                *length = value;
                            }
                            _ => panic!("{context}"),
                        }
                        let accepts = match sound {
                            Sound::Effect(sfx, params) => synthesize_sfx(sfx, params).is_ok(),
                            other => other.measure().is_ok(),
                        };
                        assert_eq!(accepts, accepted, "{context}");
                    }
                }
                ParameterValues::Integer { min, max } => {
                    assert_eq!((min, max), (0, u32::MAX), "{context}");
                    for (text, accepted) in
                        [("0", true), ("4294967295", true), ("4294967296", false)]
                    {
                        assert_eq!(set(text).is_ok(), accepted, "{context} {text}");
                    }
                    assert!(set("1.5").is_err(), "{context}");
                }
                ParameterValues::Choice(names) => {
                    assert_eq!(
                        names,
                        ["sunset_pole_clouds", "snow_shore_macro"],
                        "{context}"
                    );
                    for name in names {
                        let settings = set(name).unwrap().settings();
                        assert!(settings.contains(&("scene", SettingValue::Choice(name))));
                    }
                }
                other => panic!("{context}: {other:?}"),
            }
        }
    }
    let snow = |length| Sound::Asmr(AsmrAmbience::WinterSnow, length).measure();
    for length in [
        0.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        MAX_CATALOG_SECONDS + 0.01,
    ] {
        assert!(snow(length).is_err(), "{length}");
    }
    assert_eq!(snow(1.0 / 48_000.0).unwrap().frames, 1);
}

#[test]
fn a_saved_sound_is_the_file_of_the_functions_that_exist_for_it() {
    sounds().into_par_iter().for_each(|sound| {
        let (saved, other) = (Scratch::new(), Scratch::new());
        let measured = sound.save_wav(&saved.0).unwrap();
        assert_eq!(measured, sound.measure().unwrap());
        let (rms, peak) = match sound {
            Sound::Effect(sfx, params) => {
                let mono = synthesize_sfx(sfx, params).unwrap();
                let stereo: Vec<_> = mono.iter().map(|&s| [s, s]).collect();
                let report = save_wav_unscaled(&stereo, &other.0).unwrap();
                assert_eq!(measured.loudness, report.loudness, "{sound:?}");
                (report.metrics.rms_dbfs, report.metrics.peak_dbfs)
            }
            Sound::Ambience(preset, profile, length) => {
                let metrics = synthesize_wav_with(preset, profile, length, &other.0).unwrap();
                (metrics.rms_dbfs, metrics.peak_dbfs)
            }
            Sound::Asmr(place, length) => {
                let metrics = synthesize_asmr(place, length, &other.0).unwrap();
                (metrics.rms_dbfs, metrics.peak_dbfs)
            }
            _ => panic!("{sound:?}"),
        };
        assert_eq!(saved.read(), other.read(), "{sound:?}");
        assert_eq!(measured.rms_dbfs, Some(rms), "{sound:?}");
        assert_eq!(measured.sample_peak_dbfs, Some(peak), "{sound:?}");
    });
}

#[test]
fn wrong_settings_leave_an_existing_file_as_it_is() {
    let effect = |sfx, strength| {
        let params = SfxParams {
            strength,
            ..SfxParams::default()
        };
        Sound::Effect(sfx, params)
    };
    let cloth = Sfx::ClothRustle {
        seconds: 0.0,
        speed: 1.0,
    };
    let step = Sfx::Footstep {
        ground: FootstepGround::Snow,
        wetness: 2.0,
    };
    let preset = AmbiencePreset::SunsetWind;
    let wrong = [
        effect(Sfx::WaterDrop, 0.0),
        effect(Sfx::WaterSplash, f32::NAN),
        effect(cloth, 0.5),
        effect(step, 0.5),
        Sound::Asmr(AsmrAmbience::WinterSnow, 61.0),
        Sound::Asmr(AsmrAmbience::RockyShore, 0.0),
        // Less than one sample, although it rounds to one.
        Sound::Asmr(AsmrAmbience::WinterSnow, 0.000_015),
        Sound::Ambience(preset, AudioProfile::Balanced, 0.000_015),
        Sound::Ambience(preset, AudioProfile::Legacy, 61.0),
        Sound::Ambience(preset, AudioProfile::Balanced, f32::NAN),
    ];
    // Links are written in place, where opening the file would already empty it.
    let (file, hard, link, absent) = (
        Scratch::new(),
        Scratch::new(),
        Scratch::new(),
        Scratch::new(),
    );
    fs::write(&file.0, b"old bytes").unwrap();
    fs::hard_link(&file.0, &hard.0).unwrap();
    let mut paths = vec![&file.0, &hard.0];
    #[cfg(unix)]
    std::os::unix::fs::symlink(&file.0, &link.0).unwrap();
    if cfg!(unix) {
        paths.push(&link.0);
    }
    for sound in wrong {
        for path in &paths {
            let error = sound.save_wav(path).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput, "{sound:?}");
            assert_eq!(file.read(), b"old bytes", "{sound:?} {path:?}");
        }
        assert!(sound.save_wav(&absent.0).is_err());
        assert!(!absent.0.exists(), "{sound:?}");
    }
    // The same paths take a sound with settings in range.
    for path in paths {
        effect(Sfx::WaterDrop, 0.5).save_wav(path).unwrap();
        assert!(file.read().starts_with(b"RIFF"), "{path:?}");
    }
}

/// The samples of a 24-bit stereo file.
fn frames_of(wav: &[u8]) -> Vec<[f64; 2]> {
    let sample = |b: &[u8]| f64::from(i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) / PCM_MAX;
    let data = wav[44..].chunks_exact(6);
    data.map(|b| [sample(&b[..3]), sample(&b[3..])]).collect()
}

/// Sum over both channels of the energy at each multiple of `spacing` Hz, by the definition of
/// the Fourier transform. The turns come from a table to be fast enough.
fn energy(frames: &[[f64; 2]], n: usize) -> Vec<f64> {
    let table: Vec<_> = (0..n)
        .map(|i| (TAU * i as f64 / n as f64).sin_cos())
        .collect();
    let line = |k: usize| {
        let mut sum = [0.0; 4];
        for (i, frame) in frames.iter().enumerate() {
            let (sin, cos) = table[i * k % n];
            for (channel, s) in frame.iter().enumerate() {
                sum[2 * channel] += s * cos;
                sum[2 * channel + 1] += s * sin;
            }
        }
        // All lines but the first and the last stand for a negative frequency as well.
        let both = if k == 0 || k == n / 2 { 1.0 } else { 2.0 };
        both * sum.iter().map(|x| x * x).sum::<f64>()
    };
    (0..=n / 2).into_par_iter().map(line).collect()
}

fn close(found: Option<f64>, wanted: f64, tolerance: f64, what: &str) {
    let found = found.unwrap_or_else(|| panic!("no {what}"));
    assert!(
        (found - wanted).abs() <= tolerance,
        "{what}: {found} instead of {wanted}"
    );
}

#[test]
fn the_measurements_are_those_of_the_file() {
    sounds().into_par_iter().for_each(|sound| {
        let file = Scratch::new();
        let measured = sound.save_wav(&file.0).unwrap();
        let frames = frames_of(&file.read());
        let levels: Vec<_> = frames.iter().map(|[l, r]| l.abs().max(r.abs())).collect();
        let peak = levels.iter().copied().fold(0.0, f64::max);
        let time = |i: usize| i as f64 / 48_000.0;
        assert_eq!(measured.frames, frames.len());
        close(
            Some(measured.duration_s),
            time(frames.len()),
            1e-12,
            "duration",
        );
        // The loop looks for each time in another way than the library, in whole PCM steps.
        let steps = |level: f64| (level * PCM_MAX).round() as i64;
        let (mut start, mut onset, mut top, mut end) = (None, None, None, 0);
        for (i, level) in levels.iter().copied().map(steps).enumerate() {
            start = start.or((level != 0).then_some(i));
            onset = onset.or((10 * level >= steps(peak)).then_some(i));
            top = top.or((level == steps(peak)).then_some(i));
            if 1000 * level >= steps(peak) {
                end = i;
            }
        }
        close(measured.start_s, time(start.unwrap()), 1e-12, "start");
        close(measured.onset_s, time(onset.unwrap()), 1e-12, "onset");
        close(measured.peak_s, time(top.unwrap()), 1e-12, "peak time");
        close(measured.decay_end_s, time(end), 1e-12, "end of the decay");
        close(measured.sample_peak_dbfs, 20.0 * peak.log10(), 1e-9, "peak");
        let square: f64 = frames.iter().flatten().map(|s| s * s).sum();
        let rms = (square / (2 * frames.len()) as f64).sqrt();
        close(measured.rms_dbfs, 20.0 * rms.log10(), 1e-9, "RMS");
        // Rounded to f32, which is not enough to move a value of the loudness by 0.001 dB.
        let samples: Vec<_> = frames.iter().map(|frame| frame.map(|s| s as f32)).collect();
        let loudness = measure_loudness(&samples).unwrap();
        for (found, wanted) in [
            (measured.loudness.integrated_lufs, loudness.integrated_lufs),
            (
                measured.loudness.max_short_term_lufs,
                loudness.max_short_term_lufs,
            ),
            (
                measured.loudness.max_momentary_lufs,
                loudness.max_momentary_lufs,
            ),
            (measured.loudness.max_brief_lufs, loudness.max_brief_lufs),
            (measured.loudness.true_peak_dbtp, loudness.true_peak_dbtp),
        ] {
            assert_eq!(found.is_some(), wanted.is_some(), "{sound:?}");
            assert!(found.is_none() || (found.unwrap() - wanted.unwrap()).abs() < 1e-3);
        }
        assert_eq!(
            measured.loudness.integrated_lufs.is_some(),
            frames.len() >= 19_200
        );

        // The slow transform is only for the short sounds.
        if frames.len() > 1 << 13 {
            return;
        }
        let n = frames.len().next_power_of_two();
        let energy = energy(&frames, n);
        let hz = |k: usize| 48_000.0 * k as f64 / n as f64;
        let total: f64 = energy.iter().sum();
        let moment: f64 = energy.iter().enumerate().map(|(k, e)| hz(k) * e).sum();
        close(
            measured.spectral_centroid_hz,
            moment / total,
            1e-6,
            "centroid",
        );
        let above = |k: usize| energy[k + 1..].iter().sum::<f64>();
        let rolloff = (0..energy.len()).find(|&k| above(k) <= 0.05 * total);
        close(
            measured.spectral_rolloff_hz,
            hz(rolloff.unwrap()),
            1e-9,
            "rolloff",
        );
        let low = energy.iter().enumerate().filter(|(k, _)| hz(*k) < 200.0);
        let low: f64 = low.map(|(_, e)| e).sum();
        close(
            measured.energy_below_200_hz,
            low / total,
            1e-9,
            "low energy",
        );
    });
}

#[test]
fn the_decay_ends_at_a_sample_of_exactly_a_thousandth_of_the_peak() {
    // The peak is 51,000 PCM steps and the last sample of at least 51 has just 51.
    let sound = with(entry("impact_stone").sound, &[("strength", "0.017370498")]);
    let file = Scratch::new();
    let measured = sound.save_wav(&file.0).unwrap();
    let frames = frames_of(&file.read());
    let steps = frames.iter().map(|f| (f[0].abs() * PCM_MAX).round() as i64);
    let steps: Vec<_> = steps.collect();
    assert_eq!(steps.iter().max(), Some(&51_000));
    assert_eq!(steps.iter().rposition(|&s| s >= 51), Some(3_124));
    assert_eq!(steps[3_124], 51);
    close(measured.decay_end_s, 3_124.0 / 48_000.0, 1e-12, "decay");
    let json = SoundReport::new(sound, measured).to_json();
    assert!(json.contains("\"decay_end_s\": 0.065083"), "{json}");
}

#[test]
fn the_sound_begins_right_after_its_sync_point() {
    for entry in SoundEntry::all() {
        let Sound::Effect(sfx, params) = entry.sound else {
            let short = with(entry.sound, &[("duration", "0.1")]);
            assert_eq!(short.measure().unwrap().sync_s, None);
            continue;
        };
        let sync = entry.sound.measure().unwrap().sync_s.unwrap();
        for size in [0.25, 1.0, 4.0] {
            for seed in 0..4 {
                let params = SfxParams {
                    size,
                    seed,
                    ..params
                };
                // The samples before rounding, because rounding hides a faint beginning.
                let samples = synthesize_sfx(sfx, params).unwrap();
                let start = samples.iter().position(|&s| s != 0.0).unwrap() as f64 / 48_000.0;
                // Water sings only once it encloses air, later for larger drops and splashes.
                let late = match sfx {
                    Sfx::WaterDrop | Sfx::WaterSplash => 0.004 * f64::from(size).max(1.0),
                    _ => 0.000_05,
                };
                assert!(
                    (0.0..late).contains(&(start - sync)),
                    "{} {params:?}: {start}",
                    entry.id
                );
            }
        }
    }
}

#[test]
fn silence_has_no_levels() {
    let sound = with(entry("impact_wood").sound, &[("strength", "1e-30")]);
    let measured = sound.measure().unwrap();
    let SoundMeasurements { loudness, .. } = measured;
    for value in [
        measured.start_s,
        measured.onset_s,
        measured.peak_s,
        measured.decay_end_s,
        measured.sample_peak_dbfs,
        measured.rms_dbfs,
        measured.spectral_centroid_hz,
        measured.spectral_rolloff_hz,
        measured.energy_below_200_hz,
        loudness.true_peak_dbtp,
        loudness.max_brief_lufs,
    ] {
        assert_eq!(value, None, "{measured:?}");
    }
    assert_eq!(measured.sync_s, Some(0.0));
    let json = SoundReport::new(sound, measured).to_json();
    assert!(json.contains("\"sample_peak_dbfs\": null"), "{json}");
    assert!(json.contains("\"sync_s\": 0.000000"), "{json}");
}

#[test]
fn the_catalog_has_the_same_bytes_for_any_number_of_threads() {
    let check = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let reports = pool.build().unwrap().install(measure_catalog).unwrap();
        let sounds: Vec<_> = reports.iter().map(|report| report.sound).collect();
        let wanted: Vec<_> = SoundEntry::all().iter().map(|entry| entry.sound).collect();
        assert_eq!(sounds, wanted);
        // The words count as well. After a change of the text, check that no number moved.
        let json = sound_catalog_json(&reports);
        let found = crc32fast::hash(json.as_bytes());
        assert_eq!(found, 3_066_725_678, "{threads} threads");
    };
    std::thread::scope(|scope| {
        for threads in [1, 2, 4, 8] {
            scope.spawn(move || check(threads));
        }
    });
}
