//! Short sounds for single events, for [synthesize_sfx].
//!
//! An impact is a set of resonances that [ring] excites. Steps, water and cloth add bubbles
//! and grains of filtered noise. Hashes of the seed choose every detail, so the same
//! arguments give the same bits on any platform.

use std::io;
use std::ops::RangeInclusive;

use super::asmr::{random, step, Filter};
use super::{invalid, noise_from, ring, Blow, Mode, SAMPLE_RATE};
use crate::math::portable::{exp_f64, ln, powf};
use crate::math::{hash_u32, sin_cos};
use crate::surface::SurfaceKind;

/// What the struck body of [Sfx::Impact] is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImpactMaterial {
    /// A slab of dense stone, about 30 cm long: a dry clack.
    Stone,
    /// A block of hardwood, about 35 cm long: a short knock.
    Wood,
    /// A steel plate, about 25 cm long, that rings for a second or more.
    Metal,
    /// A drinking glass that is struck and does not break: a clear, high clink.
    Glass,
}

/// What the shoe of [Sfx::Footstep] lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FootstepGround {
    /// Weathered concrete with some grit.
    Concrete,
    /// Limestone paving with more dust and grit.
    Limestone,
    /// Hard, dense basalt with little grit.
    Basalt,
    /// Fresh snow that is pressed together: a crunch without a knock.
    Snow,
}

impl FootstepGround {
    /// The ground for a [SurfaceKind]. `None` for plaster and fabric, which have no steps.
    pub const fn from_surface(kind: SurfaceKind) -> Option<Self> {
        match kind {
            SurfaceKind::PoleConcrete => Some(Self::Concrete),
            SurfaceKind::Limestone => Some(Self::Limestone),
            SurfaceKind::Basalt => Some(Self::Basalt),
            SurfaceKind::Snow => Some(Self::Snow),
            SurfaceKind::Plaster | SurfaceKind::PlainWeave | SurfaceKind::TwillWeave => None,
        }
    }
}

/// A sound effect for [synthesize_sfx].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Sfx {
    /// One blow on a solid body. Bounces are blows of their own.
    Impact(ImpactMaterial),
    /// One step of a walking person in shoes: the heel lands, the ball of the foot follows.
    Footstep {
        ground: FootstepGround,
        /// Water on the ground from 0, dry, to 1, a film that splashes. Wet snow is duller.
        wetness: f32,
    },
    /// A drop that falls into still water. The tone comes from the air bubble that it
    /// encloses about 20 ms after it lands.
    WaterDrop,
    /// A small splash, as from a pebble or a hand: a slap, a deep bubble and many small ones.
    WaterSplash,
    /// Cloth that slides once over cloth.
    ClothRustle {
        /// Length of the sound in s, from 0.1 to 10.
        seconds: f32,
        /// Greatest speed of the slide in m/s, from 0.05 to 3. Fast cloth sounds louder and
        /// brighter.
        speed: f32,
    },
}

