//! Does the work of a report.

use std::io;
use std::ops::Range;
use std::slice;

use symplect3d::field::{ParticleField, WindField};
use symplect3d::glam::Vec3;
use symplect3d::math::hash3;

use super::{Particles, Trace};
use crate::acts_on_terminal;
use crate::proof::is_bidi_control;
#[cfg(feature = "wgpu")]
use {
    super::{unknown_sources, Adapter, Images, Limits, Report, Scene},
    crate::json::Json,
    crate::machine::{measured, os_version, print_header},
    crate::print_line,
    crate::proof::Generator,
    symplect3d::backend::CpuRayonBackend,
    symplect3d::gpu::{Gpu, GpuInfo},
    symplect3d::qa::ParityReport,
    symplect3d::render::{try_render_dual, RenderConfig, RenderOptions},
    symplect3d::scenes::BuiltinScene,
};

/// What moves the particles: the field and the wind of `examples/gpu_particles.rs`.
const WORKLOAD: &str = "snow_in_gusty_wind";
/// FNV-1a over the little-endian `f32` bits of [words].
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

/// The bits of x of all positions, then of their y and their z, then the same of the velocities.
fn words(field: &ParticleField) -> impl Iterator<Item = u32> + '_ {
    [&field.positions, &field.velocities]
        .into_iter()
        .flat_map(|v| [&v.x, &v.y, &v.z])
        .flatten()
        .map(|x| x.to_bits())
}

/// [STATE_HASH]. No single changed word can keep the hash.
fn hash(field: &ParticleField) -> u64 {
    words(field)
        .flat_map(u32::to_le_bytes)
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
        })
}

/// What the system calls this computer. Programs do not see the variable of a shell.
#[cfg(any(feature = "wgpu", all(test, target_os = "macos")))]
fn host_names() -> Vec<String> {
    use std::process::Command;

    if cfg!(target_os = "macos") {
        let tell = |program: &str, args: &[&str]| {
            // The full path, so that no other program of this name runs.
            let output = Command::new(program).args(args).output().ok()?;
            Some(String::from_utf8_lossy(&output.stdout).into_owned())
        };
        [
            tell("/usr/sbin/sysctl", &["-n", "kern.hostname"]),
            tell("/usr/sbin/scutil", &["--get", "ComputerName"]),
            tell("/usr/sbin/scutil", &["--get", "LocalHostName"]),
        ]
        .into_iter()
        .flatten()
        .collect()
    } else {
        // Linux. Windows has a variable.
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .into_iter()
            .collect()
    }
}

