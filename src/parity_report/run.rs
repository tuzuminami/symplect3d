//! Does the work of a report.

use std::io;
use std::slice;

use symplect3d::field::{ParticleField, WindField};
use symplect3d::glam::Vec3;
use symplect3d::math::hash3;

use super::{plain, Particles, Trace};
#[cfg(feature = "wgpu")]
use {
    super::{Adapter, Images, Limits, Report, Scene},
    crate::json::Json,
    crate::machine::{measured, os_version, print_header},
    crate::proof::Generator,
    symplect3d::backend::CpuRayonBackend,
    symplect3d::gpu::{Gpu, GpuInfo},
    symplect3d::qa::ParityReport,
    symplect3d::render::{try_render_dual, RenderConfig, RenderOptions},
    symplect3d::scenes::BuiltinScene,
};

/// What moves the particles: the field and the wind of `examples/gpu_particles.rs`.
const WORKLOAD: &str = "snow_in_gusty_wind";
/// FNV-1a over the little-endian `f32` bits of all positions (x, y, z), then all velocities.
const STATE_HASH: &str = "fnv1a64_f32_le";
/// The size of the simulation that the documentation of `gpu_particles` records.
const COUNT: u32 = 20_000;
pub(super) const STEPS: u32 = 20;
/// The time between two steps in seconds.
const DT: f32 = 1.0 / 60.0;
const DRAG: f32 = 6.0;
const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);

fn wind() -> WindField {
    WindField {
        base_velocity: Vec3::new(9.5, 0.0, 2.5),
        gust_amplitude: 3.5,
        gust_frequency_hz: 0.28,
        turbulence_scale: 0.08,
    }
}

fn start(count: u32) -> ParticleField {
    let mut field = ParticleField::with_capacity(count as usize);
    for i in 0..count as i32 {
        let p = Vec3::new(hash3(i, 0, 0), hash3(i, 1, 0), hash3(i, 2, 0));
        field.push(p * Vec3::new(80.0, 30.0, 80.0), Vec3::NEG_Y, 0.004);
    }
    field
}