impl Sfx {
    /// One of each kind: dry ground, and cloth that slides for 0.6 s at up to 0.8 m/s.
    pub const PRESETS: &'static [Self] = &[
        Self::Impact(ImpactMaterial::Stone),
        Self::Impact(ImpactMaterial::Wood),
        Self::Impact(ImpactMaterial::Metal),
        Self::Impact(ImpactMaterial::Glass),
        Self::dry_step(FootstepGround::Concrete),
        Self::dry_step(FootstepGround::Limestone),
        Self::dry_step(FootstepGround::Basalt),
        Self::dry_step(FootstepGround::Snow),
        Self::WaterDrop,
        Self::WaterSplash,
        Self::ClothRustle {
            seconds: 0.6,
            speed: 0.8,
        },
    ];

    const fn dry_step(ground: FootstepGround) -> Self {
        Self::Footstep {
            ground,
            wetness: 0.0,
        }
    }

    /// A name of its own for each entry of [Sfx::PRESETS], whatever the other settings are.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Impact(ImpactMaterial::Stone) => "impact_stone",
            Self::Impact(ImpactMaterial::Wood) => "impact_wood",
            Self::Impact(ImpactMaterial::Metal) => "impact_metal",
            Self::Impact(ImpactMaterial::Glass) => "impact_glass",
            Self::Footstep { ground, .. } => match ground {
                FootstepGround::Concrete => "footstep_concrete",
                FootstepGround::Limestone => "footstep_limestone",
                FootstepGround::Basalt => "footstep_basalt",
                FootstepGround::Snow => "footstep_snow",
            },
            Self::WaterDrop => "water_drop",
            Self::WaterSplash => "water_splash",
            Self::ClothRustle { .. } => "cloth_rustle",
        }
    }

    /// Greatest sample at full strength and size 1. Twice this value stays below -3 dBFS.
    fn level(self) -> f64 {
        match self {
            Self::Impact(ImpactMaterial::Stone) => 0.35,
            Self::Impact(ImpactMaterial::Wood) => 0.31,
            Self::Impact(ImpactMaterial::Metal) => 0.33,
            Self::Impact(ImpactMaterial::Glass) => 0.25,
            Self::Footstep { ground, .. } => match ground {
                FootstepGround::Concrete => 0.17,
                FootstepGround::Limestone => 0.18,
                FootstepGround::Basalt => 0.19,
                FootstepGround::Snow => 0.12,
            },
            Self::WaterDrop => 0.11,
            Self::WaterSplash => 0.24,
            // Friction makes more sound at speed, up to 1.5 times this value.
            Self::ClothRustle { speed, .. } => {
                let speed = f64::from(speed);
                0.05 * 2.0 * speed / (speed + 1.0)
            }
        }
    }
}

/// How an event of [Sfx] happens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SfxParams {
    /// Above 0, up to 1. The peak is proportional to it, and harder blows are also brighter.
    /// For an impact it stands for the speed relative to the hardest blow in a scene.
    pub strength: f32,
    /// Size relative to the usual one, from 0.25 to 4. Larger things sound lower and louder.
    /// It scales the length of a struck body, the walker with the shoes, the drop or the
    /// splash, and the distance between the threads of cloth.
    pub size: f32,
    /// Each seed gives a slightly different sound of the same kind.
    pub seed: u32,
}

impl SfxParams {
    /// The value of [SfxParams::default], for constants.
    pub(super) const USUAL: Self = Self {
        strength: 0.7,
        size: 1.0,
        seed: 0,
    };
}

impl Default for SfxParams {
    /// Strength 0.7, size 1 and seed 0.
    fn default() -> Self {
        Self::USUAL
    }
}

/// Synthesizes one sound effect as mono samples at 48 kHz.
///
/// The event is at the first sample: the blow, the heel that lands, the drop or the pebble
/// that meets the water, or cloth that starts to slide. The sound starts and ends at zero.
/// The levels of the effects fit together, and no sample exceeds 0.7, so write them with
/// [save_wav_unscaled](super::save_wav_unscaled) or mix them. [save_wav](super::save_wav)
/// would bring them all to the same level.
///
/// The effects are models that were fitted to no recording. Uses one thread and only exactly
/// rounded operations, so the samples have the same bits on any platform. Returns an error
/// for settings outside their ranges.
///
/// ```
/// use symplect3d::audio::{synthesize_sfx, ImpactMaterial, Sfx, SfxParams};
///
/// let clack = Sfx::Impact(ImpactMaterial::Stone);
/// let peak = |strength| -> std::io::Result<f32> {
///     let sound = synthesize_sfx(clack, SfxParams { strength, ..Default::default() })?;
///     Ok(sound.iter().fold(0.0, |max, s| max.max(s.abs())))
/// };
/// assert!(peak(0.8)? > 1.9 * peak(0.4)?);
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn synthesize_sfx(sfx: Sfx, params: SfxParams) -> io::Result<Vec<f32>> {
    check_sfx(sfx, params)?;
    let SfxParams {
        strength,
        size,
        seed,
    } = params;
    let event = Event {
        strength: f64::from(strength),
        size: f64::from(size),
        // Hertz: the contact is shorter for faster blows, by the fifth root of the speed. The
        // faintest ones keep a length that suits a sound.
        contact: f64::from(size * powf(strength.max(0.01), -0.2)),
        dice: Dice::new(sfx.name(), seed),
    };
    let sound = match sfx {
        Sfx::Impact(material) => impact(material, event)?,
        Sfx::Footstep { ground, wetness } => footstep(ground, f64::from(wetness), event)?,
        Sfx::WaterDrop => water_drop(event),
        Sfx::WaterSplash => water_splash(event),
        Sfx::ClothRustle { seconds, speed } => {
            cloth_rustle(f64::from(seconds), f64::from(speed), event)
        }
    };
    let peak = sfx.level() * f64::from(strength) * f64::from(size).sqrt();
    Ok(finish(sound, peak))
}