/// Names of the user, the computer and the home directory, as far as the system tells them.
fn private_names(
    variable: impl Fn(&'static str) -> Option<String>,
    hosts: Vec<String>,
) -> Vec<String> {
    let homes = ["HOME", "USERPROFILE"].into_iter().filter_map(&variable);
    let others = [
        "USER",
        "LOGNAME",
        "USERNAME",
        "USERDOMAIN",
        "HOSTNAME",
        "COMPUTERNAME",
    ];
    let mut names = hosts;
    names.extend(others.into_iter().filter_map(&variable));
    for home in homes {
        // Usually the name of the user.
        names.extend(home.rsplit(['/', '\\']).next().map(String::from));
        names.push(home);
    }
    // A computer also goes by its name without the domain. The start of an address is no name.
    let short = |name: &String| {
        let (short, _) = name.split_once('.')?;
        let is_name = short.contains(char::is_alphabetic);
        is_name.then(|| short.to_string())
    };
    let short: Vec<_> = names.iter().filter_map(short).collect();
    names.extend(short);
    for name in &mut names {
        *name = name.trim().to_string();
    }
    names.retain(|name| name.contains(char::is_alphanumeric));
    names
}

/// The characters of a text, all in the same case. Each comes with its place in the text.
fn folded(text: &str) -> Vec<(char, Range<usize>)> {
    text.char_indices()
        .flat_map(|(at, c)| {
            let place = at..at + c.len_utf8();
            c.to_uppercase()
                .flat_map(char::to_lowercase)
                .map(move |c| (c, place.clone()))
        })
        .collect()
}

/// A text of the graphics driver on one line. Words that are one of the `private` names, in
/// any case, become `[removed]`.
fn shareable(text: &str, private: &[String]) -> String {
    // Such a character parts two words, unlike one that only acts on the order of the text.
    let text: String = text
        .chars()
        .filter(|c| !is_bidi_control(*c))
        .map(|c| if acts_on_terminal(c) { ' ' } else { c })
        .collect();
    let text = text.trim();

    // All names are searched in the same text. Otherwise one could hide a part of another.
    // Scripts without cases often have no spaces between words either, so a neighbour from one
    // of those does not save a name.
    let in_word =
        |c: Option<char>| c.is_some_and(|c| c.is_numeric() || c.is_lowercase() || c.is_uppercase());
    let letters = folded(text);
    let mut found: Vec<Range<usize>> = Vec::new();
    for name in private {
        let name: Vec<char> = folded(name).into_iter().map(|(c, _)| c).collect();
        if name.is_empty() {
            continue;
        }
        for window in letters.windows(name.len()) {
            if window.iter().map(|(c, _)| c).eq(&name) {
                let (start, end) = (window[0].1.start, window[name.len() - 1].1.end);
                let (before, after) = (&text[..start], &text[end..]);
                if !in_word(before.chars().next_back()) && !in_word(after.chars().next()) {
                    found.push(start..end);
                }
            }
        }
    }
    found.sort_unstable_by_key(|range| range.start);

    let mut shareable = String::new();
    let mut done = 0;
    for Range { start, end } in found {
        // Names may overlap. Then one mark stands for them.
        if start >= done {
            shareable.push_str(&text[done..start]);
            shareable.push_str("[removed]");
        }
        done = done.max(end);
    }
    shareable + &text[done..]
}

/// Advances the particles by one step for each of the times.
type Advance<'a> = dyn FnMut(&mut ParticleField, &[f32]) -> io::Result<()> + 'a;

/// The states after each step, and last the one after the same steps in one launch.
fn states(start: &ParticleField, advance: &mut Advance) -> io::Result<Vec<ParticleField>> {
    let times: Vec<f32> = (0..STEPS).map(|i| i as f32 * DT).collect();
    let mut field = start.clone();
    let mut states = Vec::new();
    for time in &times {
        advance(&mut field, slice::from_ref(time))?;
        states.push(field.clone());
    }
    let mut field = start.clone();
    advance(&mut field, &times)?;
    states.push(field);
    Ok(states)
}

/// The hashes of the states, which have to tell them from those of the `cpu`. A report holds no
/// more than the hashes, so this makes sure that equal ones mean equal words.
fn trace(
    states: &[ParticleField],
    cpu: &[ParticleField],
    hash: impl Fn(&ParticleField) -> u64,
) -> io::Result<Trace> {
    for (state, reference) in states.iter().zip(cpu) {
        if hash(state) == hash(reference) && !words(state).eq(words(reference)) {
            let message = "two different particle states have the same hash, so that a report \
                           cannot tell them apart";
            return Err(io::Error::other(message));
        }
    }
    let mut steps: Vec<u64> = states.iter().map(hash).collect();
    let one_launch = steps.pop().expect("there is a state after one launch");
    Ok(Trace { steps, one_launch })
}

fn on_cpu(field: &mut ParticleField, times: &[f32]) -> io::Result<()> {
    for &time in times {
        field.step(&wind(), GRAVITY, DRAG, DT, time);
    }
    Ok(())
}

/// Runs the simulation on the CPU, to go with the states of a GPU from the same start.
fn particles(
    start: &ParticleField,
    native: Option<Vec<ParticleField>>,
    exact: Vec<ParticleField>,
) -> io::Result<Particles> {
    let cpu = states(start, &mut on_cpu)?;
    Ok(Particles {
        workload: WORKLOAD.into(),
        count: start.len() as u32,
        steps: STEPS,
        state_hash: STATE_HASH.into(),
        initial: hash(start),
        cpu: trace(&cpu, &cpu, hash)?,
        native: native
            .map(|native| trace(&native, &cpu, hash))
            .transpose()?,
        exact: trace(&exact, &cpu, hash)?,
    })
}

/// Compares `gpu` with the CPU and prints what it finds. `failed` names the adapters that the
/// search for a GPU tried in vain. The second result says what does not agree.
#[cfg(feature = "wgpu")]
pub fn report(mut gpu: Gpu, failed: &[GpuInfo]) -> io::Result<(Json, Result<(), String>)> {
    print_header(format_args!("particles and pictures on the CPU and a GPU"))?;
    let info = gpu.info().clone();
    let private = private_names(|name| std::env::var(name).ok(), host_names());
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
    report.print(print_line)?;
    if let Some(why) = unknown_sources(&report.generator) {
        print_line(format_args!("{}", only_for_this_computer(why)))?;
    }
    Ok((report.to_json(), report.verdict()))
}

/// What to say about a report that [compare](super::compare) is going to refuse.
#[cfg(any(feature = "wgpu", test))]
fn only_for_this_computer(why: &str) -> String {
    format!(
        "note        parity compare will not accept this report, because it {why}. To compare \
         it with others, build from a Git checkout without changes"
    )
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
        usable.then(|| states(&start, &mut step(gpu))).transpose()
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
        limits: Limits::USUAL,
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
        let native = native.map(|advance| states(&start, advance).unwrap());
        let exact = states(&start, exact).unwrap();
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
    fn different_states_never_pass_as_equal() {
        let start = start(250);
        let cpu = states(&start, &mut on_cpu).unwrap();
        let gpu = states(&start, &mut faulty(4)).unwrap();
        // As if the hashes of these two collided.
        let forged = |_: &ParticleField| 7;
        let e = trace(&gpu, &cpu, forged).unwrap_err();
        assert!(e.to_string().contains("the same hash"), "{e}");
        trace(&cpu, &cpu, forged).unwrap();
        trace(&gpu, &cpu, hash).unwrap();
        // The two zeros are equal numbers, but not equal bits.
        let mut zero = cpu.clone();
        let mut minus = cpu.clone();
        *zero[19].positions.y.last_mut().unwrap() = 0.0;
        *minus[19].positions.y.last_mut().unwrap() = -0.0;
        trace(&zero, &minus, forged).unwrap_err();
    }

    #[test]
    fn only_builds_of_known_sources_are_comparable() {
        let mut generator = crate::proof::Generator::current();
        for (commit, dirty, expected) in [
            (true, Some(false), None),
            (true, Some(true), Some("may have uncommitted changes")),
            (true, None, Some("may have uncommitted changes")),
            (false, None, Some("because it has no commit")),
        ] {
            generator.git_commit = commit.then(|| "0".repeat(40));
            generator.git_dirty = dirty;
            let note =
                crate::parity_report::unknown_sources(&generator).map(only_for_this_computer);
            assert_eq!(note.is_some(), expected.is_some());
            if let (Some(note), Some(expected)) = (note, expected) {
                assert!(note.contains(expected), "{note}");
            }
        }
    }

    /// The names of invented people and computers.
    #[test]
    fn private_names_come_in_all_their_forms() {
        let variable = |name| match name {
            "HOME" => Some("/srv/homes/alice.example".to_string()),
            "USERPROFILE" => Some("D:\\People\\Bob".into()),
            "USER" => Some("carol".into()),
            "HOSTNAME" => Some("192.0.2.7".into()),
            _ => None,
        };
        let names = private_names(variable, vec!["Box-7.lan.example\n".into(), "-\n".into()]);
        for name in [
            "/srv/homes/alice.example",
            "alice.example",
            "alice",
            "D:\\People\\Bob",
            "Bob",
            "carol",
            "192.0.2.7",
            "Box-7.lan.example",
            "Box-7",
        ] {
            assert!(names.iter().any(|found| found == name), "{name}");
        }
        for name in ["", "-", "192"] {
            assert!(!names.iter().any(|found| found == name), "{name}");
        }
    }

    /// Says nothing about the names if it fails.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_system_tells_the_name_of_the_computer() {
        assert!(host_names().iter().any(|name| !name.trim().is_empty()));
    }

    #[test]
    fn texts_of_a_driver_are_one_line_without_controls() {
        let text = "\0 a\u{1b}[2J\nb\u{2028}c\u{2029}d\u{202e}é\r\n";
        assert_eq!(shareable(text, &[]), "a [2J b c dé");
        // Each of these could hide a name that the reader of the report still sees.
        let private = ["alice".to_string()];
        assert_eq!(shareable("by\nalice\0x", &private), "by [removed] x");
        assert_eq!(shareable("al\u{202e}ice", &private), "[removed]");
    }

    #[test]
    fn overlapping_names_leave_no_rest() {
        let mut private = ["box", "box-7", "7.lan", "bob", "bob example"].map(String::from);
        for _ in 0..private.len() {
            // The order of the names does not matter.
            private.rotate_left(1);
            for (text, expected) in [
                ("on box-7!", "on [removed]!"),
                ("on box-7.lan!", "on [removed]!"),
                ("Bob Example, box", "[removed], [removed]"),
            ] {
                assert_eq!(shareable(text, &private), expected);
            }
        }
    }

    #[test]
    fn texts_of_a_driver_lose_private_names() {
        let private = [
            "/srv/alice",
            "Alice",
            "box-7",
            "Émile",
            "STRASSE",
            "花子",
            "ΑΣ",
        ];
        let private = private.map(String::from);
        for (text, expected) in [
            ("by ÉMILE, émile", "by [removed], [removed]"),
            ("Straße", "[removed]"),
            ("ας", "[removed]"),
            ("花子のGPU", "[removed]のGPU"),
            ("Émilet İ", "Émilet İ"),
            (
                "build /srv/alice/driver by ALICE",
                "build [removed]/driver by [removed]",
            ),
            ("GPU on box-7, box-7", "GPU on [removed], [removed]"),
            // Parts of other words stay.
            ("Malice 1.0-0alice0 (a/b) é", "Malice 1.0-0alice0 (a/b) é"),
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
