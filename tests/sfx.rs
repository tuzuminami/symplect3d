//! Sound effects of single events: impacts, steps, water and cloth.
#![allow(clippy::disallowed_methods)]
use std::f64::consts::TAU;

use rayon::prelude::*;
use symplect3d::audio::{
    measure_loudness, synthesize_sfx, FootstepGround, ImpactMaterial, Sfx, SfxParams,
};
use symplect3d::surface::SurfaceKind;

const HARD: [FootstepGround; 3] = [
    FootstepGround::Concrete,
    FootstepGround::Limestone,
    FootstepGround::Basalt,
];

fn step(ground: FootstepGround, wetness: f32) -> Sfx {
    Sfx::Footstep { ground, wetness }
}

fn cloth(seconds: f32, speed: f32) -> Sfx {
    Sfx::ClothRustle { seconds, speed }
}

/// The presets, wet ground and cloth at the ends of its ranges.
fn every_kind() -> Vec<Sfx> {
    let mut all = Sfx::PRESETS.to_vec();
    all.extend(HARD.map(|ground| step(ground, 1.0)));
    all.extend([
        step(FootstepGround::Snow, 1.0),
        step(FootstepGround::Limestone, 0.5),
        cloth(0.1, 3.0),
        cloth(0.1, 0.05),
        cloth(0.5, 0.05),
    ]);
    all
}

fn sound(sfx: Sfx, strength: f32, size: f32, seed: u32) -> Vec<f32> {
    let params = SfxParams {
        strength,
        size,
        seed,
    };
    synthesize_sfx(sfx, params).unwrap()
}

fn peak(sound: &[f32]) -> f64 {
    f64::from(sound.iter().fold(0.0_f32, |max, s| max.max(s.abs())))
}

/// Greatest loudness over 100 ms in LUFS.
fn loudness(sound: &[f32]) -> f64 {
    let stereo: Vec<_> = sound.iter().map(|&s| [s, s]).collect();
    let heard = measure_loudness(&stereo).unwrap();
    heard.max_brief_lufs.unwrap()
}

/// Energy of the frequencies up to 24 kHz, with their distance in Hz.
struct Spectrum(Vec<f64>, f64);

impl Spectrum {
    fn of(sound: &[f32]) -> Self {
        let n = sound.len().next_power_of_two();
        let mut wave: Vec<_> = sound.iter().map(|&s| (f64::from(s), 0.0)).collect();
        wave.resize(n, (0.0, 0.0));
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                wave.swap(i, j);
            }
        }
        let mut half = 1;
        while half < n {
            for k in 0..half {
                let (sin, cos) = (-TAU * k as f64 / (2 * half) as f64).sin_cos();
                for a in (k..n).step_by(2 * half) {
                    let ((x, y), (u, v)) = (wave[a], wave[a + half]);
                    let (u, v) = (u * cos - v * sin, u * sin + v * cos);
                    wave[a] = (x + u, y + v);
                    wave[a + half] = (x - u, y - v);
                }
            }
            half *= 2;
        }
        let energy = wave[..n / 2].iter().map(|(x, y)| x * x + y * y).collect();
        Self(energy, 48_000.0 / n as f64)
    }

    fn lines(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.0
            .iter()
            .enumerate()
            .map(|(i, &e)| (i as f64 * self.1, e))
    }

    /// Mean frequency in Hz, weighted by energy.
    fn center(&self) -> f64 {
        self.lines().map(|(f, e)| f * e).sum::<f64>() / self.0.iter().sum::<f64>()
    }

    /// Share of the energy from `low` to `high` Hz.
    fn share(&self, low: f64, high: f64) -> f64 {
        let band = self.lines().filter(|(f, _)| (low..high).contains(f));
        band.map(|(_, e)| e).sum::<f64>() / self.0.iter().sum::<f64>()
    }

    /// The strongest frequency from `low` to `high` Hz.
    fn strongest(&self, low: f64, high: f64) -> f64 {
        let band = self.lines().filter(|(f, _)| (low..high).contains(f));
        band.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
    }
}