/// The frame of the event in every sound of [synthesize_sfx].
pub(super) const EVENT_FRAME: usize = 0;
/// Greatest [SfxParams::strength]. The strength must be above 0.
pub(super) const MAX_STRENGTH: f32 = 1.0;
pub(super) const SIZES: RangeInclusive<f32> = 0.25..=4.0;
pub(super) const WETNESS: RangeInclusive<f32> = 0.0..=1.0;
pub(super) const CLOTH_SECONDS: RangeInclusive<f32> = 0.1..=10.0;
pub(super) const CLOTH_SPEEDS: RangeInclusive<f32> = 0.05..=3.0;

/// Returns the error of [synthesize_sfx] for settings outside their ranges.
pub(super) fn check_sfx(sfx: Sfx, params: SfxParams) -> io::Result<()> {
    let SfxParams { strength, size, .. } = params;
    if !(strength > 0.0 && strength <= MAX_STRENGTH && SIZES.contains(&size)) {
        return Err(invalid(
            "a sound effect needs 0 < strength <= 1 and a size from 0.25 to 4",
        ));
    }
    match sfx {
        Sfx::Footstep { wetness, .. } if !WETNESS.contains(&wetness) => {
            Err(invalid("the wetness of the ground must be from 0 to 1"))
        }
        Sfx::ClothRustle { seconds, speed }
            if !(CLOTH_SECONDS.contains(&seconds) && CLOTH_SPEEDS.contains(&speed)) =>
        {
            Err(invalid(
                "a rustle needs 0.1 to 10 seconds and a speed from 0.05 to 3 m/s",
            ))
        }
        _ => Ok(()),
    }
}

const RATE: f64 = SAMPLE_RATE as f64;

/// Resonances above this frequency in Hz are left out.
const HIGHEST: f64 = 18_000.0;

struct Event {
    strength: f64,
    size: f64,
    /// Length of a contact relative to that at full strength and size 1.
    contact: f64,
    dice: Dice,
}

/// Random numbers in a fixed order. Every effect draws as many of them for any strength and
/// size, so that a small change of these settings changes the sound only a little.
struct Dice {
    key: u32,
    rolls: u32,
}

impl Dice {
    fn new(name: &str, seed: u32) -> Self {
        let kind = name
            .bytes()
            .fold(0x5346_5831, |key, byte| hash_u32(key ^ u32::from(byte)));
        Self {
            key: hash_u32(kind ^ hash_u32(seed)),
            rolls: 0,
        }
    }

    fn key(&mut self) -> u32 {
        self.rolls += 1;
        hash_u32(self.key ^ self.rolls)
    }

    /// From 0 to below 1.
    fn roll(&mut self) -> f64 {
        random(self.key(), 0)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }

    /// Within `share` of 1.
    fn about_one(&mut self, share: f64) -> f64 {
        self.between(1.0 - share, 1.0 + share)
    }