/// [STATE_HASH]. No single changed word can keep the hash.
fn hash(field: &ParticleField) -> u64 {
    [&field.positions, &field.velocities]
        .into_iter()
        .flat_map(|v| [&v.x, &v.y, &v.z])
        .flatten()
        .flat_map(|x| x.to_bits().to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
}

/// Names of the user, the computer and the home directory, as far as the system tells them.
#[cfg(feature = "wgpu")]
fn private_names() -> Vec<String> {
    let variables = [
        "HOME",
        "USERPROFILE",
        "USER",
        "LOGNAME",
        "USERNAME",
        "HOSTNAME",
        "COMPUTERNAME",
    ];
    variables
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        // Linux. The variable of a shell does not reach its programs.
        .chain(std::fs::read_to_string("/proc/sys/kernel/hostname"))
        .collect()
}

/// A text of the graphics driver without control characters. Words that are one of the
/// `private` names, in any case, become `[removed]`.
fn shareable(text: &str, private: &[String]) -> String {
    const REMOVED: &str = "[removed]";
    let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut text = plain(text);
    for name in private.iter().map(|name| name.trim().to_ascii_lowercase()) {
        if !name.contains(char::is_alphanumeric) {
            continue;
        }
        let mut from = 0;
        while let Some(found) = text[from..].to_ascii_lowercase().find(&name) {
            let start = from + found;
            let end = start + name.len();
            let (before, after) = (&text[..start], &text[end..]);
            if in_word(before.chars().next_back()) || in_word(after.chars().next()) {
                from = end;
            } else {
                text.replace_range(start..end, REMOVED);
                from = start + REMOVED.len();
            }
        }
    }
    text
}

/// Advances the particles by one step for each of the times.
type Advance<'a> = dyn FnMut(&mut ParticleField, &[f32]) -> io::Result<()> + 'a;

fn trace(start: &ParticleField, advance: &mut Advance) -> io::Result<Trace> {
    let times: Vec<f32> = (0..STEPS).map(|i| i as f32 * DT).collect();
    let mut field = start.clone();
    let mut steps = Vec::new();
    for time in &times {
        advance(&mut field, slice::from_ref(time))?;
        steps.push(hash(&field));
    }
    let mut field = start.clone();
    advance(&mut field, &times)?;
    Ok(Trace {
        steps,
        one_launch: hash(&field),
    })
}

fn on_cpu(field: &mut ParticleField, times: &[f32]) -> io::Result<()> {
    for &time in times {
        field.step(&wind(), GRAVITY, DRAG, DT, time);
    }
    Ok(())
}

/// Runs the simulation on the CPU, to go with the traces of a GPU from the same start.
fn particles(start: &ParticleField, native: Option<Trace>, exact: Trace) -> io::Result<Particles> {
    Ok(Particles {
        workload: WORKLOAD.into(),
        count: start.len() as u32,
        steps: STEPS,
        state_hash: STATE_HASH.into(),
        initial: hash(start),
        cpu: trace(start, &mut on_cpu)?,
        native,
        exact,
    })
}

/// Compares `gpu` with the CPU and prints what it finds. `failed` names the adapters that the
/// search for a GPU tried in vain. The second result says what does not agree.
#[cfg(feature = "wgpu")]
pub fn report(mut gpu: Gpu, failed: &[GpuInfo]) -> io::Result<(Json, Result<(), String>)> {
    print_header(format_args!("particles and pictures on the CPU and a GPU"))?;
    let info = gpu.info().clone();
    let private = private_names();
    let shareable = |text: &str| shareable(text, &private);
    let text = |text: &str| Some(shareable(text)).filter(|text| !text.is_empty());
    let adapter = Adapter {
        name: shareable(&info.name),
        api: info.api.into(),
        software: info.software,
        driver: text(gpu.driver()),
        driver_info: text(gpu.driver_info()),
    };
    let report = Report {
        generator: Generator::current(),
        os_version: os_version(),
        adapter,
        failed_adapters: failed
            .iter()
            .map(|info| shareable(&info.to_string()))
            .collect(),
        particles: particles_on(&mut gpu)?,
        images: images_on(&gpu)?,
    };
    report.print()?;
    Ok((report.to_json(), report.verdict()))
}

#[cfg(feature = "wgpu")]
fn particles_on(gpu: &mut Gpu) -> io::Result<Particles> {
    fn step(gpu: &Gpu) -> impl FnMut(&mut ParticleField, &[f32]) -> io::Result<()> + '_ {
        let wind = wind();
        move |field, times| Ok(gpu.step_particles(field, &wind, GRAVITY, DRAG, DT, times)?)
    }
    let start = start(COUNT);
    let mut on_gpu = |native| {
        gpu.set_native(native);
        // It stays off unless the adapter was found to round like the CPU.
        let usable = gpu.native() == native;
        usable.then(|| trace(&start, &mut step(gpu))).transpose()
    };
    let native = on_gpu(true)?;
    let exact = on_gpu(false)?.expect("every adapter has the exact arithmetic");
    gpu.set_native(true);
    particles(&start, native, exact)
}