fn center(sound: &[f32]) -> f64 {
    Spectrum::of(sound).center()
}

/// Time in s after which 0.1% of the energy is left.
fn ringing(sound: &[f32]) -> f64 {
    let energy = |s: &f32| f64::from(*s).powi(2);
    let total: f64 = sound.iter().map(energy).sum();
    let mut left = total;
    let end = sound.iter().position(|s| {
        left -= energy(s);
        left < 1e-3 * total
    });
    end.unwrap() as f64 / 48_000.0
}

fn rms(sound: &[f32]) -> f64 {
    let energy: f64 = sound.iter().map(|s| f64::from(*s).powi(2)).sum();
    (energy / sound.len() as f64).sqrt()
}

/// Part of a sound between two times in s.
fn during(sound: &[f32], from: f64, to: f64) -> &[f32] {
    &sound[(from * 48_000.0) as usize..(to * 48_000.0) as usize]
}

#[test]
fn every_sound_is_finite_free_of_clipping_and_offset_and_starts_and_ends_at_zero() {
    let mut cases = Vec::new();
    for sfx in every_kind() {
        for strength in [1e-30, 0.1, 1.0] {
            for size in [0.25, 1.0, 4.0] {
                cases.extend((0..4).map(|seed| (sfx, strength, size, seed)));
            }
        }
    }
    // With these seeds a grain is due in the first frame.
    let ground = |ground| step(ground, 0.0);
    cases.extend([
        (Sfx::WaterDrop, 0.7, 1.0, 833),
        (Sfx::WaterDrop, 0.7, 0.25, 556),
        (Sfx::WaterDrop, 0.7, 4.0, 3_140),
        (Sfx::WaterSplash, 0.7, 0.25, 8_757),
        (Sfx::WaterSplash, 0.7, 1.0, 90_241),
        (ground(FootstepGround::Concrete), 0.7, 1.0, 7_452),
        (ground(FootstepGround::Limestone), 0.7, 1.0, 24_470),
        (ground(FootstepGround::Basalt), 0.7, 1.0, 67_090),
        (ground(FootstepGround::Snow), 0.7, 1.0, 45_086),
        (step(FootstepGround::Concrete, 1.0), 0.7, 1.0, 2_974),
    ]);
    cases.par_iter().for_each(|&(sfx, strength, size, seed)| {
        let sound = sound(sfx, strength, size, seed);
        let case = format!("{sfx:?}, strength {strength}, size {size}, seed {seed}");
        assert!(sound.iter().all(|s| s.is_finite()), "{case}");
        let peak = peak(&sound);
        assert!(peak > 0.0 && peak <= 0.7001, "{case}: {peak}");
        assert_eq!((sound[0], sound[sound.len() - 1]), (0.0, 0.0), "{case}");
        // The last millisecond is below -50 dB of the peak, so the end makes no click.
        let end = self::peak(&sound[sound.len() - 48..]) / peak;
        assert!(end < 3e-3, "{case}: ends at {end}");
        let sum: f64 = sound.iter().map(|&s| f64::from(s)).sum();
        let offset = sum.abs() / sound.iter().map(|&s| f64::from(s.abs())).sum::<f64>();
        assert!(offset < 2e-3, "{case}: offset {offset}");
    });
}

#[test]
fn harder_is_louder() {
    for sfx in every_kind() {
        let heard = [0.125, 0.25, 0.5, 1.0].map(|strength| loudness(&sound(sfx, strength, 1.0, 1)));
        for pair in heard.windows(2) {
            // Twice the strength is about 6 dB louder.
            let gain = pair[1] - pair[0];
            assert!((4.5..8.0).contains(&gain), "{sfx:?}: {heard:?}");
        }
    }
    // The contact is shorter and excites more of the high resonances.
    for sfx in &Sfx::PRESETS[..7] {
        let (soft, hard) = (sound(*sfx, 0.1, 1.0, 1), sound(*sfx, 1.0, 1.0, 1));
        let ratio = center(&hard) / center(&soft);
        assert!(ratio > 1.05, "{sfx:?}: {ratio}");
    }
}