    /// As likely in every octave from `low` to `high`, whose ratio has the logarithm
    /// `octaves_ln`.
    fn pitch(&mut self, low: f64, octaves_ln: f64) -> f64 {
        low * exp_f64(octaves_ln * self.roll())
    }
}

fn frames(seconds: f64) -> usize {
    (seconds * RATE).round() as usize
}

/// Removes what lies below the range of hearing, fades out the rest of the tail and sets the
/// greatest sample.
fn finish(mut sound: Vec<f64>, peak: f64) -> Vec<f32> {
    let mut rumble = Filter::high_pass(30.0, std::f64::consts::FRAC_1_SQRT_2);
    for s in &mut sound {
        *s = rumble.next(*s);
    }
    let count = sound.len();
    let fade = frames(0.012).min(count / 4);
    for (i, s) in sound[count - fade..].iter_mut().enumerate() {
        *s *= 1.0 - step(0.0, 1.0, (i + 1) as f64 / fade as f64);
    }
    let greatest = sound.iter().fold(0.0_f64, |max, s| max.max(s.abs()));
    let gain = peak / greatest.max(f64::MIN_POSITIVE);
    sound.iter().map(|s| (s * gain) as f32).collect()
}

/// The resonances of a body of size 1 and the way in which it is struck.
struct Body {
    /// Frequency in Hz to which the ratios of the partials refer.
    pitch: f64,
    /// Ratio to the pitch and gain.
    partials: [(f64, f64); 8],
    /// Swings that a resonance takes to lose 60 dB in the material alone.
    swings: f64,
    /// Time in s in which the rest of the body and its support would take 60 dB.
    support: f64,
    /// Length of the contact in s.
    contact: f64,
    /// Share of the impulse in three small contacts of a rough surface.
    rough: f64,
}

impl Body {
    const fn of(material: ImpactMaterial) -> Self {
        match material {
            // Bars that swing freely have partials at 1, 2.76, 5.40 and 8.93. Twisting adds
            // some between them. The two lowest stand for what the stone lies on.
            ImpactMaterial::Stone => Self {
                pitch: 1_900.0,
                partials: [
                    (0.21, 0.30),
                    (0.43, 0.45),
                    (1.0, 1.0),
                    (1.57, 0.7),
                    (2.31, 0.55),
                    (2.76, 0.6),
                    (4.12, 0.35),
                    (5.40, 0.3),
                ],
                swings: 90.0,
                support: 0.12,
                contact: 2.4e-4,
                rough: 0.5,
            },
            // Shear softens the higher partials of a thick wooden block.
            ImpactMaterial::Wood => Self {
                pitch: 830.0,
                partials: [
                    (0.36, 0.5),
                    (1.0, 1.0),
                    (1.43, 0.4),
                    (2.52, 0.6),
                    (3.18, 0.25),
                    (4.45, 0.35),
                    (6.6, 0.2),
                    (8.9, 0.1),
                ],
                swings: 95.0,
                support: 0.2,
                contact: 6.5e-4,
                rough: 0.15,
            },
            // A plate has more partials than a bar, some of them close together.
            ImpactMaterial::Metal => Self {
                pitch: 460.0,
                partials: [
                    (1.0, 0.7),
                    (1.52, 0.8),
                    (2.44, 1.0),
                    (2.79, 0.7),
                    (4.31, 0.8),
                    (5.63, 0.6),
                    (7.94, 0.5),
                    (11.2, 0.35),
                ],
                swings: 2_600.0,
                support: 1.8,
                contact: 2.2e-4,
                rough: 0.0,
            },
            // The rim swings with 2, 3, 4 and more waves around it, at frequencies that go
            // with n (n^2 - 1) / sqrt(n^2 + 1).
            ImpactMaterial::Glass => Self {
                pitch: 1_750.0,
                partials: [
                    (1.0, 1.0),
                    (1.012, 0.5),
                    (2.83, 0.8),
                    (2.86, 0.3),
                    (3.9, 0.2),
                    (5.42, 0.5),
                    (7.1, 0.15),
                    (8.77, 0.25),
                ],
                swings: 1_900.0,
                support: 0.85,
                contact: 1.6e-4,
                rough: 0.0,
            },
        }
    }
}

