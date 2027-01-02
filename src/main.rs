//! CLI binary for symplect3d.

use std::collections::HashMap;
use std::convert::Infallible;
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use symplect3d::audio::{
    audio_frame_count, measure_catalog, sound_catalog_json, synthesize_asmr, synthesize_wav_with,
    AsmrAmbience, AudioProfile, ParameterValues, SoundEntry, SoundReport, BRIEF_WINDOW_MS,
};
use symplect3d::backend::{ComputeBackend, CpuRayonBackend};
use symplect3d::motion::{try_render_motion_with, MotionOptions, MotionOutput};
use symplect3d::qa::QaReport;
use symplect3d::render::{
    try_compose_split, try_render_with, DualRenderOutput, EncodedPng, Region, RenderConfig,
    RenderOptions, RenderPass, TimelineSchedule,
};
use symplect3d::scene_text;
use symplect3d::scenes::BuiltinScene;

use crate::device::is_windows_device;
use crate::json::Json;

mod device;
mod json;
mod machine;
mod output;
mod parity_report;
mod proof;

/// Every render pass and its name.
const PASSES: [(&str, RenderPass); 5] = [
    ("beauty", RenderPass::Beauty),
    ("clay", RenderPass::Clay),
    ("both", RenderPass::Both),
    ("split", RenderPass::Split),
    ("timeline", RenderPass::Timeline),
];

/// Prints to stdout. A reader such as `head` may close the pipe early, which must
/// not abort a render that still has frames to write.
fn print_line(line: fmt::Arguments) -> io::Result<()> {
    match writeln!(io::stdout(), "{line}") {
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn print_usage() -> io::Result<()> {
    print_line(format_args!(
        "symplect3d v{} — CUDA-independent procedural 3D physics & CGI renderer

USAGE:
  symplect3d info [--json]
  symplect3d list-scenes
  symplect3d render [OPTIONS]
  symplect3d scene check <file>   Check the text of a scene file. It cannot be rendered yet
  symplect3d scene fmt <file> [--check]   Print its canonical form, or fail if it has another
  symplect3d scene diff <old> <new>       List the objects that two scene files define differently
  symplect3d verify <proof.json> [--threads <n>] [--max-work <n>]
  symplect3d audio [OPTIONS]
  symplect3d sfx list [--json]    List sound effects and ambiences with measured values
  symplect3d sfx inspect <id> [OPTIONS]
  symplect3d sfx render <id> [OPTIONS]
  symplect3d benchmark [OPTIONS]  Time small frames, and estimate the time of a planned one
  symplect3d autotune [OPTIONS]   Find a good number of threads. This changes no setting
  symplect3d parity [OPTIONS]     Compare the GPU renderer with the CPU: speed and pictures
  symplect3d parity report [OPTIONS]
                                  Write a JSON file to share: whether a GPU gives the
                                  particle states of the CPU, bit for bit at every step
  symplect3d parity compare <a.json> <b.json>
                                  Find the first step at which two such files differ

RENDER OPTIONS:
  --scene <name>       sunset_pole_clouds (pole, default) | snow_shore_macro (shore)
  --pass <mode>        beauty | clay | both (default) | split | timeline
                       timeline writes timeline_NNNN.png for a 30 s sequence
                       with Clay at [8, 13) and [21, 25) seconds, otherwise Beauty
  --width <px>         Width (default 640, max 32768 per side and 67108864 pixels)
  --height <px>        Height (default 360)
  --region <X,Y,W,H>   Render only W x H pixels from column X and row Y of the frame
  --frame <n>          Starting frame index (default 0)
  --frames <count>     Consecutive frames (default 1)
  --fps <n>            Frames per second (default 30)
  --samples <spp>      Samples per pixel (1..=16777216, default 1)
  --shutter <degrees>  Motion blur, one moment per sample. A divisor of 360 (180 is half a frame)
  --out <dir>          Output directory (default ./out)
  --qa-json <path>     QA report (qa.json becomes qa_NNNN.json for multiple frames)
  --motion <path.flo>  Exact motion of each pixel to the next frame (motion_NNNN.flo for
                       multiple frames), plus NAME_mask.png (255 visible, 128 hidden,
                       64 leaves the picture, 0 unknown) and NAME_ids.png (surface IDs)
  --motion-background  With --motion, also give motion to the sky, clouds and water. An
                       approximation: clouds move at their mean depth, water drifts
                       with its ripples. Without it, their pixels are unknown
  --motion-backward    With --motion, also NAME_back.flo and NAME_back_mask.png: motion to
                       the previous frame, all unknown for frame 0
  --motion-masks       With --motion, also NAME_validity.png (and NAME_back_validity.png):
                       255 safe to warp, 192 at an edge of an object in either frame,
                       128 occluded, 64 outside, 0 unknown
  --threads <n>        Worker threads (1..=4096, default RAYON_NUM_THREADS, or else one per CPU
                       that the system or a container allows). The files do not depend on it
  --progress           One line of JSON on stderr after each frame, with the time left
  --proof [path]       After the last frame, also write a proof of the render (default
                       <out>/proof.json): its settings, QA and the SHA-256 of every output.
                       All outputs must be in the directory of the proof or below it.
                       Not with --gpu, whose bytes differ from those of the CPU

  --gpu                Draw on the GPU, for previews. Close to the picture of the CPU, which
                       stays the reference, but not the same bytes. Motion files still come
                       from the CPU. Needs a build with --features wgpu
  --gpu-allow-software With --gpu, also accept an adapter that runs on the CPU, for tests

VERIFY:
  Renders the settings of a proof again in a temporary directory, and succeeds only if the
  files beside the proof, the new render and the proof agree bit for bit. --threads replaces
  the recorded number of threads. A proof is not signed: it does not show who made it.
  Nothing is rendered if the files already differ from the proof, or if it asks for more
  pixel samples (width x height x samples x frames, of the region if any) than --max-work,
  which is 2^34 by default. With --shutter, a sample counts for more, and the default allows
  at most 65536 samples

AUDIO OPTIONS:
  --scene <name>       Same presets and default as render
  --duration <sec>     Positive finite duration in seconds (default 5.0)
  --profile <name>     legacy (default, the sound of v0.3.0) | balanced, which moves energy
                       above 200 Hz, where small speakers can play it.
                       asmr-snow (hushed snowfall on leaves) | asmr-surf (gentle waves on
                       pebbles) are places of their own and take no --scene
  --out <path.wav>     48 kHz 24-bit stereo WAV (default ./out/ambience.wav)

SFX OPTIONS (inspect measures a sound, render also writes it):
  --json               Print the same facts as JSON (docs/sound-catalog.schema.json)
  --out <path.wav>     For render only (default ./out/<id>.wav), 48 kHz 24-bit stereo. Effects
                       keep their levels relative to each other
  --strength <s>       For effects: above 0, up to 1 (default 0.7)
  --size <ratio>       For effects: 0.25 to 4 times the usual size (default 1)
  --seed <n>           For effects: another sound of the same kind (default 0)
  --wetness <w>        For footsteps: 0 (dry, default) to 1
  --seconds <sec>      For cloth_rustle: 0.1 to 10 (default 0.6)
  --speed <m/s>        For cloth_rustle: 0.05 to 3 (default 0.8)
  --scene <name>       For legacy and balanced, as in audio
  --duration <sec>     For ambiences: up to 60 (default 5)

BENCHMARK AND AUTOTUNE OPTIONS:
  --width <px>         Width of the small frames of both scenes (default 640)
  --height <px>        Height of the small frames (default 360)
  --runs <count>       Runs of each measurement (default 10). None starts after 30 s
  --json <path>        Also write the results as JSON
  --threads <n>        For benchmark only, as in render
  --estimate <W,H,SPP> For benchmark only, size and samples of the planned frame
                       (default 1920,1080,4)

PARITY OPTIONS (needs a build with --features wgpu):
  --scene <name>       One scene (default both)
  --width, --height, --frame, --samples, --threads
                       As in render, but by default 1920 x 1080 with 4 samples
  --runs <count>       Runs of each renderer (default 5). None starts after 30 s
  --json <path>        Also write the results as JSON
  --gpu-allow-software As in render
  Fails if any run of a scene has less than 50 dB PSNR or 0.99 SSIM, if more than 0.1 % of
  its pixels differ by over 2 code values, or if more than 0.1 % show another surface or are
  over 1 % nearer or farther. Takes at most 4096 samples, as does render --gpu

PARITY REPORT OPTIONS (needs a build with --features wgpu):
  --json <path>        The file to write (default out/parity-report.json)
  --threads, --gpu-allow-software
                       As in render
  Runs 20000 particles for 20 steps, whose states have to have the bits of the CPU, and draws
  both scenes at 640 x 360, which only have to be as close as for parity. Cloth, soft bodies
  and rigid bodies run on the CPU alone and are not part of this. The file is described in
  docs/parity-report.schema.json and also written if the comparison fails. It has no field for
  the name of a user, computer or directory. In the texts of the graphics driver, those that
  the system tells become [removed]. Read the file before you share it

PARITY COMPARE (in every build):
  Succeeds if the particle states of both files are the same, and those of each GPU also the
  same as on its CPU. Files from different versions or settings are not comparable, nor are
  those of a build with uncommitted changes or without a known commit. Commits may differ if
  the CPU gives the same states with both. This shows what the files say, not who made them

ALL COMMANDS:
  --errors json        Print an error as one line of JSON on stderr, with a stable code

EXIT CODES:
  0 success | 1 rendering, QA, verification or I/O failure | 2 invalid arguments",
        env!("CARGO_PKG_VERSION")
    ))
}

/// Names the adapters that GPU kernels and `--gpu` could use.
fn gpu_adapters() -> String {
    #[cfg(feature = "wgpu")]
    {
        let names: Vec<_> = symplect3d::gpu::Gpu::list()
            .iter()
            .map(ToString::to_string)
            .collect();
        if names.is_empty() {
            "none found".into()
        } else {
            names.join(", ")
        }
    }
    #[cfg(not(feature = "wgpu"))]
    "not searched, build with --features wgpu".into()
}

/// Opens the GPU for `flag`. Without one this fails instead of drawing on the CPU, so that
/// nobody takes one for the other.
#[cfg(feature = "wgpu")]
fn open_gpu(flag: &str, allow_software: bool) -> io::Result<symplect3d::gpu::Gpu> {
    open_gpu_trying(flag, allow_software, &mut Vec::new())
}

/// Also lists the adapters that it tried, the one in use last.
#[cfg(feature = "wgpu")]
fn open_gpu_trying(
    flag: &str,
    allow_software: bool,
    tried: &mut Vec<symplect3d::gpu::GpuInfo>,
) -> io::Result<symplect3d::gpu::Gpu> {
    use symplect3d::gpu::{Gpu, GpuError};

    let accept = |info: &_| {
        let accepted = accepts(info, allow_software);
        if accepted {
            tried.push(info.clone());
        }
        accepted
    };
    Gpu::open_where(accept).map_err(|e| {
        let skipped = Gpu::list().iter().any(|info| info.software) && !allow_software;
        let hint = match e {
            GpuError::NoAdapter => no_adapter_hint(flag, skipped),
            _ => "",
        };
        io::Error::other(format!("{flag}: {e}{hint}"))
    })
}

/// What to do without a GPU. `skipped` says whether there are adapters that run on the CPU.
/// Only a render has the CPU as an alternative, while the other commands are about a GPU.
#[cfg(feature = "wgpu")]
fn no_adapter_hint(flag: &str, skipped: bool) -> &'static str {
    match (flag, skipped) {
        ("--gpu", true) => {
            ". The adapters found here run on the CPU. For a test, accept them with \
             --gpu-allow-software"
        }
        ("--gpu", false) => ". Check the graphics driver and WGPU_BACKEND, or render on the CPU",
        (_, true) => {
            ". The adapters found here run on the CPU. To test your GPU, check its graphics \
             driver and WGPU_BACKEND until `symplect3d info` lists it as hardware. Only to try \
             the command, accept them with --gpu-allow-software"
        }
        (_, false) => {
            ". Check the graphics driver and WGPU_BACKEND until `symplect3d info` lists your GPU"
        }
    }
}

/// A software adapter is slower than the renderer of the CPU, so nobody gets one unasked.
#[cfg(feature = "wgpu")]
fn accepts(info: &symplect3d::gpu::GpuInfo, allow_software: bool) -> bool {
    allow_software || !info.software
}

/// Says how to get `flag` in a build without the GPU.
#[cfg(not(feature = "wgpu"))]
fn needs_gpu_build(flag: &str) -> io::Error {
    invalid(format!(
        "{flag} is not in this build. Build it with: cargo build --release --features wgpu"
    ))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, message.into())
}