#[test]
fn larger_is_lower_and_louder() {
    for sfx in every_kind() {
        // The hiss of the slowest and fastest cloth leaves the bands that are made.
        let most = match sfx {
            Sfx::ClothRustle { speed, .. } if speed != 0.8 => 1.0,
            _ => 0.9,
        };
        for seed in 0..3 {
            let sounds = [0.5, 1.0, 2.0].map(|size| sound(sfx, 0.7, size, seed));
            let pitch = sounds.each_ref().map(|s| center(s));
            assert!(
                pitch[1] < most * pitch[0] && pitch[2] < most * pitch[1],
                "{sfx:?}, seed {seed}: {pitch:?}"
            );
            let peaks = sounds.each_ref().map(|s| peak(s));
            assert!(
                peaks[1] > 1.3 * peaks[0] && peaks[2] > 1.3 * peaks[1],
                "{sfx:?}, seed {seed}: {peaks:?}"
            );
        }
    }
    // The resonances of a struck body go with the inverse of its length.
    let glass = [0.5, 1.0, 2.0].map(|size| {
        let sound = sound(Sfx::Impact(ImpactMaterial::Glass), 0.7, size, 0);
        Spectrum::of(&sound).strongest(100.0, 24_000.0) * f64::from(size)
    });
    assert!(glass.iter().all(|f| (f / glass[1] - 1.0).abs() < 0.01));
}

#[test]
fn materials_ring_in_their_own_way() {
    use ImpactMaterial::{Glass, Metal, Stone, Wood};
    for seed in 0..4 {
        let [stone, wood, metal, glass] =
            [Stone, Wood, Metal, Glass].map(|m| sound(Sfx::Impact(m), 0.7, 1.0, seed));
        // Stone and wood are dry, glass rings and metal rings longest.
        let times = [&stone, &wood, &glass, &metal].map(|s| ringing(s));
        assert!(times[0] < 0.04 && times[1] < 0.08, "{times:?}");
        assert!(times[0] < times[1], "{times:?}");
        assert!(times[2] > 0.15 && times[3] > 1.7 * times[2], "{times:?}");
        // Wood is dull, glass has no low partial.
        assert!(center(&wood) < 0.6 * center(&stone));
        assert!(Spectrum::of(&wood).share(1_000.0, 24_000.0) < 0.2);
        assert!(Spectrum::of(&glass).share(0.0, 1_500.0) < 0.02);
        assert!(Spectrum::of(&metal).share(0.0, 1_500.0) > 0.3);
    }
}

#[test]
fn steps_tell_the_grounds_apart() {
    for seed in 0..4 {
        let knocks = HARD.map(|ground| {
            let spectrum = Spectrum::of(&sound(step(ground, 0.0), 0.7, 1.0, seed));
            // A knock, unlike in snow.
            assert!(spectrum.share(0.0, 1_000.0) > 0.8, "{ground:?}");
            let grit = spectrum.share(4_000.0, 24_000.0);
            (spectrum.strongest(200.0, 600.0), grit)
        });
        assert!(knocks[0].0 < 0.95 * knocks[1].0 && knocks[1].0 < 0.95 * knocks[2].0);
        // Limestone is dusty.
        assert!(knocks[1].1 > 1.5 * knocks[0].1 && knocks[1].1 > 1.5 * knocks[2].1);

        let snow = Spectrum::of(&sound(step(FootstepGround::Snow, 0.0), 0.7, 1.0, seed));
        assert!(snow.share(0.0, 1_000.0) < 0.4 && snow.center() > 2_500.0);
    }
}

#[test]
fn a_step_lands_with_the_heel_and_then_the_ball() {
    for ground in HARD {
        for seed in 0..4 {
            let sound = sound(step(ground, 0.0), 0.7, 1.0, seed);
            // The ball lands 0.10 to 0.13 s after the heel, with less weight.
            let heel = peak(during(&sound, 0.0, 0.03));
            let between = peak(during(&sound, 0.08, 0.10));
            let ball = peak(during(&sound, 0.10, 0.15));
            assert!(
                ball > 0.16 * heel && ball < 0.5 * heel && ball > 2.0 * between,
                "{ground:?}: {heel} {between} {ball}"
            );
        }
    }
}

