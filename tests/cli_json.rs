//! The JSON of the command line, read by a strict parser.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

use symplect3d::audio::{measure_loudness, sound_catalog_json, SoundEntry, SoundReport};

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Value>),
    Object(BTreeMap<String, Value>),
}

use Value::{Bool, List, Null, Number, Object, Text};

const BLANK: [char; 4] = [' ', '\t', '\r', '\n'];

/// Reads one value and nothing else. A repeated name is an error as well.
fn parse(text: &str) -> Option<Value> {
    let mut rest = text.trim_start_matches(BLANK);
    let value = parse_value(&mut rest)?;
    rest.is_empty().then_some(value)
}

fn skip(rest: &mut &str, token: &str) -> Option<()> {
    *rest = rest.strip_prefix(token)?.trim_start_matches(BLANK);
    Some(())
}

fn parse_value(rest: &mut &str) -> Option<Value> {
    if skip(rest, "{").is_some() {
        let mut fields = BTreeMap::new();
        while skip(rest, "}").is_none() {
            if !fields.is_empty() {
                skip(rest, ",")?;
            }
            let name = parse_string(rest)?;
            skip(rest, ":")?;
            if fields.insert(name, parse_value(rest)?).is_some() {
                return None;
            }
        }
        return Some(Object(fields));
    }
    if skip(rest, "[").is_some() {
        let mut items = Vec::new();
        while skip(rest, "]").is_none() {
            if !items.is_empty() {
                skip(rest, ",")?;
            }
            items.push(parse_value(rest)?);
        }
        return Some(List(items));
    }
    if rest.starts_with('"') {
        return parse_string(rest).map(Text);
    }
    let in_word = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
    let end = rest.find(|c| !in_word(c)).unwrap_or(rest.len());
    let word = &rest[..end];
    skip(rest, word)?;
    match word {
        "null" => Some(Null),
        "true" => Some(Bool(true)),
        "false" => Some(Bool(false)),
        _ => parse_number(word).map(Number),
    }
}

fn parse_number(word: &str) -> Option<f64> {
    let plain = word.strip_prefix('-').unwrap_or(word);
    let (plain, exponent) = plain.split_once(['e', 'E']).unwrap_or((plain, "0"));
    let (whole, fraction) = plain.split_once('.').unwrap_or((plain, "0"));
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if ![whole, fraction, exponent].into_iter().all(digits) {
        return None;
    }
    if whole.len() > 1 && whole.starts_with('0') {
        return None;
    }
    word.parse().ok()
}

fn parse_string(rest: &mut &str) -> Option<String> {
    let mut chars = rest.strip_prefix('"')?.chars();
    // An escape can be half of a character.
    let mut utf16 = Vec::new();
    loop {
        match chars.next()? {
            '"' => break,
            '\\' => utf16.push(match chars.next()? {
                c @ ('"' | '\\' | '/') => c as u16,
                'b' => 8,
                't' => 9,
                'n' => 10,
                'f' => 12,
                'r' => 13,
                'u' => {
                    let (digits, after) = chars.as_str().split_at_checked(4)?;
                    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return None;
                    }
                    chars = after.chars();
                    u16::from_str_radix(digits, 16).ok()?
                }
                _ => return None,
            }),
            '\0'..='\x1f' => return None,
            c => utf16.extend_from_slice(c.encode_utf16(&mut [0; 2])),
        }
    }
    *rest = chars.as_str().trim_start_matches(BLANK);
    String::from_utf16(&utf16).ok()
}

impl std::ops::Index<&str> for Value {
    type Output = Value;

    fn index(&self, name: &str) -> &Value {
        match self {
            Object(fields) => fields.get(name),
            _ => None,
        }
        .unwrap_or_else(|| panic!("no {name:?} in {self:?}"))
    }
}

impl Value {
    fn names(&self) -> Vec<&str> {
        match self {
            Object(fields) => fields.keys().map(String::as_str).collect(),
            _ => panic!("{self:?} is not an object"),
        }
    }

    fn items(&self) -> &[Value] {
        match self {
            List(items) => items,
            _ => panic!("{self:?} is not a list"),
        }
    }

    fn number(&self) -> f64 {
        match self {
            Number(value) => *value,
            _ => panic!("{self:?} is not a number"),
        }
    }

    fn text(&self) -> &str {
        match self {
            Text(value) => value,
            _ => panic!("{self:?} is not a string"),
        }
    }
}