fn impact(material: ImpactMaterial, event: Event) -> io::Result<Vec<f64>> {
    let Event {
        size,
        contact,
        mut dice,
        ..
    } = event;
    let body = Body::of(material);
    let pitch = body.pitch / size * dice.about_one(0.02);
    let mut modes = Vec::with_capacity(body.partials.len());
    let mut longest: f64 = 0.0;
    for (ratio, gain) in body.partials {
        // The place of the blow decides how much of each partial it excites.
        let (detune, share) = (dice.about_one(0.006), dice.between(0.55, 1.0));
        let frequency = pitch * ratio * detune;
        let decay = 1.0 / (1.0 / (body.support * size.sqrt()) + frequency / body.swings);
        if frequency < HIGHEST {
            longest = longest.max(decay);
            modes.push(mode(frequency, decay, gain * share));
        }
    }
    let duration = body.contact * contact;
    let mut blows = vec![blow(0.0, 1.0, duration)];
    for _ in 0..3 {
        let (delay, share) = (dice.between(1.5, 9.0), dice.roll());
        let small = body.rough / 3.0 * share;
        blows.push(blow(delay * duration, small, 0.6 * duration));
    }
    rung(&modes, &blows, frames(longest + 10.0 * duration))
}

fn mode(frequency: f64, decay: f64, gain: f64) -> Mode {
    Mode {
        frequency: frequency as f32,
        decay: decay as f32,
        gain: gain as f32,
    }
}

fn blow(time: f64, impulse: f64, duration: f64) -> Blow {
    Blow {
        time,
        impulse: impulse as f32,
        duration: duration as f32,
    }
}

fn rung(modes: &[Mode], blows: &[Blow], frames: usize) -> io::Result<Vec<f64>> {
    let sound = ring(modes, blows, frames)?;
    Ok(sound.into_iter().map(f64::from).collect())
}

/// Many short bursts of the same filtered noise.
struct Grains {
    /// Start and length in s of the time in which they begin.
    from: f64,
    spread: f64,
    count: u32,
    /// Middle of the band in Hz and its sharpness.
    frequency: f64,
    q: f64,
    /// Time in s in which each fades to 1/e.
    fall: f64,
    gain: f64,
}

impl Grains {
    fn add(&self, dice: &mut Dice, sound: &mut [f64]) {
        let mut starts = vec![0.0; sound.len()];
        // The bursts add up in power, so a gain means about the same for any count.
        let scale = self.gain / f64::from(self.count).sqrt();
        for _ in 0..self.count {
            // Most come in the middle of the spread.
            let share = 0.5 * (dice.roll() + dice.roll());
            let loud = dice.roll();
            let frame = ((self.from + self.spread * share) * RATE) as usize;
            // None begins in the first frame, where every sound is zero.
            if let Some(start) = starts.get_mut(frame.max(1)) {
                *start += scale * (0.15 + 0.85 * loud * loud);
            }
        }
        let key = dice.key();
        let mut band = Filter::band_pass(self.frequency.min(15_000.0), self.q);
        let decay = exp_f64(-1.0 / (self.fall * RATE));
        let (mut energy, mut smooth) = (0.0, 0.0);
        for (i, (s, start)) in sound.iter_mut().zip(starts).enumerate() {
            energy = energy * decay + start;
            // Rises within a fraction of a millisecond instead of with a click.
            smooth += 0.08 * (energy - smooth);
            let noise = noise_from(hash_u32(key ^ i as u32));
            *s += band.next(f64::from(noise)) * smooth;
        }
    }
}

