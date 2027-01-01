use super::run::tests::{faulty, simulate};
use super::*;

fn measured() -> Vec<(&'static str, Json)> {
    let image = |psnr_db| {
        Json::object([
            ("psnr_db", psnr_db),
            ("ssim", Json::number(0.99, 6)),
            ("max_channel_diff", 255u32.into()),
            ("outlier_pct", Json::number(0.1, 5)),
        ])
    };
    // At the limits, where a picture still passes. 230 of 230400 pixels are 0.0998 %.
    vec![
        ("beauty", image(Json::number(50.0, 2))),
        ("clay", image(Json::number(f64::INFINITY, 2))),
        ("surface_mismatch_px", 200u32.into()),
        ("depth_mismatch_px", 30u32.into()),
        ("pass", true.into()),
    ]
}

/// A report without a GPU: the CPU takes its place.
fn sample() -> Report {
    Report {
        generator: Generator {
            version: "0.6.0".into(),
            git_commit: Some("0123456789abcdef0123456789abcdef01234567".into()),
            git_dirty: Some(false),
            arch: "x86_64".into(),
            os: "linux".into(),
            debug: false,
        },
        os_version: None,
        adapter: Adapter {
            name: "Example \"GPU\" 1".into(),
            api: "vulkan".into(),
            software: false,
            driver: Some("example".into()),
            driver_info: None,
        },
        failed_adapters: vec!["Other GPU (vulkan, hardware)".into()],
        particles: simulate(Some(&mut faulty(0)), &mut faulty(0)),
        images: Images {
            limits: Limits::current(),
            width: 640,
            height: 360,
            frame: 0,
            samples: 1,
            scenes: vec![Scene {
                name: "snow_shore_macro".into(),
                pass: true,
                measured: measured(),
            }],
        },
    }
}

/// The report as a reader sees it.
fn read(report: &Report) -> Report {
    Report::from_text(&report.to_json().to_string()).unwrap()
}

fn judge_quietly(reports: [&Report; 2]) -> io::Result<()> {
    judge(reports, |_| Ok(()))
}

#[test]
fn a_report_reads_back_as_written() {
    let mut report = sample();
    for native in [report.particles.native.clone(), None] {
        report.particles.native = native;
        let mut expected = report.clone();
        expected.images.scenes[0].measured.clear();
        assert_eq!(read(&report), expected);
        assert!(report.pass());
    }
}

#[test]
fn compare_names_the_first_different_step() {
    let good = sample();
    judge_quietly([&good, &good]).unwrap();
    for step in [1, 7, 20] {
        let mut bad = sample();
        bad.particles = simulate(Some(&mut faulty(step)), &mut faulty(0));
        for pair in [[&good, &bad], [&bad, &good]] {
            let e = judge_quietly(pair).unwrap_err();
            assert!(e.get_ref().unwrap().is::<Different>(), "{e}");
            let expected = format!("the particle states differ from step {step} (NATIVE)");
            assert_eq!(e.to_string(), expected);
        }
        // Equal to each other, though not to the CPU.
        judge_quietly([&bad, &bad]).unwrap();
    }
    // The earliest of several differences.
    let mut bad = sample();
    bad.particles = simulate(Some(&mut faulty(9)), &mut faulty(4));
    let e = judge_quietly([&good, &bad]).unwrap_err();
    assert!(e.to_string().ends_with("from step 4 (EXACT)"), "{e}");

    let mut bad = sample();
    bad.particles.exact.one_launch ^= 1;
    let e = judge_quietly([&good, &bad]).unwrap_err();
    assert!(e.to_string().ends_with("in one launch (EXACT)"), "{e}");

    // A missing NATIVE is no difference, but the result does not claim to cover it.
    let mut exact_only = sample();
    exact_only.particles.native = None;
    for (other, scope) in [(&good, "CPU, NATIVE, EXACT"), (&exact_only, "CPU, EXACT")] {
        let printed = std::cell::RefCell::new(String::new());
        judge([&good, other], |line| {
            *printed.borrow_mut() = line.to_string();
            Ok(())
        })
        .unwrap();
        let expected = format!("SAME particle states ({scope})");
        assert_eq!(printed.into_inner(), expected);
    }
}

