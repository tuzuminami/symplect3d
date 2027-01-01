//! `parity report` and `parity compare`.
//!
//! A report is a JSON file to share, described by docs/parity-report.schema.json. It holds two
//! comparisons of the CPU with one graphics adapter, which mean different things:
//!
//! - The state of a particle simulation after every step, as a hash of its bits. The GPU has to
//!   give the bits of the CPU.
//! - Pictures of the built-in scenes. They only have to be close, within the limits of
//!   [ParityReport](symplect3d::qa::ParityReport).
//!
//! Nobody can choose the amount of work, so that reports are comparable. [compare] finds the
//! first step at which two of them differ. A report names no user, host or file.

use std::error::Error;
use std::fmt;
use std::io;
use std::ops::RangeInclusive;
use std::path::Path;

use symplect3d::math::portable;
use symplect3d::qa::ParityReport;

use crate::json::Json;
use crate::proof::json::{self, Value};
use crate::proof::{read_text, Fields, Generator};
use crate::{acts_on_terminal, path_text, print_line};

#[cfg(any(feature = "wgpu", test))]
mod run;
#[cfg(feature = "wgpu")]
pub use run::report;

const SCHEMA: &str = "symplect3d.parity_report";
const SCHEMA_VERSION: u32 = 1;
/// How many steps the particles take in every report. [compare] asks for all of them, because
/// two reports that were cut short could hide a difference.
const STEPS: u32 = 20;
/// Much more than a report of this version needs.
const MAX_BYTES: u64 = 1 << 20;
/// The physics that only runs on the CPU, so that a report says nothing about it.
#[cfg(any(feature = "wgpu", test))]
const NOT_COVERED: [&str; 3] = ["cloth", "soft_body", "rigid_body"];

/// A file that is not a report, or one that contradicts itself.
#[derive(Debug)]
pub struct InvalidReport(String);

/// Two reports with different particle states.
#[derive(Debug)]
pub struct Different(String);

/// Two reports that cannot tell whether the GPUs agree.
#[derive(Debug)]
pub struct NotComparable(String);

macro_rules! message {
    ($($kind:ty: $text:literal),*) => {$(
        impl fmt::Display for $kind {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(f, $text, self.0)
            }
        }

        impl Error for $kind {}
    )*};
}
message!(
    InvalidReport: "invalid parity report: {}",
    Different: "the particle states differ {}",
    NotComparable: "the reports are not comparable: {}"
);

fn invalid_report(message: String) -> io::Error {
    io::Error::other(InvalidReport(message))
}

/// Where two traces part, in the order of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Difference {
    /// After this step, counted from 1, and not before.
    Step(u32),
    /// Only if the GPU takes all steps in one launch.
    OneLaunch,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Step(step) => write!(f, "from step {step}"),
            Self::OneLaunch => write!(f, "only after all steps in one launch"),
        }
    }
}

/// The hashes of the states of one simulation.
#[derive(Debug, Clone, PartialEq)]
struct Trace {
    /// After each step, with a launch of its own.
    steps: Vec<u64>,
    /// After all steps in a single launch. This is how programs run many steps, and it has to
    /// give the last state of `steps`.
    one_launch: u64,
}

impl Trace {
    /// Both have the same number of steps.
    fn difference(&self, other: &Self) -> Option<Difference> {
        let step = self
            .steps
            .iter()
            .zip(&other.steps)
            .position(|(a, b)| a != b);
        match step {
            Some(step) => Some(Difference::Step(step as u32 + 1)),
            None => (self.one_launch != other.one_launch).then_some(Difference::OneLaunch),
        }
    }

    /// With the result of the comparison with `cpu`, unless this is the trace of the CPU.
    #[cfg(any(feature = "wgpu", test))]
    fn to_json(&self, cpu: Option<&Self>) -> Json {
        let hash = |hash: &u64| Json::from(format!("{hash:016x}").as_str());
        let mut fields = vec![
            ("step_hashes", Json::list(self.steps.iter().map(hash))),
            ("one_launch_hash", hash(&self.one_launch)),
        ];
        if let Some(cpu) = cpu {
            let difference = self.difference(cpu);
            let step = difference.and_then(|difference| match difference {
                Difference::Step(step) => Some(step),
                _ => None,
            });
            fields.push(("equal", difference.is_none().into()));
            fields.push(("first_different_step", step.into()));
        }
        Json::object(fields)
    }

