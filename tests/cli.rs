use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use symplect3d::render::ImageBuffer;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        // Coarse clocks give parallel tests the same stamp.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("symplect3d-{}-{stamp}-{id}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_symplect3d"));
        command
            .current_dir(&self.0)
            .env("RAYON_NUM_THREADS", "2")
            .args(args);
        command
    }

    fn run(&self, args: &[&str], code: i32) -> Output {
        let output = self.command(args).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
        assert!(!stderr.contains("panicked"), "{stderr}");
        if code != 0 {
            assert!(stderr.starts_with("symplect3d:"), "{stderr}");
        }
        output
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn help_version_info_and_scene_list() {
    let dir = Scratch::new();
    for (args, text) in [
        (vec!["render", "--help"], "timeline"),
        (vec!["audio", "-h"], "--duration"),
        (vec!["render", "--scene", "pole", "--help"], "EXIT CODES"),
        (vec!["--help"], "--region <X,Y,W,H>"),
        (vec!["--help"], "--shutter <degrees>"),
        (vec!["--help"], "--threads <n>"),
        (vec!["benchmark", "-h"], "--estimate <W,H,SPP>"),
        (vec!["autotune", "--json", "x", "--help"], "--errors json"),
        (vec!["--version"], env!("CARGO_PKG_VERSION")),
        (vec!["info"], "CUDA required  : false"),
        (vec!["info"], "GPU adapters   : "),
        (vec!["list-scenes"], "snow_shore_macro"),
        (vec!["--help"], "symplect3d sfx list [--json]"),
        (vec!["--help"], "symplect3d sfx inspect <id> [OPTIONS]"),
        (vec!["--help"], "symplect3d sfx render <id> [OPTIONS]"),
        (vec!["sfx", "--help"], "--wetness <w>"),
        (vec!["--help"], "symplect3d parity report [OPTIONS]"),
        (
            vec!["parity", "compare", "--help"],
            "symplect3d parity compare <a.json> <b.json>",
        ),
    ] {
        let result = dir.run(&args, 0);
        assert!(String::from_utf8_lossy(&result.stdout).contains(text));
    }
}

#[test]
fn invalid_arguments_fail_before_any_files_are_written() {
    let dir = Scratch::new();
    for flag in ["--width", "--height", "--fps", "--frames", "--samples"] {
        for value in ["0", "-1", "oops", "4294967296"] {
            let output = dir.run(&["render", flag, value], 2);
            let name = flag.trim_start_matches('-');
            assert!(String::from_utf8_lossy(&output.stderr).contains(name));
        }
    }
    for args in [
        vec!["render", "--width", "4294967295", "--height", "4294967295"],
        vec!["render", "--width", "32768", "--height", "32768"],
        vec!["render", "--samples", "4294967295"],
        vec!["render", "--frame", "4294967295", "--frames", "2"],
        vec!["render", "--pass", "timeline", "--frame", "900"],
        vec!["render", "--pass", "timeline", "--fps", "4294967295"],
        vec!["render", "--pass", "bad"],
        vec!["render", "--scene", "bad"],
        vec!["render", "--unknown", "test"],
        vec!["render", "--out", "--fps", "4"],
        vec!["render", "--qa-json", "out/beauty_0000.png"],
        vec!["audio", "--duration"],
        vec!["audio", "--scene", "bad"],
        vec!["info", "--unknown"],
        vec!["unknown"],
    ] {
        dir.run(&args, 2);
    }
    for value in ["0", "-0.1", "NaN", "inf", "-inf", "1e20", "oops", "1e-10"] {
        dir.run(&["audio", "--duration", value], 2);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn timeline_matches_standalone_frames_at_all_four_cuts_and_keeps_each_report() {
    let dir = Scratch::new();
    for (fps, boundary, enters_clay) in [
        (30, 240, true),
        (30, 390, false),
        (24, 504, true),
        (24, 600, false),
    ] {
        let first = boundary - 1;
        for pass in ["both", "timeline"] {
            dir.run(
                &[
                    "render",
                    "--pass",
                    pass,
                    "--width",
                    "8",
                    "--height",
                    "4",
                    "--fps",
                    &fps.to_string(),
                    "--frame",
                    &first.to_string(),
                    "--frames",
                    "2",
                    "--out",
                    pass,
                    "--qa-json",
                    &format!("{pass}/reports/qa.json"),
                ],
                0,
            );
        }
        for frame in [first, boundary] {
            let beauty = dir.read(&format!("both/beauty_{frame:04}.png"));
            let clay = dir.read(&format!("both/clay_{frame:04}.png"));
            let selected = dir.read(&format!("timeline/timeline_{frame:04}.png"));
            assert_ne!(beauty, clay);
            let is_clay = (frame == boundary) == enters_clay;
            assert_eq!(selected, if is_clay { clay } else { beauty });
            let report = dir.read(&format!("timeline/reports/qa_{frame:04}.json"));
            assert_eq!(
                report,
                dir.read(&format!("both/reports/qa_{frame:04}.json"))
            );
            assert!(String::from_utf8(report)
                .unwrap()
                .contains(&format!("\"frame\": {frame},")));
        }
    }
    assert_eq!(fs::read_dir(dir.0.join("timeline")).unwrap().count(), 9);
}

#[test]
fn render_modes_handle_multisampling_and_the_last_u32_frame() {
    let dir = Scratch::new();
    for pass in ["beauty", "clay", "split"] {
        dir.run(
            &[
                "render",
                "--scene",
                "shore",
                "--width",
                "5",
                "--height",
                "3",
                "--frame",
                "4294967295",
                "--fps",
                "1",
                "--samples",
                "7",
                "--pass",
                pass,
                "--out",
                "images",
                "--qa-json",
                "report.json",
            ],
            0,
        );
        let image = dir.read(&format!("images/{pass}_4294967295.png"));
        assert_eq!(&image[..8], b"\x89PNG\r\n\x1a\n");
    }
    assert_eq!(fs::read_dir(dir.0.join("images")).unwrap().count(), 3);
    assert!(String::from_utf8(dir.read("report.json"))
        .unwrap()
        .contains("\"pass\": true"));
}

#[test]
fn short_audio_has_exact_length_and_io_errors_are_reported() {
    let dir = Scratch::new();
    dir.run(
        &[
            "audio",
            "--scene",
            "shore",
            "--duration",
            "0.01",
            "--out",
            "surf.wav",
        ],
        0,
    );
    assert_eq!(dir.read("surf.wav").len(), 44 + 480 * 6);
    dir.run(&["render", "--out", "surf.wav"], 1);
    dir.run(&["audio", "--out", "surf.wav/child.wav"], 1);
}

#[test]
fn a_reader_closing_stdout_does_not_stop_the_render() {
    let dir = Scratch::new();
    let mut child = dir
        .command(&["render", "--width", "8", "--height", "4", "--frames", "4"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && stderr.is_empty(), "{stderr}");
    assert_eq!(fs::read_dir(dir.0.join("out")).unwrap().count(), 8);
}

#[test]
fn failed_png_write_does_not_publish_a_success_report() {
    let dir = Scratch::new();
    fs::create_dir_all(dir.0.join("out/beauty_0000.png")).unwrap();
    dir.run(
        &[
            "render",
            "--width",
            "2",
            "--height",
            "1",
            "--qa-json",
            "report.json",
        ],
        1,
    );
    assert!(!dir.0.join("report.json").exists());
}

#[test]
fn an_encoded_png_holds_the_bytes_of_save_png() {
    let dir = Scratch::new();
    let mut image = ImageBuffer::new(31, 7);
    for (i, value) in image.rgb.iter_mut().enumerate() {
        *value = (i * 37 % 251) as u8;
    }
    let encoded = image.encode_png().unwrap();
    fs::write(dir.0.join("saved"), b"old").unwrap();
    encoded.save(dir.0.join("encoded")).unwrap();
    image.save_png(dir.0.join("saved")).unwrap();
    assert_eq!(dir.read("encoded"), dir.read("saved"));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);

    let bytes = dir.read("encoded");
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (31, 7));
    assert_eq!(info.color_type, png::ColorType::Rgb);
    assert_eq!(pixels, image.rgb);

    image.rgb.pop();
    let error = image.encode_png().unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(image.save_png(dir.0.join("saved")).is_err());
    assert_eq!(dir.read("saved"), bytes);
}

#[test]
fn every_pass_writes_the_same_files_and_lines_at_any_thread_count() {
    let results = ["1", "4"].map(|threads| {
        let dir = Scratch::new();
        let mut lines = String::new();
        for pass in ["beauty", "clay", "both", "split", "timeline"] {
            let line = format!(
                "render --pass {pass} --width 24 --height 16 --frame 239 --frames 2 \
                 --out {pass} --qa-json {pass}/qa.json"
            );
            let mut command = dir.command(&line.split_whitespace().collect::<Vec<_>>());
            let output = command.env("RAYON_NUM_THREADS", threads).output().unwrap();
            assert!(output.status.success());
            for line in String::from_utf8(output.stdout).unwrap().lines() {
                // All but the time.
                let (before, rest) = line.split_once(" in ").unwrap();
                let after = rest.split_once(" ms").unwrap().1;
                lines += &format!("{before}{after}\n");
            }
        }
        let mut files = Vec::new();
        for pass in fs::read_dir(&dir.0).unwrap() {
            for file in fs::read_dir(pass.unwrap().path()).unwrap() {
                let path = file.unwrap().path();
                let name = path.strip_prefix(&dir.0).unwrap().to_owned();
                files.push((name, fs::read(path).unwrap()));
            }
        }
        files.sort();
        (lines, files)
    });
    // 2 frames of 6 images and 5 reports.
    assert_eq!(results[0].1.len(), 22);
    assert!(results[0] == results[1]);
}

/// The message of the platform for writing a file over a directory.
fn write_over_directory(dir: &Path) -> String {
    fs::File::create(dir).unwrap_err().to_string()
}

#[test]
fn a_failed_write_names_the_frame_and_the_file() {
    let render = "render --width 24 --height 16 --frames 2 --out case --qa-json case/qa.json";
    let render: Vec<_> = render.split(' ').collect();
    let good = Scratch::new();
    good.run(&render, 0);
    let outputs = ["beauty", "clay", "qa"].map(|kind| {
        let extension = if kind == "qa" { "json" } else { "png" };
        move |frame: u32| format!("{kind}_{frame:04}.{extension}")
    });
    for (written_before, blocked) in outputs.iter().enumerate() {
        let dir = Scratch::new();
        let path = Path::new("case").join(blocked(1));
        fs::create_dir_all(dir.0.join(&path)).unwrap();
        let output = dir.run(&render, 1);
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            format!(
                "symplect3d: frame 0001: cannot write {}: {}\n",
                path.display(),
                write_over_directory(&dir.0.join(&path))
            )
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.lines().count(), 1, "{stdout}");
        assert!(stdout.contains("frame 0000"), "{stdout}");
        // The first frame and the earlier files of the second one, and nothing else.
        let mut expected: Vec<_> = outputs.iter().map(|name| name(0)).collect();
        expected.extend(outputs[..written_before].iter().map(|name| name(1)));
        for name in &expected {
            let name = format!("case/{name}");
            assert_eq!(dir.read(&name), good.read(&name), "{name}");
        }
        let count = fs::read_dir(dir.0.join("case")).unwrap().count();
        assert_eq!(count, expected.len() + 1, "{}", path.display());
    }
}

#[test]
fn a_failed_audio_write_or_directory_names_the_path() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join("wind.wav")).unwrap();
    let output = dir.run(&["audio", "--duration", "0.01", "--out", "wind.wav"], 1);
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        format!(
            "symplect3d: cannot write wind.wav: {}\n",
            write_over_directory(&dir.0.join("wind.wav"))
        )
    );
    fs::write(dir.0.join("file"), b"").unwrap();
    let output = dir.run(&["audio", "--out", "file/wind.wav"], 1);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let start = "symplect3d: cannot create the directory file: ";
    assert!(stderr.starts_with(start), "{stderr}");
    let output = dir.run(&["render", "--out", "file"], 1);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with(start), "{stderr}");
}