#[test]
fn water_changes_steps() {
    let high = |sfx, seed| Spectrum::of(&sound(sfx, 0.7, 1.0, seed)).share(1_000.0, 24_000.0);
    for seed in 0..4 {
        for ground in HARD {
            let shares = [0.0, 0.5, 1.0].map(|wetness| high(step(ground, wetness), seed));
            assert!(
                shares[0] < 0.7 * shares[1] && shares[1] < 0.9 * shares[2] && shares[2] > 0.3,
                "{ground:?}: {shares:?}"
            );
        }
        let snow = [0.0, 1.0].map(|wetness| {
            let sound = sound(step(FootstepGround::Snow, wetness), 0.7, 1.0, seed);
            center(&sound)
        });
        assert!(snow[1] < 0.75 * snow[0], "{snow:?}");
    }
}

#[test]
fn surfaces_name_the_ground_of_a_step() {
    let grounds = SurfaceKind::ALL.map(|kind| (kind, FootstepGround::from_surface(kind)));
    for (kind, ground) in grounds {
        let expected = match kind {
            SurfaceKind::PoleConcrete => Some(FootstepGround::Concrete),
            SurfaceKind::Limestone => Some(FootstepGround::Limestone),
            SurfaceKind::Basalt => Some(FootstepGround::Basalt),
            SurfaceKind::Snow => Some(FootstepGround::Snow),
            _ => None,
        };
        assert_eq!(ground, expected, "{kind:?}");
    }
}

#[test]
fn a_drop_sings_after_it_lands() {
    for size in [0.5, 1.0, 2.0] {
        for seed in 0..4 {
            let sound = sound(Sfx::WaterDrop, 0.7, size, seed);
            let pitch = 1_720.0 / f64::from(size);
            let spectrum = Spectrum::of(&sound);
            let tone = spectrum.strongest(100.0, 24_000.0) / pitch;
            assert!((0.88..1.27).contains(&tone), "{tone}");
            assert!(spectrum.share(0.85 * pitch, 1.35 * pitch) > 0.8);
            // The bubble closes about 20 ms after the drop touches the water, or later for
            // larger drops.
            let slow = f64::from(size).sqrt();
            let touch = peak(during(&sound, 0.0, 0.015 * slow));
            let bubble = peak(during(&sound, 0.015 * slow, 0.03 * slow));
            assert!(touch > 0.0 && touch < 0.3 * bubble, "{touch} {bubble}");
        }
    }
}

#[test]
fn a_splash_starts_with_a_slap_and_ends_in_bubbles() {
    for seed in 0..4 {
        let sound = sound(Sfx::WaterSplash, 0.7, 1.0, seed);
        let slap = rms(during(&sound, 0.0, 0.05));
        let bubbles = during(&sound, 0.2, 0.4);
        let share = rms(bubbles) / slap;
        assert!((0.02..0.5).contains(&share), "{share}");
        // Tones stand out of the later part, and a deep one follows the slap.
        let deep = Spectrum::of(during(&sound, 0.06, 0.16)).share(340.0, 540.0);
        assert!(deep > 0.2, "{deep}");
        assert!(ringing(&sound) > 0.3);
    }
}

