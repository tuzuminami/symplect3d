//! The procedural gait: derivatives, frames, events, limits and bit-exactness.

use symplect3d::gait::{Foot, FootStrike, Gait, GaitConfig, GaitError, GaitSample, MAX_TIME_S};
use symplect3d::glam::{Mat3, Vec3};

const GRAVITY: f32 = 9.80665;

fn presets() -> [GaitConfig; 3] {
    [
        GaitConfig::walk(),
        GaitConfig::brisk_walk(),
        GaitConfig::jog(),
    ]
}

/// Large angles, so that the cross terms of the rotation are far above the tolerances.
fn exaggerated() -> GaitConfig {
    GaitConfig {
        yaw_rad: 0.5,
        pitch_rad: 0.5,
        roll_rad: 0.5,
        lean_rad: 0.3,
        sway_m: 0.2,
        surge_m: 0.1,
        bounce_low: 0.3,
        ..GaitConfig::walk()
    }
}

fn sample(gait: &Gait, t: f64) -> GaitSample {
    gait.sample(t).unwrap()
}

#[test]
fn derivatives_match_finite_differences() {
    const H: f64 = 1.0 / 1024.0;
    for config in presets().into_iter().chain([exaggerated()]) {
        let gait = Gait::new(config).unwrap();
        for k in 0..97 {
            let t = f64::from(k) * 0.0217;
            let (a, s, b) = (sample(&gait, t - H), sample(&gait, t), sample(&gait, t + H));
            let rate = |a: Vec3, b: Vec3| (b - a) / (2.0 * H as f32);
            let close = |got: Vec3, want: Vec3, tolerance: f32, what: &str| {
                assert!(
                    (got - want).length() < tolerance + 0.001 * want.length(),
                    "{what} at {t}: {got} and {want}, {config:?}"
                );
            };
            close(s.velocity, rate(a.position, b.position), 0.01, "velocity");
            close(
                s.acceleration,
                rate(a.velocity, b.velocity),
                0.03,
                "acceleration",
            );

            // The angular velocity in the thorax frame is the skew matrix of Rᵀ dR/dt.
            let change = (b.orientation - a.orientation) * (0.5 / H as f32);
            let skew = s.orientation.transpose() * change;
            let omega = Vec3::new(skew.y_axis.z, skew.z_axis.x, skew.x_axis.y);
            close(s.angular_velocity.into(), omega, 0.01, "angular velocity");
            close(
                s.angular_acceleration.into(),
                rate(a.angular_velocity.into(), b.angular_velocity.into()),
                0.05,
                "angular acceleration",
            );
        }
    }
}

#[test]
fn specific_force_is_gravity_minus_acceleration_in_the_thorax_frame() {
    for config in presets().into_iter().chain([exaggerated()]) {
        let gait = Gait::new(config).unwrap();
        for k in 0..200 {
            let s = sample(&gait, f64::from(k) * 0.013);
            let world = s.orientation * Vec3::from(s.specific_force);
            let want = Vec3::new(0.0, -GRAVITY, 0.0) - s.acceleration;
            assert!((world - want).length() < 1e-4, "{world} and {want}");
            assert!(world.y <= 1e-4, "{world}");

            let r = s.orientation;
            let error = r.transpose() * r - Mat3::IDENTITY;
            assert!(error.to_cols_array().iter().all(|x| x.abs() < 1e-5));
            assert!((r.determinant() - 1.0).abs() < 1e-5);
        }
    }
}

#[test]
fn standing_still_is_plain_gravity() {
    let still = GaitConfig {
        stride_length_m: 0.0,
        bounce_m: 0.0,
        surge_m: 0.0,
        sway_m: 0.0,
        pelvis_sway_m: 0.0,
        yaw_rad: 0.0,
        pitch_rad: 0.0,
        roll_rad: 0.0,
        lean_rad: 0.0,
        ..GaitConfig::walk()
    };
    let gait = Gait::new(still).unwrap();
    for t in [0.0, 0.4, 12.3] {
        let s = sample(&gait, t);
        assert_eq!(s.specific_force, [0.0, -GRAVITY, 0.0]);
        assert_eq!(s.angular_velocity, [0.0; 3]);
        assert_eq!(s.angular_acceleration, [0.0; 3]);
        assert_eq!(s.position, Vec3::new(0.0, still.thorax_height_m, 0.0));
    }
}