/// An access control list can allow writing a file and creating one beside it, but not
/// replacing it. That message names both files itself.
#[cfg(target_os = "macos")]
#[test]
fn a_refused_rename_is_named_once() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join("out")).unwrap();
    fs::write(dir.0.join("out/beauty_0000.png"), b"old").unwrap();
    let chmod = |args: &[&str]| {
        let mut command = Command::new("/bin/chmod");
        assert!(command
            .current_dir(&dir.0)
            .args(args)
            .status()
            .unwrap()
            .success());
    };
    chmod(&["+a", "everyone deny delete", "out/beauty_0000.png"]);
    chmod(&["+a", "everyone deny delete_child", "out"]);
    let line = "render --pass beauty --width 8 --height 4";
    let output = dir.command(&line.split(' ').collect::<Vec<_>>()).output();
    chmod(&["-N", "out", "out/beauty_0000.png"]);
    let output = output.unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    let start = "symplect3d: frame 0000: cannot replace out/beauty_0000.png (";
    assert!(stderr.starts_with(start), "{stderr}");
    assert!(!stderr.contains("cannot write"), "{stderr}");
    assert!(stderr.contains(".symplect3d-0.tmp"), "{stderr}");
    assert_eq!(dir.read("out/beauty_0000.png"), b"old");
}

