//! The timeline mixer: times, places, limits, ambiences, export and reproducible bits.
// Expected values come from the C math library, independently of the mixer.
#![allow(clippy::disallowed_methods)]

use std::path::PathBuf;

use symplect3d::audio::{
    save_wav_at_loudness, synthesize_sfx, EventStatus, FootstepGround, ImpactMaterial, Listener,
    LoudnessMeasure, LoudnessTarget, Sfx, SfxParams, Sound, SoundBed, SoundEntry, SoundEvent,
    SoundMix, SoundTimeline,
};
use symplect3d::camera::Camera;
use symplect3d::gait::{Foot, Gait, GaitConfig};
use symplect3d::glam::{Vec2, Vec3};
use symplect3d::rigid::{impacts, RigidBody, RigidShape, RigidWorld};

const RATE: f64 = 48_000.0;

fn params(strength: f32, seed: u32) -> SfxParams {
    SfxParams {
        strength,
        seed,
        ..SfxParams::default()
    }
}

fn blow(material: ImpactMaterial, strength: f32, seed: u32) -> Sound {
    Sound::Effect(Sfx::Impact(material), params(strength, seed))
}

fn knock() -> Sound {
    blow(ImpactMaterial::Wood, 0.8, 3)
}

fn samples_of(sound: Sound) -> Vec<f32> {
    match sound {
        Sound::Effect(sfx, params) => synthesize_sfx(sfx, params).unwrap(),
        _ => panic!("not an effect"),
    }
}

fn ambience(id: &str) -> Sound {
    SoundEntry::from_id(id).unwrap().sound
}

fn timeline(seconds: f32, events: impl IntoIterator<Item = SoundEvent>) -> SoundTimeline {
    let mut timeline = SoundTimeline::new(seconds);
    timeline.events.extend(events);
    timeline
}

/// The mix for a listener at the origin that looks along -Z.
fn mix(timeline: &SoundTimeline) -> SoundMix {
    timeline.mix(|_| Listener::default()).unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("symplect3d-mix-{}-{name}", std::process::id()))
}

#[test]
fn an_effect_starts_at_the_frame_closest_to_its_event() {
    let sound = samples_of(knock());
    for time in [0.0, 0.25, 0.300_004, 0.300_016, 1.0 / 3.0, 0.777_777] {
        let mixed = mix(&timeline(2.0, [SoundEvent::new(time, knock())]));
        assert_eq!(mixed.samples.len(), 96_000);
        let placed = mixed.events[0];
        assert!((placed.frame as f64 - time * RATE).abs() <= 0.5, "{time}");
        assert_eq!(placed.status, EventStatus::Whole);
        assert_eq!(placed.gains, [1.0; 2]);
        // The very samples of the effect there, and silence everywhere else.
        let start = placed.frame as usize;
        let end = start + sound.len();
        assert_eq!(
            mixed.samples[start..end],
            sound.iter().map(|&s| [s; 2]).collect::<Vec<_>>()[..]
        );
        let rest = mixed.samples[..start].iter().chain(&mixed.samples[end..]);
        assert!(rest.flatten().all(|&s| s == 0.0));
        // The knock itself is heard within 0.05 ms of the event.
        let heard = mixed.samples.iter().position(|s| s[0] != 0.0).unwrap();
        assert!((heard as f64 / RATE - time).abs() < 5e-5, "{time}: {heard}");
    }
}

#[test]
fn overlapping_sounds_add_up() {
    let [a, b] = [knock(), blow(ImpactMaterial::Glass, 0.5, 1)];
    let mixed = mix(&timeline(
        1.5,
        [
            SoundEvent::new(0.1, a),
            SoundEvent::new(0.11, b).with_gain(-6.0),
        ],
    ));
    let [a, b] = [a, b].map(samples_of);
    let gain = 10.0_f64.powf(-6.0 / 20.0);
    for (i, s) in mixed.samples.iter().enumerate() {
        let at = |sound: &[f32], start: usize| {
            let sample = i.checked_sub(start).and_then(|i| sound.get(i));
            f64::from(sample.copied().unwrap_or(0.0))
        };
        let wanted = at(&a, 4_800) + at(&b, 5_280) * gain;
        assert!((f64::from(s[0]) - wanted).abs() < 1e-7, "{i}");
        assert_eq!(s[0], s[1]);
    }
}