#[test]
fn the_parser_of_these_tests_is_strict() {
    let text = r#" {"a": [1, -0.5e+2, true, null], "\u00e9\ud83d\ude00\/": "\"\\\n", "é": {}} "#;
    let value = parse(text).unwrap();
    assert_eq!(
        value["a"],
        List(vec![Number(1.0), Number(-50.0), Bool(true), Null])
    );
    assert_eq!(value["é😀/"], Text("\"\\\n".into()));
    assert_eq!(value["é"], Object(BTreeMap::new()));
    for text in [
        "",
        "{",
        "[1,]",
        "[,1]",
        "[1 2]",
        "{\"a\":1,}",
        "{a:1}",
        "{\"a\" 1}",
        "[1]]",
        "1 2",
        "\"a",
        "\"\n\"",
        r#""\x""#,
        r#""\u12""#,
        r#""\u+123""#,
        r#""\ud83d""#,
        "NaN",
        "inf",
        "01",
        "1.",
        ".5",
        "+1",
        "1e",
        "--1",
        "True",
        "{\"a\":1,\"a\":1}",
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
}

/// Part of the names of the directory, the user and the host in these tests. No output may
/// contain it, because people publish reports and logs.
const PRIVATE: &str = "symplect3d-json-";

/// A directory for the commands of a test, and variables for them.
struct Scratch(PathBuf, &'static [(&'static str, &'static str)]);

impl Scratch {
    fn new() -> Self {
        Self::with_variables(&[])
    }

    fn with_variables(variables: &'static [(&'static str, &'static str)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("{PRIVATE}{}-{id}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir, variables)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_symplect3d"));
        let names = ["USER", "LOGNAME", "USERNAME", "HOSTNAME", "COMPUTERNAME"];
        command
            .current_dir(&self.0)
            .envs(names.map(|name| (name, PRIVATE)))
            .envs(["HOME", "USERPROFILE"].map(|name| (name, &self.0)))
            .env("RAYON_NUM_THREADS", "2")
            .envs(self.1.iter().copied())
            .args(args);
        command
    }

    fn run(&self, args: &[&str], code: i32) -> Output {
        let output = self.command(args).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
        for text in [String::from_utf8_lossy(&output.stdout), stderr] {
            assert!(!text.contains(PRIVATE), "{args:?}: {text}");
        }
        output
    }

    fn read(&self, name: &str) -> Value {
        let text = fs::read_to_string(self.0.join(name)).unwrap();
        assert!(!text.contains(PRIVATE), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        parse(&text).expect(&text)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The part that all three reports share.
fn check_environment(report: &Value, kind: &str, others: &[&str]) {
    assert_eq!(report["schema"], Number(1.0));
    assert_eq!(report["type"], Text(kind.into()));
    assert_eq!(report["version"], Text(env!("CARGO_PKG_VERSION").into()));
    let shared = ["build", "cpu", "memory_bytes", "schema", "type", "version"];
    let mut names = [&shared[..], others].concat();
    names.sort_unstable();
    assert_eq!(report.names(), names);

    let build = &report["build"];
    let names = ["arch", "cpu_features", "debug", "env", "os"];
    assert_eq!(build.names(), names);
    assert_eq!(build["arch"], Text(std::env::consts::ARCH.into()));
    assert_eq!(build["os"], Text(std::env::consts::OS.into()));
    assert_eq!(build["debug"], Bool(cfg!(debug_assertions)));

    let cpu = &report["cpu"];
    assert_eq!(cpu.names(), ["available", "features", "logical", "model"]);
    let available = std::thread::available_parallelism().unwrap().get();
    assert_eq!(cpu["available"], Number(available as f64));
    // A program runs only on CPUs that have what its build needs.
    for feature in build["cpu_features"].items() {
        assert!(cpu["features"].items().contains(feature), "{feature:?}");
    }
    if cfg!(any(target_os = "linux", target_os = "macos")) {
        assert!(cpu["logical"].number() >= available as f64);
        assert!(report["memory_bytes"].number() > 1e8);
    }
}

#[test]
fn info_describes_the_program_and_the_computer() {
    let dir = Scratch::new();
    let output = dir.run(&["info", "--json"], 0);
    let info = parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    check_environment(&info, "info", &["backends", "gpu_adapters", "scenes"]);

    let [cpu] = info["backends"].items() else {
        panic!("{:?}", info["backends"]);
    };
    assert_eq!(cpu["worker_threads"], Number(2.0));
    assert_eq!(cpu["cuda_required"], Bool(false));
    assert_eq!(cpu["deterministic"], Bool(true));
    assert_eq!(info["gpu_adapters"] == Null, !cfg!(feature = "wgpu"));

    let mut list = String::new();
    for scene in info["scenes"].items() {
        let (name, description) = (scene["name"].text(), scene["description"].text());
        list += &format!("{name:<22} {description}\n");
    }
    let output = dir.run(&["list-scenes"], 0);
    assert_eq!(String::from_utf8(output.stdout).unwrap(), list);
}

const SMALL: [&str; 6] = ["--width", "32", "--height", "18", "--runs", "2"];

#[test]
fn benchmark_reports_the_pictures_of_render() {
    let dir = Scratch::new();
    let path = "reports/速さ 1.json";
    let options = ["--json", path, "--threads", "3", "--estimate", "96,54,2"];
    let output = dir.run(&[&["benchmark"], &SMALL[..], &options[..]].concat(), 0);
    let report = dir.read(path);
    check_environment(&report, "benchmark", &["estimates", "renders", "threads"]);
    // The option wins over the variable.
    assert_eq!(report["threads"], Number(3.0));

    let stdout = String::from_utf8(output.stdout).unwrap();
    let scenes = ["sunset_pole_clouds", "snow_shore_macro"];
    let sizes = [("32", "18", "1"), ("32", "18", "4"), ("64", "36", "1")];
    let expected = scenes
        .iter()
        .flat_map(|scene| sizes.map(|size| (scene, size)));
    assert_eq!(report["renders"].items().len(), 6);
    for (row, (scene, (width, height, samples))) in report["renders"].items().iter().zip(expected) {
        dir.run(
            &[
                "render",
                "--scene",
                scene,
                "--width",
                width,
                "--height",
                height,
                "--samples",
                samples,
                "--qa-json",
                "qa.json",
            ],
            0,
        );
        let qa = dir.read("qa.json");
        for name in [
            "scene",
            "width",
            "height",
            "geometry_hash",
            "beauty_crc32",
            "clay_crc32",
        ] {
            assert_eq!(row[name], qa[name], "{name}");
        }
        assert_eq!(row["samples"], Number(samples.parse().unwrap()));
        assert_eq!(row["runs"], Number(2.0));
        assert!(stdout.contains(qa["geometry_hash"].text()));
        let median = row["median_ms"].number();
        assert!(0.0 < row["min_ms"].number() && row["min_ms"].number() <= median);
        assert!(row["spread"].number() >= 0.0);
        let pixels = row["width"].number() * row["height"].number();
        let ns = median * 1e6 / pixels;
        assert!((row["ns_per_pixel"].number() - ns).abs() < 1.0 + ns * 0.01);
        let ns = ns / row["samples"].number();
        assert!((row["ns_per_ray"].number() - ns).abs() < 1.0 + ns * 0.01);
    }
    assert_eq!(report["estimates"].items().len(), 2);
    for (row, scene) in report["estimates"].items().iter().zip(scenes) {
        assert_eq!(row["scene"], Text(scene.into()));
        let planned = ["width", "height", "samples"].map(|name| row[name].number());
        assert_eq!(planned, [96.0, 54.0, 2.0]);
        assert!(row["ms"].number() > 0.0);
        assert!(row["from"].text().contains("32x18"), "{row:?}");
    }
}

#[test]
fn autotune_recommends_a_count_that_it_measured() {
    let dir = Scratch::new();
    let output = dir.run(
        &[&["autotune", "--json", "tune.json"], &SMALL[..]].concat(),
        0,
    );
    let report = dir.read("tune.json");
    let others = [
        "fastest_threads",
        "height",
        "recommended_threads",
        "samples",
        "tolerance",
        "trials",
        "width",
    ];
    check_environment(&report, "autotune", &others);
    let median = |name: &str| {
        let mut trials = report["trials"].items().iter();
        let trial = trials.find(|trial| trial["threads"] == report[name]);
        trial.unwrap()["median_ms"].number()
    };
    let fastest = median("fastest_threads");
    let trials = report["trials"].items();
    let available = report["cpu"]["available"].number();
    assert!(trials[0]["threads"].number() >= available);
    assert!(trials.len() > 1 || available == 1.0);
    for trial in trials {
        assert!(trial["median_ms"].number() >= fastest);
        // The second round leaves out counts that turned out far too slow.
        assert!([1.0, 2.0].contains(&trial["runs"].number()), "{trial:?}");
    }
    assert_eq!(trials[0]["runs"], Number(2.0));
    let limit = fastest * (1.0 + report["tolerance"].number()) + 0.001;
    assert!(median("recommended_threads") <= limit);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let option = format!("--threads {},", report["recommended_threads"].number());
    assert!(stdout.contains(&option), "{stdout}");
    // It saves nothing but the report.
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn threads_change_no_file() {
    let dir = Scratch::new();
    let read = |count: &str| {
        let report = format!("{count}/qa.json");
        let args = [
            "render", "--scene", "shore", "--width", "48", "--height", "27",
        ];
        let files = ["--threads", count, "--out", count, "--qa-json", &report];
        dir.run(&[&args[..], &files[..]].concat(), 0);
        ["beauty_0000.png", "clay_0000.png", "qa.json"]
            .map(|name| fs::read(dir.0.join(count).join(name)).unwrap())
    };
    let one = read("1");
    for count in ["2", "4", "8"] {
        assert!(read(count) == one, "{count} threads");
    }
}

#[test]
fn progress_goes_to_standard_error_after_each_frame() {
    let dir = Scratch::new();
    let args = [
        "render",
        "--progress",
        "--width",
        "8",
        "--height",
        "4",
        "--frame",
        "7",
    ];
    let options = ["--frames", "4", "--threads", "3"];
    let output = dir.run(&[&args[..], &options[..]].concat(), 0);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.lines().count(), 4, "{stderr}");
    let mut before = 0.0;
    for (i, line) in stderr.lines().enumerate() {
        let event = parse(line).expect(line);
        let names = [
            "done",
            "frame",
            "frames",
            "schema",
            "seconds",
            "seconds_left",
            "share",
            "threads",
            "type",
        ];
        assert_eq!(event.names(), names);
        assert_eq!(event["schema"], Number(1.0));
        assert_eq!(event["type"], Text("progress".into()));
        assert_eq!(event["threads"], Number(3.0));
        let done = i as f64 + 1.0;
        assert_eq!(event["frame"], Number(6.0 + done));
        assert_eq!(event["done"], Number(done));
        assert_eq!(event["frames"], Number(4.0));
        assert_eq!(event["share"], Number(done / 4.0));
        let seconds = event["seconds"].number();
        assert!(seconds >= before, "{stderr}");
        before = seconds;
        let left = seconds / done * (4.0 - done);
        assert!(
            (event["seconds_left"].number() - left).abs() < 0.01,
            "{stderr}"
        );
    }
    // The other output stays as it is without the option.
    let plain = dir.run(&[&args[..1], &args[2..], &["--frames", "4"]].concat(), 0);
    assert!(plain.stderr.is_empty());
    let lines = |stdout: Vec<u8>| {
        let text = String::from_utf8(stdout).unwrap();
        let without_time = |line: &str| {
            let (start, end) = line.split_once(" in ").unwrap();
            format!("{start}{}", end.split_once(" | ").unwrap().1)
        };
        text.lines().map(without_time).collect::<Vec<_>>()
    };
    assert_eq!(lines(plain.stdout), lines(output.stdout));
}

/// Runs a command that fails, with and without `--errors json`. Returns the code and the message.
fn fail(dir: &Scratch, args: &[&str], exit_code: i32) -> (String, String) {
    let plain = dir.run(args, exit_code);
    let json = dir.run(&[args, &["--errors", "json"]].concat(), exit_code);
    assert_eq!(plain.stdout, json.stdout);
    let stderr = String::from_utf8(json.stderr).unwrap();
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    let error = parse(&stderr).expect(&stderr);
    let names = ["code", "exit_code", "message", "schema", "type"];
    assert_eq!(error.names(), names);
    assert_eq!(error["schema"], Number(1.0));
    assert_eq!(error["type"], Text("error".into()));
    assert_eq!(error["exit_code"], Number(exit_code.into()));
    let message = error["message"].text();
    let plain = String::from_utf8(plain.stderr).unwrap();
    assert_eq!(plain, format!("symplect3d: {message}\n"));
    (error["code"].text().into(), message.into())
}

#[test]
fn errors_can_be_json() {
    let dir = Scratch::new();
    for args in [
        &["render", "--scene", "名前 \"x\"\\\n\u{1}"][..],
        &["render", "--fps"],
        &["render", "--threads", "0"],
        &["render", "--threads", "4097"],
        &["benchmark", "--threads", "4294967298"],
        &["audio", "--threads", "1"],
        &["benchmark", "--runs", "0"],
        &["benchmark", "--width", "20000", "--height", "1"],
        &["benchmark", "--estimate", "1920,1080"],
        &["benchmark", "--estimate", "0,1,1"],
        &["benchmark", "--json", "."],
        &["autotune", "--threads", "1"],
        &["autotune", "--json", ".."],
        &["info", "--json", "report.json"],
        &["info", "--unknown"],
        &["list-scenes", "--json"],
        &["sfx", "inspect", "名前", "--json"],
        &["parity", "名前"],
        &["parity", "compare", "a.json"],
        &["parity", "compare", "a.json", "b.json", "c.json"],
        &["parity", "compare", "a.json", "b.json", "--json", "c.json"],
        &["parity", "compare", "--json", "a.json", "b.json"],
        &[
            "parity",
            "compare",
            "a.json",
            "b.json",
            "--gpu-allow-software",
        ],
        &["parity", "report", "名前"],
        &["parity", "report", "--runs", "2"],
        &["名前"],
    ] {
        let (code, message) = fail(&dir, args, 2);
        assert_eq!(code, "invalid_arguments", "{message}");
    }
    // Wherever an option is, it is the mistake, not the number of files that it leaves.
    for args in [
        "--json a.json b.json",
        "a.json --json b.json",
        "a.json b.json --json",
        "--gpu-allow-software a.json b.json",
        "a.json b.json --gpu-allow-software",
    ] {
        let args: Vec<_> = ["parity", "compare"]
            .into_iter()
            .chain(args.split(' '))
            .collect();
        let (_, message) = fail(&dir, &args, 2);
        assert_eq!(message, "parity compare takes no options", "{args:?}");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);

    // A file where a directory is needed. Windows allows no quotes in names, which also fails,
    // and takes the backslash for a separator.
    let name = if cfg!(windows) {
        "名前 \"x\""
    } else {
        "名前 \"x\"\\"
    };
    if cfg!(unix) {
        fs::write(dir.0.join(name), "").unwrap();
    }
    let path = format!("{name}/a.json");
    for command in ["benchmark", "autotune"] {
        let (code, message) = fail(&dir, &[command, "--json", &path], 1);
        assert_eq!(code, "io_error");
        let start = format!("cannot create the directory {name}: ");
        assert!(message.starts_with(&start), "{message}");
    }

    for (format, message) in [
        (&["--errors"][..], "missing value for --errors"),
        (&["--errors", "xml"], "--errors expects json, got \"xml\""),
    ] {
        let output = dir.run(&[&["render"], format].concat(), 2);
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(stderr, format!("symplect3d: {message}\n"));
    }
}

/// Rayon would panic at its first use, or start thousands of threads.
#[test]
fn a_variable_that_asks_for_too_many_threads_is_an_error() {
    let dir = Scratch::with_variables(&[("RAYON_NUM_THREADS", "5000")]);
    for args in [
        &["info"][..],
        &["info", "--json"],
        &["render"],
        &["benchmark"],
    ] {
        let (code, message) = fail(&dir, args, 1);
        assert_eq!(code, "io_error");
        assert_eq!(message, "RAYON_NUM_THREADS must be at most 4096, got 5000");
    }
    // The option wins over the variable, and autotune does not use it.
    let size = ["--width", "8", "--height", "4"];
    dir.run(&[&["render", "--threads", "2"], &size[..]].concat(), 0);
    dir.run(&[&["autotune"], &SMALL[..]].concat(), 0);
}

/// Rayon still reads the old name where the new one has no number.
#[test]
fn the_old_variable_for_the_number_of_threads_has_the_same_limit() {
    let dir = Scratch::with_variables(&[("RAYON_RS_NUM_CPUS", "5000")]);
    let info = |threads: Option<&str>| {
        let mut command = dir.command(&["info"]);
        match threads {
            Some(threads) => command.env("RAYON_NUM_THREADS", threads),
            None => command.env_remove("RAYON_NUM_THREADS"),
        };
        command.output().unwrap()
    };
    for threads in [None, Some(""), Some("many")] {
        let output = info(threads);
        assert_eq!(output.status.code(), Some(1), "{threads:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            "symplect3d: RAYON_RS_NUM_CPUS must be at most 4096, got 5000\n",
        );
    }
    // A number under the new name wins, and 0 asks for the default.
    for threads in ["2", "0"] {
        assert!(info(Some(threads)).status.success(), "{threads}");
    }
}

/// The paths of all frames would not fit in memory.
#[test]
fn a_huge_number_of_frames_fails_at_the_first_frame_that_cannot_be_written() {
    let dir = Scratch::new();
    // A directory in the place of the first image ends the run there.
    fs::create_dir_all(dir.0.join("out/beauty_0000.png")).unwrap();
    let size = ["--pass", "beauty", "--width", "8", "--height", "4"];
    let args = [&["render", "--frames", "4294967295"], &size[..]].concat();
    let (code, message) = fail(&dir, &args, 1);
    // Windows refuses to replace a directory with "access denied".
    assert!(code == "io_error" || cfg!(windows) && code == "permission_denied");
    assert!(
        message.starts_with("frame 0000: cannot write ") && message.contains("beauty_0000.png"),
        "{message}"
    );
}

/// No address space has room for such a stack, so the system refuses every thread, as it does
/// in a container that has reached its limit.
#[cfg(all(unix, target_pointer_width = "64"))]
#[test]
fn threads_that_the_system_refuses_are_an_error() {
    let dir = Scratch::with_variables(&[("RUST_MIN_STACK", "1152921504606846976")]);
    for (args, start) in [
        (&["info"][..], "cannot start the worker threads: "),
        (&["info", "--json"], "cannot start the worker threads: "),
        (&["render"], "cannot start the worker threads: "),
        (&["render", "--threads", "3"], "cannot start 3 threads: "),
        (&["benchmark"], "cannot start the worker threads: "),
        (&["benchmark", "--threads", "3"], "cannot start 3 threads: "),
        // The number of CPUs decides how many it starts.
        (&["autotune"], "cannot start "),
    ] {
        let (code, message) = fail(&dir, args, 1);
        assert_eq!(code, "io_error");
        assert!(message.starts_with(start), "{message}");
    }
}

/// These links lead to absolute paths, which would show the name of the directory.
#[cfg(unix)]
#[test]
fn messages_name_files_only_as_the_arguments_do() {
    use std::os::unix::fs::symlink;

    let dir = Scratch::new();
    fs::write(dir.0.join("file"), "").unwrap();
    fs::create_dir(dir.0.join("same")).unwrap();
    for (link, target) in [
        ("link", "file"),
        ("loop", "loop"),
        ("wind.wav", "same"),
        ("same/beauty_0000.png", "image"),
        ("same/clay_0000.png", "image"),
    ] {
        symlink(dir.0.join(target), dir.0.join(link)).unwrap();
    }
    for (option, value, start) in [
        ("--out", "link", "cannot create the directory link: "),
        ("--qa-json", "loop", "cannot check the output loop: "),
    ] {
        let (_, message) = fail(&dir, &["render", option, value], 1);
        assert!(message.starts_with(start), "{message}");
    }
    let (_, message) = fail(&dir, &["audio", "--out", "wind.wav"], 1);
    assert!(message.starts_with("cannot write wind.wav: "), "{message}");
    let (_, message) = fail(&dir, &["render", "--out", "same"], 2);
    let expected = "outputs same/beauty_0000.png and same/clay_0000.png are the same file";
    assert_eq!(message, expected);
}

#[cfg(unix)]
#[test]
fn arguments_that_are_not_utf8_also_fail_with_json() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = Scratch::new();
    let mut command = dir.command(&["render", "--errors", "json", "--out"]);
    let output = command.arg(OsStr::from_bytes(b"\xff")).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error = parse(std::str::from_utf8(&output.stderr).unwrap()).unwrap();
    assert_eq!(error["code"], Text("invalid_arguments".into()));
    assert_eq!(
        error["message"],
        Text("arguments must be valid UTF-8".into())
    );
}

/// The rules of JSON Schema that the schemas in `docs` use. Returns what is wrong with a value. A field that the schema does not describe is wrong here, although readers
/// should ignore one.
fn problems(value: &Value, rule: &Value, schema: &Value, at: &str, found: &mut Vec<String>) {
    let Object(rules) = rule else {
        panic!("{rule:?} is not a rule")
    };
    let mut fail = |what: String| found.push(format!("{at}: {what}"));
    let is = |kind: &str| match (value, kind) {
        (Null, "null") | (Number(_), "number") | (Text(_), "string") => true,
        (Bool(_), "boolean") | (List(_), "array") | (Object(_), "object") => true,
        (Number(x), "integer") => x.fract() == 0.0,
        _ => false,
    };
    // A part of a rule does not describe every field.
    let part = |rule: &Value| {
        let mut found = Vec::new();
        problems(value, rule, schema, at, &mut found);
        found.retain(|problem| !problem.ends_with(UNKNOWN));
        found
    };
    let mut of_parts = Vec::new();
    for (name, rule) in rules {
        match (name.as_str(), value) {
            ("$schema" | "$defs" | "title" | "description", _) => {}
            ("$ref", _) => {
                let name = rule.text().strip_prefix("#/$defs/").unwrap();
                problems(value, &schema["$defs"][name], schema, at, found);
                return;
            }
            ("type", _) => {
                let fits = match rule {
                    List(kinds) => kinds.iter().any(|kind| is(kind.text())),
                    kind => is(kind.text()),
                };
                if !fits {
                    fail(format!("{value:?} is not {rule:?}"));
                }
            }
            ("const", _) if value != rule => fail(format!("{value:?} is not {rule:?}")),
            ("enum", _) if !rule.items().contains(value) => {
                fail(format!("{value:?} is not in {rule:?}"));
            }
            ("minimum", Number(x)) if *x < rule.number() => fail(format!("{x} is low")),
            ("exclusiveMinimum", Number(x)) if *x <= rule.number() => fail(format!("{x} is low")),
            ("maximum", Number(x)) if *x > rule.number() => fail(format!("{x} is high")),
            ("minLength", Text(text)) if (text.len() as f64) < rule.number() => {
                fail("too short".into());
            }
            ("pattern", Text(text)) if rule.text() == "\\S" => {
                if text.trim().is_empty() {
                    fail("blank".into());
                }
            }
            ("pattern", Text(text)) => {
                let digits = match rule.text() {
                    "^[0-9a-f]{16}$" => {
                        text.len() == 16 && !text.contains(|c: char| c.is_ascii_uppercase())
                    }
                    "^([0-9a-fA-F]{40}|[0-9a-fA-F]{64})$" => matches!(text.len(), 40 | 64),
                    other => panic!("this test does not know the pattern {other:?}"),
                };
                if !digits || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
                    fail("not a hash".into());
                }
            }
            ("minItems", List(items)) if (items.len() as f64) < rule.number() => {
                fail("too few items".into());
            }
            ("uniqueItems", List(items)) => {
                if (1..items.len()).any(|i| items[..i].contains(&items[i])) {
                    fail("an item twice".into());
                }
            }
            ("required", Object(fields)) => {
                for name in rule.items() {
                    if !fields.contains_key(name.text()) {
                        fail(format!("no {name:?}"));
                    }
                }
            }
            ("oneOf", _) => {
                let fits = |rule: &&Value| part(rule).is_empty();
                if rule.items().iter().filter(fits).count() != 1 {
                    fail("not one of the kinds".into());
                }
            }
            ("allOf", _) => of_parts.extend(rule.items().iter().flat_map(part)),
            ("if", _) if part(rule).is_empty() => of_parts.extend(part(&rules["then"])),
            ("if" | "then", _) => {}
            ("properties" | "items", _) => {}
            (
                "const" | "enum" | "minimum" | "exclusiveMinimum" | "maximum" | "minLength"
                | "minItems" | "pattern" | "required",
                _,
            ) => {}
            (other, _) => panic!("this test does not know the rule {other:?}"),
        }
    }
    found.append(&mut of_parts);
    match (value, rules.get("properties"), rules.get("items")) {
        (Object(fields), Some(Object(known)), _) => {
            for (name, value) in fields {
                let at = format!("{at}/{name}");
                match known.get(name) {
                    Some(rule) => problems(value, rule, schema, &at, found),
                    None => found.push(format!("{at}{UNKNOWN}")),
                }
            }
        }
        (List(items), _, Some(rule)) => {
            for (i, item) in items.iter().enumerate() {
                problems(item, rule, schema, &format!("{at}/{i}"), found);
            }
        }
        _ => {}
    }
}

const UNKNOWN: &str = " is not in the schema";

fn sound_schema() -> Value {
    parse(include_str!("../docs/sound-catalog.schema.json")).unwrap()
}

/// What is wrong with a document of the `sfx` command.
fn sound_problems(document: &Value) -> Vec<String> {
    let schema = sound_schema();
    let mut found = Vec::new();
    problems(document, &schema, &schema, "", &mut found);
    found
}

fn sfx(dir: &Scratch, args: &[&str]) -> Value {
    let output = dir.run(&[&["sfx"], args, &["--json"]].concat(), 0);
    assert!(output.stderr.is_empty());
    let value = parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(sound_problems(&value), Vec::<String>::new(), "{args:?}");
    value
}

#[test]
fn a_catalog_without_sounds_matches_the_schema() {
    let empty = parse(&sound_catalog_json(&[])).unwrap();
    assert_eq!(sound_problems(&empty), [] as [String; 0]);
}

/// The object behind a path such as `sound/measured`.
fn field<'a>(value: &'a mut Value, path: &str) -> &'a mut BTreeMap<String, Value> {
    let steps = path.split('/').filter(|step| !step.is_empty());
    let end = steps.fold(value, |value, step| match value {
        Object(fields) => fields.get_mut(step).unwrap(),
        List(items) => &mut items[step.parse::<usize>().unwrap()],
        _ => panic!("no {step}"),
    });
    match end {
        Object(fields) => fields,
        _ => panic!("{path} is no object"),
    }
}

#[test]
fn the_schema_of_the_sounds_finds_wrong_documents() {
    let dir = Scratch::new();
    let good = sfx(&dir, &["inspect", "cloth_rustle"]);
    let text = |s: &str| Some(Text(s.into()));
    for (path, name, value) in [
        ("", "schema_version", Some(Number(2.0))),
        ("", "sample_rate_hz", None),
        ("", "type", text("sound_catalog")),
        ("", "path", text("")),
        ("sound", "category", text("")),
        ("sound", "category", Some(Null)),
        ("sound", "summary", text("")),
        ("sound", "tags", Some(List(vec![]))),
        (
            "sound",
            "layers",
            Some(List(vec![Text("a".into()), Text("a".into())])),
        ),
        ("sound", "extra", Some(Null)),
        ("sound/settings", "strength", Some(Number(0.0))),
        ("sound/settings", "seed", Some(Number(0.5))),
        ("sound/settings", "size", Some(Number(4.5))),
        ("sound/parameters/0", "max", None),
        ("sound/parameters/0", "default", text("0.7")),
        ("sound/parameters/0", "name", Some(Null)),
        ("sound/parameters/0", "unit", Some(Number(1.0))),
        // Without `choices`.
        ("sound/parameters/0", "kind", text("choice")),
        ("sound/settings", "scene", Some(Number(1.0))),
        ("sound/measured", "frames", Some(Number(0.0))),
        ("sound/measured", "peak_s", text("0.1")),
        ("sound/measured", "true_peak_dbtp", None),
        ("sound/measured", "energy_below_200_hz", Some(Number(1.1))),
    ] {
        let mut bad = good.clone();
        let fields = field(&mut bad, path);
        match value {
            Some(value) => fields.insert(name.into(), value),
            None => fields.remove(name),
        };
        assert!(!sound_problems(&bad).is_empty(), "{path}/{name}");
    }
}

/// Later releases may add such values without a new version.
#[test]
fn new_values_match_the_schema_of_the_sounds() {
    let dir = Scratch::new();
    let good = sfx(&dir, &["inspect", "legacy", "--duration", "0.3"]);
    let text = |s: &str| Text(s.into());
    for (path, name, value) in [
        ("sound", "category", text("machine")),
        ("sound/parameters/0", "name", text("distance")),
        ("sound/parameters/0", "unit", text("Hz")),
        ("sound/settings", "scene", text("harbour")),
    ] {
        let mut new = good.clone();
        assert!(field(&mut new, path).insert(name.into(), value).is_some());
        assert_eq!(sound_problems(&new), [] as [String; 0], "{path}/{name}");
    }
    // A new kind has neither a range nor choices.
    let mut new = good.clone();
    let parameter = field(&mut new, "sound/parameters/0");
    parameter.retain(|name, _| ["name", "description", "unit"].contains(&name.as_str()));
    parameter.insert("kind".into(), text("switch"));
    parameter.insert("default".into(), Bool(true));
    assert_eq!(sound_problems(&new), [] as [String; 0]);
}

/// The schema accepts any text in these fields, so this finds a value that it does not list, and
/// one that it lists without need.
#[test]
fn the_schema_lists_the_values_of_the_catalog() {
    // The measurements do not matter here, so one sound lends them to all.
    let measured = SoundEntry::from_id("impact_stone").unwrap().sound.measure();
    let measured = measured.unwrap();
    let reports = SoundEntry::all().iter();
    let reports: Vec<_> = reports
        .map(|entry| SoundReport::new(entry.sound, measured))
        .collect();
    let catalog = parse(&sound_catalog_json(&reports)).unwrap();
    assert_eq!(sound_problems(&catalog), [] as [String; 0]);

    let mut used = BTreeMap::<_, BTreeSet<String>>::new();
    let mut add = |definition, name, value: &Value| {
        if *value != Null {
            let values = used.entry((definition, name)).or_default();
            values.insert(value.text().into());
        }
    };
    for sound in catalog["sounds"].items() {
        add("sound", "category", &sound["category"]);
        for parameter in sound["parameters"].items() {
            for name in ["name", "unit", "kind"] {
                add("parameter", name, &parameter[name]);
            }
            if parameter["name"].text() == "scene" {
                for scene in parameter["choices"].items() {
                    add("settings", "scene", scene);
                }
            }
        }
    }
    assert_eq!(used.len(), 5);
    let schema = sound_schema();
    for ((definition, name), values) in used {
        let rule = &schema["$defs"][definition]["properties"][name];
        let known = rule["description"].text().strip_prefix("Known values: ");
        let known = known.unwrap().split('.').next().unwrap();
        let known: BTreeSet<_> = known.split(", ").map(String::from).collect();
        assert_eq!(values, known, "{definition} {name}");
    }
}

/// The samples of a 24-bit stereo file as `measure_loudness` takes them.
fn samples_of(wav: &[u8]) -> Vec<[f32; 2]> {
    let sample =
        |b: &[u8]| (f64::from(i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) / 8_388_607.0) as f32;
    let frames = wav[44..].chunks_exact(6);
    frames.map(|b| [sample(&b[..3]), sample(&b[3..])]).collect()
}

#[test]
// Only compared with a tolerance.
#[allow(clippy::disallowed_methods)]
fn the_listed_sounds_are_those_of_the_files() {
    let dir = Scratch::new();
    let list = sfx(&dir, &["list"]);
    assert_eq!(list["type"], Text("sound_catalog".into()));
    let ids: Vec<_> = list["sounds"]
        .items()
        .iter()
        .map(|s| s["id"].text())
        .collect();
    let wanted = [
        "impact_stone",
        "impact_wood",
        "impact_metal",
        "impact_glass",
        "footstep_concrete",
        "footstep_limestone",
        "footstep_basalt",
        "footstep_snow",
        "water_drop",
        "water_splash",
        "cloth_rustle",
        "legacy",
        "balanced",
        "asmr-snow",
        "asmr-surf",
    ];
    assert_eq!(ids, wanted);
    for listed in list["sounds"].items() {
        let id = listed["id"].text();
        for parameter in listed["parameters"].items() {
            let name = parameter["name"].text();
            assert_eq!(
                listed["settings"][name], parameter["default"],
                "{id} {name}"
            );
        }
        assert_eq!(
            listed["settings"].names().len(),
            listed["parameters"].items().len()
        );
        // All three actions say the same.
        let file = format!("sounds/{id}.wav");
        let rendered = sfx(&dir, &["render", id, "--out", &file]);
        assert_eq!(rendered["type"], Text("sound".into()));
        assert_eq!(rendered["path"], Text(file.clone()));
        assert_eq!(&rendered["sound"], listed, "{id}");
        let wav = fs::read(dir.0.join(&file)).unwrap();
        if listed["category"].text() == "ambience" {
            // The defaults of `audio` as well.
            dir.run(&["audio", "--profile", id, "--out", "audio.wav"], 0);
            assert!(wav == fs::read(dir.0.join("audio.wav")).unwrap(), "{id}");
        } else {
            assert_eq!(&sfx(&dir, &["inspect", id])["sound"], listed, "{id}");
        }

        let samples = samples_of(&wav);
        let measured = &listed["measured"];
        assert_eq!(measured["frames"].number(), samples.len() as f64);
        let near = |name: &str, wanted: Option<f64>, tolerance: f64| match wanted {
            None => assert_eq!(measured[name], Null, "{id} {name}"),
            Some(wanted) => {
                let found = measured[name].number();
                assert!(
                    (found - wanted).abs() <= tolerance,
                    "{id} {name}: {found} {wanted}"
                );
            }
        };
        // Half of the last digit, and a little for the rounding to f32.
        let loudness = measure_loudness(&samples).unwrap();
        near("true_peak_dbtp", loudness.true_peak_dbtp, 6e-4);
        near("integrated_lufs", loudness.integrated_lufs, 6e-4);
        near("max_short_term_lufs", loudness.max_short_term_lufs, 6e-4);
        near("max_momentary_lufs", loudness.max_momentary_lufs, 6e-4);
        near("max_brief_lufs", loudness.max_brief_lufs, 6e-4);
        near("duration_s", Some(samples.len() as f64 / 48_000.0), 6e-7);
        let levels = samples.iter().map(|[l, r]| l.abs().max(r.abs()));
        let peak = levels.clone().fold(0.0, f32::max);
        near(
            "sample_peak_dbfs",
            Some(20.0 * f64::from(peak).log10()),
            6e-4,
        );
        let at = levels.clone().position(|level| level == peak).unwrap();
        near("peak_s", Some(at as f64 / 48_000.0), 6e-7);
    }
}

#[test]
fn the_settings_of_a_sound_reach_its_json_and_its_file() {
    let dir = Scratch::new();
    let settings = [
        "--strength",
        "0.3",
        "--size",
        "2",
        "--seed",
        "5",
        "--wetness",
        "1",
    ];
    let args = [&["render", "footstep_basalt"], &settings[..]].concat();
    let wet = sfx(&dir, &args);
    let found = &wet["sound"]["settings"];
    assert_eq!(found.names(), ["seed", "size", "strength", "wetness"]);
    for pair in settings.chunks(2) {
        let wanted: f64 = pair[1].parse().unwrap();
        assert_eq!(found[&pair[0][2..]], Number(wanted));
    }
    // The defaults in `parameters` stay, and the file has the usual name.
    assert_eq!(wet["path"], Text("out/footstep_basalt.wav".into()));
    let dry = sfx(&dir, &["inspect", "footstep_basalt"]);
    assert!(!dry.names().contains(&"path"));
    assert_eq!(dry["sound"]["parameters"], wet["sound"]["parameters"]);
    assert_ne!(dry["sound"]["measured"], wet["sound"]["measured"]);
    let wav = fs::read(dir.0.join("out/footstep_basalt.wav")).unwrap();
    let frames = wet["sound"]["measured"]["frames"].number() as usize;
    assert_eq!(wav.len(), 44 + 6 * frames);

    let args = ["inspect", "legacy", "--scene", "shore", "--duration", "0.3"];
    let surf = sfx(&dir, &args);
    let found = &surf["sound"];
    assert_eq!(found["settings"]["scene"], Text("snow_shore_macro".into()));
    assert_eq!(found["measured"]["frames"], Number(14_400.0));
    assert_eq!(found["measured"]["integrated_lufs"], Null);
    // Nothing but the one file.
    assert_eq!(fs::read_dir(dir.0.join("out")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
}

/// The report of one adapter, which the documentation links to. It was written by
/// `parity report`, so these tests need no GPU.
const RECORDED: &str = include_str!("../docs/parity-reports/apple-m3-pro-metal.json");

/// What is wrong with a file of `parity report`.
fn parity_problems(report: &Value) -> Vec<String> {
    let schema = parse(include_str!("../docs/parity-report.schema.json")).unwrap();
    let mut found = Vec::new();
    problems(report, &schema, &schema, "", &mut found);
    found
}

#[test]
fn the_recorded_parity_report_matches_its_schema() {
    let good = parse(RECORDED).unwrap();
    assert_eq!(parity_problems(&good), [] as [String; 0]);
    let hashes = good["particles"]["cpu"]["step_hashes"].items();
    assert_eq!(hashes.len(), 20);

    // An adapter that rounds unlike the CPU, and a build that knows nothing about itself.
    let mut other = good.clone();
    for (path, name) in [
        ("particles", "gpu_native"),
        ("generator", "git_commit"),
        ("generator", "git_dirty"),
        ("", "os_version"),
        ("images/scenes/0/beauty", "psnr_db"),
        ("images/scenes/1", "beauty"),
        ("images/scenes/1", "clay"),
    ] {
        field(&mut other, path).insert(name.into(), Null).unwrap();
    }
    assert_eq!(parity_problems(&other), [] as [String; 0]);
}

#[test]
fn the_schema_of_parity_reports_finds_wrong_documents() {
    let good = parse(RECORDED).unwrap();
    let text = |s: &str| Some(Text(s.into()));
    for (path, name, value) in [
        ("", "schema", text("symplect3d.render_proof")),
        ("", "schema_version", Some(Number(2.0))),
        ("", "pass", None),
        // Fields that would tell who made the report.
        ("", "host", text("name")),
        ("generator", "user", text("name")),
        ("adapter", "path", text("name")),
        ("generator", "git_commit", Some(Number(1.0))),
        ("generator", "git_commit", text("unknown")),
        ("generator", "version", text("   ")),
        ("particles", "workload", text("   ")),
        ("adapter", "software", Some(Null)),
        ("particles", "comparison", text("threshold")),
        ("particles", "initial_hash", text("3357987308E37974")),
        ("particles/cpu", "step_hashes", Some(List(vec![]))),
        ("particles/cpu", "one_launch_hash", text("bc81b0a0")),
        ("particles/gpu_native", "equal", None),
        (
            "particles/gpu_exact",
            "first_different_step",
            Some(Number(0.0)),
        ),
        ("images", "comparison", text("bit_exact")),
        ("images", "scenes", Some(List(vec![]))),
        ("images/scenes/1/clay", "ssim", Some(Number(1.5))),
        ("images/scenes/1/clay", "ssim", Some(Number(-1.5))),
        ("images/scenes/1/clay", "ssim", Some(Null)),
        ("images/scenes/1/clay", "psnr_db", Some(Number(-1.0))),
        ("images/scenes/1/clay", "outlier_pct", Some(Number(-1.0))),
        ("images/scenes/1/clay", "outlier_pct", Some(Null)),
        ("images/scenes/1", "clay", text("equal")),
        ("images/limits", "min_ssim", Some(Number(1.5))),
        ("images/limits", "min_psnr_db", Some(Number(-1.0))),
        ("images/scenes/1", "depth_mismatch_px", Some(Number(0.5))),
    ] {
        let mut bad = good.clone();
        let fields = field(&mut bad, path);
        match value {
            Some(value) => fields.insert(name.into(), value),
            None => fields.remove(name),
        };
        assert!(!parity_problems(&bad).is_empty(), "{path}/{name}");
    }
}

/// The fifth and the last state of the recorded simulation.
const STATE_5: &str = "c1f15df969f0ea44";
const STATE_20: &str = "bc81b0a03c94d436";

#[test]
fn compare_finds_the_first_step_that_differs() {
    let dir = Scratch::new();
    let write = |name: &str, text: &str| fs::write(dir.0.join(name), text).unwrap();
    let compare = ["parity", "compare", "a.json", "b.json"];
    write("a.json", RECORDED);
    // The system and the adapter may differ.
    let other = RECORDED
        .replace("Apple M3 Pro", "Another GPU")
        .replace("\"metal\"", "\"vulkan\"")
        .replace("\"macos\"", "\"linux\"");
    write("b.json", &other);
    let output = dir.run(&compare, 0);
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Another GPU (vulkan, hardware)"), "{text}");
    for name in ["CPU   ", "NATIVE", "EXACT "] {
        let line = format!("  {name}    the same in all 20 steps\n");
        assert!(text.contains(&line), "{text}");
    }
    assert!(
        text.ends_with("SAME particle states (CPU, NATIVE, EXACT)\n"),
        "{text}"
    );

    // One bit of a hash, on the CPU and the GPU alike, so that the file itself stays valid.
    assert_eq!(other.matches(STATE_5).count(), 3);
    write("b.json", &other.replace(STATE_5, "c1f15df969f0ea45"));
    let (code, message) = fail(&dir, &compare, 1);
    assert_eq!(code, "parity_differs");
    assert_eq!(message, "the particle states differ from step 5 (CPU)");

    // Only on the GPU with its own floats, which the file has to say itself.
    let (before, after) = other.split_once("\"gpu_native\"").unwrap();
    let (native, after) = after.split_once("\"gpu_exact\"").unwrap();
    let native = native
        .replace(STATE_5, "c1f15df969f0ea45")
        .replace("\"equal\": true", "\"equal\": false")
        .replace("step\": null", "step\": 5");
    // The passes of the particles and of the whole report.
    let (exact, end) = after.split_once("\"pass\": true").unwrap();
    let (images, end) = end.rsplit_once("\"pass\": true").unwrap();
    write(
        "b.json",
        &format!(
            "{before}\"gpu_native\"{native}\"gpu_exact\"{exact}\"pass\": false{images}\"pass\": false{end}"
        ),
    );
    let (code, message) = fail(&dir, &compare, 1);
    assert_eq!(code, "parity_differs", "{message}");
    assert_eq!(message, "the particle states differ from step 5 (NATIVE)");
}

#[test]
fn compare_does_not_judge_reports_of_different_conditions() {
    let dir = Scratch::new();
    let write = |name: &str, text: &str| fs::write(dir.0.join(name), text).unwrap();
    let compare = ["parity", "compare", "a.json", "b.json"];
    write("a.json", RECORDED);
    let recorded = parse(RECORDED).unwrap();
    let commit = recorded["generator"]["git_commit"].text();
    let version = format!("\"version\": {:?}", recorded["generator"]["version"].text());
    for (from, to, why) in [
        (version.as_str(), "\"version\": \"0.0.1\"", "versions "),
        // The states on the CPU differ below, so the code does.
        (
            commit,
            "0123456789012345678901234567890123456789",
            "commits ",
        ),
        (
            "\"particles\": 20000",
            "\"particles\": 10000",
            "particle counts 20000 and 10000",
        ),
        ("\"samples\": 1", "\"samples\": 4", "pictures 640x360 1 spp"),
        (
            "\"git_dirty\": false",
            "\"git_dirty\": true",
            "the second report is from a build",
        ),
        (
            "\"git_dirty\": false",
            "\"git_dirty\": null",
            "the second report is from a build",
        ),
    ] {
        // Different states do not matter either.
        let other = RECORDED.replace(STATE_5, STATE_20);
        assert!(other.contains(from), "{from}");
        write("b.json", &other.replace(from, to));
        let (code, message) = fail(&dir, &compare, 1);
        assert_eq!(code, "not_comparable", "{message}");
        let start = format!("the reports are not comparable: {why}");
        assert!(message.starts_with(&start), "{message}");
        let output = dir.run(&compare, 1);
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(
            !text.contains("SAME") && !text.contains("the same"),
            "{text}"
        );
        assert!(!text.contains("    differ "), "{text}");
    }
}

/// A change of other code keeps the states on the CPU. So the recorded report stays useful
/// for later commits of its version.
#[test]
fn compare_takes_other_commits_with_the_same_states_on_the_cpu() {
    let dir = Scratch::new();
    let recorded = parse(RECORDED).unwrap();
    let commit = recorded["generator"]["git_commit"].text();
    let other = RECORDED.replace(commit, "0123456789012345678901234567890123456789");
    fs::write(dir.0.join("a.json"), RECORDED).unwrap();
    fs::write(dir.0.join("b.json"), other).unwrap();
    let output = dir.run(&["parity", "compare", "a.json", "b.json"], 0);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("note  the commits differ, but"), "{text}");
    assert!(text.contains("\nSAME particle states"), "{text}");
}

/// Otherwise a file could tell the result of its own comparison.
#[cfg(unix)]
#[test]
fn names_of_files_cannot_add_lines_to_the_output() {
    let dir = Scratch::new();
    let forged = "SAME particle states (CPU, NATIVE, EXACT)";
    for (mark, shown) in [
        ("\n", "\\n"),
        ("\r", "\\r"),
        ("\u{1b}[2K", "\\u{1b}[2K"),
        ("\u{202e}", "\\u{202e}"),
        ("\u{2028}", "\\u{2028}"),
        ("\u{2029}", "\\u{2029}"),
    ] {
        let name = format!("b{mark}{forged}{mark}");
        let path = dir.0.join(&name);
        let compare = ["parity", "compare", "a.json", &name];
        let shown = format!("b{shown}{forged}{shown}");
        fs::write(dir.0.join("a.json"), RECORDED).unwrap();

        // Missing, no regular file, no report, and a report with other states.
        let mut outputs = vec![dir.run(&compare, 1)];
        fs::create_dir(&path).unwrap();
        outputs.push(dir.run(&compare, 1));
        fs::remove_dir(&path).unwrap();
        for text in ["{}".into(), RECORDED.replace(STATE_5, STATE_20)] {
            fs::write(&path, text).unwrap();
            outputs.push(dir.run(&compare, 1));
        }
        for output in outputs {
            let text = [output.stdout, output.stderr].concat();
            let text = String::from_utf8(text).unwrap();
            assert!(text.contains(&shown), "{text}");
            assert!(!text.contains(&name), "{text:?}");
            assert!(!text.lines().any(|line| line.starts_with("SAME")), "{text}");
        }
    }
}

#[test]
fn compare_refuses_files_that_are_no_reports() {
    let dir = Scratch::new();
    let write = |name: &str, text: &str| fs::write(dir.0.join(name), text).unwrap();
    let compare = ["parity", "compare", "a.json", "b.json"];
    write("a.json", RECORDED);
    let (code, message) = fail(&dir, &compare, 1);
    assert_eq!(code, "io_error");
    assert!(message.starts_with("cannot read b.json: "), "{message}");
    for (text, why) in [
        (String::new(), ""),
        ("{}".into(), "schema"),
        (
            RECORDED.replace("parity_report\"", "render_proof\""),
            "schema must be \"symplect3d.parity_report\"",
        ),
        (
            RECORDED.replace("\"schema_version\": 1", "\"schema_version\": 2"),
            "this release reads schema_version 1, not 2",
        ),
        (
            RECORDED.replacen(STATE_5, STATE_20, 1),
            "the result of gpu_native does not match its hashes",
        ),
        (
            RECORDED.replace("Apple M3 Pro", "\\u001b[2JApple"),
            "a text has a control character",
        ),
        // No picture is like that.
        (
            RECORDED.replace("0.00043", "-1"),
            "outlier_pct is out of range",
        ),
        (
            RECORDED.replace("\"max_channel_diff\": 51", "\"max_channel_diff\": 0"),
            "the numbers of beauty contradict each other",
        ),
        (" ".repeat(2 << 20), ""),
    ] {
        write("b.json", &text);
        let (code, message) = fail(&dir, &compare, 1);
        assert_eq!(code, "invalid_report", "{message}");
        let start = "invalid parity report: ";
        assert!(
            message.starts_with(start) && message.contains("b.json"),
            "{message}"
        );
        assert!(message.contains(why), "{message}");
    }
}

/// The recorded report only shows the schema of one adapter.
#[cfg(feature = "wgpu")]
#[test]
fn the_parity_report_of_this_gpu_matches_the_schema() {
    if symplect3d::gpu::Gpu::list().is_empty() {
        let required = std::env::var("SYMPLECT3D_REQUIRE_GPU").as_deref() == Ok("1");
        assert!(!required, "no GPU adapter found");
        eprintln!("skipped: no GPU adapter");
        return;
    }
    let dir = Scratch::new();
    let path = dir.0.join("private").join("report.json");
    let args = ["parity", "report", "--gpu-allow-software", "--json"];
    let output = dir.command(&args).arg(&path).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let report = dir.read("private/report.json");
    assert_eq!(parity_problems(&report), [] as [String; 0]);
    assert_eq!(report["pass"], Bool(true));
    assert_eq!(
        report["particles"]["cpu"]["one_launch_hash"],
        Text(STATE_20.into())
    );
    // The command says at once if `parity compare` is not going to take the report.
    let stdout = String::from_utf8(output.stdout).unwrap();
    let usable = report["generator"]["git_dirty"] == Bool(false);
    let note = "parity compare will not accept this report";
    assert_eq!(stdout.contains(note), !usable, "{stdout}");
    // A build from a downloaded archive knows neither its commit nor whether it has changes.
    let reason = if report["generator"]["git_commit"] == Null {
        "the second report has no commit"
    } else {
        "the second report is from a build that may have uncommitted changes"
    };
    fs::write(dir.0.join("recorded.json"), RECORDED).unwrap();
    // The recorded report stays at its version, which a later one cannot be compared with.
    let same_version =
        report["generator"]["version"] == parse(RECORDED).unwrap()["generator"]["version"];
    for (first, comparable) in [
        ("private/report.json", true),
        ("recorded.json", same_version),
    ] {
        let compare = ["parity", "compare", first, "private/report.json"];
        let output = dir.command(&compare).output().unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(
            output.status.success(),
            usable && comparable,
            "{first}: {stderr}"
        );
        if !comparable {
            assert!(stderr.contains("not comparable: versions"), "{stderr}");
        }
        if !usable {
            assert!(stderr.contains(reason), "{stderr}");
        }
    }
}