/// A file size limit of zero stops every write like a full disk or a kill signal does.
#[cfg(unix)]
#[test]
fn stopped_writes_leave_no_partial_file() {
    let dir = Scratch::new();
    let names = ["beauty_0000.png", "clay_0000.png", "qa.json", "wind.wav"];
    let commands = |out: &str| {
        let render = "render --width 8 --height 4 --out DIR --qa-json DIR/qa.json";
        let audio = "audio --duration 0.01 --out DIR/wind.wav";
        [render, audio].map(|line| line.replace("DIR", out))
    };
    for line in commands("old") {
        dir.run(&line.split(' ').collect::<Vec<_>>(), 0);
    }
    let read_all = || names.map(|name| dir.read(&format!("old/{name}")));
    let before = read_all();
    // SIGXFSZ kills the process. If the shell ignores it, the write returns an error instead.
    for (signal, code) in [("", None), ("trap '' XFSZ; ", Some(1))] {
        for line in ["old", "new"].into_iter().flat_map(commands) {
            let output = Command::new("/bin/sh")
                .current_dir(&dir.0)
                .arg("-c")
                .arg(format!("{signal}ulimit -f 0; exec \"$0\" {line}"))
                .arg(env!("CARGO_BIN_EXE_symplect3d"))
                .output()
                .unwrap();
            assert_eq!(output.status.code(), code, "{line}");
        }
        assert!(read_all() == before);
        assert!(names
            .iter()
            .all(|name| !dir.0.join("new").join(name).exists()));
    }
}

/// Runs a small render whose report would end up in one of its images, and expects nothing
/// to be written.
#[cfg(unix)]
fn assert_shared_outputs_are_rejected(dir: &Scratch, frames: &str) {
    let snapshot = || {
        let mut files: Vec<_> = fs::read_dir(&dir.0)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| (path.clone(), fs::read(path).ok()))
            .collect();
        files.sort();
        files
    };
    let before = snapshot();
    let line = "render --pass beauty --width 8 --height 4 --out . --qa-json qa.json --frames";
    let mut args: Vec<_> = line.split(' ').collect();
    args.push(frames);
    let output = dir.run(&args, 2);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("same file"), "{stderr}");
    assert!(snapshot() == before);
}

#[cfg(unix)]
#[test]
fn outputs_that_share_a_file_are_rejected_before_rendering() {
    use std::os::unix::fs::symlink;
    // A symbolic link to an image, whether it exists yet or not.
    for (link, target, existing) in [
        ("qa.json", "beauty_0000.png", true),
        ("qa.json", "beauty_0000.png", false),
        ("beauty_0000.png", "qa.json", false),
    ] {
        let dir = Scratch::new();
        if existing {
            fs::write(dir.0.join(target), b"old").unwrap();
        }
        symlink(target, dir.0.join(link)).unwrap();
        assert_shared_outputs_are_rejected(&dir, "1");
    }
    // Hard links, between an image and a report and between two images of a sequence.
    for (first, second, frames) in [
        ("beauty_0000.png", "qa.json", "1"),
        ("beauty_0002.png", "qa_0001.json", "3"),
        ("beauty_0000.png", "beauty_0002.png", "3"),
    ] {
        let dir = Scratch::new();
        fs::write(dir.0.join(first), b"old").unwrap();
        fs::hard_link(dir.0.join(first), dir.0.join(second)).unwrap();
        assert_shared_outputs_are_rejected(&dir, frames);
    }
}