/// One sample of a small frame, so that a slow adapter also finishes soon.
#[cfg(feature = "wgpu")]
fn images_on(gpu: &Gpu) -> io::Result<Images> {
    let cfg = RenderConfig {
        width: 640,
        height: 360,
        frame: 0,
        fps: 30,
        samples: 1,
    };
    let backend = CpuRayonBackend::new();
    let mut scenes = Vec::new();
    for id in BuiltinScene::all() {
        let scene = id.build_gpu();
        let reference = try_render_dual(scene.as_ref(), &backend, cfg)?;
        let picture = gpu.render(scene.as_ref(), &backend, cfg, RenderOptions::default())?;
        let parity = ParityReport::compare(&reference, &picture);
        scenes.push(Scene {
            name: id.name().into(),
            pass: parity.pass,
            measured: measured(&parity).into(),
        });
    }
    Ok(Images {
        limits: Limits::current(),
        width: cfg.width,
        height: cfg.height,
        frame: cfg.frame,
        samples: cfg.samples,
        scenes,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::parity_report::Difference;

    /// A small simulation with these steps in place of a GPU.
    pub(in crate::parity_report) fn simulate(
        native: Option<&mut Advance>,
        exact: &mut Advance,
    ) -> Particles {
        simulate_many(250, native, exact)
    }

    fn simulate_many(count: u32, native: Option<&mut Advance>, exact: &mut Advance) -> Particles {
        let start = start(count);
        let native = native.map(|advance| trace(&start, advance).unwrap());
        let exact = trace(&start, exact).unwrap();
        particles(&start, native, exact).unwrap()
    }

    /// Advances on the CPU, but flips the last bit of one word once, when the particles have
    /// taken `step` steps. Does so again for every new simulation.
    pub(in crate::parity_report) fn faulty(
        step: u32,
    ) -> impl FnMut(&mut ParticleField, &[f32]) -> io::Result<()> {
        move |field, times| {
            for time in times {
                on_cpu(field, slice::from_ref(time))?;
                if (time / DT).round() as u32 + 1 == step {
                    let word = &mut field.velocities.z[123];
                    *word = f32::from_bits(word.to_bits() ^ 1);
                }
            }
            Ok(())
        }
    }

    #[test]
    fn the_cpu_gives_the_recorded_state() {
        let particles = simulate_many(COUNT, Some(&mut on_cpu), &mut on_cpu);
        // `gpu_particles 20000 20` printed this on all recorded platforms.
        let recorded = 0xbc81_b0a0_3c94_d436;
        assert_eq!(particles.cpu.steps.last(), Some(&recorded));
        assert_eq!(particles.cpu.one_launch, recorded);
        assert_eq!(particles.cpu.steps.len(), STEPS as usize);
        assert_eq!(particles.difference(), None);
        // Otherwise the steps would not show when two simulations part.
        let mut different = particles.cpu.steps.clone();
        different.push(particles.initial);
        different.sort_unstable();
        different.dedup();
        assert_eq!(different.len(), STEPS as usize + 1);
    }

    #[test]
    fn one_wrong_bit_shows_at_its_step() {
        for step in [1, 7, STEPS] {
            let native = simulate(Some(&mut faulty(step)), &mut on_cpu);
            let expected = Difference::Step(step);
            assert_eq!(native.difference(), Some((expected, "NATIVE")));
            let exact = simulate(None, &mut faulty(step));
            assert_eq!(exact.difference(), Some((expected, "EXACT")));
        }
    }

    #[test]
    fn texts_of_a_driver_lose_private_names() {
        let private = ["/srv/alice", "Alice", "box-7\n", "", "/"].map(String::from);
        for (text, expected) in [
            (
                "build /srv/alice/driver by ALICE",
                "build [removed]/driver by [removed]",
            ),
            ("GPU on box-7, box-7", "GPU on [removed], [removed]"),
            // Parts of other words stay.
            (
                "Malice 1.0-0alice0 (a/b) \u{1b}é",
                "Malice 1.0-0alice0 (a/b) é",
            ),
        ] {
            assert_eq!(shareable(text, &private), expected);
        }
    }

    #[test]
    fn a_wrong_bit_of_a_single_launch_also_counts() {
        let mut advance = |field: &mut ParticleField, times: &[f32]| {
            on_cpu(field, times)?;
            if times.len() > 1 {
                let word = &mut field.positions.x[0];
                *word = f32::from_bits(word.to_bits() ^ 1);
            }
            Ok(())
        };
        let particles = simulate(None, &mut advance);
        let expected = Some((Difference::OneLaunch, "EXACT"));
        assert_eq!(particles.difference(), expected);
    }
}