#[test]
fn reports_under_other_conditions_get_no_verdict() {
    let good = sample();
    type Change = fn(&mut Report);
    let changes: [(Change, &str); 18] = [
        (|r| r.generator.version = "0.6.1".into(), "versions"),
        (|r| r.generator.git_commit = Some("f".repeat(40)), "commits"),
        (|r| r.generator.git_commit = None, "has no commit"),
        (
            |r| r.generator.git_dirty = Some(true),
            "uncommitted changes",
        ),
        (|r| r.generator.git_dirty = None, "uncommitted changes"),
        (|r| r.particles.workload = "rain".into(), "workloads"),
        (|r| r.particles.count = 1, "particle counts"),
        (
            |r| r.particles.state_hash = "crc32".into(),
            "hash functions",
        ),
        (|r| r.particles.initial ^= 1, "initial states"),
        (|r| r.images.limits.min_psnr_db = 40.0, "pictures"),
        (|r| r.images.limits.min_ssim = 0.9, "pictures"),
        (|r| r.images.limits.max_outlier_pct = 1.0, "pictures"),
        (
            |r| {
                let scene = &r.images.scenes[0];
                r.images.scenes = vec![scene.clone(), scene.clone()];
            },
            "pictures",
        ),
        (|r| r.images.width = 1, "pictures"),
        (|r| r.images.height = 1, "pictures"),
        (|r| r.images.frame = 1, "pictures"),
        (|r| r.images.samples = 2, "pictures"),
        (|r| r.images.scenes[0].name = "other".into(), "pictures"),
    ];
    for (change, reason) in changes {
        let mut other = sample();
        change(&mut other);
        // Also if the states differ, because that says nothing under other conditions.
        for step in [0, 3] {
            other.particles.exact = simulate(None, &mut faulty(step)).exact;
            for pair in [[&good, &other], [&other, &good]] {
                let e = judge_quietly(pair).unwrap_err();
                assert!(e.get_ref().unwrap().is::<NotComparable>(), "{e}");
                assert!(e.to_string().contains(reason), "{e}");
            }
        }
    }
    let mut short = sample();
    let p = &mut short.particles;
    p.steps = 19;
    for trace in [Some(&mut p.cpu), p.native.as_mut(), Some(&mut p.exact)] {
        let trace = trace.unwrap();
        trace.steps.pop();
        trace.one_launch = trace.steps[18];
    }
    let e = judge_quietly([&good, &short]).unwrap_err();
    assert!(e.to_string().contains("step counts 20 and 19"), "{e}");

    // Two builds without a commit could come from any two sources.
    let mut unknown = sample();
    unknown.generator.git_commit = None;
    unknown.generator.git_dirty = None;
    let e = judge_quietly([&unknown, &unknown]).unwrap_err();
    assert!(e.to_string().contains("second report has no commit"), "{e}");

    // These do not change the bits, or are what the comparison is about.
    let mut other = sample();
    other.generator.arch = "aarch64".into();
    other.generator.os = "macos".into();
    other.generator.debug = true;
    other.os_version = Some("27.2".into());
    other.adapter.name = "Another".into();
    other.adapter.software = true;
    other.adapter.driver = None;
    other.failed_adapters.clear();
    judge_quietly([&good, &other]).unwrap();
}