#[cfg(unix)]
#[test]
fn links_to_separate_files_and_devices_are_still_written() {
    use std::os::unix::fs::symlink;
    let dir = Scratch::new();
    symlink("image.png", dir.0.join("beauty_0000.png")).unwrap();
    for name in ["qa_0000.json", "qa_0001.json", "beauty_0001.png"] {
        symlink("/dev/null", dir.0.join(name)).unwrap();
    }
    let line = "render --pass beauty --width 8 --height 4 --frames 2 --out . --qa-json qa.json";
    dir.run(&line.split(' ').collect::<Vec<_>>(), 0);
    assert_eq!(&dir.read("image.png")[..4], b"\x89PNG");
}

/// Two links to names that a file system may or may not treat as one, such as the composed
/// and the decomposed form of a letter. Neither file exists yet.
#[cfg(unix)]
#[test]
fn an_image_is_never_replaced_by_a_report_under_another_spelling() {
    use std::os::unix::fs::symlink;
    for (image, report, linked) in [
        ("\u{30AC}", "\u{30AB}\u{3099}", true),
        ("caf\u{e9}", "cafe\u{301}", true),
        ("image", "IMAGE", true),
        ("beauty_0000.png", "BEAUTY_0000.png", false),
    ] {
        let dir = Scratch::new();
        fs::write(dir.0.join(image), b"probe").unwrap();
        let one_file = dir.0.join(report).exists();
        fs::remove_file(dir.0.join(image)).unwrap();
        if linked {
            symlink(image, dir.0.join("beauty_0000.png")).unwrap();
        }
        symlink(report, dir.0.join("qa.json")).unwrap();
        let line = "render --pass beauty --width 8 --height 4 --out . --qa-json qa.json";
        // The second run finds the files of the first one.
        for _ in 0..2 {
            let output = dir.run(
                &line.split(' ').collect::<Vec<_>>(),
                if one_file { 2 } else { 0 },
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert_eq!(stderr.contains("same file"), one_file, "{image}: {stderr}");
            assert!(!stderr.contains("cannot write"), "{image}: {stderr}");
            assert_eq!(&dir.read("beauty_0000.png")[..4], b"\x89PNG", "{image}");
        }
    }
}

/// An access control list can hide which file a link leads to, but still allow writing it.
#[cfg(target_os = "macos")]
#[test]
fn outputs_that_cannot_be_checked_are_not_written() {
    use std::os::unix::fs::symlink;
    // The attributes of an existing file, or of the directory that would hold a new one.
    for (denied, existing) in [("dest/both", true), ("dest", false)] {
        let dir = Scratch::new();
        fs::create_dir(dir.0.join("dest")).unwrap();
        if existing {
            fs::write(dir.0.join("dest/both"), b"old").unwrap();
        }
        for name in ["beauty_0000.png", "qa.json"] {
            symlink("dest/both", dir.0.join(name)).unwrap();
        }
        let chmod = |args: &[&str]| {
            let mut command = Command::new("/bin/chmod");
            command.current_dir(&dir.0).args(args).arg(denied);
            assert!(command.status().unwrap().success());
        };
        chmod(&["+a", "everyone deny readattr"]);
        let line = "render --pass beauty --width 8 --height 4 --out . --qa-json qa.json";
        let output = dir.command(&line.split(' ').collect::<Vec<_>>()).output();
        chmod(&["-N"]);
        let output = output.unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{denied}: {stderr}");
        assert!(stderr.contains("beauty_0000.png"), "{stderr}");
        if existing {
            assert_eq!(dir.read("dest/both"), b"old");
        } else {
            assert!(!dir.0.join("dest/both").exists());
        }
    }
}

#[cfg(unix)]
#[test]
fn a_report_can_go_to_standard_output() {
    let dir = Scratch::new();
    for path in ["/dev/stdout", "/dev/fd/1"] {
        let line = "render --pass beauty --width 8 --height 4 --out . --qa-json";
        let mut args: Vec<_> = line.split(' ').collect();
        args.push(path);
        let output = dir.run(&args, 0);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("\"pass\": true"), "{path}: {stdout}");
    }
}

#[cfg(windows)]
#[test]
fn a_report_can_be_discarded() {
    let dir = Scratch::new();
    let line = "render --pass beauty --width 8 --height 4 --out . --qa-json NUL";
    dir.run(&line.split(' ').collect::<Vec<_>>(), 0);
}

fn decode(bytes: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut reader = png::Decoder::new(bytes).read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut rgb).unwrap();
    (info.width as usize, info.height as usize, rgb)
}

#[test]
fn a_region_is_the_same_part_of_the_full_render() {
    let dir = Scratch::new();
    let line = "render --width 16 --height 9 --samples 4 --frame 7";
    let full: Vec<_> = line.split(' ').chain(["--out", "full"]).collect();
    dir.run(&full, 0);
    let part = line
        .split(' ')
        .chain(["--out", "part", "--region", "5,2,11,7"]);
    dir.run(&part.collect::<Vec<_>>(), 0);
    for name in ["beauty_0007.png", "clay_0007.png"] {
        let (width, _, full) = decode(&dir.read(&format!("full/{name}")));
        let (w, h, part) = decode(&dir.read(&format!("part/{name}")));
        assert_eq!((w, h), (11, 7));
        for (y, row) in part.chunks_exact(11 * 3).enumerate() {
            let start = ((y + 2) * width + 5) * 3;
            assert_eq!(row, &full[start..start + 11 * 3], "{name}, row {y}");
        }
    }
}