/// The gains of an event at `place` for `listener`.
fn gains(place: Vec3, listener: Listener, reference: f32) -> [f64; 2] {
    let mut timeline = timeline(0.5, [SoundEvent::new(0.1, knock()).at(place)]);
    timeline.reference_distance = reference;
    let mixed = timeline.mix(|_| listener).unwrap();
    let gains = mixed.events[0].gains;
    // The gains are those of the samples.
    let loudest = |channel: usize| {
        let samples = mixed.samples.iter().map(|s| f64::from(s[channel].abs()));
        samples.fold(0.0, f64::max)
    };
    let peak = samples_of(knock())
        .iter()
        .fold(0.0_f32, |m, s| m.max(s.abs()));
    for (channel, gain) in gains.into_iter().enumerate() {
        assert!(close(loudest(channel), f64::from(peak) * gain), "{place}");
    }
    gains
}

#[test]
fn distance_and_direction_set_the_gains() {
    let ahead = Listener::default();
    let level = |[l, r]: [f64; 2]| ((l * l + r * r) / 2.0).sqrt();
    // Up to the reference distance the level is full, then it falls by 6 dB per doubling.
    for (distance, wanted) in [
        (0.0, 1.0),
        (0.5, 1.0),
        (1.0, 1.0),
        (2.0, 0.5),
        (40.0, 0.025),
    ] {
        let [l, r] = gains(Vec3::new(0.0, 0.0, -distance), ahead, 1.0);
        assert!(close(l, wanted) && close(r, wanted), "{distance}: {l} {r}");
    }
    for (distance, wanted) in [(5.0, 1.0), (10.0, 1.0), (40.0, 0.25)] {
        let level = level(gains(Vec3::NEG_Z * distance, ahead, 10.0));
        assert!(close(level, wanted), "{distance}: {level}");
    }

    // To the right by 3 of 5 m, at the same power as ahead.
    let [l, r] = gains(Vec3::new(3.0, 0.0, -4.0), ahead, 1.0);
    assert!(close(l, 0.4_f64.sqrt() / 5.0), "{l}");
    assert!(close(r, 1.6_f64.sqrt() / 5.0), "{r}");
    assert!(close(level([l, r]), 0.2));
    // Mirrored to the left, and the same from behind and from above.
    assert_eq!(gains(Vec3::new(-3.0, 0.0, -4.0), ahead, 1.0), [r, l]);
    assert_eq!(gains(Vec3::new(3.0, 0.0, 4.0), ahead, 1.0), [l, r]);
    assert_eq!(gains(Vec3::new(3.0, 4.0, 0.0), ahead, 1.0), [l, r]);
    // Entirely to one side.
    let [l, r] = gains(Vec3::new(-2.0, 0.0, 0.0), ahead, 1.0);
    assert!(close(l, 0.5 * 2.0_f64.sqrt()) && r == 0.0, "{l} {r}");
    // Within the reference distance a place moves smoothly to the middle.
    let [l, r] = gains(Vec3::new(0.25, 0.0, 0.0), ahead, 1.0);
    assert!(close(l, 0.75_f64.sqrt()) && close(r, 1.25_f64.sqrt()));

    // A listener elsewhere who looks along +X has +Z to the right. Lengths do not matter.
    let turned = Listener {
        position: Vec3::new(10.0, 1.0, 0.0),
        forward: Vec3::X * 7.0,
        up: Vec3::Y * 0.01,
    };
    let [l, r] = gains(Vec3::new(14.0, 1.0, 3.0), turned, 1.0);
    assert!(close(l, 0.4_f64.sqrt() / 5.0) && close(r, 1.6_f64.sqrt() / 5.0));
    // Upside down, right is left.
    let upside_down = Listener {
        up: Vec3::NEG_Y,
        ..turned
    };
    let swapped = gains(Vec3::new(14.0, 1.0, 3.0), upside_down, 1.0);
    assert!(close(swapped[0], r) && close(swapped[1], l));

    // A camera hears what is on the right of its picture on the right.
    let camera = Camera::look_at(Vec3::new(2.0, 3.0, 5.0), Vec3::ZERO, Vec3::Y, 40.0);
    let place = camera.position + camera.forward * 4.0 + camera.right * 3.0;
    let [l, r] = gains(place, Listener::from(&camera), 1.0);
    assert!(close(l, 0.4_f64.sqrt() / 5.0) && close(r, 1.6_f64.sqrt() / 5.0));
}