    fn read(mut fields: Fields, steps: u32, cpu: Option<&Self>) -> Result<Self, String> {
        let what = fields.what;
        let trace = Self {
            steps: fields.list("step_hashes", |value| to_hash(value, "a step hash"))?,
            one_launch: to_hash(fields.take("one_launch_hash")?, "one_launch_hash")?,
        };
        if trace.steps.len() != steps as usize {
            let found = trace.steps.len();
            return Err(format!("{what} has {found} hashes for {steps} steps"));
        }
        if let Some(cpu) = cpu {
            let equal = fields.bool("equal")?;
            let step = fields.optional("first_different_step", to_whole)?;
            let difference = trace.difference(cpu);
            let fits = match difference {
                Some(Difference::Step(first)) => step == Some(first),
                _ => step.is_none(),
            };
            if equal != difference.is_none() || !fits {
                return Err(format!("the result of {what} does not match its hashes"));
            }
        } else if trace.steps.last() != Some(&trace.one_launch) {
            return Err(format!("{what} contradicts itself"));
        }
        Ok(trace)
    }
}

fn to_hash(value: Value, name: &str) -> Result<u64, String> {
    let text = Fields::to_text(value, name)?;
    let digit = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    let fits = text.len() == 16 && text.bytes().all(digit);
    fits.then(|| u64::from_str_radix(&text, 16).ok())
        .flatten()
        .ok_or_else(|| format!("{name} must have 16 lowercase hexadecimal digits"))
}

#[derive(Debug, Clone, PartialEq)]
struct Particles {
    workload: String,
    count: u32,
    steps: u32,
    state_hash: String,
    initial: u64,
    cpu: Trace,
    /// `None` unless the adapter was found to round like the CPU. Kernels do not use its `f32`
    /// arithmetic otherwise.
    native: Option<Trace>,
    exact: Trace,
}

