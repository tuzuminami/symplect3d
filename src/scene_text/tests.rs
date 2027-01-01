//! The records that the checks hand to the builder. `tests/scene_text.rs` covers the
//! public behavior and the refusals.

use super::lex::Pos;
use super::record::*;
use super::{lex, parse};

const SCENE: &str = "schema_version 1
hole difference b=pin a=block chamfer=1 show=1
block box size=40,20,10 pos=-0,1.5,-2e1 rot=0,90,0 scale=2 mat=clay
pin cylinder r=2 h=30
clay mat rgb=0.5,0.25,0 rough=1
row line a=-50,0,0 b=50,0,0 rot=0,0,90
pins place part=pin on=row spacing=10 seam=6
area patch center=0,0,0 size=90,40
grid place part=pin on=area count=3,2 seam=0,1
view camera eye=0,-100,0 target=0,0,0 fov=40
sun light dir=0,0,1
";

#[test]
fn records_hold_typed_values_names_and_positions() {
    let spec = parse::parse(SCENE.as_bytes()).unwrap();
    let names: Vec<_> = spec.definitions.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        names,
        ["hole", "block", "pin", "clay", "row", "pins", "area", "grid", "view", "sun"]
    );
    let lines: Vec<_> = spec.definitions.iter().map(|d| d.pos.line).collect();
    assert_eq!(lines, (2..12).collect::<Vec<_>>());
    assert_eq!(spec.definitions[0].op_pos, Pos { line: 2, column: 6 });

    let Item::Shape(hole) = &spec.definitions[0].item else {
        panic!("hole is a shape");
    };
    assert!(hole.show && hole.material.is_none());
    assert_eq!(hole.scale, 1.0);
    // Forward references, with `a` and `b` taken by key and not by their order.
    let Geometry::Boolean { op, a, b, edge } = &hole.geometry else {
        panic!("hole is a boolean");
    };
    assert_eq!((*op, a.index, b.index), (Boolean::Difference, 1, 2));
    assert_eq!(*edge, Some(Edge::Chamfer(1.0)));
    assert_eq!(
        b.pos,
        Pos {
            line: 2,
            column: 19
        }
    );

    let Item::Shape(block) = &spec.definitions[1].item else {
        panic!("block is a shape");
    };
    // Millimetres and degrees as written, with -0 stored as 0.
    assert_eq!(
        block.pos.map(f32::to_bits),
        [0.0, 1.5, -20.0].map(f32::to_bits)
    );
    assert_eq!(block.rot, [0.0, 90.0, 0.0]);
    assert_eq!(block.scale, 2.0);
    assert_eq!(block.material.unwrap().index, 3);
    assert!(!block.show);

    let Item::Material(clay) = &spec.definitions[3].item else {
        panic!("clay is a material");
    };
    assert_eq!((clay.rough, clay.metal, clay.spec), (1.0, 0.0, 0.04));

    let Item::Shape(pins) = &spec.definitions[5].item else {
        panic!("pins is a shape");
    };
    assert!(matches!(
        &pins.geometry,
        Geometry::Place { repeat: Repeat::Spacing(s), seam, .. } if s == &[10.0] && seam == &[6.0]
    ));
    let Item::Shape(grid) = &spec.definitions[7].item else {
        panic!("grid is a shape");
    };
    assert!(matches!(
        &grid.geometry,
        Geometry::Place { repeat: Repeat::Count(c), seam, .. } if c == &[3, 2] && seam == &[0.0, 1.0]
    ));

    let Item::Camera(view) = &spec.definitions[8].item else {
        panic!("view is a camera");
    };
    assert_eq!((view.fov, view.up), (40.0, [0.0, 0.0, 1.0]));
    let Item::Light(sun) = &spec.definitions[9].item else {
        panic!("sun is a light");
    };
    assert_eq!((sun.dir, sun.rgb), ([0.0, 0.0, 1.0], [1.0; 3]));
}

#[test]
fn numbers_follow_the_grammar() {
    for text in [
        "0", "-0", "7", "120", "0.5", "-12.25", "1e3", "1E+3", "2.5e-3",
    ] {
        assert!(lex::is_number(text), "{text}");
    }
    for text in [
        "", "-", "+1", "01", "-01", ".5", "5.", "1e", "1e+", "1.e2", "0x1", "1_000", "--1", "1-",
        "e3", "nan", "inf",
    ] {
        assert!(!lex::is_number(text), "{text}");
    }
}