#[test]
fn the_listener_is_asked_for_the_time_of_each_event() {
    let place = Vec3::new(0.0, 0.0, -4.0);
    let mut timeline = timeline(
        1.0,
        [-0.05, 0.25, 0.5, 3.0].map(|time| SoundEvent::new(time, knock()).at(place)),
    );
    timeline.events.push(SoundEvent::new(0.7, knock()));
    let asked = std::cell::RefCell::new(Vec::new());
    // Walks toward the place at 4 m/s.
    let mixed = timeline.mix(|time| {
        asked.borrow_mut().push(time);
        Listener {
            position: Vec3::new(0.0, 0.0, -4.0 * time as f32),
            ..Listener::default()
        }
    });
    let mixed = mixed.unwrap();
    // Times outside the mix become its ends, and events without a place need no listener.
    assert_eq!(asked.into_inner(), [0.0, 0.25, 0.5, 1.0]);
    let left: Vec<_> = mixed.events.iter().map(|event| event.gains[0]).collect();
    let wanted = [0.25, 1.0 / 3.0, 0.5, 0.0, 1.0];
    assert!(
        left.iter().zip(wanted).all(|(&a, b)| close(a, b)),
        "{left:?}"
    );
}

#[test]
fn the_ends_of_the_mix_cut_sounds_without_a_click() {
    let sound = samples_of(knock());
    let length = sound.len() as f64 / RATE;
    let early = SoundEvent::new(-0.02, knock());
    let late = SoundEvent::new(0.98, knock());
    let gone = [
        SoundEvent::new(-length, knock()),
        SoundEvent::new(1.0, knock()),
        SoundEvent::new(-1e6, knock()),
        SoundEvent::new(1e6, knock()),
    ];
    let mixed = mix(&timeline(1.0, [early, late].into_iter().chain(gone)));
    let status: Vec<_> = mixed.events.iter().map(|event| event.status).collect();
    assert_eq!(status[..2], [EventStatus::Cut; 2]);
    assert_eq!(status[2..], [EventStatus::Outside; 4]);
    assert!(mixed.events[2..].iter().all(|e| e.gains == [0.0; 2]));
    assert_eq!(mixed.events[0].frame, -960);
    assert_eq!(mixed.events[4].frame, -48_000_000_000);

    // The sounds keep their times. A straight ramp of 5 ms leads to zero at both ends.
    for (i, s) in mixed.samples.iter().enumerate() {
        let wanted = if i < 24_000 {
            let sample = sound.get(i + 960).copied().unwrap_or(0.0);
            f64::from(sample) * (i as f64 / 240.0).min(1.0)
        } else {
            let sample = i.checked_sub(47_040).map_or(0.0, |i| sound[i]);
            f64::from(sample) * ((47_999 - i) as f64 / 240.0).min(1.0)
        };
        assert!((f64::from(s[0]) - wanted).abs() < 1e-7, "{i}");
    }
    assert_eq!(mixed.samples[0], [0.0; 2]);
    assert_eq!(mixed.samples[47_999], [0.0; 2]);

    // Nothing is cut from a sound that just fits.
    let exact = mix(&timeline(length as f32, [SoundEvent::new(0.0, knock())]));
    assert_eq!(exact.samples.len(), sound.len());
    assert_eq!(exact.events[0].status, EventStatus::Whole);
    assert!(exact.samples.iter().zip(&sound).all(|(a, &b)| a[0] == b));
    // One frame before the start is already cut.
    let cut = mix(&timeline(1.0, [SoundEvent::new(-1.0 / RATE, knock())]));
    assert_eq!(cut.events[0].status, EventStatus::Cut);
}