#[test]
fn signs_follow_the_documented_frames() {
    let gait = Gait::new(GaitConfig::walk()).unwrap();
    let stride = 120.0 / 108.0;

    // A left foot strike: the right arm and the left hip are forward.
    let strike = sample(&gait, 0.0);
    assert_eq!(strike.foot, Foot::Left);
    assert!(strike.arm_swing < 0.0 && strike.pelvis_yaw < 0.0);
    assert!((strike.orientation * Vec3::Z).x > 0.0, "thorax turns left");
    assert!((strike.orientation * Vec3::Y).z > 0.0, "thorax leans ahead");

    // The left stance: over the left foot, with the left hip raised.
    let stance = sample(&gait, 0.25 * stride);
    assert!(stance.position.x > 0.0 && stance.pelvis_position.x > 0.0);
    assert!(stance.pelvis_roll > 0.0);
}

#[test]
fn feet_alternate_and_the_body_is_lowest_as_configured() {
    for config in presets() {
        let gait = Gait::new(config).unwrap();
        let step = 60.0 / f64::from(config.cadence_spm);
        for k in -4_i64..40 {
            let start = k as f64 * step;
            let mid = sample(&gait, start + 0.5 * step);
            assert_eq!(mid.step_index, k);
            assert_eq!(
                mid.foot,
                if k.rem_euclid(2) == 0 {
                    Foot::Left
                } else {
                    Foot::Right
                }
            );
            assert!((mid.step_phase - 0.5).abs() < 1e-5);

            let low = sample(&gait, start + f64::from(config.bounce_low) * step);
            let floor = config.thorax_height_m - config.bounce_m;
            assert!((low.position.y - floor).abs() < 1e-5, "{}", low.position.y);
        }
    }
}

#[test]
fn strikes_are_the_moments_at_which_the_step_changes() {
    let odd = GaitConfig {
        cadence_spm: 97.3,
        ..GaitConfig::walk()
    };
    let slow = GaitConfig {
        cadence_spm: 30.0,
        ..GaitConfig::walk()
    };
    for config in presets().into_iter().chain([odd, slow]) {
        let gait = Gait::new(config).unwrap();
        let strikes = |from, to| gait.strikes(from, to).unwrap().collect::<Vec<FootStrike>>();
        for from in [-30.0, 0.0, 86_400.0, -MAX_TIME_S, MAX_TIME_S - 60.0] {
            let found = strikes(from, from + 60.0);
            assert!((found.len() as f32 - config.cadence_spm).abs() <= 1.0);
            for strike in &found {
                let at = sample(&gait, strike.time);
                assert_eq!((at.step_index, at.foot), (strike.step_index, strike.foot));
                // The step before lasts until just before the strike.
                if strike.time - 1e-9 >= -MAX_TIME_S {
                    let before = sample(&gait, strike.time - 1e-9);
                    assert_eq!(before.step_index, strike.step_index - 1);
                }
            }
            assert!(found
                .windows(2)
                .all(|w| w[1].step_index == w[0].step_index + 1));
            // Cut anywhere, also exactly at a strike, no strike is lost or doubled.
            for cut in [from + 17.3, found[5].time, found[6].time] {
                let mut parts = strikes(from, cut);
                parts.extend(strikes(cut, from + 60.0));
                assert_eq!(parts, found);
            }
        }
        assert_eq!(strikes(0.0, 0.1).first().map(|s| s.time), Some(0.0));
        assert_eq!(strikes(1.0, 1.0), []);
        assert_eq!(strikes(9.0, 1.0), []);
        for bad in [f64::NAN, f64::INFINITY, 1.1 * MAX_TIME_S] {
            assert_eq!(gait.strikes(bad, 0.0).err(), Some(GaitError::InvalidTime));
            assert_eq!(gait.strikes(0.0, bad).err(), Some(GaitError::InvalidTime));
        }
    }
}