/// Adds the tone of an air bubble that rings and rises toward the surface, which raises its
/// pitch a little. One with a radius of R m sings at about 3.26 / R Hz (Minnaert).
fn bubble(sound: &mut [f64], at: f64, frequency: f64, gain: f64) {
    /// Swings in which the tone fades to 1/e.
    const SWINGS: f64 = 13.0;
    if frequency >= HIGHEST / 1.2 {
        return;
    }
    let decay = exp_f64(-frequency / (SWINGS * RATE));
    let (mut turns, mut strength) = (0.0, 1.0);
    for s in sound.iter_mut().skip(frames(at)) {
        // It starts at zero. End it at -100 dB.
        *s += gain * strength * sin_cos(turns * std::f64::consts::TAU).0;
        turns += frequency * (1.0 + 0.15 * (1.0 - strength)) / RATE;
        turns -= turns.round();
        strength *= decay;
        if strength < 1e-5 {
            break;
        }
    }
}

/// How a hard ground sounds under a shoe.
struct Paving {
    /// Frequencies in Hz of the knock.
    knock: [f64; 3],
    /// Share of the hard edge of the heel.
    edge: f64,
    grit: f64,
    grit_frequency: f64,
}

fn footstep(ground: FootstepGround, wetness: f64, event: Event) -> io::Result<Vec<f64>> {
    let paving = match ground {
        FootstepGround::Concrete => Paving {
            knock: [310.0, 720.0, 1_700.0],
            edge: 0.30,
            grit: 0.75,
            grit_frequency: 3_100.0,
        },
        FootstepGround::Limestone => Paving {
            knock: [370.0, 900.0, 2_150.0],
            edge: 0.34,
            grit: 1.1,
            grit_frequency: 3_900.0,
        },
        FootstepGround::Basalt => Paving {
            knock: [450.0, 1_150.0, 2_900.0],
            edge: 0.50,
            grit: 0.40,
            grit_frequency: 4_800.0,
        },
        FootstepGround::Snow => return snow_step(wetness, event),
    };
    let Event {
        strength,
        size,
        contact,
        mut dice,
    } = event;
    // Legs swing like pendulums, so their times go with the root of the length.
    let slow = size.sqrt();
    let ball = 0.115 * slow * dice.about_one(0.12);
    let leave = ball + 0.17 * slow;
    let pitch = dice.about_one(0.05) / slow;

    let mut modes = vec![mode(105.0 * pitch, 0.10 * slow, 0.45)];
    for (frequency, gain) in paving.knock.into_iter().zip([1.0, 1.2, 1.5]) {
        let frequency = frequency * pitch * dice.about_one(0.04);
        let gain = gain * dice.about_one(0.2);
        modes.push(mode(frequency, 12.0 / frequency + 0.008, gain));
    }
    // A film of water softens the hard edge.
    let edge = paving.edge * strength.sqrt() * (1.0 - 0.4 * wetness);
    let soft = 0.0013 * contact / slow;
    let blows = [
        blow(0.0, 1.0, soft),
        blow(0.2 * soft, edge, 0.18 * soft),
        blow(ball, 0.38, 1.6 * soft),
        blow(ball + 0.3 * soft, 0.3 * edge, 0.35 * soft),
    ];
    let length = leave + 0.06 + 0.22 * slow;
    let mut sound = rung(&modes, &blows, frames(length))?;

    let greatest = sound.iter().fold(0.0_f64, |max, s| max.max(s.abs()));
    let grit = Grains {
        from: 0.0,
        spread: 0.05 * slow,
        count: 40,
        frequency: paving.grit_frequency * pitch,
        q: 0.9,
        fall: 0.0018,
        gain: greatest * paving.grit * (1.0 - 0.8 * wetness),
    };
    grit.add(&mut dice, &mut sound);
    let turn = Grains {
        from: ball,
        spread: 0.14 * slow,
        count: 60,
        gain: 0.7 * grit.gain,
        ..grit
    };
    turn.add(&mut dice, &mut sound);

    // Water is pressed out from under the heel and the ball and sticks to the sole.
    let wet = greatest * wetness;
    for (from, gain) in [(0.0, 1.3), (ball, 0.8)] {
        let slap = Grains {
            from,
            spread: 0.035 * slow,
            count: 50,
            frequency: 1_700.0 * pitch,
            q: 0.6,
            fall: 0.006,
            gain: gain * wet,
        };
        slap.add(&mut dice, &mut sound);
    }
    let lift = Grains {
        from: leave - 0.02,
        spread: 0.07 * slow,
        count: 30,
        frequency: 2_600.0 * pitch,
        q: 0.8,
        fall: 0.003,
        gain: 0.35 * wet,
    };
    lift.add(&mut dice, &mut sound);
    for _ in 0..9 {
        let at = dice.between(0.01, leave + 0.05);
        let frequency = dice.pitch(1_100.0, 1.2) * pitch;
        let gain = dice.between(0.02, 0.13) * wet;
        bubble(&mut sound, at, frequency, gain);
    }
    Ok(sound)
}