impl Particles {
    /// The traces of the GPU and the names of their arithmetic.
    fn on_gpu(&self) -> [(&'static str, Option<&Trace>); 2] {
        [
            ("NATIVE", self.native.as_ref()),
            ("EXACT", Some(&self.exact)),
        ]
    }

    /// The first difference between the GPU and the CPU.
    fn difference(&self) -> Option<(Difference, &'static str)> {
        self.on_gpu()
            .into_iter()
            .filter_map(|(name, trace)| Some((trace?.difference(&self.cpu)?, name)))
            .min()
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Images {
    limits: Limits,
    width: u32,
    height: u32,
    frame: u32,
    samples: u32,
    scenes: Vec<Scene>,
}

impl Images {
    fn pass(&self) -> bool {
        self.scenes.iter().all(|scene| scene.pass)
    }
}

/// What a picture has to reach, see [ParityReport](symplect3d::qa::ParityReport).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Limits {
    min_psnr_db: f64,
    min_ssim: f64,
    max_outlier_pct: f64,
}

impl Limits {
    /// Those of this release.
    const USUAL: Self = Self {
        min_psnr_db: ParityReport::MIN_PSNR_DB,
        min_ssim: ParityReport::MIN_SSIM,
        max_outlier_pct: ParityReport::MAX_OUTLIER_PCT,
    };

    fn read(mut fields: Fields) -> Result<Self, String> {
        Ok(Self {
            min_psnr_db: decimal(&mut fields, "min_psnr_db", 0.0..=f64::MAX)?,
            min_ssim: decimal(&mut fields, "min_ssim", -1.0..=1.0)?,
            max_outlier_pct: decimal(&mut fields, "max_outlier_pct", 0.0..=100.0)?,
        })
    }

    /// Rounding cannot take a value that passed over its limit.
    fn admit(&self, distance: &Distance) -> bool {
        distance.psnr_db.is_none_or(|x| x >= self.min_psnr_db)
            && distance.ssim >= self.min_ssim
            && distance.outlier_pct <= self.max_outlier_pct
    }
}

impl fmt::Display for Limits {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Self {
            min_psnr_db,
            min_ssim,
            max_outlier_pct,
        } = self;
        write!(
            f,
            "{min_psnr_db} dB, SSIM {min_ssim}, {max_outlier_pct} % outliers"
        )
    }
}

fn to_decimal(value: Value, name: &str) -> Result<f64, String> {
    match value {
        Value::Number(word) => word.parse().ok().filter(|x: &f64| x.is_finite()),
        _ => None,
    }
    .ok_or_else(|| format!("{name} must be a number"))
}

fn decimal(fields: &mut Fields, name: &str, range: RangeInclusive<f64>) -> Result<f64, String> {
    to_decimal_in(range, fields.take(name)?, name)
}

fn to_decimal_in(range: RangeInclusive<f64>, value: Value, name: &str) -> Result<f64, String> {
    let number = to_decimal(value, name)?;
    if range.contains(&number) {
        Ok(number)
    } else {
        Err(format!("{name} is out of range"))
    }
}

/// Reads a whole number in any spelling of JSON, because the schema takes `20.0` and `2e1` for
/// 20 too. Another program that copies a report may write these.
fn to_whole<T: TryFrom<u64>>(value: Value, name: &str) -> Result<T, String> {
    match value {
        Value::Number(word) => whole(&word).and_then(|number| T::try_from(number).ok()),
        _ => None,
    }
    .ok_or_else(|| format!("{name} must be a whole number in range"))
}

/// The exact value of a number in JSON, unless it is negative, has a fraction or is too large.
fn whole(word: &str) -> Option<u64> {
    let (number, exponent) = word.split_once(['e', 'E']).unwrap_or((word, "0"));
    let (integer, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits = [integer.trim_start_matches('-'), fraction].concat();
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    if integer.starts_with('-') {
        return None;
    }
    // The value is `digits` without the zeros at the end, times a power of ten.
    let significant = digits.trim_end_matches('0');
    let zeros = (digits.len() - significant.len()) as i64;
    let power = i64::from(exponent.parse::<i32>().ok()?) - fraction.len() as i64 + zeros;
    let scale = 10_u64.checked_pow(power.try_into().ok()?)?;
    significant.parse::<u64>().ok()?.checked_mul(scale)
}

fn whole_number<T: TryFrom<u64>>(fields: &mut Fields, name: &str) -> Result<T, String> {
    to_whole(fields.take(name)?, name)
}

/// The written distance of a picture from that of the CPU, see
/// [ImageDiff](symplect3d::qa::ImageDiff).
struct Distance {
    /// `None` if the pictures are equal.
    psnr_db: Option<f64>,
    ssim: f64,
    max_channel_diff: u8,
    outlier_pct: f64,
}

impl Distance {
    /// Refuses numbers out of their range, and those that [is_possible](Self::is_possible)
    /// rules out.
    fn read(mut fields: Fields, pixels: u64) -> Result<Self, String> {
        let what = fields.what;
        let distance = Self {
            psnr_db: fields.optional("psnr_db", |value, name| {
                to_decimal_in(0.0..=f64::MAX, value, name)
            })?,
            ssim: decimal(&mut fields, "ssim", -1.0..=1.0)?,
            max_channel_diff: whole_number(&mut fields, "max_channel_diff")?,
            outlier_pct: decimal(&mut fields, "outlier_pct", 0.0..=100.0)?,
        };
        if distance.is_possible(pixels as f64) {
            Ok(distance)
        } else {
            Err(format!("the numbers of {what} contradict each other"))
        }
    }

    /// Whether the PSNR, the largest difference and the share of outliers fit together. All
    /// follow from the differences of the channels, which are whole numbers. This does not prove
    /// that two such pictures exist: the SSIM only has to fit if they are equal.
    fn is_possible(&self, pixels: f64) -> bool {
        // Half a unit of the last written digit, and a little for the arithmetic here.
        const ROUNDED_PCT: f64 = 0.000_005_1;
        const ROUNDED_DB: f64 = 0.005_1;

        let largest = f64::from(self.max_channel_diff);
        let Some(psnr_db) = self.psnr_db else {
            return largest == 0.0 && self.outlier_pct == 0.0 && self.ssim > 0.999_999;
        };
        // How many pixels differ by more than the tolerance of 2.
        let count = |pct: f64| pct * pixels / 100.0;
        let fewest = count(self.outlier_pct - ROUNDED_PCT).ceil().max(0.0);
        let most = count(self.outlier_pct + ROUNDED_PCT).floor();
        let outliers = if largest > 2.0 {
            fewest.max(1.0)..=most
        } else if self.outlier_pct == 0.0 {
            0.0..=0.0
        } else {
            // Not even a small share that rounds to no pixel.
            return false;
        };
        if largest == 0.0 || outliers.is_empty() {
            return false;
        }
        // The least and the largest sum of the squares. One channel has the largest difference,
        // and every other outlier has one of at least 3.
        let others = (outliers.start() - 1.0).max(0.0);
        let least = largest * largest + others * 9.0;
        let usual = largest.min(2.0);
        let inside = (pixels - outliers.end()) * usual * usual;
        let greatest = 3.0 * (outliers.end() * largest * largest + inside);
        let psnr = |squares: u128| {
            let ratio = 255.0 * 255.0 * 3.0 * pixels / squares as f64;
            10.0 / std::f64::consts::LN_10 * f64::from(portable::ln(ratio as f32))
        };
        // The sum is a whole number too, so few values of a high PSNR exist. Finds the least sum
        // whose PSNR is not above the written one. A larger sum only has a lower one.
        let (mut least, mut greatest) = (least as u128, greatest as u128);
        while least < greatest {
            let middle = least + (greatest - least) / 2;
            if psnr(middle) <= psnr_db + ROUNDED_DB {
                greatest = middle;
            } else {
                least = middle + 1;
            }
        }
        (psnr(least) - psnr_db).abs() <= ROUNDED_DB
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Scene {
    name: String,
    pass: bool,
    /// The result and the values behind it. Empty in a report from a file, because nothing
    /// here compares the pictures of two reports.
    measured: Vec<(&'static str, Json)>,
}

impl Scene {
    /// Refuses a pass that the measured values rule out. The reverse is possible, because both
    /// renders also have to pass a check of their own.
    fn read(value: Value, limits: &Limits, pixels: u64) -> Result<Self, String> {
        let mut fields = Fields::new(value, "a scene")?;
        let name = filled(&mut fields, "scene")?;
        let pass = fields.bool("pass")?;
        let mut close = |what| {
            // `null` if the two pictures could not be compared, for example because of their
            // sizes.
            let image = fields.optional(what, |value, _| Fields::new(value, what))?;
            let distance = image
                .map(|image| Distance::read(image, pixels))
                .transpose()?;
            Ok::<_, String>(distance.is_some_and(|distance| limits.admit(&distance)))
        };
        let (beauty, clay) = (close("beauty")?, close("clay")?);
        let surfaces = u64::from(whole_number::<u32>(&mut fields, "surface_mismatch_px")?);
        let wrong = surfaces + u64::from(whole_number::<u32>(&mut fields, "depth_mismatch_px")?);
        if wrong > pixels {
            return Err(format!("{name:?} has more wrong pixels than pixels"));
        }
        let few = wrong as f64 <= pixels as f64 * (limits.max_outlier_pct / 100.0);
        if pass && !(beauty && clay && few) {
            return Err(format!("{name:?} passes beyond its limits"));
        }
        Ok(Self {
            name,
            pass,
            measured: Vec::new(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Adapter {
    name: String,
    api: String,
    software: bool,
    driver: Option<String>,
    driver_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    generator: Generator,
    os_version: Option<String>,
    adapter: Adapter,
    /// Adapters that this program tried before `adapter`. They did not open, or did not pass
    /// the check of [Gpu::open](symplect3d::gpu::Gpu::open).
    failed_adapters: Vec<String>,
    particles: Particles,
    images: Images,
}

impl Report {
    fn pass(&self) -> bool {
        self.particles.difference().is_none() && self.images.pass()
    }

    #[cfg(any(feature = "wgpu", test))]
    pub fn to_json(&self) -> Json {
        let text = |value: &Option<String>| Json::from(value.as_deref());
        let (a, p, i) = (&self.adapter, &self.particles, &self.images);
        let adapter = Json::object([
            ("name", a.name.as_str().into()),
            ("api", a.api.as_str().into()),
            ("software", a.software.into()),
            ("driver", text(&a.driver)),
            ("driver_info", text(&a.driver_info)),
        ]);
        let particles = Json::object([
            ("comparison", "bit_exact".into()),
            ("workload", p.workload.as_str().into()),
            ("particles", p.count.into()),
            ("steps", p.steps.into()),
            ("state_hash", p.state_hash.as_str().into()),
            (
                "initial_hash",
                format!("{:016x}", p.initial).as_str().into(),
            ),
            ("cpu", p.cpu.to_json(None)),
            (
                "gpu_native",
                p.native.as_ref().map(|t| t.to_json(Some(&p.cpu))).into(),
            ),
            ("gpu_exact", p.exact.to_json(Some(&p.cpu))),
            ("pass", p.difference().is_none().into()),
        ]);
        let limits = Json::object([
            ("min_psnr_db", Json::number(i.limits.min_psnr_db, 1)),
            ("min_ssim", Json::number(i.limits.min_ssim, 2)),
            ("max_outlier_pct", Json::number(i.limits.max_outlier_pct, 1)),
        ]);
        let scenes = i.scenes.iter().map(|scene| {
            let name = [("scene", scene.name.as_str().into())];
            Json::object(name.into_iter().chain(scene.measured.iter().cloned()))
        });
        let images = Json::object([
            ("comparison", "threshold".into()),
            ("width", i.width.into()),
            ("height", i.height.into()),
            ("frame", i.frame.into()),
            ("samples", i.samples.into()),
            ("limits", limits),
            ("scenes", Json::list(scenes)),
            ("pass", i.pass().into()),
        ]);
        let failed = self.failed_adapters.iter().map(|name| name.as_str().into());
        Json::object([
            ("schema", SCHEMA.into()),
            ("schema_version", SCHEMA_VERSION.into()),
            ("generator", self.generator.to_json()),
            ("os_version", text(&self.os_version)),
            ("adapter", adapter),
            ("failed_adapters", Json::list(failed)),
            ("particles", particles),
            ("images", images),
            ("not_covered", Json::list(NOT_COVERED.map(Json::from))),
            ("pass", self.pass().into()),
        ])
    }

    /// What does not agree, for a message.
    #[cfg(feature = "wgpu")]
    fn verdict(&self) -> Result<(), String> {
        if let Some((difference, name)) = self.particles.difference() {
            let what = "the particle states of the GPU differ from those of the CPU";
            return Err(format!("{what} {difference} ({name})"));
        }
        if !self.images.pass() {
            return Err("the GPU picture is too far from that of the CPU".into());
        }
        Ok(())
    }

    /// Ignores unknown fields, which later releases may add to this version.
    fn from_text(text: &str) -> Result<Self, String> {
        let value = json::parse(text).map_err(|e| e.to_string())?;
        let mut top = Fields::new(value, "the report")?;
        if top.text("schema")? != SCHEMA {
            return Err(format!("schema must be {SCHEMA:?}"));
        }
        let version = whole_number::<u32>(&mut top, "schema_version")?;
        if version != SCHEMA_VERSION {
            return Err(format!(
                "this release reads schema_version {SCHEMA_VERSION}, not {version}"
            ));
        }
        let mut generator = Generator::read(&mut top.object("generator")?)?;
        let Generator {
            version, arch, os, ..
        } = &generator;
        for (name, text) in [("version", version), ("arch", arch), ("os", os)] {
            not_blank(text, name)?;
        }
        if let Some(commit) = &mut generator.git_commit {
            if !is_commit(commit) {
                return Err("git_commit must be a full commit or null".into());
            }
            // Both cases name the same one.
            commit.make_ascii_lowercase();
        }
        let mut a = top.object("adapter")?;
        let adapter = Adapter {
            // The only text that a driver may leave empty.
            name: a.text("name")?,
            api: filled(&mut a, "api")?,
            software: a.bool("software")?,
            driver: a.optional("driver", to_filled)?,
            driver_info: a.optional("driver_info", to_filled)?,
        };

        let mut p = top.object("particles")?;
        if p.text("comparison")? != "bit_exact" {
            return Err("particles must be compared \"bit_exact\"".into());
        }
        let steps = positive(&mut p, "steps")?;
        let cpu = Trace::read(p.object("cpu")?, steps, None)?;
        let native = p.optional("gpu_native", |value, _| Fields::new(value, "gpu_native"))?;
        let native = native.map(|trace| Trace::read(trace, steps, Some(&cpu)));
        let particles = Particles {
            workload: filled(&mut p, "workload")?,
            count: positive(&mut p, "particles")?,
            steps,
            state_hash: filled(&mut p, "state_hash")?,
            initial: to_hash(p.take("initial_hash")?, "initial_hash")?,
            native: native.transpose()?,
            exact: Trace::read(p.object("gpu_exact")?, steps, Some(&cpu))?,
            cpu,
        };

        let mut i = top.object("images")?;
        if i.text("comparison")? != "threshold" {
            return Err("images must be compared by \"threshold\"".into());
        }
        let limits = Limits::read(i.object("limits")?)?;
        let [width, height] = [positive(&mut i, "width")?, positive(&mut i, "height")?];
        let pixels = u64::from(width) * u64::from(height);
        let images = Images {
            limits,
            width,
            height,
            frame: whole_number(&mut i, "frame")?,
            samples: positive(&mut i, "samples")?,
            scenes: i.list("scenes", |value| Scene::read(value, &limits, pixels))?,
        };
        if images.scenes.is_empty() {
            return Err("scenes must not be empty".into());
        }
        top.list("not_covered", |value| to_filled(value, "not_covered"))?;
        let report = Self {
            generator,
            os_version: top.optional("os_version", to_filled)?,
            adapter,
            failed_adapters: top.list("failed_adapters", |value| {
                to_filled(value, "failed_adapters")
            })?,
            particles,
            images,
        };
        let passes = [
            (p.bool("pass")?, report.particles.difference().is_none()),
            (i.bool("pass")?, report.images.pass()),
            (top.bool("pass")?, report.pass()),
        ];
        if passes.iter().any(|(said, found)| said != found) {
            return Err("a pass field does not match the results".into());
        }
        // Somebody else may have written this file, and a terminal acts on such characters.
        if report.texts().any(|text| text.contains(acts_on_terminal)) {
            return Err("a text has a control character".into());
        }
        Ok(report)
    }

    /// Every text that [compare] may print.
    fn texts(&self) -> impl Iterator<Item = &String> {
        let (g, a, p) = (&self.generator, &self.adapter, &self.particles);
        let optional = [&g.git_commit, &self.os_version, &a.driver, &a.driver_info];
        [&g.version, &g.arch, &g.os, &a.name, &a.api]
            .into_iter()
            .chain([&p.workload, &p.state_hash])
            .chain(optional.into_iter().flatten())
            .chain(&self.failed_adapters)
            .chain(self.images.scenes.iter().map(|scene| &scene.name))
    }

    /// Describes the adapter and the results of this report.
    fn print(&self, print_line: impl Fn(fmt::Arguments) -> io::Result<()>) -> io::Result<()> {
        let (g, a, p) = (&self.generator, &self.adapter, &self.particles);
        let kind = if a.software { "software" } else { "hardware" };
        let driver: Vec<_> = [&a.driver, &a.driver_info]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        let driver = if driver.is_empty() {
            "unknown, or part of the system".into()
        } else {
            driver.join(" ")
        };
        let system = self.os_version.as_deref().unwrap_or("version not recorded");
        print_line(format_args!("  Adapter   {} ({}, {kind})", a.name, a.api))?;
        print_line(format_args!("  Driver    {driver}"))?;
        print_line(format_args!("  System    {} {} ({system})", g.os, g.arch))?;
        for name in &self.failed_adapters {
            print_line(format_args!(
                "  Skipped   {name}: did not open or pass the check at the start"
            ))?;
        }
        for (name, trace) in p.on_gpu() {
            let result = match trace.map(|trace| trace.difference(&p.cpu)) {
                None => "not used, the adapter is not known to round like the CPU".into(),
                Some(None) => format!("the bits of the CPU in all {} steps", p.steps),
                Some(Some(difference)) => format!("differs from the CPU {difference}"),
            };
            print_line(format_args!("  Particles {name:<6} {result}"))?;
        }
        for scene in &self.images.scenes {
            let result = if scene.pass {
                "close enough"
            } else {
                "too far"
            };
            print_line(format_args!(
                "  Picture   {}: {result} (limits, not bits)",
                scene.name
            ))?;
        }
        let limits = &self.images.limits;
        if *limits != Limits::USUAL {
            let usual = Limits::USUAL;
            print_line(format_args!(
                "  Limits    {limits} for the pictures, unlike those of this release: {usual}"
            ))?;
        }
        Ok(())
    }
}

fn positive(fields: &mut Fields, name: &str) -> Result<u32, String> {
    match whole_number(fields, name)? {
        0 => Err(format!("{name} must be positive")),
        number => Ok(number),
    }
}

/// Two blank texts would agree with each other, although they say nothing.
fn not_blank(text: &str, name: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        Err(format!("{name} must not be blank"))
    } else {
        Ok(())
    }
}

/// For [Fields::optional] and the items of a list.
fn to_filled(value: Value, name: &str) -> Result<String, String> {
    let text = Fields::to_text(value, name)?;
    not_blank(&text, name)?;
    Ok(text)
}

fn filled(fields: &mut Fields, name: &str) -> Result<String, String> {
    to_filled(fields.take(name)?, name)
}

/// A full hash of Git, with SHA-1 or SHA-256.
fn is_commit(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Why no report of this build is comparable: its sources are unknown.
fn unknown_sources(generator: &Generator) -> Option<&'static str> {
    if generator.git_commit.is_none() {
        Some("has no commit")
    } else if generator.git_dirty != Some(false) {
        Some("is from a build that may have uncommitted changes")
    } else {
        None
    }
}

/// Why two reports cannot be compared. The adapter and the system may differ, and the kind of
/// build, because it does not change the bits. Commits may differ if the CPU takes the same
/// steps in both, because this shows that they ask the GPU for the same result. This takes all
/// [STEPS], so a report with fewer is never comparable.
fn obstacles([a, b]: [&Report; 2]) -> Vec<String> {
    let mut found = Vec::new();
    let mut same = |what: &str, a: &dyn fmt::Display, b: &dyn fmt::Display| {
        let [a, b] = [a.to_string(), b.to_string()];
        if a != b {
            found.push(format!("{what} {a} and {b}"));
        }
    };
    same("versions", &a.generator.version, &b.generator.version);
    let (p, q) = (&a.particles, &b.particles);
    same("workloads", &p.workload, &q.workload);
    same("particle counts", &p.count, &q.count);
    same("hash functions", &p.state_hash, &q.state_hash);
    let [start, other] = [p, q].map(|particles| format!("{:016x}", particles.initial));
    same("initial states", &start, &other);
    let picture = |images: &Images| {
        let names: Vec<_> = images.scenes.iter().map(|s| s.name.as_str()).collect();
        let Images {
            width,
            height,
            frame,
            samples,
            limits,
            ..
        } = images;
        format!("{width}x{height} {samples} spp frame {frame} of {names:?} within {limits}")
    };
    same("pictures", &picture(&a.images), &picture(&b.images));
    let commits = (&a.generator.git_commit, &b.generator.git_commit);
    if let (Some(one), Some(other)) = commits {
        let difference = p.cpu.difference(&q.cpu);
        if let Some(difference) = difference.filter(|_| one != other && p.steps == q.steps) {
            found.push(format!(
                "commits {one} and {other}, whose states on the CPU differ {difference}"
            ));
        }
    }
    for (name, report) in [("first", a), ("second", b)] {
        let steps = report.particles.steps;
        if steps != STEPS {
            found.push(format!(
                "the {name} report has a step count of {steps}, not {STEPS}"
            ));
        }
        if let Some(why) = unknown_sources(&report.generator) {
            found.push(format!("the {name} report {why}"));
        }
    }
    found
}

/// Reads two reports and compares them with [judge].
pub fn compare(paths: [&Path; 2]) -> io::Result<()> {
    let read = |path: &Path| {
        let name = path_text(path);
        let invalid = |why: String| invalid_report(format!("{name}: {why}"));
        let text = read_text(path, MAX_BYTES, |why| {
            // One of the messages starts with the name.
            if why.starts_with(&format!("{name} is ")) {
                invalid_report(why)
            } else {
                invalid(why)
            }
        })?;
        Report::from_text(&text).map_err(invalid)
    };
    let reports = [read(paths[0])?, read(paths[1])?];
    for (path, report) in paths.iter().zip(&reports) {
        let generator = &report.generator;
        print_line(format_args!(
            "{}: symplect3d {} at commit {}",
            path_text(path),
            generator.version,
            generator.git_commit.as_deref().unwrap_or("unknown")
        ))?;
        report.print(print_line)?;
    }
    judge(reports.each_ref(), print_line)
}

/// Compares the particle states of two reports step by step. Fails if they differ, if a GPU
/// differs from its CPU, or if the conditions of the reports differ.
fn judge(
    reports: [&Report; 2],
    print_line: impl Fn(fmt::Arguments) -> io::Result<()>,
) -> io::Result<()> {
    let obstacles = obstacles(reports);
    if !obstacles.is_empty() {
        return Err(io::Error::other(NotComparable(obstacles.join("; "))));
    }

    let [a, b] = reports.map(|report| &report.particles);
    print_line(format_args!(
        "Particle states of both reports, bit for bit:"
    ))?;
    let steps = a.steps;
    let traces = [("CPU", Some(&a.cpu), Some(&b.cpu))].into_iter().chain(
        a.on_gpu()
            .into_iter()
            .zip(b.on_gpu())
            .map(|((name, a), (_, b))| (name, a, b)),
    );
    let mut first: Option<(Difference, String)> = None;
    let mut compared = Vec::new();
    for (name, one, other) in traces {
        // A computer without NATIVE gives the bits of its CPU, or its EXACT is at fault. So a
        // NATIVE in one report alone has to have those too.
        let (difference, what) = match (one, other) {
            (Some(one), Some(other)) => {
                let difference = one.difference(other);
                let result = match difference {
                    Some(difference) => format!("differ {difference}"),
                    None => format!("the same in all {steps} steps"),
                };
                print_line(format_args!("  {name:<6}    {result}"))?;
                compared.push(name.to_string());
                (difference, name.to_string())
            }
            (None, None) => {
                print_line(format_args!("  {name:<6}    in neither report"))?;
                continue;
            }
            (one, other) => {
                let (trace, cpu, here, there) = match one {
                    Some(one) => (one, &b.cpu, "first", "second"),
                    None => (other.unwrap_or(&b.cpu), &a.cpu, "second", "first"),
                };
                let difference = trace.difference(cpu);
                let result = match difference {
                    Some(difference) => format!("differs from the CPU of the {there} {difference}"),
                    None => format!("the bits of the CPU of the {there} in all {steps} steps"),
                };
                print_line(format_args!(
                    "  {name:<6}    only in the {here} report, {result}"
                ))?;
                compared.push(format!("{name} of the {here} report"));
                let what = format!("{name} of the {here} report, CPU of the {there}");
                (difference, what)
            }
        };
        if let Some(difference) = difference {
            // The CPU comes first and wins a tie, because the GPU is held against it.
            if first
                .as_ref()
                .is_none_or(|(earliest, _)| difference < *earliest)
            {
                first = Some((difference, what));
            }
        }
    }
    print_line(format_args!(
        "  The pictures of the two reports are not compared, only each with its own CPU"
    ))?;
    let [one, other] = reports.map(|report| &report.generator.git_commit);
    if let Some((difference, what)) = first {
        let cause = if one == other {
            ""
        } else {
            ". The commits differ too, so the cause may be the code or the GPU"
        };
        let message = format!("{difference} ({what}){cause}");
        return Err(io::Error::other(Different(message)));
    }
    // Then both differ from the CPU in the same way.
    if let Some((difference, name)) = a.difference() {
        let message = format!("from those of the CPU {difference} ({name}), alike in both reports");
        return Err(io::Error::other(Different(message)));
    }
    if one != other {
        print_line(format_args!(
            "note  the commits differ, but the CPU gives the same states with both"
        ))?;
    }
    for (name, report) in ["first", "second"].into_iter().zip(reports) {
        if report.adapter.software {
            print_line(format_args!(
                "note  the adapter of the {name} report runs on the CPU, which tells nothing \
                 about a GPU"
            ))?;
        }
        if !report.images.pass() {
            print_line(format_args!(
                "note  the pictures of the {name} report are too far from those of its CPU"
            ))?;
        }
    }
    print_line(format_args!(
        "SAME particle states ({})",
        compared.join(", ")
    ))
}

#[cfg(test)]
mod tests;