/// Events with every kind of tie: the same time, sound, gain or place.
fn crowd() -> SoundTimeline {
    let mut timeline = SoundTimeline::new(3.0);
    for i in 0..90_u32 {
        let time = f64::from(i / 3) * 0.09;
        let ground = [FootstepGround::Snow, FootstepGround::Basalt][i as usize % 2];
        let sound = match i % 5 {
            0 => blow(ImpactMaterial::Stone, 0.9, i % 2),
            1 => blow(ImpactMaterial::Metal, 0.4, 7),
            2 => Sound::Effect(
                Sfx::Footstep {
                    ground,
                    wetness: 0.3,
                },
                params(0.6, i),
            ),
            3 => Sound::Effect(Sfx::WaterSplash, params(0.8, 5)),
            _ => Sound::Effect(
                Sfx::ClothRustle {
                    seconds: 0.4,
                    speed: 1.0,
                },
                params(0.5, 2),
            ),
        };
        let mut event = SoundEvent::new(time - 0.1, sound).with_gain((i % 4) as f32 * -1.7);
        if i % 7 != 0 {
            let side = (i % 11) as f32 - 5.0;
            event = event.at(Vec3::new(side, 0.3, -1.0 - (i % 6) as f32));
        }
        timeline.events.push(event);
    }
    for (id, gain_db) in [
        ("asmr-surf", -20.0),
        ("balanced", -26.0),
        ("asmr-surf", -23.0),
    ] {
        let sound = ambience(id);
        timeline.beds.push(SoundBed { sound, gain_db });
    }
    timeline.max_voices = 12;
    timeline
}

fn walking(time: f64) -> Listener {
    Listener {
        position: Vec3::new(0.4 * time as f32, 1.6, 2.0),
        forward: Vec3::new(0.2 * time as f32, -0.1, -1.0),
        up: Vec3::Y,
    }
}

fn bits(samples: &[[f32; 2]]) -> Vec<[u32; 2]> {
    samples.iter().map(|s| s.map(f32::to_bits)).collect()
}

#[test]
fn the_order_of_events_and_beds_does_not_matter() {
    let first = crowd();
    let mixed = first.mix(walking).unwrap();
    let count = |status| mixed.events.iter().filter(|e| e.status == status).count();
    // The case is worth something only if the limit and both ends take part.
    assert!(count(EventStatus::OverLimit) > 5 && count(EventStatus::Cut) > 3);
    for step in [89, 7, 41] {
        let mut other = first.clone();
        other.beds.reverse();
        let from = |i: usize| i * step % 90;
        other.events = (0..90).map(|i| first.events[from(i)]).collect();
        let found = other.mix(walking).unwrap();
        assert!(bits(&found.samples) == bits(&mixed.samples), "{step}");
        for (i, event) in found.events.iter().enumerate() {
            assert_eq!(*event, mixed.events[from(i)], "{step} {i}");
        }
    }

    // Of two equally loud sounds at one time, the same one is left out in either order.
    let left = SoundEvent::new(0.1, knock()).at(Vec3::new(-3.0, 0.0, -4.0));
    let right = left.at(Vec3::new(3.0, 0.0, -4.0));
    let seeds = [3, 4].map(|seed| blow(ImpactMaterial::Wood, 0.8, seed));
    for events in [
        [left, right],
        seeds.map(|sound| SoundEvent::new(0.1, sound)),
    ] {
        let mut pair = timeline(1.0, events);
        pair.max_voices = 1;
        let one = mix(&pair);
        pair.events.reverse();
        let other = mix(&pair);
        assert!(bits(&one.samples) == bits(&other.samples));
        assert_eq!(one.events[0], other.events[1]);
        assert_eq!(one.events[1], other.events[0]);
        assert_ne!(one.events[0].status, one.events[1].status);
    }
}

