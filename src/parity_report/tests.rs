use super::run::tests::{faulty, simulate};
use super::*;

/// As [measured](crate::machine::measured) writes it.
fn image(psnr_db: Option<f64>, ssim: f64, max_channel_diff: u32, outlier_pct: f64) -> Json {
    Json::object([
        ("psnr_db", Json::number(psnr_db.unwrap_or(f64::INFINITY), 2)),
        ("ssim", Json::number(ssim, 6)),
        ("max_channel_diff", max_channel_diff.into()),
        ("outlier_pct", Json::number(outlier_pct, 5)),
    ])
}

fn measured() -> Vec<(&'static str, Json)> {
    // At the limits, where a picture still passes. 230 of 230400 pixels are 0.0998 %.
    vec![
        ("beauty", image(Some(50.0), 0.99, 255, 230.0 / 2304.0)),
        ("clay", image(None, 1.0, 0, 0.0)),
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
            limits: Limits::USUAL,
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

/// The lines of a comparison that succeeds.
fn judged(reports: [&Report; 2]) -> Vec<String> {
    let lines = std::cell::RefCell::new(Vec::new());
    judge(reports, |line| {
        lines.borrow_mut().push(line.to_string());
        Ok(())
    })
    .unwrap();
    lines.into_inner()
}

/// What a comparison says about states that differ.
fn difference(reports: [&Report; 2]) -> String {
    let e = judge_quietly(reports).unwrap_err();
    assert!(e.get_ref().unwrap().is::<Different>(), "{e}");
    e.to_string()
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
            let expected = format!("the particle states differ from step {step} (NATIVE)");
            assert_eq!(difference(pair), expected);
        }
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

    // The CPU decides what is right, so its own difference comes first.
    let mut bad = sample();
    bad.particles = simulate(Some(&mut faulty(4)), &mut faulty(4));
    bad.particles.cpu = bad.particles.exact.clone();
    let message = difference([&good, &bad]);
    assert!(message.ends_with("from step 4 (CPU)"), "{message}");
}

#[test]
fn states_that_differ_from_the_cpu_are_never_the_same() {
    // Both GPUs could share a fault.
    for (native, exact, name) in [(6, 0, "NATIVE"), (0, 6, "EXACT")] {
        let mut bad = sample();
        bad.particles = simulate(Some(&mut faulty(native)), &mut faulty(exact));
        let expected = format!(
            "the particle states differ from those of the CPU from step 6 ({name}), alike in \
             both reports"
        );
        assert_eq!(difference([&bad, &bad]), expected);
    }

    // Without a counterpart, NATIVE has to agree with the CPU.
    let good = sample();
    let mut exact_only = sample();
    exact_only.particles.native = None;
    let mut bad = sample();
    bad.particles = simulate(Some(&mut faulty(6)), &mut faulty(0));
    for (pair, here, there) in [
        ([&bad, &exact_only], "first", "second"),
        ([&exact_only, &bad], "second", "first"),
    ] {
        let expected = format!(
            "the particle states differ from step 6 (NATIVE of the {here} report, CPU of the \
             {there})"
        );
        assert_eq!(difference(pair), expected);
    }

    // The result claims no more than was compared.
    for (pair, scope) in [
        ([&good, &good], "CPU, NATIVE, EXACT"),
        (
            [&good, &exact_only],
            "CPU, NATIVE of the first report, EXACT",
        ),
        (
            [&exact_only, &good],
            "CPU, NATIVE of the second report, EXACT",
        ),
        ([&exact_only, &exact_only], "CPU, EXACT"),
    ] {
        let lines = judged(pair);
        let expected = format!("SAME particle states ({scope})");
        assert_eq!(lines.last(), Some(&expected));
    }
}

#[test]
fn commits_may_differ_if_the_cpu_gives_the_same_states() {
    let good = sample();
    let mut other = sample();
    other.generator.git_commit = Some("f".repeat(40));
    for pair in [[&good, &other], [&other, &good]] {
        let lines = judged(pair).join("\n");
        assert!(
            lines.contains("note  the commits differ, but the CPU"),
            "{lines}"
        );
    }
    assert!(!judged([&good, &good]).join("\n").contains("commits"));

    // Then a difference of the GPU can come from the code too.
    let mut bad = other.clone();
    bad.particles = simulate(Some(&mut faulty(0)), &mut faulty(5));
    for pair in [[&good, &bad], [&bad, &good]] {
        let expected = "the particle states differ from step 5 (EXACT). The commits differ too, \
                        so the cause may be the code or the GPU";
        assert_eq!(difference(pair), expected);
    }

    // With other states on the CPU, the two ask the GPU for different results. This counts for
    // each of its steps and for the single launch.
    let mut single = other.clone();
    single.particles.cpu.one_launch ^= 1;
    for step in [0, 1, 20] {
        let mut changed = other.clone();
        if step == 0 {
            changed = single.clone();
        } else {
            changed.particles.cpu.steps[step - 1] ^= 1;
        }
        for pair in [[&good, &changed], [&changed, &good]] {
            let e = judge_quietly(pair).unwrap_err();
            assert!(e.get_ref().unwrap().is::<NotComparable>(), "{e}");
            assert!(e.to_string().contains("states on the CPU differ"), "{e}");
        }
    }

    // Git takes both cases.
    let text = good.to_json().to_string();
    let text = text.replace("0123456789abcdef0123", "0123456789ABCDEF0123");
    assert_eq!(read(&good), Report::from_text(&text).unwrap());
}

#[test]
fn a_comparison_tells_what_its_result_does_not_cover() {
    let good = sample();
    let plain = judged([&good, &good]).join("\n");
    assert!(!plain.contains("note"), "{plain}");

    let mut software = sample();
    software.adapter.software = true;
    let lines = judged([&good, &software]).join("\n");
    let expected = "note  the adapter of the second report runs on the CPU";
    assert!(lines.contains(expected), "{lines}");
    assert!(!lines.contains("of the first report runs"), "{lines}");

    let mut far = sample();
    far.images.scenes[0].pass = false;
    let lines = judged([&far, &good]).join("\n");
    let expected = "note  the pictures of the first report are too far";
    assert!(lines.contains(expected), "{lines}");
}

#[test]
fn reports_under_other_conditions_get_no_verdict() {
    let good = sample();
    type Change = fn(&mut Report);
    let changes: [(Change, &str); 17] = [
        (|r| r.generator.version = "0.6.1".into(), "versions"),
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
    // Steps that both reports lack could hide a difference, whatever their commits are.
    for steps in [1, 19] {
        let mut short = sample();
        let p = &mut short.particles;
        p.steps = steps;
        for trace in [Some(&mut p.cpu), p.native.as_mut(), Some(&mut p.exact)] {
            let trace = trace.unwrap();
            trace.steps.truncate(steps as usize);
            trace.one_launch = trace.steps[steps as usize - 1];
        }
        let short = read(&short);
        let mut other = short.clone();
        other.generator.git_commit = Some("f".repeat(40));
        let lacks = |name| format!("the {name} report has a step count of {steps}, not 20");
        for (pair, reasons) in [
            ([&short, &good], vec![lacks("first")]),
            ([&good, &short], vec![lacks("second")]),
            ([&short, &short], vec![lacks("first"), lacks("second")]),
            ([&short, &other], vec![lacks("first"), lacks("second")]),
        ] {
            let e = judge_quietly(pair).unwrap_err();
            assert!(e.get_ref().unwrap().is::<NotComparable>(), "{e}");
            let expected = format!("the reports are not comparable: {}", reasons.join("; "));
            assert_eq!(e.to_string(), expected);
        }
    }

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
            "reads schema_version 1, not 2",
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
        ("\"ssim\": 0.990000", "\"ssim\": null", "must be a number"),
        (
            "\"ssim\": 0.990000",
            "\"ssim\": 1.5",
            "ssim is out of range",
        ),
        ("0.09983", "-1", "outlier_pct is out of range"),
        ("0.09983", "100.1", "outlier_pct is out of range"),
        ("0.09983", "0.10026", "beyond its limits"),
        ("_mismatch_px\": 30", "_mismatch_px\": 31", "beyond"),
        ("_mismatch_px\": 200", "_mismatch_px\": 230370", "beyond"),
        (
            "_mismatch_px\": 200",
            "_mismatch_px\": 230371",
            "more wrong",
        ),
        // The limits themselves.
        ("\"min_ssim\": 0.99", "\"min_ssim\": 1.1", "out of range"),
        ("\"min_psnr_db\": 50", "\"min_psnr_db\": -1", "out of range"),
        (
            "max_outlier_pct\": 0.1",
            "max_outlier_pct\": 101",
            "out of range",
        ),
        ("\"beauty\"", "\"other\"", "lacks \"beauty\""),
        ("x86_64", "x\\u001b[2J", "control character"),
        ("Other GPU", "\u{202e}", "control character"),
        ("Example", "\u{2028}", "control character"),
        ("Example", "\u{2029}", "control character"),
        // Two empty texts would agree with each other.
        ("0.6.0", "", "version must not be blank"),
        ("x86_64", "", "arch must not be blank"),
        ("\"linux\"", "\"\"", "os must not be blank"),
        (
            "\"os_version\": null",
            "\"os_version\": \"\"",
            "os_version must not be blank",
        ),
        ("\"vulkan\"", "\"\"", "api must not be blank"),
        ("\"example\"", "\"\"", "driver must not be blank"),
        (
            "\"driver_info\": null",
            "\"driver_info\": \"\"",
            "driver_info must not be blank",
        ),
        (
            "Other GPU (vulkan, hardware)",
            "",
            "failed_adapters must not be blank",
        ),
        ("snow_in_gusty_wind", "", "workload must not be blank"),
        ("fnv1a64_f32_le", "", "state_hash must not be blank"),
        ("snow_shore_macro", "", "scene must not be blank"),
        (
            "\"not_covered\": [",
            "\"not_covered\": [\"\",",
            "not_covered must not be blank",
        ),
        ("0.6.0", "   ", "version must not be blank"),
        ("snow_in_gusty_wind", " \\t", "workload must not be blank"),
        // Whole numbers keep their value in any spelling.
        ("\"steps\": 20", "\"steps\": 2.1e1", "hashes for 21 steps"),
        ("\"steps\": 20", "\"steps\": 20.5", "steps must be a whole"),
        ("\"samples\": 1", "\"samples\": 0.0", "be positive"),
        (
            "\"psnr_db\": 50.00",
            "\"psnr_db\": -0.001",
            "psnr_db is out of range",
        ),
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

/// The schema asks for integers, and JSON Schema does not care how they are written.
#[test]
fn whole_numbers_may_have_any_spelling_of_json() {
    for (word, value) in [
        ("0", Some(0)),
        ("-0.0", Some(0)),
        ("0e-99999999999", Some(0)),
        ("20", Some(20)),
        ("20.0", Some(20)),
        ("2e1", Some(20)),
        ("0.2E+2", Some(20)),
        ("2000e-2", Some(20)),
        ("18446744073709551615", Some(u64::MAX)),
        ("18446744073709551616", None),
        ("1e20", None),
        ("1e99999999999", None),
        ("20.5", None),
        // A float would round this to 20.
        ("20.00000000000000000001", None),
        ("2e-1", None),
        ("-1", None),
    ] {
        assert_eq!(whole(word), value, "{word}");
    }
    assert!(to_whole::<u8>(Value::Number("2.55e2".into()), "x").is_ok());
    assert!(to_whole::<u8>(Value::Number("2.56e2".into()), "x").is_err());

    let text = sample().to_json().to_string();
    let mut other = text.clone();
    for (from, to) in [
        ("\"schema_version\": 1", "\"schema_version\": 1.0"),
        ("\"steps\": 20", "\"steps\": 2e1"),
        ("\"width\": 640", "\"width\": 6.4E2"),
        ("\"frame\": 0", "\"frame\": 0.0"),
        ("\"samples\": 1", "\"samples\": 1.0"),
        ("\"max_channel_diff\": 255", "\"max_channel_diff\": 255.0"),
        ("_mismatch_px\": 200", "_mismatch_px\": 2e2"),
        ("_mismatch_px\": 30", "_mismatch_px\": 3e1"),
    ] {
        assert!(other.contains(from), "{from}");
        other = other.replacen(from, to, 1);
    }
    assert_eq!(Report::from_text(&other).unwrap(), read(&sample()));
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

/// Whether the distance of a picture with 640 x 360 pixels can be read.
fn is_possible(psnr_db: Option<f64>, ssim: f64, max: u32, outlier_pct: f64) -> bool {
    let text = image(psnr_db, ssim, max, outlier_pct).to_string();
    let fields = Fields::new(json::parse(&text).unwrap(), "a picture").unwrap();
    Distance::read(fields, 640 * 360).is_ok()
}

#[test]
fn numbers_that_no_picture_has_are_refused() {
    let one = 100.0 / 230_400.0;
    for (psnr_db, ssim, max, outlier_pct, possible) in [
        (None, 1.0, 0, 0.0, true),
        (None, 0.9, 0, 0.0, false),
        (None, 1.0, 1, 0.0, false),
        (None, 1.0, 0, one, false),
        // Any finite value takes a difference.
        (Some(99.0), 1.0, 0, 0.0, false),
        // One channel by 1, all by 1 and a little beyond both.
        (Some(106.53), 1.0, 1, 0.0, true),
        (Some(48.13), 0.9, 1, 0.0, true),
        (Some(106.55), 1.0, 1, 0.0, false),
        (Some(48.11), 0.9, 1, 0.0, false),
        // The sum of the squares is 2 or 3 here, and would have to lie between whole numbers.
        (Some(103.52), 1.0, 1, 0.0, true),
        (Some(101.76), 1.0, 1, 0.0, true),
        (Some(105.0), 1.0, 1, 0.0, false),
        (Some(102.6), 1.0, 1, 0.0, false),
        // One outlier by 51 alone, and with all others by 2.
        (Some(72.38), 1.0, 51, one, true),
        (Some(42.10), 1.0, 51, one, true),
        (Some(72.40), 1.0, 51, one, false),
        (Some(42.08), 1.0, 51, one, false),
        // The tolerance of 2 decides what an outlier is.
        (Some(60.0), 1.0, 3, 0.0, false),
        (Some(60.0), 1.0, 2, one, false),
        // Half a pixel.
        (Some(60.0), 1.0, 51, 1.5 * one, false),
        (Some(60.0), 1.0, 51, 2.0 * one, true),
        // Black against white.
        (Some(0.0), 0.0, 255, 100.0, true),
        (Some(0.0), 0.0, 255, 100.1, false),
        (Some(-0.1), 0.0, 255, 100.0, false),
        (Some(60.0), 1.0, 51, -one, false),
        (Some(60.0), 1.5, 51, one, false),
        (Some(60.0), -1.5, 51, one, false),
        (Some(60.0), -1.0, 51, one, true),
    ] {
        let what = format!("{psnr_db:?} {ssim} {max} {outlier_pct}");
        assert_eq!(
            is_possible(psnr_db, ssim, max, outlier_pct),
            possible,
            "{what}"
        );
    }
    // A share of outliers without any, which the writer would round to 0.
    for (max, outlier_pct, possible) in
        [(1, "0.000004", false), (2, "1e-9", false), (2, "0.0", true)]
    {
        let text = image(Some(75.61), 1.0, max, 0.0).to_string();
        let text = text.replace(
            "\"outlier_pct\": 0.00000",
            &format!("\"outlier_pct\": {outlier_pct}"),
        );
        assert!(text.contains(outlier_pct), "{text}");
        let fields = Fields::new(json::parse(&text).unwrap(), "a picture").unwrap();
        assert_eq!(
            Distance::read(fields, 640 * 360).is_ok(),
            possible,
            "{text}"
        );
    }
    // Also if the picture does not claim to pass.
    let mut report = sample();
    report.images.scenes[0].pass = false;
    report.images.scenes[0].measured[0].1 = image(Some(50.0), 1.5, 255, 0.0);
    let why = Report::from_text(&report.to_json().to_string()).unwrap_err();
    assert!(why.contains("ssim is out of range"), "{why}");
}

/// The writer and the reader have to agree on what a picture can be.
#[test]
fn the_distance_of_any_two_pictures_can_be_read() {
    use symplect3d::qa::ImageDiff;
    use symplect3d::render::ImageBuffer;

    let (width, height) = (40, 30);
    let mut dark = ImageBuffer::new(width, height);
    dark.rgb.fill(0);
    for changed in [0, 1, 2, 7, 1200, 3600] {
        for by in [1, 2, 3, 128, 255] {
            let mut other = dark.clone();
            for i in 0..changed {
                // Far apart first, so that few changes are in different pixels.
                other.rgb[i * 7 % 3600] = by;
            }
            let diff = ImageDiff::measure(&dark, &other).unwrap();
            let psnr_db = Some(diff.psnr_db).filter(|x| x.is_finite());
            let max = u32::from(diff.max_channel_diff);
            let text = image(psnr_db, diff.ssim, max, diff.outlier_pct).to_string();
            let fields = Fields::new(json::parse(&text).unwrap(), "a picture").unwrap();
            let read = Distance::read(fields, u64::from(width * height));
            assert!(read.is_ok(), "{changed} channels by {by}: {text}");
        }
    }
}

#[test]
fn pictures_that_were_not_compared_can_only_fail() {
    for i in [0, 1] {
        let mut report = sample();
        report.images.scenes[0].measured[i].1 = Json::number(f64::NAN, 0);
        let why = Report::from_text(&report.to_json().to_string()).unwrap_err();
        assert!(why.contains("beyond its limits"), "{why}");
        report.images.scenes[0].pass = false;
        report.images.scenes[0].measured[4].1 = false.into();
        assert!(!read(&report).pass());
    }
}

#[test]
fn other_limits_than_those_of_this_release_are_shown() {
    let lines = |report: &Report| {
        let lines = std::cell::RefCell::new(String::new());
        let print = |line: fmt::Arguments| {
            *lines.borrow_mut() += &format!("{line}\n");
            Ok(())
        };
        report.print(print).unwrap();
        lines.into_inner()
    };
    assert!(!lines(&sample()).contains("unlike"));
    let mut lenient = sample();
    lenient.images.limits.min_psnr_db = 1.0;
    let lines = lines(&lenient);
    assert!(lines.contains("unlike those of this release"), "{lines}");
}