/// Snow gives way in many small breaks, first under the heel and then under the ball.
fn snow_step(wetness: f64, event: Event) -> io::Result<Vec<f64>> {
    let Event {
        strength,
        size,
        contact,
        mut dice,
    } = event;
    let slow = size.sqrt();
    let ball = 0.15 * slow * dice.about_one(0.12);
    let pitch = dice.about_one(0.06) / slow;
    // Hard steps break the snow faster. Wet snow is dull.
    let bright = pitch * (0.8 + 0.2 * strength) * (1.0 - 0.45 * wetness);

    let thump = [mode(85.0 * pitch, 0.09 * slow, 1.0)];
    let soft = 0.012 * contact / slow;
    let blows = [blow(0.0, 0.10, soft), blow(ball, 0.07, soft)];
    let mut sound = rung(&thump, &blows, frames(ball + 0.09 + 0.24 * slow))?;
    for (from, spread, gain) in [(0.0, 0.13, 1.0), (ball, 0.20, 0.85)] {
        for (frequency, q, fall, share) in [
            (780.0, 0.9, 0.005, 0.55),
            (2_300.0, 0.8, 0.0022, 1.0),
            (5_600.0, 0.9, 0.0012, 0.5 * (1.0 - 0.7 * wetness)),
        ] {
            let breaks = Grains {
                from,
                spread: spread * slow,
                count: 110,
                frequency: frequency * bright,
                q,
                fall,
                gain: gain * share,
            };
            breaks.add(&mut dice, &mut sound);
        }
    }
    Ok(sound)
}

fn water_drop(event: Event) -> Vec<f64> {
    let Event {
        strength,
        size,
        mut dice,
        ..
    } = event;
    let slow = size.sqrt();
    let enclosed = 0.019 * slow * dice.about_one(0.2);
    // A bubble with a radius of 1.9 mm.
    let frequency = 1_720.0 / size * dice.about_one(0.1);
    let second = enclosed + 0.03 * slow * dice.about_one(0.4);
    let (ratio, echo) = (dice.between(1.4, 2.3), dice.between(0.0, 0.3));

    let mut sound = vec![0.0; frames(second + 0.02 + 110.0 / frequency)];
    let touch = Grains {
        from: 0.0,
        spread: 0.003 * slow,
        count: 6,
        frequency: 5_200.0 / slow,
        q: 0.8,
        fall: 0.0012,
        gain: 0.35 * strength,
    };
    touch.add(&mut dice, &mut sound);
    bubble(&mut sound, enclosed, frequency, 1.0);
    bubble(&mut sound, second, ratio * frequency, echo);
    sound
}