/// Puts `what` in front of a message. The kind stays, because it decides the exit code.
fn context(e: io::Error, what: impl fmt::Display) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// Characters that start a line, change the order of the text around them or control a
/// terminal. In the name of a file they could make up a line of output.
fn acts_on_terminal(c: char) -> bool {
    c.is_control() || proof::is_bidi_control(c) || matches!(c, '\u{2028}' | '\u{2029}')
}

/// The path for a line of output, with an escape in place of each of [acts_on_terminal].
fn path_text(path: &Path) -> String {
    let mut text = String::new();
    for c in path.display().to_string().chars() {
        if acts_on_terminal(c) {
            text.extend(c.escape_default());
        } else {
            text.push(c);
        }
    }
    text
}

/// Says which file an action failed on, unless the message already names the files. Messages
/// name files as the arguments do and never by a resolved path, because logs can be public.
fn name_file(e: io::Error, action: &str, path: &Path) -> io::Error {
    // The messages of replace_file, write_target and same_file.
    let named = ["cannot replace ", "cannot check the output ", "outputs "];
    let message = e.to_string();
    if named.iter().any(|start| message.starts_with(start)) {
        e
    } else {
        context(e, format_args!("cannot {action} {}", path_text(path)))
    }
}

/// Says that a picture is wrong, unlike other errors of the kind [ErrorKind::Other].
#[derive(Debug)]
struct QaFailure(String);

impl fmt::Display for QaFailure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for QaFailure {}

/// Whether an error of this type is inside.
fn is<T: Error + 'static>(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<T>())
}

/// A fault of a scene file, after the file as the argument names it.
#[derive(Debug)]
struct InvalidScene(String);