#[test]
fn a_stride_repeats_and_covers_its_length() {
    for config in presets() {
        let gait = Gait::new(config).unwrap();
        let stride = 120.0 / f64::from(config.cadence_spm);
        for k in 0..20 {
            let t = f64::from(k) * 0.071;
            let (a, b) = (sample(&gait, t), sample(&gait, t + 10.0 * stride));
            let gone = b.position - a.position;
            let want = Vec3::new(0.0, 0.0, 10.0 * config.stride_length_m);
            assert!((gone - want).length() < 1e-4, "{gone}");
            let turn = Vec3::from(a.angular_velocity) - Vec3::from(b.angular_velocity);
            assert!(turn.length() < 1e-4, "{turn}");
            assert_eq!(b.step_index, a.step_index + 20);
        }
        let mean = sample(&gait, 100.0 * stride).position.z / (100.0 * stride) as f32;
        assert!((mean - config.speed()).abs() < 1e-5);
    }
}

#[test]
fn hours_later_the_phase_is_still_sharp() {
    let gait = Gait::new(GaitConfig::brisk_walk()).unwrap();
    let stride = 120.0 / 128.0;
    let early = sample(&gait, 0.3);
    let late = sample(&gait, 0.3 + 38_400.0 * stride);
    assert!((early.stride_phase - late.stride_phase).abs() < 1e-6);
    let difference = Vec3::from(early.specific_force) - Vec3::from(late.specific_force);
    assert!(difference.length() < 1e-4, "{difference}");

    // Just before a strike the phases stay below one.
    let before = sample(&gait, -1e-12);
    assert!(before.stride_phase < 1.0 && before.step_phase < 1.0);
    assert_eq!(before.step_index, -1);
}

#[test]
fn presets_are_ordered_by_effort() {
    let [walk, brisk, jog] = presets();
    assert!(walk.speed() < brisk.speed() && brisk.speed() < jog.speed());
    assert!((walk.speed() - 1.215).abs() < 1e-5);
    assert!(walk.cadence_spm < brisk.cadence_spm && brisk.cadence_spm < jog.cadence_spm);
    let shake = |config| {
        let gait = Gait::new(config).unwrap();
        (0..200)
            .map(|k| sample(&gait, f64::from(k) * 0.01).acceleration.y.abs())
            .fold(0.0, f32::max)
    };
    assert!(shake(walk) < shake(brisk) && shake(brisk) < shake(jog));
}

type Field = fn(&mut GaitConfig) -> &mut f32;

#[test]
fn every_field_is_checked() {
    let fields: [(&str, Field, f32, f32); 16] = [
        ("cadence_spm", |c| &mut c.cadence_spm, 30.0, 240.0),
        ("stride_length_m", |c| &mut c.stride_length_m, 0.0, 4.0),
        ("thorax_height_m", |c| &mut c.thorax_height_m, 0.0, 3.0),
        ("pelvis_height_m", |c| &mut c.pelvis_height_m, 0.0, 3.0),
        ("bounce_m", |c| &mut c.bounce_m, 0.0, 0.15),
        ("bounce_low", |c| &mut c.bounce_low, 0.0, 1.0),
        ("surge_m", |c| &mut c.surge_m, 0.0, 0.1),
        ("sway_m", |c| &mut c.sway_m, 0.0, 0.2),
        ("pelvis_sway_m", |c| &mut c.pelvis_sway_m, 0.0, 0.2),
        ("yaw_rad", |c| &mut c.yaw_rad, 0.0, 0.5),
        ("pitch_rad", |c| &mut c.pitch_rad, 0.0, 0.5),
        ("roll_rad", |c| &mut c.roll_rad, 0.0, 0.5),
        ("lean_rad", |c| &mut c.lean_rad, -0.5, 0.5),
        ("pelvis_yaw_rad", |c| &mut c.pelvis_yaw_rad, 0.0, 0.5),
        ("pelvis_roll_rad", |c| &mut c.pelvis_roll_rad, 0.0, 0.5),
        ("arm_swing", |c| &mut c.arm_swing, 0.0, 1.0),
    ];
    // A slow walk, so that no allowed bounce reaches gravity here.
    let slow = GaitConfig {
        cadence_spm: 60.0,
        ..GaitConfig::walk()
    };
    for (name, field, low, high) in fields {
        let with = |value| {
            let mut config = if name == "cadence_spm" {
                GaitConfig {
                    bounce_m: 0.0,
                    ..slow
                }
            } else {
                slow
            };
            *field(&mut config) = value;
            Gait::new(config).map(|_| ())
        };
        assert_eq!(with(low), Ok(()), "{name}");
        assert_eq!(with(high), Ok(()), "{name}");
        for value in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            low - 0.001,
            high + 0.001,
        ] {
            assert_eq!(with(value), Err(GaitError::InvalidConfig(name)), "{value}");
        }
    }
}