fn water_splash(event: Event) -> Vec<f64> {
    const BUBBLES: u32 = 90;
    let Event {
        strength,
        size,
        mut dice,
        ..
    } = event;
    let slow = size.sqrt();
    let spread = 0.45 * slow;
    let mut sound = vec![0.0; frames(0.17 + 1.3 * spread)];

    let pitch = dice.about_one(0.06) / slow;
    let slap = Grains {
        from: 0.0,
        spread: 0.03 * slow,
        count: 60,
        frequency: 1_500.0 * pitch,
        q: 0.5,
        fall: 0.012 * slow,
        gain: 1.6,
    };
    slap.add(&mut dice, &mut sound);
    let spray = Grains {
        from: 0.03 * slow,
        spread: 0.9 * spread,
        count: 160,
        frequency: 4_600.0 * pitch,
        q: 0.6,
        fall: 0.004,
        gain: 0.5 * strength,
    };
    spray.add(&mut dice, &mut sound);

    // The hole behind the pebble closes over a bubble with a radius of about 8 mm.
    let closed = 0.045 * slow * dice.about_one(0.2);
    let deep = 410.0 / size * dice.about_one(0.12);
    bubble(&mut sound, closed, deep, 0.55);
    // A harder splash encloses more bubbles.
    let filled = f64::from(BUBBLES) * (0.3 + 0.7 * strength);
    for i in 0..BUBBLES {
        let share = dice.roll();
        let at = closed + spread * share * (0.4 + 0.6 * share);
        let height = dice.roll();
        // Large bubbles are louder and rarer.
        let frequency = 560.0 * pitch * exp_f64(2.0 * height);
        let gain = 0.30 * (1.0 - 0.75 * height) * dice.roll() * (1.0 - 0.7 * share);
        let there = (filled - f64::from(i)).clamp(0.0, 1.0);
        bubble(&mut sound, at, frequency, gain * there);
    }
    sound
}

fn cloth_rustle(seconds: f64, speed: f64, event: Event) -> Vec<f64> {
    /// Middles of the bands in Hz.
    const BANDS: [f32; 5] = [500.0, 1_100.0, 2_400.0, 5_000.0, 10_000.0];
    let Event {
        strength,
        size,
        mut dice,
        ..
    } = event;
    let mut sound = vec![0.0; frames(seconds)];
    // Threads this many m apart pass each other and set the pitch of the hiss.
    let threads = 3.2e-4 * size * dice.about_one(0.06);
    // The cloth meets another fold about every 3 cm.
    let fold = 0.03 * dice.about_one(0.2);
    let folds = dice.key();
    let noises = BANDS.map(|_| dice.key());
    let mut bands = BANDS.map(|frequency| Filter::band_pass(f64::from(frequency), 0.8));
    let middles = BANDS.map(|frequency| f64::from(ln(frequency)));

    let mut way = 0.0;
    for (i, s) in sound.iter_mut().enumerate() {
        let share = i as f64 / (seconds * RATE);
        // Speeds up, slides and slows down.
        let pace = step(0.0, 0.35, share) * (1.0 - step(0.5, 1.0, share));
        way += speed * pace / RATE;
        let number = (way / fold).floor();
        let press = |number: f64| 0.25 + 0.75 * random(folds, number as u32);
        let (now, next) = (press(number), press(number + 1.0));
        let pressed = now + (next - now) * step(0.0, 1.0, way / fold - number);

        let middle = (speed * pace / threads).max(60.0);
        let middle = f64::from(ln(middle as f32));
        let weights = middles.map(|at| exp_f64(-0.5 * (at - middle) * (at - middle)));
        // The bands share out the same power at any speed.
        let power: f64 = weights.iter().map(|weight| weight * weight).sum();
        let scale = pace * pressed / power.sqrt();
        for ((band, weight), noise) in bands.iter_mut().zip(weights).zip(noises) {
            let hiss = f64::from(noise_from(hash_u32(noise ^ i as u32)));
            *s += band.next(hiss) * weight * scale;
        }
    }
    // Fibers that catch and let go. A firm grip has more of them.
    let snags = Grains {
        from: 0.12 * seconds,
        spread: 0.7 * seconds,
        count: 24,
        frequency: 2_800.0 / size.sqrt(),
        q: 0.7,
        fall: 0.003,
        gain: 0.5 * strength,
    };
    snags.add(&mut dice, &mut sound);
    sound
}