#[test]
fn cloth_follows_its_length_and_speed() {
    for seconds in [0.1_f32, 0.6, 1.5] {
        let sound = sound(cloth(seconds, 0.8), 0.7, 1.0, 0);
        assert_eq!(sound.len(), (seconds * 48_000.0).round() as usize);
        // It swells and fades and fills the time between.
        let n = sound.len();
        let middle = rms(&sound[n / 4..n * 3 / 4]);
        assert!(rms(&sound[..n / 20]) < 0.1 * middle);
        assert!(rms(&sound[n - n / 20..]) < 0.1 * middle);
        for part in sound[n / 4..n * 3 / 4].chunks_exact(n / 10) {
            assert!(rms(part) > 0.2 * middle);
        }
    }
    for seed in 0..4 {
        let sounds = [0.2, 0.6, 1.8].map(|speed| sound(cloth(0.6, speed), 0.7, 1.0, seed));
        let heard = sounds.each_ref().map(|s| loudness(s));
        assert!(heard[1] > heard[0] + 3.0 && heard[2] > heard[1] + 3.0);
        let bright = sounds.each_ref().map(|s| center(s));
        assert!(bright[1] > 1.2 * bright[0] && bright[2] > 1.2 * bright[1]);
    }
}

#[test]
fn seeds_vary_a_sound_but_keep_its_kind() {
    for sfx in every_kind() {
        let sounds: Vec<_> = (0..4).map(|seed| sound(sfx, 0.7, 1.0, seed)).collect();
        assert_eq!(sounds[0], sound(sfx, 0.7, 1.0, 0));
        for (i, a) in sounds.iter().enumerate() {
            for b in &sounds[..i] {
                let distance: f64 = a.iter().zip(b).map(|(a, b)| f64::from(a - b).powi(2)).sum();
                let energy: f64 = a.iter().map(|a| f64::from(*a).powi(2)).sum();
                assert!(distance > 1e-3 * energy, "{sfx:?}: too close");
                let louder = (loudness(a) - loudness(b)).abs();
                assert!(louder < 5.0, "{sfx:?}: {louder} dB apart");
                let ratio = center(a) / center(b);
                assert!((0.6..1.7).contains(&ratio), "{sfx:?}: {ratio}");
            }
        }
    }
}

#[test]
fn settings_outside_their_ranges_are_rejected() {
    let good = SfxParams::default();
    let stone = Sfx::Impact(ImpactMaterial::Stone);
    assert!(synthesize_sfx(stone, good).is_ok());
    let rejected = |sfx, params| {
        let error = synthesize_sfx(sfx, params).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    };
    for strength in [0.0, -0.5, 1.01, f32::NAN, f32::INFINITY] {
        rejected(stone, SfxParams { strength, ..good });
    }
    for size in [0.0, 0.24, 4.1, -1.0, f32::NAN, f32::INFINITY] {
        rejected(stone, SfxParams { size, ..good });
    }
    for wetness in [-0.1, 1.1, f32::NAN] {
        rejected(step(FootstepGround::Basalt, wetness), good);
        rejected(step(FootstepGround::Snow, wetness), good);
    }
    for seconds in [0.0, 0.09, 10.1, f32::NAN, f32::INFINITY] {
        rejected(cloth(seconds, 1.0), good);
    }
    for speed in [0.0, 0.04, 3.1, f32::NAN, f32::INFINITY] {
        rejected(cloth(1.0, speed), good);
    }
}

#[test]
fn every_preset_has_a_name_of_its_own() {
    let mut names = Sfx::PRESETS
        .iter()
        .map(|sfx| sfx.name())
        .collect::<Vec<_>>();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Sfx::PRESETS.len());
}

/// The bits of every kind of sound at three strengths and sizes, in a fixed order.
#[test]
fn threads_and_platforms_do_not_change_a_bit() {
    let cases: Vec<_> = every_kind()
        .into_iter()
        .flat_map(|sfx| [(0.3, 0.5, 7), (0.7, 1.0, 0), (1.0, 3.0, 12_345)].map(|p| (sfx, p)))
        .collect();
    for threads in [1, 2, 4, 8] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let sounds: Vec<_> = pool.build().unwrap().install(|| {
            cases
                .par_iter()
                .map(|&(sfx, (strength, size, seed))| sound(sfx, strength, size, seed))
                .collect()
        });
        let mut crc = crc32fast::Hasher::new();
        for s in sounds.iter().flatten() {
            crc.update(&s.to_bits().to_le_bytes());
        }
        assert_eq!(crc.finalize(), 3_249_966_825, "{threads} threads");
    }
}