impl fmt::Display for InvalidScene {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for InvalidScene {}

/// A scene file that `scene fmt --check` finds in another than the canonical form.
#[derive(Debug)]
struct NotCanonical(String);

impl fmt::Display for NotCanonical {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for NotCanonical {}

/// What programs can rely on, because messages may change.
fn error_code(e: &io::Error) -> &'static str {
    match e.kind() {
        ErrorKind::InvalidInput if is::<InvalidScene>(e) => "invalid_scene",
        ErrorKind::InvalidInput => "invalid_arguments",
        ErrorKind::InvalidData => "render_failed",
        ErrorKind::OutOfMemory => "out_of_memory",
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "storage_full",
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => "permission_denied",
        _ if is::<QaFailure>(e) => "qa_failed",
        _ if is::<NotCanonical>(e) => "not_canonical",
        _ if is::<proof::VerifyFailure>(e) => "verify_failed",
        _ if is::<proof::InvalidProof>(e) => "invalid_proof",
        _ if is::<parity_report::Different>(e) => "parity_differs",
        _ if is::<parity_report::NotComparable>(e) => "not_comparable",
        _ if is::<parity_report::InvalidReport>(e) => "invalid_report",
        _ => "io_error",
    }
}

/// Prints one line of JSON to stderr, in one piece so that no other output splits it.
fn print_event(kind: &str, fields: impl IntoIterator<Item = (&'static str, Json)>) {
    let line = machine::report(kind, fields).line() + "\n";
    let _ = io::stderr().write_all(line.as_bytes());
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    // Read before all else, so that it also applies to errors in the arguments.
    let json = args.windows(2).any(|pair| pair == ["--errors", "json"]);
    let Err(e) = run(args) else {
        return ExitCode::SUCCESS;
    };
    let code = if e.kind() == ErrorKind::InvalidInput {
        2
    } else {
        1
    };
    if json {
        let fields = [
            ("code", error_code(&e).into()),
            ("message", e.to_string().as_str().into()),
            ("exit_code", u32::from(code).into()),
        ];
        print_event("error", fields);
    } else {
        let _ = writeln!(io::stderr(), "symplect3d: {e}");
    }
    ExitCode::from(code)
}

fn run(args: Vec<OsString>) -> io::Result<()> {
    let args = args
        .into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| invalid("arguments must be valid UTF-8"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let mut args = args.iter().map(String::as_str).peekable();
    let Some(command) = args.next() else {
        return print_usage();
    };
    // The options without a value that are there. All others come in pairs.
    let mut switches = Vec::new();
    let mut options = Vec::new();
    // `--proof` of render may come without a path, `verify` takes its path on its own.
    let mut proof = None;
    let mut proof_to_verify = None;
    // The action of `sfx`, `parity` or `scene`, and what it acts on.
    let mut words = Vec::new();
    while let Some(flag) = args.next() {
        match (command, flag) {
            (_, "--help" | "-h") => return print_usage(),
            ("info" | "sfx", "--json")
            | (
                "render",
                "--progress"
                | "--motion-background"
                | "--motion-backward"
                | "--motion-masks"
                | "--gpu"
                | "--gpu-allow-software",
            )
            | ("parity", "--gpu-allow-software")
            | ("scene", "--check") => switches.push(flag),
            ("render", "--proof") => proof = Some(args.next_if(|path| !path.starts_with('-'))),
            ("verify", path) if !path.starts_with('-') && proof_to_verify.is_none() => {
                proof_to_verify = Some(path);
            }
            ("sfx" | "parity" | "scene", word) if !word.starts_with('-') => words.push(word),
            // Only `main` needs it.
            (_, "--errors") => match args.next() {
                Some("json") => {}
                Some(other) => {
                    return Err(invalid(format!("--errors expects json, got {other:?}")))
                }
                None => return Err(invalid("missing value for --errors")),
            },
            _ => options.extend([flag].into_iter().chain(args.next())),
        }
    }
    let options = options.as_slice();
    let switch = !switches.is_empty();
    match command {
        "-h" | "--help" | "help" => print_usage()?,
        "-V" | "--version" => print_line(format_args!("symplect3d {}", env!("CARGO_PKG_VERSION")))?,
        "info" if switch && options.is_empty() => {
            start_threads(None)?;
            print_line(format_args!("{}", machine::info()))?;
        }
        "info" if switch => {
            let message = "info --json prints to standard output and takes no other options";
            return Err(invalid(message));
        }
        "info" if options.is_empty() => {
            start_threads(None)?;
            let caps = CpuRayonBackend::new().capabilities();
            let names: Vec<_> = BuiltinScene::all().iter().map(BuiltinScene::name).collect();
            print_line(format_args!("symplect3d v{}", env!("CARGO_PKG_VERSION")))?;
            print_line(format_args!("Backend        : {}", caps.name))?;
            print_line(format_args!("Worker threads : {}", caps.worker_threads))?;
            print_line(format_args!("CUDA required  : {}", caps.cuda_required))?;
            print_line(format_args!("Deterministic  : {}", caps.deterministic))?;
            print_line(format_args!("GPU adapters   : {}", gpu_adapters()))?;
            print_line(format_args!("Built-in scenes: {}", names.join(", ")))?;
        }
        "list-scenes" if options.is_empty() => {
            for id in BuiltinScene::all() {
                let description = id.build().description();
                print_line(format_args!("{:<22} {description}", id.name()))?;
            }
        }
        "info" | "list-scenes" => return Err(invalid(format!("{command} takes no options"))),
        "render" => cmd_render(options, &switches, proof)?,
        "verify" => cmd_verify(proof_to_verify, options)?,
        "audio" => cmd_audio(options)?,
        "sfx" => cmd_sfx(&words, options, switch)?,
        "scene" => cmd_scene(&words, options, &switches)?,
        "benchmark" | "autotune" => cmd_measure(command, options)?,
        "parity" => match *words {
            [] => cmd_parity(options, switch)?,
            ["report"] => cmd_parity_report(options, switch)?,
            ["report", other, ..] => return Err(invalid(format!("unexpected argument {other:?}"))),
            // An option may have taken a file for its value, so this comes before their number.
            ["compare", ..] if !options.is_empty() || switch => {
                return Err(invalid("parity compare takes no options"))
            }
            ["compare", a, b] => parity_report::compare([a, b].map(Path::new))?,
            ["compare", _, _, other, ..] => {
                return Err(invalid(format!("unexpected argument {other:?}")))
            }
            ["compare", ..] => {
                let message = "parity compare needs two files: parity compare <a.json> <b.json>";
                return Err(invalid(message));
            }
            [other, ..] => {
                return Err(invalid(format!(
                    "unknown action {other:?} of parity, use report or compare"
                )))
            }
        },
        other => return Err(invalid(format!("unknown subcommand {other:?}, try --help"))),
    }
    Ok(())
}

fn option_values<'a>(args: &'a [&'a str]) -> impl Iterator<Item = io::Result<(&'a str, &'a str)>> {
    args.chunks(2).map(|pair| match *pair {
        [flag, value] if !value.is_empty() && !value.starts_with("--") => Ok((flag, value)),
        _ => Err(invalid(format!("missing value for {}", pair[0]))),
    })
}

fn parse_scene(value: &str) -> io::Result<BuiltinScene> {
    BuiltinScene::from_name(value).ok_or_else(|| invalid(format!("unknown scene {value:?}")))
}

fn parse_uint(flag: &str, value: &str) -> io::Result<u32> {
    value
        .parse()
        .map_err(|_| invalid(format!("{flag} expects an unsigned integer, got {value:?}")))
}

fn parse_count(flag: &str, value: &str) -> io::Result<u32> {
    match parse_uint(flag, value)? {
        0 => Err(invalid(format!("{flag} must be positive"))),
        count => Ok(count),
    }
}

/// A generous limit. Systems refuse too many threads only after they have started thousands of
/// them, and Rayon quietly lowers a number above its own limit.
fn max_threads() -> usize {
    rayon::max_num_threads().min(4096)
}

fn parse_threads(flag: &str, value: &str) -> io::Result<usize> {
    let most = max_threads();
    let threads = value.parse::<usize>().ok();
    threads.filter(|n| (1..=most).contains(n)).ok_or_else(|| {
        invalid(format!(
            "{flag} expects a number from 1 to {most}, got {value:?}"
        ))
    })
}

/// Parses as many numbers as `names` has, for example `X,Y`.
fn parse_list<const N: usize>(flag: &str, names: &str, value: &str) -> io::Result<[u32; N]> {
    let numbers: Result<Vec<u32>, _> = value.split(',').map(str::parse).collect();
    numbers
        .ok()
        .and_then(|numbers| numbers.try_into().ok())
        .ok_or_else(|| invalid(format!("{flag} expects {names}, got {value:?}")))
}

fn parse_region(value: &str) -> io::Result<Region> {
    let [x, y, width, height] = parse_list("--region", "X,Y,W,H", value)?;
    Ok(Region {
        x,
        y,
        width,
        height,
    })
}

/// The part of the frame interval that the shutter stays open, from its angle.
fn parse_shutter(value: &str) -> io::Result<NonZeroU32> {
    let degrees = value.parse::<u32>().ok();
    degrees
        .filter(|&d| d != 0 && 360 % d == 0)
        .and_then(|d| NonZeroU32::new(360 / d))
        .ok_or_else(|| {
            invalid(format!(
                "--shutter expects whole degrees that divide 360, such as 180 or 90, got {value:?}"
            ))
        })
}

fn create_parent(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| name_file(e, "create the directory", parent))?;
    }
    Ok(())
}

fn report_path(path: &Path, frame: u32, frames: u32) -> PathBuf {
    if frames == 1 {
        return path.to_owned();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().and_then(|v| v.to_str()).unwrap_or("json");
    path.with_file_name(format!("{stem}_{frame:04}.{ext}"))
}

/// The motion files of one frame.
struct MotionPaths {
    /// The flow to the next frame, its visibility mask and the surface IDs.
    forward: [PathBuf; 3],
    /// The flow to the previous frame and its visibility mask.
    backward: Option<[PathBuf; 2]>,
    validity: Option<PathBuf>,
    backward_validity: Option<PathBuf>,
}

impl MotionPaths {
    fn new(path: &Path, frame: u32, frames: u32, options: MotionOptions) -> Self {
        let flow = report_path(path, frame, frames);
        let stem = flow.file_stem().unwrap_or_default().to_string_lossy();
        let file = |end: &str| flow.with_file_name(format!("{stem}_{end}"));
        Self {
            backward: options
                .backward
                .then(|| [file("back.flo"), file("back_mask.png")]),
            validity: options.validity.then(|| file("validity.png")),
            backward_validity: (options.validity && options.backward)
                .then(|| file("back_validity.png")),
            forward: [flow.clone(), file("mask.png"), file("ids.png")],
        }
    }

    /// The files that there are, each with its role in a proof.
    fn all(self) -> impl Iterator<Item = (&'static str, PathBuf)> {
        let backward = self.backward.into_iter();
        ["flow", "flow_mask", "ids"]
            .into_iter()
            .zip(self.forward)
            .chain(backward.flat_map(|paths| ["back_flow", "back_mask"].into_iter().zip(paths)))
            .chain(self.validity.map(|path| ("validity", path)))
            .chain(self.backward_validity.map(|path| ("back_validity", path)))
    }
}

/// Identifies an existing file or directory.
#[cfg(unix)]
type Identity = (u64, u64);

#[cfg(unix)]
fn identity(path: &Path) -> io::Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).map(|found| (found.dev(), found.ino()))
}

/// The standard library cannot tell hard links apart on this platform.
#[cfg(not(unix))]
type Identity = PathBuf;

#[cfg(not(unix))]
fn identity(path: &Path) -> io::Result<Identity> {
    fs::canonicalize(path).or_else(|e| match e.raw_os_error() {
        // RAM disks and virtual drives without a system-managed letter fail with 1 or 1005.
        Some(1 | 1005) => std::path::absolute(path),
        // Others fail with 3, which also means that a directory is missing.
        Some(3) if path.exists() => std::path::absolute(path),
        _ => Err(e),
    })
}

/// What a write to a path changes: a file, or a name in a directory if there is none yet.
type Target = (Identity, Option<OsString>);

/// `None` for devices, pipes and other paths that are not regular files, and if the directory
/// is missing, so that the write fails.
fn write_target(path: &Path) -> io::Result<Option<Target>> {
    find_target(path).map_err(|e| {
        let message = format!("cannot check the output {}: {e}", path.display());
        io::Error::new(e.kind(), message)
    })
}