#[test]
fn the_quietest_voices_over_the_limit_are_left_out_whole() {
    let loud = blow(ImpactMaterial::Metal, 0.9, 1);
    let soft = blow(ImpactMaterial::Metal, 0.3, 1);
    let status = |timeline: &SoundTimeline| -> Vec<_> {
        let mixed = mix(timeline);
        // The mix is that of the other events alone.
        let kept: Vec<_> = (0..timeline.events.len())
            .filter(|&i| mixed.events[i].status != EventStatus::OverLimit)
            .map(|i| timeline.events[i])
            .collect();
        let mut rest = timeline.clone();
        rest.events = kept;
        rest.max_voices = usize::MAX;
        assert!(bits(&mix(&rest).samples) == bits(&mixed.samples));
        let left_out = |i: &usize| mixed.events[*i].status == EventStatus::OverLimit;
        let left_out: Vec<_> = (0..timeline.events.len()).filter(left_out).collect();
        assert!(left_out.iter().all(|&i| mixed.events[i].gains == [0.0; 2]));
        left_out
    };
    let at = |time, sound| SoundEvent::new(time, sound);
    // The quietest goes, no matter when it started.
    for (order, quiet) in [
        ([soft, loud, loud], 0),
        ([loud, soft, loud], 1),
        ([loud, loud, soft], 2),
    ] {
        let times = [0.1, 0.12, 0.14];
        let mut crowded = timeline(1.0, times.into_iter().zip(order).map(|(t, s)| at(t, s)));
        crowded.max_voices = 2;
        assert_eq!(status(&crowded), [quiet]);
        crowded.max_voices = 3;
        assert_eq!(status(&crowded), [0; 0]);
    }
    // Distance and gain count, and of equal ones the later goes.
    let mut far = timeline(1.0, [at(0.1, loud).at(Vec3::Z * 9.0), at(0.1, soft)]);
    far.max_voices = 1;
    assert_eq!(status(&far), [0]);
    let mut turned_down = timeline(1.0, [at(0.1, loud).with_gain(-20.0), at(0.1, soft)]);
    turned_down.max_voices = 1;
    assert_eq!(status(&turned_down), [0]);
    let mut equal = timeline(1.0, [at(0.2, loud), at(0.1, loud), at(0.15, loud)]);
    equal.max_voices = 1;
    assert_eq!(status(&equal), [0, 2]);
    // Sounds one after another do not count together, down to the frame.
    let length = samples_of(knock()).len() as f64 / RATE;
    let mut row = timeline(2.0, [0.0, 1.0, 2.0].map(|i| at(i * length, knock())));
    row.max_voices = 1;
    assert_eq!(status(&row), [0; 0]);
    row.events[1].time -= 1.0 / RATE;
    assert_eq!(status(&row), [1]);
}

#[test]
fn the_limit_compares_what_is_heard_in_the_mix() {
    let at = |frame: i32, sound| SoundEvent::new(f64::from(frame) / RATE, sound);
    let limited = |events: &[SoundEvent]| {
        let mut timeline = timeline(1.0, events.iter().copied());
        timeline.max_voices = 1;
        mix(&timeline)
    };
    let peak = |event| {
        let alone = limited(&[event]).samples;
        alone
            .iter()
            .flatten()
            .fold(0.0_f32, |max, s| max.max(s.abs()))
    };

    // The end of the mix silences a louder copy that starts at the last frame.
    let stone = ambience("impact_stone");
    let events = [at(47_520, stone), at(47_999, stone).with_gain(6.0)];
    let mixed = limited(&events);
    assert_eq!(mixed.events[0].status, EventStatus::Cut);
    assert_eq!(mixed.events[1].status, EventStatus::OverLimit);
    assert!(bits(&mixed.samples) == bits(&limited(&events[..1]).samples));
    let heard = mixed.samples.iter().filter(|s| **s != [0.0; 2]).count();
    assert!(heard > 400, "{heard}");

    // The peak of each sound alone in the mix decides, with its cut, its ramp and its side.
    let metal = blow(ImpactMaterial::Metal, 0.9, 1);
    let soft = blow(ImpactMaterial::Metal, 0.4, 1);
    for [quiet, loud] in [
        // The loud start of the first one is before the mix.
        [at(-9_600, metal), at(0, soft)],
        // Both start before it, and the ramp takes most of one.
        [at(-10, stone), at(-2_400, metal)],
        // The ramp at the end takes most of the later one.
        [at(47_900, metal), at(47_000, soft)],
        // The same distance ahead and to the side.
        [
            at(100, soft).at(Vec3::NEG_Z * 2.0),
            at(100, soft).at(Vec3::X * 2.0),
        ],
    ] {
        assert!(peak(quiet) < 0.9 * peak(loud), "{quiet:?} {loud:?}");
        for events in [[quiet, loud], [loud, quiet]] {
            let mixed = limited(&events);
            for (event, placed) in events.iter().zip(&mixed.events) {
                let left_out = placed.status == EventStatus::OverLimit;
                assert_eq!(left_out, *event == quiet, "{event:?}");
            }
        }
    }
}

