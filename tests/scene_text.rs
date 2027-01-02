//! Checking of scene files, through the library and `symplect3d scene check`.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use symplect3d::scene_text::{check, diff, format, Change, DiffError, SceneError, MAX_FILE_BYTES};

/// Four scenes with the constructs of the public benchmark tasks: a box with holes and
/// bolts, steps with an arched doorway, a riveted plate and a cracked rock.
const EXAMPLES: [(&str, &str); 4] = [
    ("enclosure", include_str!("scenes/enclosure.s3d")),
    ("gateway", include_str!("scenes/gateway.s3d")),
    ("riveted_panel", include_str!("scenes/riveted_panel.s3d")),
    ("split_rock", include_str!("scenes/split_rock.s3d")),
];

/// Lines 1 to 8 of the scenes with a fault, which starts on line 9.
const BASE: &str = "schema_version 1
ball sphere r=10 show=1
cam camera eye=0,-100,0 target=0,0,0 fov=40
sun light dir=1,1,1
paint mat rgb=1,0,0 rough=0.5
square profile xy=0,0,1,0,1,1,0,1
rail line a=0,0,0 b=100,0,0
wall patch center=0,0,0 size=10,10
";

fn refused(source: &[u8]) -> SceneError {
    match check(source) {
        Ok(summary) => panic!("accepted: {summary:?}"),
        Err(error) => error,
    }
}

/// Checks that the text is refused at `line` and `column` for a reason with `part`.
#[track_caller]
fn assert_refused(source: &str, line: u32, column: u32, part: &str) {
    let error = match check(source.as_bytes()) {
        Ok(summary) => panic!("accepted: {summary:?}\n{source}"),
        Err(error) => error,
    };
    assert_eq!((error.line, error.column), (line, column), "{error}");
    assert!(error.reason.contains(part), "{error}\nwanted: {part}");
}

/// The same for one line added to `BASE`.
#[track_caller]
fn assert_line_refused(added: &str, column: u32, part: &str) {
    assert_refused(&format!("{BASE}{added}\n"), 9, column, part);
}