#[test]
fn a_report_with_wrong_contents_is_refused() {
    let text = sample().to_json().to_string();
    let hash = format!("{:016x}", sample().particles.cpu.steps[2]);
    let changed = format!("{:016x}", sample().particles.cpu.steps[2] ^ 1);
    for (from, to, error) in [
        (
            "symplect3d.parity_report",
            "symplect3d.proof",
            "schema must be",
        ),
        (
            "\"schema_version\": 1",
            "\"schema_version\": 2",
            "schema_version 2",
        ),
        ("\"steps\": 20", "\"steps\": 21", "20 hashes for 21 steps"),
        ("\"steps\": 20", "\"steps\": -1", "steps must be"),
        // The first one is that of the CPU, so the GPU no longer agrees.
        (&hash, &changed, "does not match its hashes"),
        (&hash, "0123", "16 lowercase hexadecimal digits"),
        (&hash, "+123456789abcdef", "16 lowercase hexadecimal digits"),
        (
            "\"equal\": true",
            "\"equal\": false",
            "does not match its hashes",
        ),
        (
            "\"first_different_step\": null",
            "\"first_different_step\": 1",
            "does not match its hashes",
        ),
        ("\"pass\": true", "\"pass\": false", "a pass field"),
        ("\"arch\": \"x86_64\",", "", "lacks \"arch\""),
        ("0123456789abcdef0123", "", "full commit or null"),
        (
            "0123456789abcdef0123",
            "unknown!!!!!!!!!!!!!",
            "full commit",
        ),
        ("bit_exact", "threshold", "must be compared"),
        ("\"threshold\"", "\"bit_exact\"", "must be compared"),
        ("\"particles\": 250", "\"particles\": 0", "be positive"),
        ("\"width\": 640", "\"width\": 0", "be positive"),
        ("\"height\": 360", "\"height\": 0", "be positive"),
        ("\"samples\": 1", "\"samples\": 0", "be positive"),
        ("\"not_covered\"", "\"other\"", "lacks \"not_covered\""),
        ("\"min_ssim\": 0.99", "\"min_ssim\": null", "be a number"),
        // The values of a picture that says it passes.
        ("\"psnr_db\": 50.00", "\"psnr_db\": 49.99", "beyond"),
        ("\"ssim\": 0.990000", "\"ssim\": 0.989999", "beyond"),
        ("\"ssim\": 0.990000", "\"ssim\": null", "beyond"),
        ("0.10000", "0.10001", "beyond its limits"),
        ("_mismatch_px\": 30", "_mismatch_px\": 31", "beyond"),
        ("_mismatch_px\": 200", "_mismatch_px\": 230400", "beyond"),
        ("\"beauty\"", "\"other\"", "lacks \"beauty\""),
        ("x86_64", "x\\u001b[2J", "control character"),
        ("Other GPU", "\u{202e}", "control character"),
        ("{", "[{", "not valid JSON"),
    ] {
        assert!(text.contains(from), "{from}");
        let why = Report::from_text(&text.replacen(from, to, 1)).unwrap_err();
        assert!(why.contains(error), "{from} -> {to}: {why}");
    }
    let mut nothing = sample();
    nothing.images.scenes.clear();
    let why = Report::from_text(&nothing.to_json().to_string()).unwrap_err();
    assert!(why.contains("scenes must not be empty"), "{why}");
    // Later releases may add fields.
    let added = text.replace("\"steps\": 20", "\"steps\": 20, \"later\": [{}]");
    let added = added.replacen('{', "{\"later\": 1,", 1);
    assert_eq!(Report::from_text(&added).unwrap(), read(&sample()));
}

#[test]
fn a_report_fails_if_any_part_does() {
    let mut report = sample();
    report.particles.exact.steps[4] ^= 1;
    assert!(!report.pass());
    let text = report.to_json().to_string();
    assert!(text.contains("\"first_different_step\": 5"), "{text}");

    let mut report = sample();
    report.images.scenes[0].pass = false;
    assert!(!report.pass());
    assert!(report.particles.difference().is_none());
}

#[test]
fn texts_of_a_driver_lose_what_a_terminal_would_act_on() {
    assert_eq!(plain("a\u{1b}[2J\n b\u{202e}é"), "a[2J bé");
}