#[test]
fn a_bed_is_the_file_of_its_ambience_for_the_whole_mix() {
    let seconds = 1.3;
    let path = scratch("bed.wav");
    for id in ["legacy", "balanced", "asmr-snow", "asmr-surf"] {
        let sound = ambience(id).with_setting("duration", "1.3").unwrap();
        sound.save_wav(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        let step = 1.0 / 8_388_607.0;
        let written: Vec<_> = file[44..]
            .chunks_exact(3)
            .map(|b| f64::from(i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) * step)
            .collect();
        for (gain_db, gain) in [(0.0, 1.0), (-20.0, 0.1)] {
            // Its own length of 5 s does not matter.
            let mut timeline = SoundTimeline::new(seconds);
            let sound = ambience(id);
            timeline.beds.push(SoundBed { sound, gain_db });
            let mixed = mix(&timeline);
            assert_eq!(mixed.samples.len() * 2, written.len());
            // Half a step from rounding the file and a quarter from f32.
            for (i, (&s, w)) in mixed.samples.iter().flatten().zip(&written).enumerate() {
                assert!(
                    (f64::from(s) - w * gain).abs() < 0.76 * step,
                    "{id} {gain_db} {i}"
                );
            }
        }
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_export_reaches_its_loudness_and_never_exceeds_its_peak() {
    let mut timeline = crowd();
    let path = scratch("export.wav");
    let target = |lufs| LoudnessTarget {
        measure: LoudnessMeasure::Integrated,
        lufs,
        max_true_peak_dbtp: -1.5,
    };
    let mixed = timeline.mix(walking).unwrap();
    let report = save_wav_at_loudness(&mixed.samples, target(-30.0), &path).unwrap();
    assert!(!report.peak_limited);
    assert!((report.loudness.integrated_lufs.unwrap() + 30.0).abs() <= 0.01);

    // Far beyond full scale, the limit decides.
    for event in &mut timeline.events {
        event.gain_db = 20.0;
    }
    let mixed = timeline.mix(walking).unwrap();
    assert!(mixed.samples.iter().flatten().any(|s| s.abs() > 1.5));
    let report = save_wav_at_loudness(&mixed.samples, target(-3.0), &path).unwrap();
    assert!(report.peak_limited);
    let peak = report.loudness.true_peak_dbtp.unwrap();
    assert!((-1.51..=-1.5).contains(&peak), "{peak}");
    assert_eq!(report.clipped_samples, 0);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn wrong_timelines_are_refused_by_name() {
    let bed = |sound, gain_db| SoundBed { sound, gain_db };
    let hit = SoundEvent::new(0.1, knock());
    type Change = Box<dyn Fn(&mut SoundTimeline)>;
    let event = |change: fn(&mut SoundEvent)| -> Change {
        Box::new(move |t: &mut SoundTimeline| change(&mut t.events[1]))
    };
    let cases: Vec<(Change, &str)> = vec![
        (Box::new(|t| t.seconds = 0.0), "duration"),
        (Box::new(|t| t.seconds = f32::NAN), "duration"),
        (Box::new(|t| t.reference_distance = 0.0), "reference"),
        (Box::new(|t| t.reference_distance = f32::NAN), "reference"),
        (
            Box::new(|t| t.reference_distance = f32::INFINITY),
            "reference",
        ),
        (Box::new(|t| t.max_voices = 0), "voice"),
        (event(|e| e.time = f64::NAN), "event 1: the time"),
        (event(|e| e.time = 1.000_001e6), "event 1: the time"),
        (event(|e| e.time = -1.000_001e6), "event 1: the time"),
        (event(|e| e.gain_db = f32::NAN), "event 1: the gain"),
        (event(|e| e.gain_db = 20.1), "event 1: the gain"),
        (event(|e| e.gain_db = -100.1), "event 1: the gain"),
        (
            event(|e| e.position = Some(Vec3::new(0.0, f32::NAN, 0.0))),
            "event 1: the position",
        ),
        (
            event(|e| e.sound = blow(ImpactMaterial::Stone, 0.0, 0)),
            "event 1: a sound effect",
        ),
        // Also where nothing of it would be heard.
        (
            event(|e| *e = SoundEvent::new(9.0, blow(ImpactMaterial::Stone, 2.0, 0))),
            "event 1: a sound effect",
        ),
        (
            event(|e| e.sound = ambience("legacy")),
            "event 1: an ambience",
        ),
        (
            Box::new(move |t| t.beds.push(bed(knock(), 0.0))),
            "bed 1: an effect",
        ),
        (
            Box::new(move |t| t.beds.push(bed(ambience("legacy"), f32::INFINITY))),
            "bed 1: the gain",
        ),
    ];
    let mut good = timeline(0.5, [hit, hit.at(Vec3::X)]);
    good.beds.push(bed(ambience("asmr-snow"), -20.0));
    for (change, wanted) in cases {
        let mut wrong = good.clone();
        change(&mut wrong);
        let error = wrong.mix(|_| Listener::default()).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains(wanted), "{wanted}: {error}");
    }
    // The ends of the ranges are fine.
    good.events[1].gain_db = 20.0;
    good.events[0].gain_db = -100.0;
    good.events[0].time = -1e6;
    mix(&good);

    let ahead = Listener::default();
    let listeners = [
        (Vec3::splat(f32::NAN), Vec3::X, Vec3::Y, "finite"),
        (Vec3::ZERO, Vec3::X, Vec3::splat(f32::INFINITY), "finite"),
        (Vec3::ZERO, Vec3::ZERO, Vec3::Y, "parallel"),
        (Vec3::ZERO, Vec3::X, Vec3::ZERO, "parallel"),
        (Vec3::ZERO, Vec3::Y, Vec3::NEG_Y * 3.0, "parallel"),
        (Vec3::ZERO, Vec3::splat(0.1), Vec3::splat(0.7), "parallel"),
    ];
    for (position, forward, up, wanted) in listeners {
        let listener = Listener {
            position,
            forward,
            up,
        };
        let error = good.mix(|_| listener).unwrap_err().to_string();
        assert!(
            error.contains("event 1") && error.contains(wanted),
            "{error}"
        );
    }
    // A listener far away or with tiny directions is none of these.
    let far = Listener {
        position: Vec3::splat(3e38),
        forward: ahead.forward * 1e-30,
        up: ahead.up * 1e30,
    };
    assert!(good
        .mix(|_| far)
        .unwrap()
        .samples
        .iter()
        .flatten()
        .all(|s| s.is_finite()));
}

/// Opening a link already empties the file behind it, so every error must come before that.
#[test]
fn a_refused_mix_leaves_an_existing_file_as_it_is() {
    let (path, link) = (scratch("kept.wav"), scratch("kept-link.wav"));
    std::fs::write(&path, "kept").unwrap();
    std::fs::hard_link(&path, &link).unwrap();
    let export = |timeline: &SoundTimeline, target: LoudnessTarget| {
        let mixed = timeline.mix(|_| Listener::default())?;
        save_wav_at_loudness(&mixed.samples, target, &link)
    };
    let target = LoudnessTarget {
        measure: LoudnessMeasure::Integrated,
        lufs: -20.0,
        max_true_peak_dbtp: -1.0,
    };
    let good = timeline(1.0, [SoundEvent::new(0.2, knock())]);
    let mut wrong = good.clone();
    wrong.events[0].time = f64::NAN;
    let loud = LoudnessTarget {
        max_true_peak_dbtp: 0.1,
        ..target
    };
    let mut short = good.clone();
    short.seconds = 0.3;
    for (timeline, target) in [(&wrong, target), (&good, loud), (&short, target)] {
        export(timeline, target).unwrap_err();
        assert_eq!(std::fs::read(&path).unwrap(), b"kept");
        assert_eq!(std::fs::read(&link).unwrap(), b"kept");
    }
    export(&good, target).unwrap();
    assert!(std::fs::read(&link).unwrap().starts_with(b"RIFF"));
    std::fs::remove_file(path).unwrap();
    std::fs::remove_file(link).unwrap();
}

/// A stone that falls beside a walker who passes by.
#[test]
fn a_scene_is_heard_at_the_times_of_its_contacts_and_steps() {
    let corners: Vec<Vec3> = (0..8)
        .map(|i| Vec3::new((i & 1) as f32, ((i >> 1) & 1) as f32, (i >> 2) as f32) * 0.2)
        .collect();
    let quads = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let triangles: Vec<[u32; 3]> = quads
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    let shape = RigidShape::from_mesh(&corners, &triangles).unwrap();
    let mut world = RigidWorld::default();
    let place = Vec3::new(-2.0, 1.0, 2.0);
    let body = RigidBody::new(&shape, 2600.0, place).unwrap();
    world.add(body).unwrap();
    let (mut contacts, mut events) = (Vec::new(), Vec::new());
    for step in 0..1_440 {
        let ground = |_: Vec2| (0.0, Vec3::Y);
        world.step(&ground, 1.0 / 960.0, &mut events).unwrap();
        let time = f64::from(step) / 960.0;
        contacts.extend(events.drain(..).map(|event| (time, event)));
    }
    let hits = impacts(&contacts, 1e9, 0.02).unwrap();
    let mut timeline = SoundTimeline::new(1.5);
    let stone = |hit: &symplect3d::rigid::Impact| hit.sound(ImpactMaterial::Stone, 1.0, 6.0);
    timeline.events.extend(hits.iter().map(stone));

    let gait = Gait::new(GaitConfig::walk()).unwrap();
    for strike in gait.strikes(0.0, 1.5).unwrap() {
        let walker = gait.sample(strike.time).unwrap().position;
        let side = if strike.foot == Foot::Left { 0.1 } else { -0.1 };
        let sound = Sound::Effect(
            Sfx::Footstep {
                ground: FootstepGround::Limestone,
                wetness: 0.0,
            },
            params(0.4, strike.step_index as u32),
        );
        let foot = Vec3::new(walker.x + side, 0.0, walker.z);
        timeline
            .events
            .push(SoundEvent::new(strike.time, sound).at(foot));
    }
    // The ears of the walker, who heads along +Z with +X to the left.
    let ears = |time| {
        let walker = gait.sample(time).unwrap();
        Listener {
            position: walker.position,
            forward: walker.orientation.z_axis,
            up: walker.orientation.y_axis,
        }
    };
    let mixed = timeline.mix(ears).unwrap();
    // The box falls from 1 m to its lower side, which theory puts at 0.45 s.
    let fall = (2.0 * f64::from(place.y - 0.1) / 9.81).sqrt();
    let landed = mixed.events[0].frame as f64 / RATE;
    assert!((landed - fall).abs() < 3.0 / 960.0, "{landed} {fall}");
    let [l, r] = mixed.events[0].gains;
    assert!(r > 1.5 * l, "the stone falls on the right: {l} {r}");
    let steps = &mixed.events[hits.len()..];
    assert_eq!(steps.len(), 3);
    for (k, step) in steps.iter().enumerate() {
        assert!((step.frame as f64 / RATE - k as f64 * 60.0 / 108.0).abs() <= 0.5 / RATE);
        let [l, r] = step.gains;
        assert_eq!(l > r, k % 2 == 0, "step {k}: {l} {r}");
    }
    // No offset and no silence in the sum.
    let count = mixed.samples.len() as f64;
    for channel in 0..2 {
        let sum: f64 = mixed.samples.iter().map(|s| f64::from(s[channel])).sum();
        assert!((sum / count).abs() < 1e-4, "{}", sum / count);
    }
}

#[test]
fn the_mix_has_the_same_bits_for_any_number_of_threads() {
    let check = |threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let mixed = pool.build().unwrap().install(|| crowd().mix(walking));
        let mut hash = crc32fast::Hasher::new();
        for sample in mixed.unwrap().samples.iter().flatten() {
            hash.update(&sample.to_bits().to_le_bytes());
        }
        assert_eq!(hash.finalize(), 3_704_061_202, "{threads} threads");
    };
    std::thread::scope(|scope| {
        for threads in [1, 2, 4, 8] {
            scope.spawn(move || check(threads));
        }
    });
}