#[test]
fn a_bounce_beyond_gravity_is_refused() {
    let fast = |bounce_m| {
        Gait::new(GaitConfig {
            cadence_spm: 180.0,
            bounce_m,
            ..GaitConfig::jog()
        })
    };
    // 9.80665 / (2π · 3 Hz)² = 0.027601 m.
    assert!(fast(0.0276).is_ok());
    assert_eq!(fast(0.0277).map(|_| ()), Err(GaitError::ExceedsGravity));
}

#[test]
fn unusable_times_are_refused() {
    let gait = Gait::new(GaitConfig::walk()).unwrap();
    for t in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        MAX_TIME_S + 1.0,
        -MAX_TIME_S - 1.0,
    ] {
        assert_eq!(gait.sample(t).map(|_| ()), Err(GaitError::InvalidTime));
    }
    for t in [-MAX_TIME_S, -3.0, 0.0, MAX_TIME_S] {
        let s = sample(&gait, t);
        assert!(s.position.is_finite() && s.velocity.is_finite());
        assert!(s.specific_force.iter().all(|x| x.is_finite()));
    }
    assert!(!GaitError::InvalidTime.to_string().is_empty());
}

fn fnv(hash: &mut u64, word: u32) {
    for byte in word.to_le_bytes() {
        *hash = (*hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    }
}

/// A time computed as a strike time can fall just short of it in f64 and round up in f32.
#[test]
fn a_strike_that_rounds_keeps_its_step() {
    for cadence in [108.0_f32, 100.0, 125.0, 160.0] {
        let gait = Gait::new(GaitConfig {
            cadence_spm: cadence,
            ..GaitConfig::walk()
        })
        .unwrap();
        for k in 0..=2000_i64 {
            let t = k as f64 * 60.0 / f64::from(cadence);
            let s = sample(&gait, t);
            let steps = s.step_index as f64 + f64::from(s.step_phase);
            assert!((steps - k as f64).abs() < 1e-6, "{cadence} {k}: {steps}");
            assert!((0.0..1.0).contains(&s.step_phase), "{cadence} {k}");
            assert!((0.0..1.0).contains(&s.stride_phase), "{cadence} {k}");
            assert_eq!(
                s.stride_phase >= 0.5,
                s.foot == Foot::Right,
                "{cadence} {k}: {} {}",
                s.stride_phase,
                s.step_index
            );
        }
    }
    // Just before time zero the walker is still in the step before the first strike.
    let s = sample(&Gait::new(GaitConfig::walk()).unwrap(), -1e-20);
    assert_eq!((s.step_index, s.foot), (-1, Foot::Right));
    assert!(s.step_phase > 0.999 && s.stride_phase > 0.999);
}

#[test]
fn samples_keep_their_bits() {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for config in presets() {
        let gait = Gait::new(config).unwrap();
        // Many times, so that a change of rounding shows in at least one of them.
        let spread = (0..2000).map(|k| f64::from(k) * 0.0137);
        for t in [-2.5, 59.9, 3600.0, 123_456.789].into_iter().chain(spread) {
            let s = sample(&gait, t);
            let vectors = [
                s.position,
                s.velocity,
                s.acceleration,
                s.orientation.x_axis,
                s.orientation.y_axis,
                s.orientation.z_axis,
                s.specific_force.into(),
                s.angular_velocity.into(),
                s.angular_acceleration.into(),
                s.pelvis_position,
                Vec3::new(s.pelvis_yaw, s.pelvis_roll, s.arm_swing),
                Vec3::new(s.stride_phase, s.step_phase, s.step_index as f32),
            ];
            for v in vectors {
                for x in v.to_array() {
                    fnv(&mut hash, x.to_bits());
                }
            }
        }
    }
    assert_eq!(hash, 0x926b_b421_6958_9f3e, "{hash:#018x}");
}