#[test]
fn invalid_regions_exit_with_2_and_write_nothing() {
    let dir = Scratch::new();
    for region in [
        "0,0,0,1",
        "0,0,1,0",
        "640,0,1,1",
        "0,360,1,1",
        "1,0,640,1",
        "4294967295,0,2,1",
        "0,0,1",
        "0,0,1,1,1",
        "0,0,1,x",
        "-1,0,1,1",
        "0, 0,1,1",
        "",
    ] {
        let args = ["render", "--region", region, "--qa-json", "r/qa.json"];
        dir.run(&args, 2);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn shutter_renders_both_scenes_and_is_no_blur_at_one_sample() {
    let dir = Scratch::new();
    for scene in ["pole", "shore"] {
        let line = "render --width 16 --height 9 --frame 100 --scene";
        for (out, more) in [
            ("sharp", &[][..]),
            ("one", &["--shutter", "180"]),
            ("four", &["--shutter", "360", "--samples", "4"]),
        ] {
            let out = format!("{scene}/{out}");
            let args = line.split(' ').chain([scene, "--out", &out]);
            dir.run(&args.chain(more.iter().copied()).collect::<Vec<_>>(), 0);
        }
        for name in ["beauty_0100.png", "clay_0100.png"] {
            let sharp = dir.read(&format!("{scene}/sharp/{name}"));
            assert_eq!(sharp, dir.read(&format!("{scene}/one/{name}")));
            assert!(dir.0.join(format!("{scene}/four/{name}")).exists());
        }
    }
}

#[test]
fn invalid_shutters_explain_themselves_and_write_nothing() {
    let dir = Scratch::new();
    for value in ["0", "7", "361", "720", "-180", "180.0", "oops"] {
        let output = dir.run(&["render", "--shutter", value], 2);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("divide 360"), "{value}: {stderr}");
    }
    // Frame or rate times samples and part no longer fits u32.
    for args in [
        "render --shutter 180 --frame 4294967295",
        "render --shutter 180 --frame 2147483647 --frames 2",
        "render --shutter 1 --fps 4294967295",
        "render --shutter 360 --samples 16 --frame 268435456 --qa-json r/qa.json",
    ] {
        dir.run(&args.split(' ').collect::<Vec<_>>(), 2);
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn motion_files_follow_the_frames_and_leave_the_pictures_alone() {
    let dir = Scratch::new();
    let render = |out: &str, more: &[&str]| {
        let mut args = vec![
            "render",
            "--scene",
            "shore",
            "--width",
            "64",
            "--height",
            "36",
            "--samples",
            "1",
            "--frames",
            "2",
            "--out",
            out,
        ];
        args.extend_from_slice(more);
        dir.run(&args, 0);
    };
    render("plain", &[]);
    render("moved", &["--motion", "flow/motion.flo"]);
    for frame in ["0000", "0001"] {
        let name = format!("beauty_{frame}.png");
        assert_eq!(
            dir.read(&format!("plain/{name}")),
            dir.read(&format!("moved/{name}"))
        );
        let flo = dir.read(&format!("flow/motion_{frame}.flo"));
        assert_eq!(flo.len(), 12 + 64 * 36 * 8);
        assert_eq!(&flo[..12], b"PIEH\x40\0\0\0\x24\0\0\0");
        for kind in ["mask", "ids"] {
            let png = dir.read(&format!("flow/motion_{frame}_{kind}.png"));
            assert!(png.starts_with(b"\x89PNG"));
        }
    }
}

#[test]
fn motion_of_a_region_has_its_size() {
    let dir = Scratch::new();
    dir.run(
        &[
            "render",
            "--scene",
            "shore",
            "--width",
            "64",
            "--height",
            "36",
            "--samples",
            "1",
            "--region",
            "8,4,16,8",
            "--motion",
            "a.flo",
        ],
        0,
    );
    let flo = dir.read("a.flo");
    assert_eq!(&flo[..12], b"PIEH\x10\0\0\0\x08\0\0\0");
    assert_eq!(flo.len(), 12 + 16 * 8 * 8);
}

#[test]
fn invalid_motion_requests_write_nothing() {
    let dir = Scratch::new();
    fs::create_dir(dir.0.join("folder.flo")).unwrap();
    for more in [
        vec!["--motion", "motion.png"],
        vec!["--motion", "folder.flo"],
        vec!["--motion", "a.flo", "--frame", "4294967295"],
        vec!["--motion", "a.flo", "--qa-json", "a.flo"],
        vec!["--motion"],
    ] {
        let mut args = vec![
            "render",
            "--width",
            "16",
            "--height",
            "16",
            "--samples",
            "1",
        ];
        args.extend(more);
        dir.run(&args, 2);
    }
    // The output directory may exist, as with other colliding paths, but holds nothing.
    for entry in fs::read_dir(&dir.0).unwrap() {
        let path = entry.unwrap().path();
        assert!(path.is_dir(), "{path:?}");
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }
}

#[test]
fn motion_options_add_files_and_keep_the_others() {
    let dir = Scratch::new();
    let render = |out: &str, more: &[&str]| {
        let flow = format!("{out}/motion.flo");
        let mut args = vec![
            "render", "--scene", "shore", "--width", "64", "--height", "36", "--frames", "2",
            "--out", out, "--motion", &flow,
        ];
        args.extend_from_slice(more);
        dir.run(&args, 0);
    };
    render("plain", &[]);
    render("more", &["--motion-backward", "--motion-masks"]);
    render(
        "all",
        &["--motion-masks", "--motion-background", "--motion-backward"],
    );
    let count = |out: &str| fs::read_dir(dir.0.join(out)).unwrap().count();
    // Beauty, Clay and three motion files per frame, then the backward flow with its mask
    // and two validity masks.
    assert_eq!(count("plain"), 2 * 5);
    assert_eq!(count("more"), 2 * 9);
    assert_eq!(count("all"), 2 * 9);
    for frame in ["0000", "0001"] {
        for kind in [".flo", "_mask.png", "_ids.png"] {
            let name = format!("motion_{frame}{kind}");
            let plain = dir.read(&format!("plain/{name}"));
            assert_eq!(plain, dir.read(&format!("more/{name}")), "{name}");
        }
        let back = dir.read(&format!("all/motion_{frame}_back.flo"));
        assert_eq!(back.len(), 12 + 64 * 36 * 8);
        for kind in ["back_mask", "validity", "back_validity"] {
            let png = dir.read(&format!("all/motion_{frame}_{kind}.png"));
            assert!(png.starts_with(b"\x89PNG"));
        }
        let name = format!("motion_{frame}.flo");
        assert_ne!(
            dir.read(&format!("plain/{name}")),
            dir.read(&format!("all/{name}"))
        );
    }
}

#[test]
fn motion_options_without_motion_or_over_a_report_write_nothing() {
    let dir = Scratch::new();
    for args in [
        "render --motion-background",
        "render --motion-backward",
        "render --motion-masks",
        "render --motion a.flo --motion-backward --qa-json a_back.flo",
        "render --motion a.flo --motion-masks --qa-json a_validity.png",
        "audio --motion-masks",
    ] {
        dir.run(&args.split(' ').collect::<Vec<_>>(), 2);
    }
    // As above, the output directory may exist but holds nothing.
    for entry in fs::read_dir(&dir.0).unwrap() {
        let path = entry.unwrap().path();
        assert!(path.is_dir(), "{path:?}");
        assert_eq!(fs::read_dir(path).unwrap().count(), 0);
    }
}

#[test]
fn the_audio_profile_is_legacy_unless_asked() {
    let dir = Scratch::new();
    let audio = |out: &str, more: &[&str]| {
        let mut args = vec![
            "audio",
            "--scene",
            "shore",
            "--duration",
            "0.5",
            "--out",
            out,
        ];
        args.extend_from_slice(more);
        dir.run(&args, 0);
        dir.read(out)
    };
    let default = audio("default.wav", &[]);
    assert_eq!(default, audio("legacy.wav", &["--profile", "legacy"]));
    let balanced = audio("balanced.wav", &["--profile", "balanced"]);
    assert_eq!(balanced.len(), default.len());
    assert_ne!(balanced, default);
    for more in [&["--profile", "flat"][..], &["--profile"]] {
        let mut args = vec!["audio", "--out", "none.wav"];
        args.extend_from_slice(more);
        dir.run(&args, 2);
    }
    assert!(!dir.0.join("none.wav").exists());
}

#[test]
fn the_close_places_are_profiles_without_a_scene() {
    let dir = Scratch::new();
    let audio = |profile: &str, out: &str| {
        let args = ["audio", "--profile", profile, "--duration", "0.5"];
        dir.run(&[&args[..], &["--out", out]].concat(), 0);
        dir.read(out)
    };
    let snow = audio("asmr-snow", "snow.wav");
    let surf = audio("asmr-surf", "surf.wav");
    assert_eq!(snow, audio("asmr-snow", "again.wav"));
    assert_eq!(snow.len(), 44 + 24_000 * 6);
    assert_eq!(surf.len(), snow.len());
    assert_ne!(snow, surf);
    // A scene would be ignored, so asking for both is an error.
    for profile in ["asmr-snow", "asmr-surf"] {
        for scene in ["shore", "sunset"] {
            let args = ["audio", "--scene", scene, "--profile", profile];
            dir.run(&[&args[..], &["--out", "none.wav"]].concat(), 2);
        }
    }
    dir.run(&["audio", "--profile", "asmr", "--out", "none.wav"], 2);
    assert!(!dir.0.join("none.wav").exists());
}

/// The message has to say what to do, and no directory may appear for a render that never ran.
#[cfg(not(feature = "wgpu"))]
#[test]
fn a_build_without_the_gpu_says_how_to_get_it() {
    let dir = Scratch::new();
    for args in [
        &["render", "--gpu"][..],
        &[
            "render",
            "--gpu",
            "--gpu-allow-software",
            "--out",
            "pictures",
        ],
        &["parity"],
        &[
            "parity",
            "--gpu-allow-software",
            "--json",
            "new/parity.json",
        ],
        &["parity", "report"],
        &["parity", "report", "--json", "new/report.json"],
    ] {
        let output = dir.run(args, 2);
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("--features wgpu"), "{args:?}: {message}");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn the_switch_for_software_adapters_needs_the_gpu() {
    let dir = Scratch::new();
    let output = dir.run(&["render", "--gpu-allow-software"], 2);
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("needs --gpu"), "{message}");
    dir.run(&["audio", "--gpu"], 2);
    dir.run(&["benchmark", "--gpu"], 2);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

/// An API without a driver on this system. With it in WGPU_BACKEND no adapter is left.
#[cfg(feature = "wgpu")]
const ABSENT: &str = if cfg!(target_os = "macos") {
    "dx12"
} else {
    "metal"
};

#[cfg(feature = "wgpu")]
#[test]
fn a_missing_gpu_is_an_error_and_never_a_render_on_the_cpu() {
    let dir = Scratch::new();
    for args in [&["render", "--gpu"][..], &["parity"], &["parity", "report"]] {
        let output = dir.command(args).env("WGPU_BACKEND", ABSENT).output();
        let output = output.unwrap();
        let message = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{message}");
        assert!(message.contains("no suitable GPU adapter"), "{message}");
        assert!(message.contains("WGPU_BACKEND"), "{message}");
        // The CPU is no replacement in a comparison with the GPU.
        let render = args[0] == "render";
        assert_eq!(message.contains("render on the CPU"), render, "{message}");
        assert_eq!(message.contains("symplect3d info"), !render, "{message}");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

/// The limits of the GPU renderer come before the device, the files and the render on the CPU.
/// With the check too late, the first command would trace 34.7 trillion samples on the CPU.
#[cfg(feature = "wgpu")]
#[test]
fn more_samples_than_the_gpu_takes_are_refused_before_anything_starts() {
    let dir = Scratch::new();
    for args in [
        &["parity", "--samples", "16777216", "--json", "new/a.json"][..],
        &["parity", "--samples", "4097", "--json", "new/a.json"],
        &["render", "--gpu", "--samples", "4097", "--out", "pictures"],
    ] {
        let output = dir.command(args).env("WGPU_BACKEND", ABSENT).output();
        let output = output.unwrap();
        let message = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {message}");
        assert!(message.contains("at most 4096 samples"), "{message}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

/// The names of the fields, each once.
#[cfg(feature = "wgpu")]
fn names(json: &str) -> std::collections::BTreeSet<&str> {
    json.lines()
        .filter_map(|line| line.trim().strip_prefix('"')?.split_once("\": "))
        .map(|(name, _)| name)
        .collect()
}

/// Nothing that names the user, the computer or a directory may reach a file that people
/// share. Exactly the known fields are in it, and `tests/cli_json.rs` checks those of the
/// recorded report against the schema.
#[cfg(feature = "wgpu")]
#[test]
fn the_gpu_writes_a_parity_report_without_private_names() {
    if symplect3d::gpu::Gpu::list().is_empty() {
        let required = std::env::var("SYMPLECT3D_REQUIRE_GPU").as_deref() == Ok("1");
        assert!(!required, "no GPU adapter found");
        eprintln!("skipped: no GPU adapter");
        return;
    }
    const PRIVATE: &str = "private-name";
    let dir = Scratch::new();
    let home = dir.0.join(PRIVATE);
    fs::create_dir(&home).unwrap();
    let variables = ["USER", "LOGNAME", "USERNAME", "HOSTNAME"];
    // No driver tells a private name, so the computer gets the name of the adapter.
    let adapter = symplect3d::gpu::Gpu::open_where(|_| true).unwrap();
    let adapter = adapter.info().name.clone();
    let output = dir
        .command(&["parity", "report", "--gpu-allow-software", "--json"])
        .arg(home.join("report.json"))
        .current_dir(&home)
        .envs(variables.map(|name| (name, PRIVATE)))
        .env("COMPUTERNAME", &adapter)
        .envs(["HOME", "USERPROFILE"].map(|name| (name, &home)))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    let text = String::from_utf8(dir.read(&format!("{PRIVATE}/report.json"))).unwrap();
    let directory = dir.0.file_name().unwrap().to_str().unwrap();
    for private in [PRIVATE, directory, adapter.as_str()] {
        assert!(!text.contains(private), "{text}");
    }
    assert!(text.contains("\"name\": \"[removed]"), "{text}");
    let recorded = include_str!("../docs/parity-reports/apple-m3-pro-metal.json");
    assert_eq!(names(&text), names(recorded), "{text}");
    // The bits of the recorded adapter.
    let last = "\"one_launch_hash\": \"bc81b0a03c94d436\"";
    assert!(text.matches(last).count() >= 2, "{text}");
    // `compare` reads what `report` writes. It may refuse to judge a build with changes.
    let path = format!("{PRIVATE}/report.json");
    let output = dir
        .command(&["parity", "compare", &path, &path])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let refused = stderr.contains("the reports are not comparable: ");
    assert!(output.status.success() || refused, "{stderr}");
    println!("compared parity report: particles and pictures pass");
}

#[cfg(feature = "wgpu")]
#[test]
fn the_gpu_renders_files_and_reports_its_distance_from_the_cpu() {
    let dir = Scratch::new();
    if symplect3d::gpu::Gpu::list().is_empty() {
        let required = std::env::var("SYMPLECT3D_REQUIRE_GPU").as_deref() == Ok("1");
        assert!(!required, "no GPU adapter found");
        eprintln!("skipped: no GPU adapter");
        return;
    }
    let size = ["--width", "160", "--height", "90", "--gpu-allow-software"];
    let gpu = [
        &["render", "--gpu", "--out", "gpu", "--qa-json", "gpu.json"][..],
        &size,
    ]
    .concat();
    let output = dir.run(&gpu, 0);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("Drawing on the GPU: "), "{text}");
    dir.run(
        &["render", "--out", "cpu", "--width", "160", "--height", "90"],
        0,
    );
    for pass in ["beauty", "clay"] {
        let [gpu, cpu] = ["gpu", "cpu"].map(|from| {
            let (width, height, rgb) = decode(&dir.read(&format!("{from}/{pass}_0000.png")));
            ImageBuffer {
                width: width as u32,
                height: height as u32,
                rgb,
            }
        });
        assert_eq!((gpu.width, gpu.height), (160, 90), "{pass}");
        let diff = symplect3d::qa::ImageDiff::measure(&cpu, &gpu).unwrap();
        // One of the 14400 pixels may lie on the other side of an edge.
        let close = diff.psnr_db >= 45.0 && diff.ssim >= 0.99 && diff.outlier_pct <= 0.1;
        assert!(close, "{pass}: {diff:?}");
    }
    assert!(String::from_utf8(dir.read("gpu.json"))
        .unwrap()
        .contains("\"pass\": true"));

    let parity = [
        &[
            "parity",
            "--scene",
            "shore",
            "--runs",
            "1",
            "--samples",
            "1",
        ][..],
        &size,
    ];
    let parity = [&parity.concat()[..], &["--json", "parity.json"]].concat();
    let output = dir.run(&parity, 0);
    let text = String::from_utf8_lossy(&output.stdout);
    for part in ["GPU: ", "PSNR", "SSIM", "max channel diff", "pass=true"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let json = String::from_utf8(dir.read("parity.json")).unwrap();
    for part in ["\"type\": \"parity\"", "\"psnr_db\": ", "\"speedup\": "] {
        assert!(json.contains(part), "{part}: {json}");
    }
}

#[test]
fn sounds_can_be_listed_inspected_and_rendered() {
    let dir = Scratch::new();
    let text = |args: &[&str]| String::from_utf8(dir.run(args, 0).stdout).unwrap();
    let list = text(&["sfx", "list"]);
    for id in ["impact_stone", "cloth_rustle", "legacy", "asmr-surf"] {
        assert!(
            list.lines().any(|line| line.starts_with(&format!("{id} "))),
            "{list}"
        );
    }
    let glass = text(&["sfx", "inspect", "impact_glass", "--seed", "3"]);
    assert!(
        glass.starts_with("Sound          : impact_glass (impact)\n"),
        "{glass}"
    );
    for line in [
        "--strength     : 0.7 (above 0, up to 1)",
        "--seed         : 3 (from 0 to 4294967295)",
        "Sync point     : 0.000 s. The two bodies touch.",
    ] {
        assert!(glass.lines().any(|found| found == line), "{glass}");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    // Options may stand before the words.
    let args = [
        "sfx",
        "--seed",
        "3",
        "render",
        "--out",
        "a/glass.wav",
        "impact_glass",
    ];
    let rendered = text(&args);
    let path = "Written to     : a/glass.wav\n";
    assert_eq!(rendered, glass + path);
    assert_eq!(&dir.read("a/glass.wav")[..4], b"RIFF");
    // The seed of the file is the one asked for.
    dir.run(&["sfx", "render", "impact_glass"], 0);
    assert_ne!(dir.read("a/glass.wav"), dir.read("out/impact_glass.wav"));

    fs::write(dir.0.join("file"), "").unwrap();
    let output = dir.run(
        &["sfx", "render", "water_drop", "--out", "file/drop.wav"],
        1,
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot create the directory file"));
}

#[test]
fn wrong_arguments_of_sfx_write_nothing() {
    let dir = Scratch::new();
    for (args, reason) in [
        ("", "needs an action"),
        ("play", "unknown action \"play\""),
        ("impact_stone", "unknown action"),
        ("list impact_stone", "takes no options"),
        ("list --seed 1", "takes no options"),
        ("list --out a.json", "takes no options"),
        ("inspect", "needs the id"),
        ("render --json", "needs the id"),
        ("render splash", "unknown sound \"splash\""),
        (
            "render impact_stone impact_wood",
            "unexpected argument \"impact_wood\"",
        ),
        (
            "inspect impact_stone --out a.wav",
            "--out belongs to sfx render",
        ),
        ("render impact_stone --out", "missing value for --out"),
        (
            "render impact_stone --seed --json",
            "missing value for --seed",
        ),
        (
            "render impact_stone --profile legacy",
            "no setting \"profile\"",
        ),
        ("render impact_stone --wetness 1", "no setting \"wetness\""),
        (
            "render impact_stone --duration 1",
            "no setting \"duration\"",
        ),
        ("render water_drop -s 1", "unknown sfx option \"-s\""),
        ("render legacy --strength 1", "no setting \"strength\""),
        ("render asmr-snow --scene pole", "no setting \"scene\""),
        (
            "render impact_stone --strength 0",
            "strength expects a number above 0, up to 1",
        ),
        ("render impact_stone --strength 1.01", "strength expects"),
        ("render impact_stone --strength NaN", "strength expects"),
        (
            "render impact_stone --size 0.2",
            "size expects a number from 0.25 to 4",
        ),
        ("render impact_stone --size -1", "size expects"),
        (
            "render impact_stone --seed 1.5",
            "seed expects a whole number",
        ),
        ("render impact_stone --seed 4294967296", "seed expects"),
        ("render footstep_snow --wetness 2", "wetness expects"),
        ("render cloth_rustle --seconds 11", "seconds expects"),
        ("render cloth_rustle --speed 0", "speed expects"),
        ("render legacy --duration 0", "duration expects"),
        ("render legacy --duration 61", "duration expects"),
        (
            "render legacy --scene moon",
            "scene expects one of sunset_pole_clouds",
        ),
    ] {
        let words = args.split_whitespace();
        let args: Vec<_> = ["sfx"].into_iter().chain(words).collect();
        let output = dir.run(&args, 2);
        let message = String::from_utf8(output.stderr).unwrap();
        assert!(message.contains(reason), "{args:?}: {message}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}