fn find_target(path: &Path) -> io::Result<Option<Target>> {
    // The system follows links such as /dev/stdout, which do not name their target.
    match fs::metadata(path) {
        Ok(found) if found.is_file() => return Ok(Some((identity(path)?, None))),
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(_) if is_windows_device(path) => return Ok(None),
        Err(e) => return Err(e),
    }
    // Follow links by hand to the name that a write would create.
    let mut path = path.to_owned();
    for _ in 0..40 {
        match fs::symlink_metadata(&path) {
            Ok(found) if found.is_symlink() => {
                let link = fs::read_link(&path)?;
                path = path.parent().unwrap_or(Path::new("")).join(link);
            }
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => break,
        }
    }
    let Some(name) = path.file_name() else {
        return Ok(None);
    };
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
    match identity(parent.unwrap_or(Path::new("."))) {
        Ok(parent) => Ok(Some((parent, Some(name.to_owned())))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn same_file(first: &Path, second: &Path) -> io::Error {
    invalid(format!(
        "outputs {} and {} are the same file",
        first.display(),
        second.display()
    ))
}

/// Most frames whose outputs are compared before the first one is rendered.
const CHECKED_FRAMES: u32 = 1 << 16;

/// Links can make two outputs one file, so that a report would overwrite an image.
fn require_separate_files(outputs: impl Iterator<Item = PathBuf>) -> io::Result<()> {
    let mut targets = HashMap::new();
    for output in outputs {
        let Some(target) = write_target(&output)? else {
            continue;
        };
        if let Some(other) = targets.insert(target, output.clone()) {
            return Err(same_file(&other, &output));
        }
    }
    Ok(())
}

/// Writes an output of `frame` unless it is a file that this run has written. An error says
/// which frame and file it is about.
fn write_frame_output(
    written: &mut HashMap<Target, PathBuf>,
    frame: u32,
    path: &Path,
    write: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    write_output(written, path, write).map_err(|e| {
        context(
            name_file(e, "write", path),
            format_args!("frame {frame:04}"),
        )
    })
}

/// Writes an output unless it is a file that this run has written. Only the file system knows
/// which names of files that do not exist yet are one, such as two spellings of a letter.
fn write_output(
    written: &mut HashMap<Target, PathBuf>,
    path: &Path,
    write: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(target) = write_target(path)? {
        if let Some(other) = written.get(&target) {
            // Whoever moved or removed that file may have freed its identity for another one.
            if write_target(other)?.as_ref() == Some(&target) {
                return Err(same_file(other, path));
            }
        }
    }
    write(path)?;
    if let Some(target) = write_target(path)? {
        written.insert(target, path.to_owned());
    }
    Ok(())
}

fn cannot_start(threads: impl fmt::Display, e: rayon::ThreadPoolBuildError) -> io::Error {
    io::Error::other(format!("cannot start {threads} threads: {e}"))
}

/// Starts the worker threads, by default as many as Rayon chooses. This has to come before the
/// first use of Rayon, which would start them as well, but panic if the system refuses.
fn start_threads(threads: Option<usize>) -> io::Result<()> {
    if threads.is_none() {
        // Rayon reads the variables in the same way: it ignores what is not a number, and the
        // old name counts only if the new one has none, even 0.
        let variable = |name| env::var(name).ok()?.parse().ok().map(|n: usize| (name, n));
        let wanted = variable("RAYON_NUM_THREADS").or_else(|| variable("RAYON_RS_NUM_CPUS"));
        let most = max_threads();
        if let Some((name, wanted)) = wanted.filter(|&(_, n)| n > most) {
            return Err(io::Error::other(format!(
                "{name} must be at most {most}, got {wanted}"
            )));
        }
    }
    // Rayon takes 0 for its default.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads.unwrap_or(0));
    pool.build_global().map_err(|e| match threads {
        Some(threads) => cannot_start(threads, e),
        None => cannot_start("the worker", e),
    })
}

/// What `render` makes. `verify` makes the same from a proof.
struct RenderJob {
    scene: BuiltinScene,
    pass: RenderPass,
    /// Its frame is the first one.
    cfg: RenderConfig,
    frames: u32,
    out_dir: PathBuf,
    qa_json: Option<PathBuf>,
    motion: Option<PathBuf>,
    motion_options: MotionOptions,
    options: RenderOptions,
    /// Draws the images on the GPU, with `Some(true)` also on one that runs on the CPU. A
    /// proof holds the bytes of the CPU, so it never comes with this.
    #[cfg(feature = "wgpu")]
    gpu: Option<bool>,
}

impl RenderJob {
    /// The last frame and the timeline, if the frames and the region are valid. Writes nothing.
    fn check(&self) -> io::Result<(u32, Option<TimelineSchedule>)> {
        let cfg = self.cfg;
        cfg.validate()?;
        if self.frames == 0 {
            return Err(invalid("--frames must be positive"));
        }
        let last = cfg
            .frame
            .checked_add(self.frames - 1)
            .ok_or_else(|| invalid("--frame plus --frames exceeds the u32 frame range"))?;
        self.options
            .validate(&RenderConfig { frame: last, ..cfg })?;
        let schedule = if self.pass == RenderPass::Timeline {
            let schedule = TimelineSchedule::for_fps(cfg.fps)
                .ok_or_else(|| invalid("--fps is too large for the 30-second timeline"))?;
            if last >= schedule.total_frames {
                return Err(invalid(format!(
                    "--pass timeline requires frames 0..{}",
                    schedule.total_frames
                )));
            }
            Some(schedule)
        } else {
            None
        };
        Ok((last, schedule))
    }

    fn image_names(&self) -> &'static [&'static str] {
        match self.pass {
            RenderPass::Beauty => &["beauty"],
            RenderPass::Clay => &["clay"],
            RenderPass::Both => &["beauty", "clay"],
            RenderPass::Split => &["split"],
            RenderPass::Timeline => &["timeline"],
        }
    }

    fn image_path(&self, name: &str, frame: u32) -> PathBuf {
        self.out_dir.join(format!("{name}_{frame:04}.png"))
    }

    /// Every file of a frame, each with its role.
    fn outputs(&self, frame: u32) -> impl Iterator<Item = (&'static str, PathBuf)> + '_ {
        let images = self.image_names().iter();
        let images = images.map(move |&name| (name, self.image_path(name, frame)));
        let motion = self
            .motion
            .as_deref()
            .map(|path| MotionPaths::new(path, frame, self.frames, self.motion_options));
        let report = self.qa_json.as_deref();
        images
            .chain(motion.into_iter().flat_map(MotionPaths::all))
            .chain(report.map(|path| ("qa", report_path(path, frame, self.frames))))
    }

    /// Renders all frames and returns the files that it wrote. `proof` is the path of a file
    /// that the caller writes afterwards. `on_frame` gets the QA of each finished frame, the
    /// milliseconds of its images and the time since the first frame started.
    fn render(
        &self,
        threads: Option<usize>,
        proof: Option<&Path>,
        mut on_frame: impl FnMut(&QaReport, f64, Duration) -> io::Result<()>,
    ) -> io::Result<HashMap<Target, PathBuf>> {
        let (last, schedule) = self.check()?;
        let mut cfg = self.cfg;
        let first = cfg.frame;
        let (frames, pass, options) = (self.frames, self.pass, self.options);
        let (out_dir, motion_options) = (self.out_dir.as_path(), self.motion_options);
        let qa_json = self.qa_json.as_deref();
        let motion = self.motion.as_deref();
        // Before any directory or file, because this fails on computers without a GPU.
        #[cfg(feature = "wgpu")]
        let gpu = match self.gpu {
            Some(allow_software) => {
                let scene = self.scene.build_gpu();
                let cfg = RenderConfig { frame: last, ..cfg };
                symplect3d::gpu::Gpu::check(scene.as_ref(), cfg, options)?;
                Some((open_gpu("--gpu", allow_software)?, scene))
            }
            None => None,
        };
        if let Some(path) = qa_json {
            if path.file_name().is_none()
                || path.is_dir()
                || path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                return Err(invalid(
                    "--qa-json requires a report filename separate from the PNGs",
                ));
            }
            create_parent(path)?;
        }
        if motion.is_none() && motion_options != MotionOptions::default() {
            return Err(invalid(
                "--motion-background, --motion-backward and --motion-masks need --motion",
            ));
        }
        if let Some(path) = motion {
            let flo = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("flo"));
            if !flo || path.is_dir() {
                return Err(invalid("--motion requires a filename that ends in .flo"));
            }
            if last == u32::MAX {
                return Err(invalid("--motion needs a frame after the last one"));
            }
            create_parent(path)?;
        }
        fs::create_dir_all(out_dir).map_err(|e| name_file(e, "create the directory", out_dir))?;
        // Holding the paths of billions of frames would run out of memory before the first one.
        // Past the frames checked here, `write_output` still refuses to overwrite a written file.
        let checked = last.min(first.saturating_add(CHECKED_FRAMES - 1));
        let outputs = (first..=checked).flat_map(|frame| self.outputs(frame));
        let outputs = outputs.map(|(_, path)| path);
        require_separate_files(outputs.chain(proof.map(Path::to_owned)))?;
        start_threads(threads)?;
        let scene = self.scene.build();
        let backend = CpuRayonBackend::new();
        let mut written = HashMap::new();
        let render = |cfg| {
            #[cfg(feature = "wgpu")]
            if let Some((gpu, scene)) = &gpu {
                return gpu.render(scene.as_ref(), &backend, cfg, options);
            }
            try_render_with(scene.as_ref(), &backend, cfg, options)
        };
        #[cfg(feature = "wgpu")]
        if let Some((gpu, _)) = &gpu {
            print_line(format_args!("Drawing on the GPU: {}", gpu.info()))?;
        }
        let start = Instant::now();

        for frame in first..=last {
            cfg.frame = frame;
            let t0 = Instant::now();
            let out = render(cfg)
                .map_err(|e| context(e, format_args!("frame {frame:04}: cannot render")))?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let sources = match pass {
                RenderPass::Beauty => vec![Source::Beauty],
                RenderPass::Clay => vec![Source::Clay],
                RenderPass::Both => vec![Source::Beauty, Source::Clay],
                RenderPass::Split => vec![Source::Split],
                RenderPass::Timeline => {
                    let is_clay = schedule.as_ref().is_some_and(|s| s.is_clay_frame(frame));
                    vec![if is_clay {
                        Source::Clay
                    } else {
                        Source::Beauty
                    }]
                }
            };
            let images = sources
                .into_iter()
                .zip(self.image_names())
                .map(|(source, name)| (source, self.image_path(name, frame)))
                .collect();
            let finished = Frame {
                scene: scene.name(),
                index: frame,
                out: &out,
                images,
                motion: match motion {
                    Some(path) => Some((
                        try_render_motion_with(
                            scene.as_ref(),
                            &backend,
                            cfg,
                            options.region,
                            motion_options,
                        )
                        .map_err(|e| context(e, format_args!("frame {frame:04}: cannot render")))?,
                        MotionPaths::new(path, frame, frames, motion_options),
                    )),
                    None => None,
                },
                report: qa_json.map(|path| report_path(path, frame, frames)),
            };
            let qa = publish_frame(&backend, &mut written, finished)?;
            on_frame(&qa, elapsed_ms, start.elapsed())?;
        }
        Ok(written)
    }
}

fn cmd_render(args: &[&str], switches: &[&str], proof: Option<Option<&str>>) -> io::Result<()> {
    let has = |flag| switches.contains(&flag);
    let progress = has("--progress");
    let mut job = RenderJob {
        scene: BuiltinScene::SunsetPoleClouds,
        pass: RenderPass::Both,
        cfg: RenderConfig {
            width: 640,
            height: 360,
            frame: 0,
            fps: 30,
            samples: 1,
        },
        frames: 1,
        out_dir: PathBuf::from("out"),
        qa_json: None,
        motion: None,
        motion_options: MotionOptions {
            background: has("--motion-background"),
            backward: has("--motion-backward"),
            validity: has("--motion-masks"),
        },
        options: RenderOptions::default(),
        #[cfg(feature = "wgpu")]
        gpu: None,
    };
    let on_gpu = has("--gpu");
    if has("--gpu-allow-software") && !on_gpu {
        return Err(invalid("--gpu-allow-software needs --gpu"));
    }
    // A proof records bytes that `verify` renders again on the CPU. The GPU has other bytes.
    if on_gpu && proof.is_some() {
        return Err(invalid(
            "--proof cannot be used with --gpu: verify renders on the CPU and compares every bit, \
             and the GPU does not draw the same bytes",
        ));
    }
    #[cfg(not(feature = "wgpu"))]
    if on_gpu {
        return Err(needs_gpu_build("--gpu"));
    }
    #[cfg(feature = "wgpu")]
    if on_gpu {
        job.gpu = Some(has("--gpu-allow-software"));
    }
    let mut threads = None;

    for pair in option_values(args) {
        let (flag, val) = pair?;
        match flag {
            "--scene" => job.scene = parse_scene(val)?,
            "--pass" => {
                let named = PASSES.into_iter().find(|(name, _)| *name == val);
                job.pass = named
                    .ok_or_else(|| invalid(format!("unknown --pass {val:?}")))?
                    .1;
            }
            "--width" => job.cfg.width = parse_uint(flag, val)?,
            "--height" => job.cfg.height = parse_uint(flag, val)?,
            "--frame" => job.cfg.frame = parse_uint(flag, val)?,
            "--frames" => job.frames = parse_uint(flag, val)?,
            "--fps" => job.cfg.fps = parse_uint(flag, val)?,
            "--samples" => job.cfg.samples = parse_uint(flag, val)?,
            "--out" => job.out_dir = PathBuf::from(val),
            "--qa-json" => job.qa_json = Some(PathBuf::from(val)),
            "--motion" => job.motion = Some(PathBuf::from(val)),
            "--region" => job.options = job.options.region(parse_region(val)?),
            "--shutter" => job.options = job.options.shutter(parse_shutter(val)?),
            "--threads" => threads = Some(parse_threads(flag, val)?),
            _ => return Err(invalid(format!("unknown render option {flag:?}"))),
        }
    }
    let (last, _) = job.check()?;
    let proof =
        proof.map(|path| path.map_or_else(|| job.out_dir.join("proof.json"), PathBuf::from));
    let mut recorder = proof
        .as_deref()
        .map(|path| proof::Recorder::new(&job, last, path))
        .transpose()?;

    let RenderConfig {
        width,
        height,
        samples,
        ..
    } = job.cfg;
    let (scene, first, frames) = (job.scene.name(), job.cfg.frame, job.frames);
    let mut written = job.render(threads, proof.as_deref(), |qa, elapsed_ms, elapsed| {
        let frame = qa.frame;
        print_line(format_args!(
            "Rendered {scene} frame {frame:04} ({width}x{height}, {samples} spp) in {elapsed_ms:.1} ms | geo_hash={} | clay_max_chroma={} | pass={}",
            qa.geometry_hash_hex, qa.clay_max_chroma_diff, qa.pass
        ))?;
        if progress {
            print_progress(frame, frame - first + 1, frames, elapsed);
        }
        match &mut recorder {
            Some(recorder) => recorder.record(&job, qa),
            None => Ok(()),
        }
    })?;
    if let (Some(recorder), Some(path)) = (recorder, proof) {
        // Also refuses to overwrite an output under another spelling of its name.
        write_output(&mut written, &path, |_| {
            recorder.publish(rayon::current_num_threads())
        })?;
    }
    Ok(())
}

fn cmd_verify(path: Option<&str>, args: &[&str]) -> io::Result<()> {
    let mut threads = None;
    let mut max_work = proof::MAX_WORK;
    for pair in option_values(args) {
        let (flag, val) = pair?;
        match flag {
            "--threads" => threads = Some(parse_threads(flag, val)?),
            "--max-work" => {
                max_work = val.parse().map_err(|_| {
                    invalid(format!("{flag} expects an unsigned integer, got {val:?}"))
                })?;
            }
            _ => return Err(invalid(format!("unknown verify option {flag:?}"))),
        }
    }
    let path = path.ok_or_else(|| invalid("verify needs the path of a proof.json"))?;
    proof::verify(Path::new(path), threads, max_work)
}

/// Assumes that the other frames take as long as the finished ones on average.
fn print_progress(frame: u32, done: u32, frames: u32, elapsed: Duration) {
    let seconds = elapsed.as_secs_f64();
    let left = seconds / f64::from(done) * f64::from(frames - done);
    let fields = [
        ("frame", frame.into()),
        ("done", done.into()),
        ("frames", frames.into()),
        (
            "share",
            Json::number(f64::from(done) / f64::from(frames), 4),
        ),
        ("seconds", Json::number(seconds, 3)),
        ("seconds_left", Json::number(left, 3)),
        ("threads", rayon::current_num_threads().into()),
    ];
    print_event("progress", fields);
}

/// Which pixels of a frame go into an image.
#[derive(Clone, Copy)]
enum Source {
    Beauty,
    Clay,
    Split,
}

impl Source {
    fn encode(self, out: &DualRenderOutput) -> io::Result<EncodedPng> {
        match self {
            Self::Beauty => out.beauty.encode_png(),
            Self::Clay => out.clay.encode_png(),
            Self::Split => try_compose_split(&out.beauty, &out.clay)?.encode_png(),
        }
    }
}

/// A rendered frame and the files to make of it.
struct Frame<'a> {
    scene: &'a str,
    index: u32,
    out: &'a DualRenderOutput,
    images: Vec<(Source, PathBuf)>,
    motion: Option<(MotionOutput, MotionPaths)>,
    report: Option<PathBuf>,
}