#[test]
fn examples_of_the_benchmark_tasks_are_accepted() {
    for (name, text) in EXAMPLES {
        let summary = check(text.as_bytes()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let lines = text.lines().filter(|line| !line.is_empty()).count();
        assert_eq!(summary.definitions, lines - 1, "{name}");
    }
    let summary = check(EXAMPLES[0].1.as_bytes()).unwrap();
    assert_eq!(summary.shown, ["body", "covers", "studs"]);
    assert_eq!(summary.cameras, ["front", "top"]);
}

#[test]
fn layout_does_not_matter() {
    let spaced = "\n\r\n  schema_version \t 1  \r\n\n\tball   sphere\tr=10 show=1\t\r\n\
                  cam camera eye=0,-100,0 target=0,0,0 fov=40\r\nsun light dir=1,1,1";
    let summary = check(spaced.as_bytes()).unwrap();
    assert_eq!((summary.definitions, summary.shown.len()), (3, 1));
    // Columns count the bytes of the line, with its indentation.
    assert_refused(
        "schema_version 1\r\n \t ball sphere r=0\r\n",
        2,
        18,
        "above 0",
    );
}

#[test]
fn the_header_comes_first_and_once() {
    assert_refused("", 1, 1, "missing the header");
    assert_refused("\n\n", 3, 1, "missing the header");
    assert_refused("ball sphere r=1\n", 1, 1, "expected the header");
    assert_refused("schema_version\n", 1, 1, "missing version");
    assert_refused(
        "schema_version 2\n",
        1,
        16,
        "unsupported schema_version '2'",
    );
    assert_refused("schema_version 1 1\n", 1, 18, "after the header");
    assert_line_refused("schema_version 1", 1, "reserved");
}

#[test]
fn bytes_outside_the_format_are_refused() {
    assert_refused("\u{feff}schema_version 1\n", 1, 1, "byte order mark");
    assert_line_refused("b\u{e9} sphere r=1", 2, "non-ASCII byte 0xc3");
    assert_line_refused("b sphere\u{c} r=1", 9, "control byte 0x0c");
    assert_line_refused("b sphere\r r=1", 9, "carriage return");
    assert_eq!(refused(b"schema_version 1\n\0").column, 1);
    assert_eq!(refused(b"schema_version 1\nb sphere r=\xff").column, 12);
}

#[test]
fn malformed_lines_are_refused() {
    assert_line_refused("1b sphere r=1", 1, "not a valid name");
    assert_line_refused("b-c sphere r=1", 1, "not a valid name");
    assert_line_refused("b", 1, "missing operation");
    assert_line_refused("b sphere r", 10, "expected key=value");
    assert_line_refused("b sphere =1", 10, "expected a key");
    assert_line_refused("b sphere r =1", 10, "expected key=value");
    assert_line_refused("b sphere r= 1", 12, "missing value");
    assert_line_refused("b sphere r=1 pos=1, 2,3", 20, "cannot contain spaces");
    assert_line_refused("b sphere r=1=2", 12, "not a number or a name");
    assert_line_refused("b sphere r=.5", 12, "not a number or a name");
    assert_line_refused("b sphere r=1 pos=0,+1,0", 20, "not a number or a name");
}

#[test]
fn names_are_lowercase_words() {
    for name in ["a", "a1", "a_b_2", "z__"] {
        let text = format!("{BASE}{name} sphere r=1\n");
        assert!(check(text.as_bytes()).is_ok(), "{name}");
    }
    for name in ["Ball2", "bAll", "B", "_b", "1b", "b-c", "b.c"] {
        assert_line_refused(&format!("{name} sphere r=1"), 1, "not a valid name");
    }
    // Keys are not names of objects and keep their own message.
    assert_line_refused("b sphere R=1", 10, "unknown key 'R'");
}

#[test]
fn only_a_shape_can_be_the_ground() {
    let slab = "ground box size=500,500,10 pos=0,0,-20";
    for shown in ["", " show=1"] {
        let text = format!("{BASE}{slab}{shown}\n");
        assert!(check(text.as_bytes()).is_ok(), "{shown}");
    }
    for other in [
        "ground mat rgb=0,0,0 rough=1",
        "ground profile xy=0,0,1,0,0,1",
        "ground line a=0,0,0 b=1,0,0",
        "ground patch center=0,0,0 size=1,1",
        "ground camera eye=0,-9,0 target=0,0,0 fov=40",
        "ground light dir=0,0,1",
    ] {
        assert_line_refused(other, 1, "reserved for the ground");
    }
}

#[test]
fn z_is_up_unless_a_camera_says_otherwise() {
    // Looking along Y leaves the default up free, and looking along Z does not.
    let along_y = format!("{BASE}c camera eye=0,-9,0 target=0,0,0 fov=40\n");
    assert!(check(along_y.as_bytes()).is_ok());
    assert_line_refused(
        "c camera eye=0,0,-9 target=0,0,0 fov=40",
        28,
        "default up 0,0,1",
    );
    let from_above = format!("{BASE}c camera eye=0,0,9 target=0,0,0 fov=40 up=0,1,0\n");
    assert!(check(from_above.as_bytes()).is_ok());
}

#[test]
fn sizes_are_compared_as_the_geometry_sees_them() {
    // 1000.001 and 1000.00104 mm differ in f32, and both are 1.0000011 m.
    let cases = [
        (
            "l loft sections=square,square heights=1000.001,1000.00104",
            48,
            "above the height before",
        ),
        (
            "t torus major=1000.00104 minor=1000.001",
            32,
            "below 'major'",
        ),
        (
            "x box size=2000.0021,3000,3000 bevel=1000.001",
            38,
            "below half of the shortest side",
        ),
        (
            "p profile xy=1000.001,0,1000.00104,0,0,5",
            25,
            "neighbouring corners",
        ),
        (
            "p profile xy=1000.001,0,0,5,1000.00104,0",
            29,
            "neighbouring corners",
        ),
        (
            "a line a=1000.001,0,0 b=1000.00104,0,0",
            25,
            "the same point",
        ),
        (
            "a path xyz=0,0,0,1000.001,0,0,1000.00104,0,0 normal=0,0,1",
            31,
            "in a row",
        ),
        // Apart in metres, but the square of the distance is not a normal f32.
        ("a line a=0,0,0 b=1e-20,0,0", 18, "too close"),
        ("a line a=-3e38,0,0 b=3e38,0,0", 22, "too far apart"),
        (
            "c camera eye=1000.001,0,0 target=1000.00104,0,0 fov=40",
            34,
            "the same point",
        ),
        (
            "a arc center=0,0,0 r=1 start=90 angle=1e-7",
            39,
            "move from 'start'",
        ),
        (
            "a band center=0,0,0 r=1 start=90 angle=1e-7 h=1",
            40,
            "move from 'start'",
        ),
    ];
    for (line, column, part) in cases {
        assert_line_refused(line, column, part);
    }
}

#[test]
fn a_carriage_return_belongs_only_before_a_line_feed() {
    let scene = BASE.replace('\n', "\r\n");
    assert!(check(scene.as_bytes()).is_ok());
    assert_refused(&format!("{BASE}b sphere r=1\r"), 9, 13, "carriage return");
    assert_refused(&format!("{BASE}\r"), 9, 1, "carriage return");
    assert_line_refused("b sphere r=1\r\r", 13, "carriage return");
}

#[test]
fn unknown_and_duplicate_words_are_refused() {
    assert_line_refused("b blob r=1", 3, "unknown operation 'blob'");
    assert_line_refused("b sphere r=1 h=2", 14, "unknown key 'h' for sphere");
    assert_line_refused("b sphere radius=1", 10, "expected one of: r, pos");
    assert_line_refused("l line a=0,0,0 b=1,0,0 show=1", 24, "unknown key 'show'");
    assert_line_refused(
        "b sphere r=1 r=2",
        14,
        "duplicate key 'r' (first at column 10)",
    );
    assert_line_refused(
        "ball sphere r=1",
        1,
        "duplicate name 'ball' (first defined at line 2, column 1)",
    );
    assert_line_refused("rail sphere r=1", 1, "line 7");
    assert_line_refused("two light dir=1,0,0", 5, "one light, already on line 4");
}

#[test]
fn values_have_their_count_and_type() {
    assert_line_refused("b sphere", 3, "needs the key 'r'");
    assert_line_refused("b sphere r=1,2", 14, "'r' takes 1 value, got 2");
    assert_line_refused("b box size=1,2", 7, "'size' takes 3 values, got 2");
    assert_line_refused("b sphere r=big", 12, "expected a number, got 'big'");
    assert_line_refused("b sphere r=1 mat=3", 18, "unknown reference '3'");
    assert_line_refused("b sphere r=1 show=2", 19, "'show' is 0 or 1");
    assert_line_refused("b sphere r=1 show=yes", 19, "'show' is 0 or 1");
    assert_line_refused("p profile xy=0,0,1,0", 11, "at least 3 corners");
    assert_line_refused("p profile xy=0,0,1,0,1,1,0", 11, "pairs");
    assert_line_refused("p path xyz=0,0,0 normal=0,0,1", 8, "at least 2 points");
    assert_line_refused("p path xyz=0,0,0,1,1,1 ", 3, "needs the key 'normal'");
}

#[test]
fn non_finite_numbers_and_underflow_are_refused() {
    for word in ["nan", "NaN", "inf", "-inf", "+Infinity"] {
        assert_line_refused(&format!("b sphere r={word}"), 12, "non-finite number");
    }
    assert_line_refused("b sphere r=1e39", 12, "too large for f32");
    assert_line_refused("b sphere r=1 pos=0,-1e999,0", 20, "too large for f32");
    assert_line_refused("b sphere r=1e-46", 12, "'1e-46' underflows to zero");
    assert_line_refused("b sphere r=1 pos=-1e-999,0,0", 18, "underflows to zero");
    // Nonzero in f32 but zero in the unit that the geometry uses.
    assert_line_refused("b sphere r=1e-43", 12, "underflows to zero in metres");
    assert_line_refused("b sphere r=1 rot=1e-44,0,0", 18, "zero in radians");
    // Zero written in any way is zero.
    let zero = format!("{BASE}b sphere r=1 pos=-0,0.000,0e-999\n");
    assert!(check(zero.as_bytes()).is_ok());
}

#[test]
fn values_outside_their_range_are_refused() {
    let cases = [
        ("b sphere r=-1", 12, "above 0"),
        ("b box size=1,0,1", 14, "above 0"),
        (
            "b box size=8,20,30 bevel=4",
            26,
            "below half of the shortest side",
        ),
        ("b box size=8,20,30 chamfer=0", 28, "above 0"),
        (
            "b box size=8,8,8 chamfer=1 bevel=1",
            28,
            "exclude each other",
        ),
        ("b torus major=2 minor=2", 23, "below 'major'"),
        (
            "b capsule a=0,0,0 b=0.09,0,0 r=1",
            21,
            "at least 0.1 mm apart",
        ),
        ("b sphere r=1 scale=0", 20, "above 0"),
        ("m mat rgb=0,1.1,0 rough=0.5", 13, "from 0 to 1"),
        ("m mat rgb=0,0,0 rough=0.01", 23, "from 0.05 to 1"),
        ("m mat rgb=0,0,0 rough=1 metal=-0.1", 31, "from 0 to 1"),
        ("c camera eye=0,1,0 target=0,0,0 fov=180", 37, "below 180"),
        (
            "c camera eye=1,2,3 target=1,2,3 fov=40",
            27,
            "the same point",
        ),
        ("c camera eye=0,0,9 target=0,0,0 fov=40", 27, "default up"),
        (
            "c camera eye=0,9,0 target=0,0,0 fov=40 up=0,-2,0",
            43,
            "parallel",
        ),
        (
            "c camera eye=0,9,0 target=0,0,0 fov=40 up=0,0,0",
            43,
            "cannot be zero",
        ),
        (
            "a arc center=0,0,0 r=1 start=0 angle=361",
            38,
            "at most 360",
        ),
        ("a line a=1,1,1 b=1,1,1", 18, "same point"),
        ("a path xyz=0,0,0,1,0,0,1,0,0 normal=0,0,1", 24, "in a row"),
        ("l loft sections=square heights=0", 8, "at least 2 sections"),
        (
            "l loft sections=square,square heights=0",
            31,
            "takes 2 values",
        ),
        (
            "l loft sections=square,square heights=5,5",
            41,
            "above the height before",
        ),
        (
            "p place part=ball on=rail count=0 seam=1",
            33,
            "positive integer",
        ),
        (
            "p place part=ball on=rail count=1.5 seam=1",
            33,
            "positive integer",
        ),
        ("p place part=ball on=rail count=2 seam=-1", 40, "0 or more"),
        ("p place part=ball on=rail spacing=0 seam=1", 35, "above 0"),
        (
            "p place part=ball on=rail count=2,2 seam=1",
            35,
            "takes 1 value",
        ),
        (
            "p place part=ball on=wall count=2 seam=1,1",
            27,
            "takes 2 values",
        ),
        (
            "p place part=ball on=rail seam=1",
            3,
            "either 'count' or 'spacing'",
        ),
        (
            "p place part=ball on=rail count=2 spacing=3 seam=1",
            35,
            "exclude",
        ),
    ];
    for (line, column, part) in cases {
        assert_line_refused(line, column, part);
    }
    assert_refused(
        "schema_version 1\nsun light dir=0,0,0\n",
        2,
        15,
        "cannot be zero",
    );
    assert_refused(
        "schema_version 1\nsun light dir=1,0,0 rgb=1,-1,1\n",
        2,
        27,
        "0 or more",
    );
}

#[test]
fn references_are_resolved_and_typed() {
    let cases = [
        (
            "u union a=ball b=rim",
            18,
            "unknown reference 'rim' (expected shape)",
        ),
        (
            "u union a=paint b=ball",
            11,
            "'paint' is a material (expected shape)",
        ),
        (
            "b sphere r=1 mat=ball",
            18,
            "'ball' is a shape (expected material)",
        ),
        (
            "s sweep profile=rail path=rail",
            17,
            "is a curve (expected profile)",
        ),
        (
            "s sweep profile=square path=wall",
            29,
            "(expected line, path or arc)",
        ),
        (
            "p place part=ball on=cam count=1 seam=0",
            22,
            "is a camera (expected guide)",
        ),
        (
            "p place part=rail on=rail count=1 seam=0",
            14,
            "expected shape",
        ),
        ("u difference a=ball b=ball", 23, "same shape"),
        ("u union a=ball b=ball bevel=1", 18, "same shape"),
    ];
    for (line, column, part) in cases {
        assert_line_refused(line, column, part);
    }
    let plain = format!("{BASE}u union a=ball b=ball\n");
    assert!(check(plain.as_bytes()).is_ok());
    // Loft sections need the same number of corners.
    assert_refused(
        &format!("{BASE}tri profile xy=0,0,1,0,0,1\nl loft sections=square,tri heights=0,1\n"),
        10,
        24,
        "3 corners but the first has 4",
    );
}

#[test]
fn cycles_are_refused_at_the_reference_that_closes_them() {
    assert_line_refused("u union a=ball b=u", 18, "cyclic reference: u -> u");
    assert_refused(
        &format!(
            "{BASE}x union a=ball b=y\ny union a=z b=ball\nz place part=x on=rail count=1 seam=0\n"
        ),
        11,
        14,
        "cyclic reference: x -> y -> z -> x",
    );
    // A long cycle gives a short message.
    let ring = (0..40)
        .map(|i| format!("n{i} union a=ball b=n{}\n", (i + 1) % 40))
        .collect::<Vec<_>>()
        .concat();
    let error = refused(format!("{BASE}{ring}").as_bytes());
    assert!(error.reason.contains("..."), "{error}");
    assert!(error.reason.len() < 200, "{error}");
}

#[test]
fn a_scene_needs_a_shown_shape_a_camera_and_a_light() {
    let (ball, cam, sun) = (
        "ball sphere r=1 show=1\n",
        "cam camera eye=0,-9,0 target=0,0,0 fov=40\n",
        "sun light dir=1,1,1\n",
    );
    let scene = |parts: &[&str]| format!("schema_version 1\n{}", parts.concat());
    assert!(check(scene(&[ball, cam, sun]).as_bytes()).is_ok());
    assert_refused(&scene(&["ball sphere r=1\n", cam, sun]), 5, 1, "show=1");
    assert_refused(&scene(&[ball, sun]), 4, 1, "no camera");
    assert_refused(&scene(&[ball, cam]), 4, 1, "no light");
    assert_refused("schema_version 1", 2, 1, "show=1");
}

#[test]
fn names_and_lines_have_a_length_limit() {
    let name = "n".repeat(64);
    assert!(check(format!("{BASE}{name} sphere r=1\n").as_bytes()).is_ok());
    assert_line_refused(&format!("{name}n sphere r=1"), 1, "longer than 64 bytes");

    let padded = |length: usize| format!("b sphere r={:0<1$}", "1.", length - "b sphere r=".len());
    assert!(check(format!("{BASE}{}\r\n", padded(16_384)).as_bytes()).is_ok());
    assert_line_refused(&padded(16_385), 16_385, "line is longer than 16384");
    // A long word is shortened in the message.
    let error = refused(format!("{BASE}b {}\n", "x".repeat(10_000)).as_bytes());
    assert!(error.reason.len() < 500, "{}", error.reason.len());
}

#[test]
fn files_definitions_and_corners_have_a_limit() {
    let mut text = BASE.to_owned();
    text.push_str(&"\n".repeat(MAX_FILE_BYTES - text.len()));
    assert!(check(text.as_bytes()).is_ok());
    text.push('\n');
    let lines = MAX_FILE_BYTES as u32 - BASE.len() as u32 + 9;
    assert_refused(&text, lines, 1, "file is longer than 1048576 bytes");

    // `BASE` holds 7 definitions.
    let many = |count: usize| {
        let added = (7..count)
            .map(|i| format!("s{i} sphere r=1\n"))
            .collect::<Vec<_>>()
            .concat();
        format!("{BASE}{added}")
    };
    assert!(check(many(4096).as_bytes()).is_ok());
    assert_refused(&many(4097), 4098, 1, "more than 4096 definitions");

    let profile = |corners: usize| {
        format!(
            "p profile xy={}",
            ["1,2", "2,1"]
                .iter()
                .cycle()
                .take(corners)
                .copied()
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    assert!(check(format!("{BASE}{}\n", profile(256)).as_bytes()).is_ok());
    // The first number of corner 257.
    let column = "p profile xy=".len() as u32 + 256 * 4 + 1;
    assert_line_refused(&profile(257), column, "at most 256 corners");
}

#[test]
fn chains_of_references_have_a_limit() {
    // `n0` is a union of the ball, so a chain of `count` unions has `count + 1` members.
    let chain = |count: usize| {
        let mut text = format!("{BASE}n0 union a=ball b=ball\n");
        for i in 1..count {
            text += &format!("n{i} union a=n{} b=ball\n", i - 1);
        }
        text
    };
    assert!(check(chain(63).as_bytes()).is_ok());
    // Line 9 holds n0, so n63 is on line 72.
    assert_refused(&chain(64), 72, 13, "more than 64 definitions in a chain");
    // Deep enough to overflow the stack of a recursive search.
    let backwards = (0..4000)
        .map(|i| format!("n{i} union a=n{} b=ball\n", i + 1))
        .collect::<Vec<_>>()
        .concat();
    let error = refused(format!("{BASE}{backwards}n4000 sphere r=1\n").as_bytes());
    assert!(error.reason.contains("chain"), "{error}");
}

#[test]
fn expanded_sizes_have_a_limit_and_nothing_is_expanded_first() {
    // Each level doubles the surfaces, 2^60 in the end.
    let mut doubling = format!("{BASE}n0 union a=ball b=ball\n");
    for i in 1..60 {
        doubling += &format!("n{i} union a=n{} b=n{}\n", i - 1, i - 1);
    }
    // n15 on line 24 is the first with more than 65535.
    assert_refused(
        &doubling,
        24,
        5,
        "'n15' expands to more than 65535 surfaces",
    );

    assert_line_refused(
        "p place part=ball on=rail count=65536 seam=0",
        33,
        "count is above the limit of 65535",
    );
    assert_line_refused(
        "p place part=ball on=rail count=99999999999 seam=0",
        33,
        "count is above the limit",
    );
    assert_line_refused(
        "p place part=ball on=wall count=256,256 seam=0,0",
        3,
        "more than 65535 surfaces",
    );
    // The ball and 65534 more fit, and one more does not.
    let shown =
        |count: u32| format!("{BASE}p place part=ball on=rail count={count} seam=0 show=1\n");
    assert!(check(shown(65_534).as_bytes()).is_ok());
    assert_refused(&shown(65_535), 9, 1, "the shown scene expands");

    // An edge adds a surface to those of its two shapes, and so does a smooth union.
    for join in ["union bevel=1", "difference chamfer=1", "smooth_union k=1"] {
        let placed = |count: u32| {
            format!(
                "{BASE}dot sphere r=2\nj {join} a=ball b=dot\n\
                 p place part=j on=rail count={count} seam=0\n"
            )
        };
        assert!(check(placed(21_845).as_bytes()).is_ok(), "{join}");
        assert_refused(&placed(21_846), 11, 3, "more than 65535 surfaces");
    }

    // A loft of 4 corners and 2 sections has 12 triangles.
    let lofts = |count: u32| {
        format!(
            "{BASE}l loft sections=square,square heights=0,1\n\
             p place part=l on=rail count={count} seam=0\n"
        )
    };
    assert!(check(lofts(21_845).as_bytes()).is_ok());
    assert_refused(&lofts(21_846), 10, 3, "more than 262144 triangles");
}

/// A fixed sequence of numbers, splitmix64.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % limit as u64) as usize
    }
}

/// Any result will do, as long as there is one and its position is in range.
fn survives(source: &[u8]) {
    if let Err(error) = check(source) {
        assert!(error.line >= 1 && error.column >= 1, "{error}");
        assert!(!error.reason.is_empty());
    }
}

#[test]
fn any_bytes_are_answered_without_a_panic() {
    let mut random = Random(0x5eed);
    let pieces: &[&[u8]] = &[
        b" ",
        b"\t",
        b"\n",
        b"\r",
        b"=",
        b",",
        b".",
        b"-",
        b"+",
        b"e",
        b"0",
        b"1",
        b"9",
        b"a",
        b"b",
        b"_",
        b"\0",
        b"\xff",
        b"\xc3\xa9",
        b"1e999",
        b"1e-999",
        b"nan",
        b"ball",
        b"rail",
        b"wall",
        b"square",
        b"paint",
        b" union ",
        b" place ",
        b" loft ",
        b" sweep ",
        b" box ",
        b" camera ",
        b" path ",
        b"a=",
        b"b=",
        b"on=",
        b"part=",
        b"count=",
        b"seam=",
        b"sections=",
        b"heights=",
        b"mat=",
        b"show=1",
        b"schema_version 1\n",
    ];
    for round in 0..4000 {
        let length = random.below(200);
        let bytes: Vec<u8> = (0..length).map(|_| random.below(256) as u8).collect();
        survives(&bytes);

        let mut text = if round % 2 == 0 {
            b"schema_version 1\n".to_vec()
        } else {
            BASE.as_bytes().to_vec()
        };
        for _ in 0..random.below(40) {
            text.extend_from_slice(pieces[random.below(pieces.len())]);
        }
        survives(&text);
    }
    // Small damage to valid scenes reaches the later checks.
    for (_, example) in EXAMPLES {
        for _ in 0..3000 {
            let mut text = example.as_bytes().to_vec();
            for _ in 0..1 + random.below(4) {
                let at = random.below(text.len());
                let piece = pieces[random.below(pieces.len())];
                match random.below(4) {
                    0 => drop(text.remove(at)),
                    1 => drop(text.splice(at..at, piece.iter().copied())),
                    2 => text[at] = random.below(256) as u8,
                    // Copies a stretch from elsewhere, such as a key or a whole line.
                    _ => {
                        let from = random.below(text.len());
                        let end = text.len().min(from + random.below(60));
                        let copy = text[from..end].to_vec();
                        text.splice(at..at, copy);
                    }
                }
            }
            survives(&text);
        }
    }
}

/// Prints the time of `check`. The goal of the roadmap for parsing and checking is 10 ms.
/// `cargo test --release --test scene_text -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check"]
fn time_of_check() {
    // The slowest inputs found within the limits: the most definitions, and the most
    // bytes in lines of the most references.
    let mut many = BASE.to_owned();
    for i in 7..4096 {
        many += &format!(
            "definition_with_a_long_name_{i:04} box size=10,20,30 pos=1.25,2.5,3.75 \
             rot=10,20,30 bevel=1 mat=paint\n"
        );
    }
    let mut long = BASE.to_owned();
    let count = 1100;
    let line = format!(
        "sections={} heights={}",
        vec!["square"; count].join(","),
        (0..count)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    for i in 0.. {
        let next = format!("l{i} loft {line}\n");
        if long.len() + next.len() > MAX_FILE_BYTES {
            break;
        }
        long += &next;
    }
    let mut inputs = EXAMPLES.to_vec();
    inputs.push(("4096 definitions", &many));
    inputs.push(("1 MiB of references", &long));
    for (name, text) in inputs {
        let mut times: Vec<Duration> = (0..200)
            .map(|_| {
                let start = Instant::now();
                let result = check(std::hint::black_box(text.as_bytes()));
                let time = start.elapsed();
                assert!(result.is_ok(), "{name}: {result:?}");
                time
            })
            .collect();
        times.sort_unstable();
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        println!(
            "{name}: {} bytes, median {:.4} ms, p95 {:.4} ms",
            text.len(),
            ms(times[99]),
            ms(times[189])
        );
    }
}

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_symplect3d"))
        .args(args)
        .output()
        .unwrap()
}

/// An empty directory of this test run.
fn directory() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = std::env::temp_dir().join(format!(
        "symplect3d-scene-text-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).unwrap();
    path
}

#[test]
fn scene_check_reports_a_valid_file_without_claiming_to_render_it() {
    let dir = directory();
    let file = dir.join("ok.s3d");
    fs::write(&file, EXAMPLES[0].1).unwrap();
    let out = cli(&["scene", "check", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("Definitions: 16, shown shapes: 3, cameras: front, top"),
        "{text}"
    );
    assert!(text.contains("cannot render scene files"), "{text}");
    // Nothing is written.
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_check_exits_with_2_and_names_file_line_and_column() {
    let dir = directory();
    let file = dir.join("part.s3d");
    let name = file.to_str().unwrap();
    fs::write(&file, format!("{BASE}u union a=ball b=rim\n")).unwrap();
    let message = format!("{name}:9:18 unknown reference 'rim' (expected shape)");

    let out = cli(&["scene", "check", name]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    let text = String::from_utf8(out.stderr).unwrap();
    assert_eq!(text, format!("symplect3d: {message}\n"));

    let out = cli(&["scene", "check", name, "--errors", "json"]);
    assert_eq!(out.status.code(), Some(2));
    let text = String::from_utf8(out.stderr).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    let escaped = message.replace('\\', "\\\\");
    for field in [
        "\"code\": \"invalid_scene\"".to_owned(),
        format!("\"message\": \"{escaped}\""),
        "\"exit_code\": 2".to_owned(),
    ] {
        assert!(text.contains(&field), "{field}\n{text}");
    }
    // A file over the limit is refused after one byte too many is read.
    fs::write(&file, vec![b'\n'; MAX_FILE_BYTES + 5000]).unwrap();
    let out = cli(&["scene", "check", name]);
    assert_eq!(out.status.code(), Some(2));
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains(":1048577:1 file is longer"), "{text}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_check_tells_io_failures_from_wrong_arguments() {
    let dir = directory();
    for path in [dir.join("missing.s3d"), dir.clone()] {
        let out = cli(&["scene", "check", path.to_str().unwrap(), "--errors", "json"]);
        assert_eq!(out.status.code(), Some(1), "{path:?}");
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(text.contains("cannot read "), "{text}");
        assert!(text.contains("\"exit_code\": 1"), "{text}");
    }
    for args in [
        &["scene"] as &[&str],
        &["scene", "check"],
        &["scene", "check", "a", "b"],
        &["scene", "check", "a", "--json"],
        &["scene", "render", "a"],
    ] {
        let out = cli(&[args, &["--errors", "json"]].concat());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(text.contains("\"code\": \"invalid_arguments\""), "{text}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Points that differ, but whose squared distance is no normal f32, are not reported
/// as the same point.
#[test]
fn a_distance_without_a_normal_square_says_which_way_it_fails() {
    for (line, column, part) in [
        (
            "x profile xy=0,0,1e23,0,0,1",
            18,
            "too far apart: the squared distance in metres overflows",
        ),
        (
            "x line a=0,0,0 b=1e-16,0,0",
            18,
            "too close: the squared distance in metres underflows",
        ),
        ("x path xyz=0,0,0,1e23,0,0 normal=0,0,1", 18, "overflows"),
        (
            "x camera eye=0,0,0 target=0,1e-16,0 fov=40",
            27,
            "underflows",
        ),
        ("x line a=5,0,0 b=5,0,0", 18, "are the same point in metres"),
    ] {
        assert_line_refused(line, column, part);
    }
}

/// `BASE` with its lines, words and numbers written another way.
const REWRITTEN: &str = "\r
   schema_version   1\r
sun\tlight  rgb=1.0,1,1e0   dir=1,1.0,10e-1\r
\r
wall patch size=10,10 center=-0,0,0 rot=0,0,0\r
rail line normal=0,0,1 b=1e2,0,0 a=0,0,0\r
square profile xy=0,0,1,0,1,1,0,1\r
paint mat spec=4e-2 metal=0 rough=0.50 rgb=1,0,0\r
cam camera up=0,0,1 fov=40.0 target=0,0,0 eye=0,-100,0\r
ball sphere show=1 scale=1 pos=0,0,0 r=10";

const CANONICAL: &str = "schema_version 1
ball sphere r=10 show=1
cam camera eye=0,-100,0 fov=40 target=0,0,0
paint mat rgb=1,0,0 rough=0.5
rail line a=0,0,0 b=100,0,0
square profile xy=0,0,1,0,1,1,0,1
sun light dir=1,1,1
wall patch center=0,0,0 size=10,10
";

#[test]
fn format_writes_one_text_for_one_scene() {
    assert_eq!(format(BASE.as_bytes()).unwrap(), CANONICAL);
    assert_eq!(format(REWRITTEN.as_bytes()).unwrap(), CANONICAL);
    // A key that looks like a default but is required stays.
    let kept = "b mat rgb=1,1,1 rough=1\nc path normal=0,0,1 xyz=0,0,0,1,0,0\n";
    let text = format(format!("{BASE}{kept}").as_bytes()).unwrap();
    assert!(text.contains("\nb mat rgb=1,1,1 rough=1\n"), "{text}");
    assert!(
        text.contains("\nc path normal=0,0,1 xyz=0,0,0,1,0,0\n"),
        "{text}"
    );
}

#[test]
fn a_formatted_scene_is_a_fixed_point() {
    // Every operation, values at both ends of the number forms and a name such as `nan`.
    let all = format!(
        "{BASE}nan box size=2e9,30,30 bevel=1.5 pos=1e-7,-0.0,3e8 mat=paint scale=2.50
         c cylinder r=2 h=30 rot=0,90,0
         d capsule a=0,0,0 b=0,0,10 r=2
         e torus major=10 minor=2
         f union a=ball b=nan chamfer=1
         g difference b=c a=nan
         h intersection a=ball b=c
         i smooth_union a=ball b=c k=2
         j loft sections=square,square heights=0,5 twist=-0 end_scale=0.5
         k sweep profile=square path=bend
         l place part=ball on=wall spacing=10,20 seam=0,1
         m place part=ball on=rail count=65535 seam=1 show=0
         bend arc center=0,0,0 r=5 start=0 angle=90
         n band center=0,0,0 r=5 start=0 angle=90 h=2
"
    );
    let examples = EXAMPLES.map(|(_, text)| text);
    for source in examples.into_iter().chain([all.as_str()]) {
        let once = format(source.as_bytes()).unwrap();
        assert_eq!(format(once.as_bytes()).unwrap(), once);
        assert_eq!(check(once.as_bytes()), check(source.as_bytes()));
        assert_eq!(diff(source.as_bytes(), once.as_bytes()).unwrap(), []);
    }
    let once = format(all.as_bytes()).unwrap();
    let line = "nan box bevel=1.5 mat=paint pos=1e-7,0,300000000 scale=2.5 size=2e9,30,30\n";
    assert!(once.contains(line), "{once}");
    assert!(once.contains("count=65535"), "{once}");
}

/// Written numbers can grow, so a file near a limit may have no canonical form.
#[test]
fn a_canonical_form_over_a_limit_is_refused() {
    let points: Vec<_> = (0..1500).map(|i| format!("{i},1e8,0")).collect();
    let line = format!("p path xyz={} normal=0,0,1", points.join(","));
    assert!(line.len() <= 16 << 10);
    let source = format!("{BASE}{line}\n");
    assert!(check(source.as_bytes()).is_ok());
    let error = format(source.as_bytes()).unwrap_err();
    assert_eq!((error.line, error.column), (9, 1), "{error}");
    assert!(error.reason.contains("canonical form"), "{error}");
}

fn changed(name: &str, old_line: u32, new_line: u32) -> Change {
    Change::Changed {
        name: name.to_owned(),
        old_line,
        new_line,
    }
}

#[test]
fn diff_ignores_how_a_scene_is_written() {
    assert_eq!(diff(BASE.as_bytes(), REWRITTEN.as_bytes()).unwrap(), []);
}

#[test]
fn diff_lists_exactly_the_edited_object() {
    let old = format!("{BASE}b box size=10,10,10 mat=paint show=1\nu union a=ball b=b\n");
    // An edit of one value of one object, also of one that others refer to.
    for (from, to, name, line) in [
        ("sphere r=10", "sphere r=11", "ball", 2),
        ("rgb=1,0,0", "rgb=0,1,0", "paint", 5),
        ("xy=0,0,1,0,1,1,0,1", "xy=0,0,1,0,1,1,0,2", "square", 6),
        ("b=100,0,0", "b=100,0,0 rot=0,0,1", "rail", 7),
        ("union a=ball b=b", "union a=b b=ball", "u", 10),
        ("union", "intersection", "u", 10),
        ("mat=paint show=1", "show=1", "b", 9),
    ] {
        assert_eq!(old.matches(from).count(), 1, "{from}");
        let new = old.replace(from, to);
        let changes = diff(old.as_bytes(), new.as_bytes()).unwrap();
        assert_eq!(changes, [changed(name, line, line)], "{from} to {to}");
    }
}

#[test]
fn diff_lists_added_removed_and_changed_objects_in_the_order_of_names() {
    let old = format!("{BASE}m sphere r=1\nz sphere r=1\nu union a=ball b=m\n");
    // `m` is renamed to `a1`, which also changes what refers to it, and `z` moves.
    let new = format!("{BASE}z sphere r=2\nu union a=ball b=a1\na1 sphere r=1\n");
    let changes = diff(old.as_bytes(), new.as_bytes()).unwrap();
    let added = Change::Added {
        name: "a1".to_owned(),
        line: 11,
    };
    let removed = Change::Removed {
        name: "m".to_owned(),
        line: 9,
    };
    assert_eq!(
        changes,
        [added, removed, changed("u", 11, 10), changed("z", 10, 9)]
    );
}

#[test]
fn diff_says_which_file_has_a_fault() {
    let bad = "schema_version 2\n";
    let old = diff(bad.as_bytes(), BASE.as_bytes()).unwrap_err();
    assert!(matches!(&old, DiffError::Old(e) if e.line == 1), "{old}");
    let new = diff(BASE.as_bytes(), bad.as_bytes()).unwrap_err();
    assert!(matches!(&new, DiffError::New(e) if e.line == 1), "{new}");
}

#[test]
fn scene_fmt_prints_the_canonical_form_and_checks_for_it() {
    let dir = directory();
    let [messy, clean] = ["messy.s3d", "clean.s3d"].map(|name| dir.join(name));
    fs::write(&messy, REWRITTEN).unwrap();
    fs::write(&clean, CANONICAL).unwrap();
    let [messy, clean] = [&messy, &clean].map(|path| path.to_str().unwrap());

    let out = cli(&["scene", "fmt", messy]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, CANONICAL.as_bytes());
    // The file stays as it is.
    assert_eq!(fs::read_to_string(messy).unwrap(), REWRITTEN);

    let out = cli(&["scene", "fmt", clean, "--check"]);
    assert_eq!((out.status.code(), out.stdout.len()), (Some(0), 0));
    let out = cli(&["scene", "fmt", "--check", messy, "--errors", "json"]);
    assert_eq!(out.status.code(), Some(1));
    let error = String::from_utf8(out.stderr).unwrap();
    assert!(error.contains("\"code\": \"not_canonical\""), "{error}");
    assert!(error.contains("messy.s3d"), "{error}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn scene_diff_prints_the_objects_and_names_a_faulty_file() {
    let dir = directory();
    let write = |name: &str, text: &str| {
        let path = dir.join(name);
        fs::write(&path, text).unwrap();
        path.to_str().unwrap().to_owned()
    };
    let old = write("old.s3d", BASE);
    let same = write("same.s3d", REWRITTEN);
    let new = write("new.s3d", &BASE.replace("r=10", "r=12"));
    let bad = write("bad.s3d", "schema_version 2\n");

    let out = cli(&["scene", "diff", &old, &same]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"No object differs.\n");
    let out = cli(&["scene", "diff", &old, &new]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"changed ball (old line 2, new line 2)\n");
    for args in [[&bad, &old], [&old, &bad]] {
        let out = cli(&["scene", "diff", args[0], args[1]]);
        assert_eq!(out.status.code(), Some(2));
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(error.contains("bad.s3d:1:16"), "{error}");
    }
    for args in [
        &["scene", "diff", &old][..],
        &["scene", "diff", &old, &new, "--check"],
        &["scene", "check", &old, "--check"],
        &["scene", "fmt", &old, "--out", "x"],
    ] {
        assert_eq!(cli(args).status.code(), Some(2), "{args:?}");
    }
    fs::remove_dir_all(dir).unwrap();
}