/// Work on a finished frame. No job needs the result of another one.
enum Job<'a> {
    Check(&'a mut Option<QaReport>),
    Compress(Source, &'a mut Option<io::Result<EncodedPng>>),
}

/// Checks and compresses a frame at the same time, then writes its files one after the other:
/// no image before the QA has passed, and the report of a passed frame after all images.
fn publish_frame(
    backend: &impl ComputeBackend,
    written: &mut HashMap<Target, PathBuf>,
    frame: Frame,
) -> io::Result<QaReport> {
    let index = frame.index;
    let mut qa = None;
    let mut pngs: Vec<_> = frame.images.iter().map(|_| None).collect();
    let mut jobs = vec![Job::Check(&mut qa)];
    let compress = frame.images.iter().zip(&mut pngs);
    jobs.extend(compress.map(|((source, _), png)| Job::Compress(*source, png)));
    // No job fails here. An encoding error waits until its file is due.
    let done: Result<(), Infallible> = backend.try_for_each_mut(&mut jobs, |_, job| {
        match job {
            Job::Check(qa) => **qa = Some(QaReport::evaluate(frame.scene, index, frame.out)),
            Job::Compress(source, png) => **png = Some(source.encode(frame.out)),
        }
        Ok(())
    });
    if let Err(never) = done {
        match never {}
    }
    drop(jobs);
    let qa = qa.expect("the backend runs every job");

    if !qa.pass {
        if let Some(path) = &frame.report {
            write_frame_output(written, index, path, |path| qa.save_json(path))
                .map_err(|e| io::Error::new(e.kind(), format!("{e} (QA failed for this frame)")))?;
        }
        return Err(qa_failure(&qa, frame.report.as_deref()));
    }
    for ((_, path), png) in frame.images.iter().zip(pngs) {
        let png = png.expect("the backend runs every job");
        write_frame_output(written, index, path, |path| png?.save(path))?;
    }
    if let Some((motion, paths)) = &frame.motion {
        let [flow, mask, ids] = &paths.forward;
        let field = &motion.forward;
        write_frame_output(written, index, flow, |path| field.save_flo(path))?;
        write_frame_output(written, index, mask, |path| field.save_visibility_png(path))?;
        write_frame_output(written, index, ids, |path| field.save_surface_id_png(path))?;
        if let (Some(field), Some([flow, mask])) = (&motion.backward, &paths.backward) {
            write_frame_output(written, index, flow, |path| field.save_flo(path))?;
            write_frame_output(written, index, mask, |path| field.save_visibility_png(path))?;
        }
        let masks = [
            (&motion.forward_validity, &paths.validity),
            (&motion.backward_validity, &paths.backward_validity),
        ];
        for (mask, path) in masks {
            if let (Some(mask), Some(path)) = (mask, path) {
                write_frame_output(written, index, path, |path| mask.save_png(path))?;
            }
        }
    }
    // A successful report must only be published after all requested files flush.
    if let Some(path) = &frame.report {
        write_frame_output(written, index, path, |path| qa.save_json(path))?;
    }
    Ok(qa)
}

fn qa_failure(qa: &QaReport, report: Option<&Path>) -> io::Error {
    let report = report.map_or_else(String::new, |path| {
        format!(", report in {}", path.display())
    });
    io::Error::other(QaFailure(format!(
        "frame {:04}: QA failed, no PNG was written{report}: {}",
        qa.frame,
        qa.to_json()
    )))
}

fn cmd_scene(words: &[&str], options: &[&str], switches: &[&str]) -> io::Result<()> {
    let plain = options.is_empty() && switches.is_empty();
    match words {
        ["check", file] if plain => check_scene(Path::new(file)),
        ["check", ..] => Err(invalid("scene check takes one file and no other options")),
        ["fmt", file] if options.is_empty() => format_scene(Path::new(file), !switches.is_empty()),
        ["fmt", ..] => Err(invalid(
            "scene fmt takes one file and no option but --check",
        )),
        ["diff", old, new] if plain => diff_scenes(Path::new(old), Path::new(new)),
        ["diff", ..] => Err(invalid("scene diff takes two files and no other options")),
        [other, ..] => Err(invalid(format!(
            "unknown scene action {other:?}, expected check, fmt or diff"
        ))),
        [] => Err(invalid(
            "scene needs an action: check <file>, fmt <file> or diff <old> <new>",
        )),
    }
}

/// The bytes of a scene file, cut off after the first one over the limit.
fn read_scene(path: &Path) -> io::Result<Vec<u8>> {
    // One byte more than the limit is enough to refuse a file of any size.
    let mut source = Vec::new();
    fs::File::open(path)
        .and_then(|file| {
            let most = scene_text::MAX_FILE_BYTES as u64 + 1;
            file.take(most).read_to_end(&mut source)
        })
        // A failure to read is not a fault of the arguments, whatever the system calls it.
        .map_err(|e| match e.kind() {
            ErrorKind::InvalidInput => io::Error::other(e),
            _ => e,
        })
        .map_err(|e| name_file(e, "read", path))?;
    Ok(source)
}

fn scene_fault(path: &Path, fault: scene_text::SceneError) -> io::Error {
    let message = format!("{}:{fault}", path.display());
    io::Error::new(ErrorKind::InvalidInput, InvalidScene(message))
}

fn check_scene(path: &Path) -> io::Result<()> {
    let summary = scene_text::check(&read_scene(path)?).map_err(|e| scene_fault(path, e))?;
    print_line(format_args!(
        "{}: the text is valid. Definitions: {}, shown shapes: {}, cameras: {}",
        path.display(),
        summary.definitions,
        summary.shown.len(),
        summary.cameras.join(", ")
    ))?;
    print_line(format_args!(
        "No geometry was built. This version cannot render scene files."
    ))
}

/// Prints the canonical form, or with `check` only says whether the file has it.
fn format_scene(path: &Path, check: bool) -> io::Result<()> {
    let source = read_scene(path)?;
    let text = scene_text::format(&source).map_err(|e| scene_fault(path, e))?;
    if !check {
        // `print_line` ends the last line.
        return print_line(format_args!("{}", text.trim_end_matches('\n')));
    }
    if text.as_bytes() == source {
        return Ok(());
    }
    let message = format!("{} is not in canonical form", path_text(path));
    Err(io::Error::other(NotCanonical(message)))
}

fn diff_scenes(old: &Path, new: &Path) -> io::Result<()> {
    let sources = (read_scene(old)?, read_scene(new)?);
    let changes = scene_text::diff(&sources.0, &sources.1).map_err(|e| match e {
        scene_text::DiffError::Old(fault) => scene_fault(old, fault),
        scene_text::DiffError::New(fault) => scene_fault(new, fault),
    })?;
    if changes.is_empty() {
        return print_line(format_args!("No object differs."));
    }
    for change in changes {
        match change {
            scene_text::Change::Added { name, line } => {
                print_line(format_args!("added {name} (new line {line})"))?
            }
            scene_text::Change::Removed { name, line } => {
                print_line(format_args!("removed {name} (old line {line})"))?
            }
            scene_text::Change::Changed {
                name,
                old_line,
                new_line,
            } => print_line(format_args!(
                "changed {name} (old line {old_line}, new line {new_line})"
            ))?,
            _ => return Err(io::Error::other("unknown kind of change")),
        }
    }
    Ok(())
}

fn cmd_audio(args: &[&str]) -> io::Result<()> {
    /// The sound of a scene, or a place of its own.
    enum Sound {
        Scene(AudioProfile),
        Place(&'static str, AsmrAmbience),
    }
    let mut scene = None;
    let mut duration = 5.0;
    let mut sound = Sound::Scene(AudioProfile::Legacy);
    let mut path = Path::new("out/ambience.wav");
    for pair in option_values(args) {
        let (flag, val) = pair?;
        match flag {
            "--scene" => scene = Some(parse_scene(val)?),
            "--duration" => duration = val.parse().map_err(|_| invalid("invalid --duration"))?,
            "--out" => path = Path::new(val),
            "--profile" => {
                sound = match val {
                    "legacy" => Sound::Scene(AudioProfile::Legacy),
                    "balanced" => Sound::Scene(AudioProfile::Balanced),
                    "asmr-snow" => Sound::Place("winter_snow", AsmrAmbience::WinterSnow),
                    "asmr-surf" => Sound::Place("rocky_shore", AsmrAmbience::RockyShore),
                    _ => return Err(invalid(format!("unknown --profile {val:?}"))),
                }
            }
            _ => return Err(invalid(format!("unknown audio option {flag:?}"))),
        }
    }
    if scene.is_some() && matches!(sound, Sound::Place(..)) {
        return Err(invalid("--profile asmr-snow and asmr-surf take no --scene"));
    }
    let scene = scene.unwrap_or(BuiltinScene::SunsetPoleClouds);
    audio_frame_count(duration)?;
    create_parent(path)?;
    let t0 = Instant::now();
    let (name, metrics) = match sound {
        Sound::Scene(profile) => (
            scene.name(),
            synthesize_wav_with(scene.ambience(), profile, duration, path),
        ),
        Sound::Place(name, ambience) => (name, synthesize_asmr(ambience, duration, path)),
    };
    let metrics = metrics.map_err(|e| name_file(e, "write", path))?;
    print_line(format_args!(
        "Synthesized {} ({duration:.2}s, {} Hz, {}-bit {}ch) in {:.1} ms | RMS={:.2} dBFS | Peak={:.2} dBFS -> {}",
        name, metrics.sample_rate, metrics.bit_depth, metrics.channels,
        t0.elapsed().as_secs_f64() * 1000.0, metrics.rms_dbfs, metrics.peak_dbfs, path.display()
    ))
}

fn cmd_sfx(words: &[&str], args: &[&str], json: bool) -> io::Result<()> {
    let (action, id) = match *words {
        ["list"] if args.is_empty() => return list_sounds(json),
        ["list", ..] => return Err(invalid("sfx list takes no options but --json")),
        [action @ ("inspect" | "render"), id] => (action, id),
        [action @ ("inspect" | "render")] => {
            return Err(invalid(format!(
                "sfx {action} needs the id of a sound, see: symplect3d sfx list"
            )))
        }
        ["inspect" | "render", _, other, ..] => {
            return Err(invalid(format!("unexpected argument {other:?}")))
        }
        [] => return Err(invalid("sfx needs an action: list, inspect or render")),
        [other, ..] => {
            return Err(invalid(format!(
                "unknown action {other:?} of sfx, use list, inspect or render"
            )))
        }
    };
    let entry = SoundEntry::from_id(id)
        .ok_or_else(|| invalid(format!("unknown sound {id:?}, see: symplect3d sfx list")))?;
    let mut sound = entry.sound;
    let mut path = PathBuf::from(format!("out/{id}.wav"));
    for pair in option_values(args) {
        let (flag, value) = pair?;
        match flag.strip_prefix("--") {
            Some("out") if action == "render" => path = value.into(),
            Some("out") => return Err(invalid("--out belongs to sfx render")),
            Some(name) => sound = sound.with_setting(name, value)?,
            None => return Err(invalid(format!("unknown sfx option {flag:?}"))),
        }
    }
    let measured = if action == "render" {
        create_parent(&path)?;
        let saved = sound.save_wav(&path);
        saved.map_err(|e| name_file(e, "write", &path))?
    } else {
        sound.measure()?
    };
    let report = SoundReport::new(sound, measured);
    if json {
        let report = match action {
            "render" => report.to_json_with_path(&path),
            _ => report.to_json(),
        };
        return print_line(format_args!("{report}"));
    }
    print_sound(&report)?;
    if action == "render" {
        print_line(format_args!("Written to     : {}", path.display()))?;
    }
    Ok(())
}

/// A measurement for people, or a dash if there is none.
fn shown(value: Option<f64>, decimals: usize) -> String {
    value.map_or_else(|| "-".into(), |value| format!("{value:.decimals$}"))
}

fn list_sounds(json: bool) -> io::Result<()> {
    start_threads(None)?;
    let reports = measure_catalog()?;
    if json {
        return print_line(format_args!("{}", sound_catalog_json(&reports)));
    }
    print_line(format_args!(
        "{:<19} {:>8} {:>10} {:>9} {:>12}  SOUND",
        "ID", "LENGTH s", "PEAK dBTP", "LUFS max", "CENTROID Hz"
    ))?;
    for report in &reports {
        let (entry, measured) = (report.sound.entry(), &report.measured);
        print_line(format_args!(
            "{:<19} {:>8.3} {:>10} {:>9} {:>12}  {}",
            entry.id,
            measured.duration_s,
            shown(measured.loudness.true_peak_dbtp, 2),
            shown(measured.loudness.max_brief_lufs, 2),
            shown(measured.spectral_centroid_hz, 0),
            entry.summary
        ))?;
    }
    print_line(format_args!(
        "LUFS max is the loudest window of {BRIEF_WINDOW_MS} ms. More: symplect3d sfx inspect <id>"
    ))
}

fn print_sound(report: &SoundReport) -> io::Result<()> {
    let (entry, measured) = (report.sound.entry(), &report.measured);
    let loudness = &measured.loudness;
    let line = |name: &str, value: &str| print_line(format_args!("{name:<15}: {value}"));
    line(
        "Sound",
        &format!("{} ({})", entry.id, entry.category.name()),
    )?;
    line("Summary", entry.summary)?;
    line("Good for", &entry.good_for.join("; "))?;
    line("Avoid for", &entry.avoid.join("; "))?;
    line("Tags", &entry.tags.join(", "))?;
    line("Goes with", &entry.layers.join(", "))?;
    for (parameter, (_, value)) in entry.parameters().iter().zip(report.sound.settings()) {
        let range = match &parameter.values {
            ParameterValues::Number {
                min,
                max,
                min_included,
            } => {
                if *min_included {
                    format!("from {min} to {max}")
                } else {
                    format!("above {min}, up to {max}")
                }
            }
            ParameterValues::Integer { min, max } => format!("from {min} to {max}"),
            ParameterValues::Choice(names) => names.join(" or "),
            _ => String::new(),
        };
        let unit = parameter
            .unit
            .map_or_else(String::new, |unit| format!(" {unit}"));
        line(
            &format!("--{}", parameter.name),
            &format!("{value}{unit} ({range})"),
        )?;
    }
    line("Length", &format!("{:.3} s", measured.duration_s))?;
    if let Some(meaning) = entry.sync_point {
        line(
            "Sync point",
            &format!("{} s. {meaning}", shown(measured.sync_s, 3)),
        )?;
    }
    line(
        "Starts, peaks",
        &format!(
            "{} s, {} s",
            shown(measured.start_s, 3),
            shown(measured.peak_s, 3)
        ),
    )?;
    line(
        "Decayed 60 dB",
        &format!("{} s", shown(measured.decay_end_s, 3)),
    )?;
    line(
        "Peak",
        &format!(
            "{} dBFS, {} dBTP",
            shown(measured.sample_peak_dbfs, 2),
            shown(loudness.true_peak_dbtp, 2)
        ),
    )?;
    line(
        "Loudness",
        &format!(
            "{} LUFS integrated, at most {} in 3 s, {} in 400 ms, {} in {BRIEF_WINDOW_MS} ms",
            shown(loudness.integrated_lufs, 2),
            shown(loudness.max_short_term_lufs, 2),
            shown(loudness.max_momentary_lufs, 2),
            shown(loudness.max_brief_lufs, 2)
        ),
    )?;
    line("RMS", &format!("{} dBFS", shown(measured.rms_dbfs, 2)))?;
    line(
        "Spectrum",
        &format!(
            "centroid {} Hz, 95 % below {} Hz, {} % below 200 Hz",
            shown(measured.spectral_centroid_hz, 0),
            shown(measured.spectral_rolloff_hz, 0),
            shown(measured.energy_below_200_hz.map(|share| 100.0 * share), 1)
        ),
    )
}

/// `benchmark` and `autotune`.
fn cmd_measure(command: &str, args: &[&str]) -> io::Result<()> {
    let is_benchmark = command == "benchmark";
    let mut cfg = RenderConfig {
        width: 640,
        height: 360,
        frame: 0,
        fps: 30,
        samples: 1,
    };
    let mut planned = [1920, 1080, 4];
    let mut runs = 10;
    let mut threads = None;
    let mut json = None;
    for pair in option_values(args) {
        let (flag, val) = pair?;
        match flag {
            "--width" => cfg.width = parse_uint(flag, val)?,
            "--height" => cfg.height = parse_uint(flag, val)?,
            "--runs" => runs = parse_count(flag, val)?,
            "--json" => json = Some(Path::new(val)),
            "--threads" if is_benchmark => threads = Some(parse_threads(flag, val)?),
            "--estimate" if is_benchmark => planned = parse_list(flag, "W,H,SPP", val)?,
            _ => return Err(invalid(format!("unknown {command} option {flag:?}"))),
        }
    }
    cfg.validate()?;
    let [width, height, samples] = planned;
    let planned = RenderConfig {
        width,
        height,
        samples,
        ..cfg
    };
    if is_benchmark {
        planned.validate().map_err(|e| context(e, "--estimate"))?;
        machine::twice(cfg)
            .validate()
            .map_err(|e| context(e, "twice the size of the small frame"))?;
    }
    prepare_report(json)?;
    let report = if is_benchmark {
        start_threads(threads)?;
        machine::benchmark(cfg, planned, runs)?
    } else {
        // It starts its own threads.
        machine::autotune(cfg, runs)?
    };
    write_report(json, &report)
}

/// Checks the path of `--json` before a long measurement.
fn prepare_report(json: Option<&Path>) -> io::Result<()> {
    let Some(path) = json else {
        return Ok(());
    };
    if path.file_name().is_none() || path.is_dir() {
        return Err(invalid(format!(
            "--json requires a filename, got directory {}",
            path_text(path)
        )));
    }
    create_parent(path)
}

fn write_report(json: Option<&Path>, report: &Json) -> io::Result<()> {
    let Some(path) = json else {
        return Ok(());
    };
    output::replace_file(path, |file| writeln!(file, "{report}"))
        .map_err(|e| name_file(e, "write", path))
}

#[cfg(not(feature = "wgpu"))]
fn cmd_parity(_: &[&str], _: bool) -> io::Result<()> {
    Err(needs_gpu_build("parity"))
}

#[cfg(feature = "wgpu")]
fn cmd_parity(args: &[&str], allow_software: bool) -> io::Result<()> {
    let mut cfg = RenderConfig {
        width: 1920,
        height: 1080,
        frame: 0,
        fps: 30,
        samples: 4,
    };
    let mut scenes = BuiltinScene::all().to_vec();
    let mut runs = 5;
    let mut threads = None;
    let mut json = None;
    for pair in option_values(args) {
        let (flag, val) = pair?;
        match flag {
            "--scene" => scenes = vec![parse_scene(val)?],
            "--width" => cfg.width = parse_uint(flag, val)?,
            "--height" => cfg.height = parse_uint(flag, val)?,
            "--frame" => cfg.frame = parse_uint(flag, val)?,
            "--samples" => cfg.samples = parse_uint(flag, val)?,
            "--runs" => runs = parse_count(flag, val)?,
            "--json" => json = Some(Path::new(val)),
            "--threads" => threads = Some(parse_threads(flag, val)?),
            _ => return Err(invalid(format!("unknown parity option {flag:?}"))),
        }
    }
    // Before the CPU starts on a picture that the GPU then refuses.
    for scene in &scenes {
        let scene = scene.build_gpu();
        symplect3d::gpu::Gpu::check(scene.as_ref(), cfg, RenderOptions::default())?;
    }
    let gpu = open_gpu("parity", allow_software)?;
    prepare_report(json)?;
    start_threads(threads)?;
    let (report, passed) = machine::parity(&gpu, &scenes, cfg, runs)?;
    write_report(json, &report)?;
    if passed {
        Ok(())
    } else {
        let message = "the GPU picture is too far from that of the CPU";
        Err(io::Error::other(QaFailure(message.into())))
    }
}

#[cfg(not(feature = "wgpu"))]
fn cmd_parity_report(_: &[&str], _: bool) -> io::Result<()> {
    Err(needs_gpu_build("parity report"))
}

#[cfg(feature = "wgpu")]
fn cmd_parity_report(args: &[&str], allow_software: bool) -> io::Result<()> {
    let mut path = Path::new("out/parity-report.json");
    let mut threads = None;
    for pair in option_values(args) {
        let (flag, val) = pair?;
        match flag {
            "--json" => path = Path::new(val),
            "--threads" => threads = Some(parse_threads(flag, val)?),
            _ => return Err(invalid(format!("unknown parity report option {flag:?}"))),
        }
    }
    let mut failed = Vec::new();
    let gpu = open_gpu_trying("parity report", allow_software, &mut failed)?;
    // The last one is in use.
    failed.pop();
    prepare_report(Some(path))?;
    start_threads(threads)?;
    let (report, verdict) = parity_report::report(gpu, &failed)?;
    write_report(Some(path), &report)?;
    print_line(format_args!("Written to  {}", path_text(path)))?;
    verdict.map_err(|message| io::Error::other(QaFailure(message)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use symplect3d::render::{hash_geometry, ImageBuffer, PixelGeometry};

    #[cfg(feature = "wgpu")]
    #[test]
    fn the_hint_without_a_gpu_fits_the_command() {
        for skipped in [false, true] {
            for flag in ["parity", "parity report"] {
                let hint = no_adapter_hint(flag, skipped);
                assert!(hint.contains("graphics driver"), "{hint}");
                assert!(!hint.contains("render on the CPU"), "{hint}");
            }
            let accepts = "--gpu-allow-software";
            assert_eq!(no_adapter_hint("--gpu", skipped).contains(accepts), skipped);
            assert_eq!(
                no_adapter_hint("parity", skipped).contains(accepts),
                skipped
            );
        }
    }

    #[cfg(feature = "wgpu")]
    #[test]
    fn software_adapters_are_taken_only_on_request() {
        let adapter = |software| symplect3d::gpu::GpuInfo {
            name: "adapter".into(),
            api: "vulkan",
            software,
        };
        assert!(accepts(&adapter(false), false));
        assert!(accepts(&adapter(false), true));
        assert!(!accepts(&adapter(true), false));
        assert!(accepts(&adapter(true), true));
    }

    #[test]
    fn a_message_names_each_file_once_and_keeps_its_kind() {
        let path = Path::new("out/clay_0001.png");
        let plain = io::Error::new(ErrorKind::PermissionDenied, "denied");
        let named = name_file(plain, "write", path);
        assert_eq!(named.kind(), ErrorKind::PermissionDenied);
        assert_eq!(
            named.to_string(),
            format!("cannot write {}: denied", path.display())
        );
        for message in [
            "cannot replace a (b), the new contents may be in c",
            "cannot check the output a: b",
        ] {
            let kept = name_file(io::Error::other(message), "write", path);
            assert_eq!(kept.to_string(), message);
        }
        // Exit code 2 rests on this kind.
        let shared = name_file(same_file(path, path), "write", path);
        assert_eq!(shared.kind(), ErrorKind::InvalidInput);
        assert!(shared.to_string().starts_with("outputs "), "{shared}");
    }

    #[test]
    fn a_number_of_threads_has_limits() {
        for (value, threads) in [("1", 1), ("08", 8), ("4096", 4096)] {
            assert_eq!(parse_threads("--threads", value).unwrap(), threads);
        }
        // The last two are 2 with 32 and with 64 bits.
        for value in [
            "0",
            "-1",
            "1.5",
            "two",
            "",
            "4097",
            "4294967298",
            "18446744073709551618",
        ] {
            let e = parse_threads("--threads", value).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::InvalidInput);
            let message = format!("--threads expects a number from 1 to 4096, got {value:?}");
            assert_eq!(e.to_string(), message);
        }
    }

    #[test]
    fn errors_have_codes() {
        let expected = [
            (ErrorKind::InvalidInput, "invalid_arguments"),
            (ErrorKind::InvalidData, "render_failed"),
            (ErrorKind::OutOfMemory, "out_of_memory"),
            (ErrorKind::StorageFull, "storage_full"),
            (ErrorKind::QuotaExceeded, "storage_full"),
            (ErrorKind::PermissionDenied, "permission_denied"),
            (ErrorKind::ReadOnlyFilesystem, "permission_denied"),
            (ErrorKind::NotFound, "io_error"),
            (ErrorKind::Other, "io_error"),
        ];
        for (kind, code) in expected {
            // The code outlives the notes about the frame and the file.
            let e = context(
                name_file(kind.into(), "write", Path::new("a")),
                "frame 0000",
            );
            assert_eq!(error_code(&e), code);
        }
        assert_eq!(
            error_code(&io::Error::other(QaFailure("a".into()))),
            "qa_failed"
        );
    }

    #[test]
    fn a_frame_that_fails_qa_writes_its_report_and_no_image() {
        let name = format!("symplect3d-qa-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        let geometry = vec![PixelGeometry::default(); 2];
        let mut out = DualRenderOutput {
            beauty: ImageBuffer::new(2, 1),
            clay: ImageBuffer::new(2, 1),
            geometry_hash: hash_geometry(&geometry),
            geometry,
        };
        // One tinted Clay pixel.
        out.clay.rgb[0] = 1;
        let report = dir.join("qa.json");
        let publish = |report: Option<PathBuf>| {
            let frame = Frame {
                scene: "test",
                index: 7,
                out: &out,
                images: vec![
                    (Source::Beauty, dir.join("beauty.png")),
                    (Source::Clay, dir.join("clay.png")),
                ],
                motion: None,
                report,
            };
            let backend = CpuRayonBackend::new();
            publish_frame(&backend, &mut HashMap::new(), frame).unwrap_err()
        };
        let error = publish(Some(report.clone()));
        assert_eq!(error.kind(), ErrorKind::Other);
        assert_eq!(error_code(&error), "qa_failed");
        let start = format!(
            "frame 0007: QA failed, no PNG was written, report in {}: {{",
            report.display()
        );
        assert!(error.to_string().starts_with(&start), "{error}");
        let json = fs::read_to_string(&report).unwrap();
        assert!(json.contains("\"pass\": false"), "{json}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);

        let error = publish(None).to_string();
        let start = "frame 0007: QA failed, no PNG was written: {";
        assert!(error.starts_with(start), "{error}");

        // A report that cannot be written does not hide the failed QA.
        fs::remove_file(&report).unwrap();
        fs::create_dir(&report).unwrap();
        let error = publish(Some(report.clone())).to_string();
        let start = format!("frame 0007: cannot write {}: ", report.display());
        assert!(error.starts_with(&start), "{error}");
        assert!(error.ends_with(" (QA failed for this frame)"), "{error}");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
