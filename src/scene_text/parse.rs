//! From lines to typed records: first the names, operations and keys of every line,
//! then the values, once every name is known.

use std::collections::HashMap;

use super::graph;
use super::lex::{self, quote, Pos, Token};
use super::record::*;
use super::{SceneError, MAX_DEFINITIONS, MAX_NAME_BYTES, MAX_PROFILE_VERTICES, MAX_SURFACES};

/// The name that only the ground of a scene can have.
const GROUND: &str = "ground";

/// What a definition is, which decides where its name can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Material,
    Shape,
    Curve,
    Surface,
    Profile,
    Camera,
    Light,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Material => "a material",
            Kind::Shape => "a shape",
            Kind::Curve => "a curve",
            Kind::Surface => "a surface guide",
            Kind::Profile => "a profile",
            Kind::Camera => "a camera",
            Kind::Light => "a light",
        }
    }
}

/// The kinds that a reference accepts, with their name for messages.
type Expected = (&'static [Kind], &'static str);

const SHAPE: Expected = (&[Kind::Shape], "shape");
const MATERIAL: Expected = (&[Kind::Material], "material");
const PROFILE: Expected = (&[Kind::Profile], "profile");
const CURVE: Expected = (&[Kind::Curve], "line, path or arc");
const GUIDE: Expected = (&[Kind::Curve, Kind::Surface], "guide");

/// Every operation, its kind and its own keys.
const OPERATIONS: [(&str, Kind, &[&str]); 21] = [
    ("mat", Kind::Material, &["rgb", "rough", "metal", "spec"]),
    ("sphere", Kind::Shape, &["r"]),
    ("box", Kind::Shape, &["size", "chamfer", "bevel"]),
    ("cylinder", Kind::Shape, &["r", "h"]),
    ("capsule", Kind::Shape, &["a", "b", "r"]),
    ("torus", Kind::Shape, &["major", "minor"]),
    ("union", Kind::Shape, &["a", "b", "chamfer", "bevel"]),
    ("difference", Kind::Shape, &["a", "b", "chamfer", "bevel"]),
    ("intersection", Kind::Shape, &["a", "b", "chamfer", "bevel"]),
    ("smooth_union", Kind::Shape, &["a", "b", "k"]),
    (
        "loft",
        Kind::Shape,
        &["sections", "heights", "twist", "end_scale"],
    ),
    (
        "sweep",
        Kind::Shape,
        &["profile", "path", "twist", "end_scale"],
    ),
    (
        "place",
        Kind::Shape,
        &["part", "on", "count", "spacing", "seam"],
    ),
    ("profile", Kind::Profile, &["xy"]),
    ("line", Kind::Curve, &["a", "b", "normal"]),
    ("path", Kind::Curve, &["xyz", "normal"]),
    ("arc", Kind::Curve, &["center", "r", "start", "angle"]),
    ("patch", Kind::Surface, &["center", "size"]),
    (
        "band",
        Kind::Surface,
        &["center", "r", "start", "angle", "h"],
    ),
    ("camera", Kind::Camera, &["eye", "target", "fov", "up"]),
    ("light", Kind::Light, &["dir", "rgb"]),
];

/// Keys that every shape takes besides its own.
const SHAPE_KEYS: [&str; 5] = ["pos", "rot", "scale", "mat", "show"];
/// Key that every guide takes besides its own.
const GUIDE_KEYS: [&str; 1] = ["rot"];

fn common_keys(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Shape => &SHAPE_KEYS,
        Kind::Curve | Kind::Surface => &GUIDE_KEYS,
        _ => &[],
    }
}

pub(super) struct Field<'a> {
    pub key: Token<'a>,
    /// At least one element.
    pub value: Vec<Token<'a>>,
}

/// A line whose name, operation and keys are valid.
pub(super) struct Record<'a> {
    pub name: Token<'a>,
    pub op: Token<'a>,
    kind: Kind,
    /// At most one per key of the operation.
    pub fields: Vec<Field<'a>>,
}

/// Checks one line and returns its record.
fn record<'a>(
    name: Token<'a>,
    mut words: impl Iterator<Item = Token<'a>>,
) -> Result<Record<'a>, SceneError> {
    if name.text == "schema_version" {
        let reason = "'schema_version' is reserved for the header, which appears once";
        return Err(name.pos.error(reason));
    }
    if !lex::is_name(name.text) {
        let reason = format!(
            "{} is not a valid name: use a lowercase letter, then lowercase letters, \
             digits or '_'",
            quote(name.text)
        );
        return Err(name.pos.error(reason));
    }
    if name.text.len() > MAX_NAME_BYTES {
        let reason = format!("name is longer than {MAX_NAME_BYTES} bytes");
        return Err(name.pos.error(reason));
    }
    let Some(op) = words.next() else {
        let reason = format!("missing operation after {}", quote(name.text));
        return Err(name.pos.error(reason));
    };
    let Some(&(_, kind, keys)) = OPERATIONS.iter().find(|(known, ..)| *known == op.text) else {
        let known: Vec<_> = OPERATIONS.iter().map(|(known, ..)| *known).collect();
        let reason = format!(
            "unknown operation {} (expected one of: {})",
            quote(op.text),
            known.join(", ")
        );
        return Err(op.pos.error(reason));
    };
    if name.text == GROUND && kind != Kind::Shape {
        let reason = format!("'{GROUND}' is reserved for the ground, which is a shape");
        return Err(name.pos.error(reason));
    }
    let mut fields: Vec<Field> = Vec::new();
    for word in words {
        let (key, value) = lex::key_value(word)?;
        if !keys.contains(&key.text) && !common_keys(kind).contains(&key.text) {
            let reason = format!(
                "unknown key {} for {} (expected one of: {})",
                quote(key.text),
                op.text,
                [keys, common_keys(kind)].concat().join(", ")
            );
            return Err(key.pos.error(reason));
        }
        if let Some(first) = fields.iter().find(|field| field.key.text == key.text) {
            let reason = format!(
                "duplicate key '{}' (first at column {})",
                key.text, first.key.pos.column
            );
            return Err(key.pos.error(reason));
        }
        fields.push(Field { key, value });
    }
    Ok(Record {
        name,
        op,
        kind,
        fields,
    })
}

/// Reads the header and every line.
pub(super) fn records(source: &[u8]) -> Result<Vec<Record<'_>>, SceneError> {
    let mut records: Vec<Record> = Vec::new();
    let mut header = false;
    for (line, bytes) in lex::lines(source)? {
        let mut words = lex::words(line, bytes)?;
        let Some(first) = words.next() else {
            continue;
        };
        if !header {
            if first.text != "schema_version" {
                let reason = "expected the header 'schema_version 1'";
                return Err(first.pos.error(reason));
            }
            let Some(version) = words.next() else {
                return Err(first.pos.error("missing version after 'schema_version'"));
            };
            if version.text != "1" {
                let reason = format!("unsupported schema_version {}", quote(version.text));
                return Err(version.pos.error(reason));
            }
            if let Some(extra) = words.next() {
                let reason = format!("unexpected {} after the header", quote(extra.text));
                return Err(extra.pos.error(reason));
            }
            header = true;
            continue;
        }
        if records.len() == MAX_DEFINITIONS {
            let reason = format!("more than {MAX_DEFINITIONS} definitions");
            return Err(first.pos.error(reason));
        }
        records.push(record(first, words)?);
    }
    if !header {
        let reason = "missing the header 'schema_version 1'";
        return Err(lex::end_of(source).error(reason));
    }
    Ok(records)
}

/// The values of one record.
struct Values<'r, 'a> {
    record: &'r Record<'a>,
    names: &'r HashMap<&'a str, usize>,
    records: &'r [Record<'a>],
}

impl<'r, 'a> Values<'r, 'a> {
    fn find(&self, key: &str) -> Option<&'r Field<'a>> {
        self.record.fields.iter().find(|f| f.key.text == key)
    }

    fn need(&self, key: &str) -> Result<&'r Field<'a>, SceneError> {
        self.find(key).ok_or_else(|| {
            let reason = format!(
                "{} {} needs the key '{key}'",
                self.record.op.text,
                quote(self.record.name.text)
            );
            self.record.op.pos.error(reason)
        })
    }

    /// The elements of a field that takes exactly `count`.
    fn exactly(field: &'r Field<'a>, count: usize) -> Result<&'r [Token<'a>], SceneError> {
        if field.value.len() == count {
            return Ok(&field.value);
        }
        let plural = if count == 1 { "value" } else { "values" };
        let reason = format!(
            "'{}' takes {count} {plural}, got {}",
            field.key.text,
            field.value.len()
        );
        // The first element too many, or else the key.
        let pos = field.value.get(count).map_or(field.key.pos, |t| t.pos);
        Err(pos.error(reason))
    }

    fn one(&self, key: &str) -> Result<Token<'a>, SceneError> {
        Ok(Self::exactly(self.need(key)?, 1)?[0])
    }

    fn reference(&self, token: Token, (kinds, what): Expected) -> Result<Ref, SceneError> {
        let Some(&index) = self.names.get(token.text) else {
            let reason = format!("unknown reference {} (expected {what})", quote(token.text));
            return Err(token.pos.error(reason));
        };
        let kind = self.records[index].kind;
        if !kinds.contains(&kind) {
            let reason = format!("{} is {} (expected {what})", quote(token.text), kind.name());
            return Err(token.pos.error(reason));
        }
        Ok(Ref {
            index,
            pos: token.pos,
        })
    }

    fn one_reference(&self, key: &str, expected: Expected) -> Result<Ref, SceneError> {
        self.reference(self.one(key)?, expected)
    }

    fn vector<const N: usize>(
        field: &'r Field<'a>,
        element: Element,
    ) -> Result<[f32; N], SceneError> {
        let tokens = Self::exactly(field, N)?;
        let mut vector = [0.0; N];
        for (slot, &token) in vector.iter_mut().zip(tokens) {
            *slot = element(token)?;
        }
        Ok(vector)
    }

    fn list(field: &'r Field<'a>, element: Element) -> Result<Vec<f32>, SceneError> {
        field.value.iter().map(|&token| element(token)).collect()
    }

    fn scalar(&self, key: &str, element: Element) -> Result<f32, SceneError> {
        element(self.one(key)?)
    }

    fn point(&self, key: &str) -> Result<[f32; 3], SceneError> {
        Self::vector(self.need(key)?, length)
    }

    fn optional<T>(
        &self,
        key: &str,
        default: T,
        read: impl FnOnce(&'r Field<'a>) -> Result<T, SceneError>,
    ) -> Result<T, SceneError> {
        self.find(key).map_or(Ok(default), read)
    }

    fn optional_scalar(
        &self,
        key: &str,
        default: f32,
        element: Element,
    ) -> Result<f32, SceneError> {
        self.optional(key, default, |field| element(Self::exactly(field, 1)?[0]))
    }

    /// `chamfer` or `bevel` if the record has one, with its token.
    fn edge(&self) -> Result<Option<(Edge, Token<'a>)>, SceneError> {
        let mut edge: Option<(Edge, Token)> = None;
        for field in &self.record.fields {
            let make = match field.key.text {
                "chamfer" => Edge::Chamfer,
                "bevel" => Edge::Bevel,
                _ => continue,
            };
            if edge.is_some() {
                let reason = "'chamfer' and 'bevel' exclude each other";
                return Err(field.key.pos.error(reason));
            }
            let token = Self::exactly(field, 1)?[0];
            edge = Some((make(positive(token)?), token));
        }
        Ok(edge)
    }
}

type Element = fn(Token) -> Result<f32, SceneError>;

/// A finite number that is zero only if the text says zero.
fn number(token: Token) -> Result<f32, SceneError> {
    let Token { text, pos } = token;
    if lex::is_non_finite(text) {
        return Err(pos.error(format!("non-finite number {}", quote(text))));
    }
    // `key_value` let only numbers and names through, and no name starts like a number.
    if !text.starts_with(|c: char| c == '-' || c.is_ascii_digit()) {
        return Err(pos.error(format!("expected a number, got {}", quote(text))));
    }
    let value: f32 = text
        .parse()
        .map_err(|_| pos.error(format!("{} is not a number", quote(text))))?;
    if !value.is_finite() {
        let reason = format!("non-finite number: {} is too large for f32", quote(text));
        return Err(pos.error(reason));
    }
    if value == 0.0 {
        let digits = text.split(['e', 'E']).next().unwrap_or_default();
        if digits.bytes().any(|b| matches!(b, b'1'..=b'9')) {
            let reason = format!("{} underflows to zero", quote(text));
            return Err(pos.error(reason));
        }
        // Stores -0 as 0.
        return Ok(0.0);
    }
    Ok(value)
}

/// A number that stays nonzero after the change of its unit.
fn converted(token: Token, convert: fn(f32) -> f32, unit: &str) -> Result<f32, SceneError> {
    let value = number(token)?;
    if value != 0.0 && convert(value) == 0.0 {
        let reason = format!("{} underflows to zero in {unit}", quote(token.text));
        return Err(token.pos.error(reason));
    }
    Ok(value)
}

/// A coordinate or offset in mm.
fn length(token: Token) -> Result<f32, SceneError> {
    converted(token, metres, "metres")
}

fn angle(token: Token) -> Result<f32, SceneError> {
    converted(token, radians, "radians")
}

fn check_that(value: f32, token: Token, holds: bool, wanted: &str) -> Result<f32, SceneError> {
    if holds {
        return Ok(value);
    }
    let reason = format!("{} is out of range: must be {wanted}", quote(token.text));
    Err(token.pos.error(reason))
}

/// A length above zero.
fn positive(token: Token) -> Result<f32, SceneError> {
    let value = length(token)?;
    check_that(value, token, value > 0.0, "above 0")
}

/// A factor above zero, without a unit.
fn factor(token: Token) -> Result<f32, SceneError> {
    let value = number(token)?;
    check_that(value, token, value > 0.0, "above 0")
}

fn gap(token: Token) -> Result<f32, SceneError> {
    let value = length(token)?;
    check_that(value, token, value >= 0.0, "0 or more")
}

fn fraction(token: Token) -> Result<f32, SceneError> {
    let value = number(token)?;
    check_that(value, token, (0.0..=1.0).contains(&value), "from 0 to 1")
}

fn roughness(token: Token) -> Result<f32, SceneError> {
    let value = number(token)?;
    check_that(
        value,
        token,
        (0.05..=1.0).contains(&value),
        "from 0.05 to 1",
    )
}

fn intensity(token: Token) -> Result<f32, SceneError> {
    let value = number(token)?;
    check_that(value, token, value >= 0.0, "0 or more")
}

fn sweep_angle(token: Token) -> Result<f32, SceneError> {
    let value = angle(token)?;
    let holds = value > 0.0 && value <= 360.0;
    check_that(value, token, holds, "above 0 and at most 360")
}

fn field_of_view(token: Token) -> Result<f32, SceneError> {
    let value = angle(token)?;
    let holds = value > 0.0 && value < 180.0;
    check_that(value, token, holds, "above 0 and below 180")
}

fn count(token: Token) -> Result<u32, SceneError> {
    let digits = token.text.bytes().all(|b| b.is_ascii_digit());
    if !digits || token.text.starts_with('0') {
        let reason = format!("expected a positive integer, got {}", quote(token.text));
        return Err(token.pos.error(reason));
    }
    match token.text.parse() {
        Ok(count) if u64::from(count) <= MAX_SURFACES => Ok(count),
        _ => {
            let reason = format!("count is above the limit of {MAX_SURFACES}");
            Err(token.pos.error(reason))
        }
    }
}

/// A direction that is not zero.
fn direction(field: &Field) -> Result<[f32; 3], SceneError> {
    let vector: [f32; 3] = Values::vector(field, number)?;
    if vector == [0.0; 3] {
        let reason = format!("'{}' cannot be zero", field.key.text);
        return Err(field.value[0].pos.error(reason));
    }
    Ok(vector)
}

/// Why two points in mm are not apart as the geometry sees them: the squared length
/// between them in metres has to be a normal f32, or it has no direction.
fn not_apart<const N: usize>(a: [f32; N], b: [f32; N]) -> Option<&'static str> {
    let between: [f32; N] = std::array::from_fn(|i| metres(b[i]) - metres(a[i]));
    let squared: f32 = between.iter().map(|d| d * d).sum();
    if squared.is_normal() {
        None
    } else if between == [0.0; N] {
        Some("the same point in metres")
    } else if squared.is_finite() {
        Some("too close: the squared distance in metres underflows f32")
    } else {
        Some("too far apart: the squared distance in metres overflows f32")
    }
}

fn material(values: &Values) -> Result<Material, SceneError> {
    Ok(Material {
        rgb: Values::vector(values.need("rgb")?, fraction)?,
        rough: values.scalar("rough", roughness)?,
        metal: values.optional_scalar("metal", 0.0, fraction)?,
        spec: values.optional_scalar("spec", 0.04, fraction)?,
    })
}

fn box_geometry(values: &Values) -> Result<Geometry, SceneError> {
    let size: [f32; 3] = Values::vector(values.need("size")?, positive)?;
    let edge = values.edge()?;
    if let Some((Edge::Chamfer(width) | Edge::Bevel(width), token)) = edge {
        let half = metres(size[0].min(size[1]).min(size[2])) * 0.5;
        let wanted = "below half of the shortest side";
        check_that(width, token, metres(width) < half, wanted)?;
    }
    Ok(Geometry::Box {
        size,
        edge: edge.map(|(edge, _)| edge),
    })
}

fn capsule(values: &Values) -> Result<Geometry, SceneError> {
    let a = values.point("a")?;
    let b = values.point("b")?;
    let r = values.scalar("r", positive)?;
    // The same arithmetic and bound as the capsule of `sdf`, which cannot draw a shorter axis.
    let [x, y, z] = std::array::from_fn(|i| metres(b[i]) - metres(a[i]));
    let squared = x * x + y * y + z * z;
    if !(squared >= 1e-8 && squared.is_finite()) {
        let reason = "the ends of the capsule must be at least 0.1 mm apart and a finite distance";
        return Err(values.need("b")?.value[0].pos.error(reason));
    }
    Ok(Geometry::Capsule { a, b, r })
}

fn boolean(values: &Values, op: Boolean) -> Result<Geometry, SceneError> {
    let a = values.one_reference("a", SHAPE)?;
    let b = values.one_reference("b", SHAPE)?;
    let edge = values.edge()?.map(|(edge, _)| edge);
    if a.index == b.index && (edge.is_some() || op == Boolean::Difference) {
        let reason = "'a' and 'b' are the same shape, which only a plain union, \
                      intersection or smooth_union can take";
        return Err(b.pos.error(reason));
    }
    Ok(Geometry::Boolean { op, a, b, edge })
}

fn loft(values: &Values) -> Result<Geometry, SceneError> {
    let field = values.need("sections")?;
    if field.value.len() < 2 {
        return Err(field.key.pos.error("a loft needs at least 2 sections"));
    }
    let sections = field
        .value
        .iter()
        .map(|&token| values.reference(token, PROFILE))
        .collect::<Result<Vec<_>, _>>()?;
    let heights_field = values.need("heights")?;
    let tokens = Values::exactly(heights_field, sections.len())?;
    let heights = Values::list(heights_field, length)?;
    for (pair, &token) in heights.windows(2).zip(&tokens[1..]) {
        let above = metres(pair[1]) > metres(pair[0]);
        check_that(pair[1], token, above, "above the height before")?;
    }
    Ok(Geometry::Loft {
        sections,
        heights,
        twist: values.optional_scalar("twist", 0.0, angle)?,
        end_scale: values.optional_scalar("end_scale", 1.0, factor)?,
        pos: field.key.pos,
    })
}

fn place(values: &Values) -> Result<Geometry, SceneError> {
    let part = values.one_reference("part", SHAPE)?;
    let on = values.one_reference("on", GUIDE)?;
    // A curve has one direction to repeat along, a surface two.
    let axes = if values.records[on.index].kind == Kind::Curve {
        1
    } else {
        2
    };
    let seam_field = values.need("seam")?;
    Values::exactly(seam_field, axes)?;
    let seam = Values::list(seam_field, gap)?;
    let repeat = match (values.find("count"), values.find("spacing")) {
        (Some(field), None) => {
            let tokens = Values::exactly(field, axes)?;
            let counts = tokens
                .iter()
                .map(|&token| count(token))
                .collect::<Result<_, _>>()?;
            Repeat::Count(counts)
        }
        (None, Some(field)) => {
            Values::exactly(field, axes)?;
            Repeat::Spacing(Values::list(field, positive)?)
        }
        (Some(count), Some(spacing)) => {
            let later = count.key.pos.column.max(spacing.key.pos.column);
            let pos = Pos {
                column: later,
                ..count.key.pos
            };
            return Err(pos.error("'count' and 'spacing' exclude each other"));
        }
        (None, None) => {
            let reason = "place needs either 'count' or 'spacing'";
            return Err(values.record.op.pos.error(reason));
        }
    };
    Ok(Geometry::Place {
        part,
        on,
        repeat,
        seam,
    })
}

fn geometry(values: &Values) -> Result<Geometry, SceneError> {
    let scalar = |key, element| values.scalar(key, element);
    Ok(match values.record.op.text {
        "sphere" => Geometry::Sphere {
            r: scalar("r", positive)?,
        },
        "box" => box_geometry(values)?,
        "cylinder" => Geometry::Cylinder {
            r: scalar("r", positive)?,
            h: scalar("h", positive)?,
        },
        "capsule" => capsule(values)?,
        "torus" => {
            let major = scalar("major", positive)?;
            let token = values.one("minor")?;
            let minor = positive(token)?;
            let below = metres(minor) < metres(major);
            check_that(minor, token, below, "below 'major'")?;
            Geometry::Torus { major, minor }
        }
        "union" => boolean(values, Boolean::Union)?,
        "difference" => boolean(values, Boolean::Difference)?,
        "intersection" => boolean(values, Boolean::Intersection)?,
        "smooth_union" => Geometry::SmoothUnion {
            a: values.one_reference("a", SHAPE)?,
            b: values.one_reference("b", SHAPE)?,
            k: scalar("k", positive)?,
        },
        "loft" => loft(values)?,
        "sweep" => Geometry::Sweep {
            profile: values.one_reference("profile", PROFILE)?,
            path: values.one_reference("path", CURVE)?,
            twist: values.optional_scalar("twist", 0.0, angle)?,
            end_scale: values.optional_scalar("end_scale", 1.0, factor)?,
        },
        // `record` accepts no other operation of a shape.
        _ => place(values)?,
    })
}

fn shape(values: &Values) -> Result<Shape, SceneError> {
    let show = match values.find("show") {
        None => false,
        Some(field) => {
            let token = Values::exactly(field, 1)?[0];
            match token.text {
                "0" => false,
                "1" => true,
                other => {
                    let reason = format!("'show' is 0 or 1, got {}", quote(other));
                    return Err(token.pos.error(reason));
                }
            }
        }
    };
    let material = values.optional("mat", None, |field| {
        let token = Values::exactly(field, 1)?[0];
        values.reference(token, MATERIAL).map(Some)
    })?;
    Ok(Shape {
        geometry: geometry(values)?,
        pos: values.optional("pos", [0.0; 3], |f| Values::vector(f, length))?,
        rot: values.optional("rot", [0.0; 3], |f| Values::vector(f, angle))?,
        scale: values.optional_scalar("scale", 1.0, factor)?,
        material,
        show,
    })
}

fn profile(values: &Values) -> Result<Vec<[f32; 2]>, SceneError> {
    let field = values.need("xy")?;
    if let Some(extra) = field.value.get(2 * MAX_PROFILE_VERTICES) {
        let reason = format!("a profile has at most {MAX_PROFILE_VERTICES} corners");
        return Err(extra.pos.error(reason));
    }
    if field.value.len() < 6 || field.value.len() % 2 != 0 {
        let reason = format!(
            "'xy' takes pairs of numbers for at least 3 corners, got {} numbers",
            field.value.len()
        );
        return Err(field.key.pos.error(reason));
    }
    let numbers = Values::list(field, length)?;
    let corners: Vec<[f32; 2]> = numbers.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    // The last corner is next to the first.
    for (index, &corner) in corners.iter().enumerate() {
        let next = (index + 1) % corners.len();
        if let Some(why) = not_apart(corner, corners[next]) {
            let reason = format!("two neighbouring corners are {why}");
            return Err(field.value[2 * index.max(next)].pos.error(reason));
        }
    }
    Ok(corners)
}

/// `start` and `angle` of an arc, whose two ends have to differ in radians.
fn arc_angles(values: &Values) -> Result<(f32, f32), SceneError> {
    let start = values.scalar("start", angle)?;
    let token = values.one("angle")?;
    let sweep = sweep_angle(token)?;
    let moves = radians(start) + radians(sweep) > radians(start);
    check_that(sweep, token, moves, "large enough to move from 'start'")?;
    Ok((start, sweep))
}

fn guide(values: &Values) -> Result<Guide, SceneError> {
    let scalar = |key, element| values.scalar(key, element);
    let path = match values.record.op.text {
        "line" => {
            let a = values.point("a")?;
            let b = values.point("b")?;
            if let Some(why) = not_apart(a, b) {
                let reason = format!("the ends of the line are {why}");
                return Err(values.need("b")?.value[0].pos.error(reason));
            }
            GuidePath::Line {
                a,
                b,
                normal: values.optional("normal", None, |f| direction(f).map(Some))?,
            }
        }
        "path" => {
            let field = values.need("xyz")?;
            if field.value.len() < 6 || field.value.len() % 3 != 0 {
                let reason = format!(
                    "'xyz' takes triples of numbers for at least 2 points, got {} numbers",
                    field.value.len()
                );
                return Err(field.key.pos.error(reason));
            }
            let numbers = Values::list(field, length)?;
            let points: Vec<[f32; 3]> = numbers
                .chunks_exact(3)
                .map(|p| [p[0], p[1], p[2]])
                .collect();
            let fault = points
                .windows(2)
                .enumerate()
                .find_map(|(i, pair)| Some((i, not_apart(pair[0], pair[1])?)));
            if let Some((index, why)) = fault {
                let reason = format!("two points in a row are {why}");
                return Err(field.value[3 * (index + 1)].pos.error(reason));
            }
            GuidePath::Polyline {
                points,
                normal: direction(values.need("normal")?)?,
            }
        }
        "arc" => {
            let center = values.point("center")?;
            let r = scalar("r", positive)?;
            let (start, angle) = arc_angles(values)?;
            GuidePath::Arc {
                center,
                r,
                start,
                angle,
            }
        }
        "patch" => GuidePath::Patch {
            center: values.point("center")?,
            size: Values::vector(values.need("size")?, positive)?,
        },
        // `record` accepts no other operation of a guide.
        _ => {
            let center = values.point("center")?;
            let r = scalar("r", positive)?;
            let (start, angle) = arc_angles(values)?;
            GuidePath::Band {
                center,
                r,
                start,
                angle,
                h: scalar("h", positive)?,
            }
        }
    };
    Ok(Guide {
        path,
        rot: values.optional("rot", [0.0; 3], |f| Values::vector(f, angle))?,
    })
}

fn camera(values: &Values) -> Result<Camera, SceneError> {
    let eye = values.point("eye")?;
    let target = values.point("target")?;
    let fov = values.scalar("fov", field_of_view)?;
    let up = values.optional("up", [0.0, 0.0, 1.0], direction)?;
    if let Some(why) = not_apart(eye, target) {
        let reason = format!("'eye' and 'target' are {why}");
        return Err(values.need("target")?.value[0].pos.error(reason));
    }
    // The angle to `up` is judged on the coordinates in metres that the renderer gets,
    // in f64 so that no square overflows.
    let [from, to] = [eye.map(metres), target.map(metres)];
    let view: [f64; 3] = std::array::from_fn(|i| f64::from(to[i]) - f64::from(from[i]));
    let above = up.map(f64::from);
    let side = [
        view[1] * above[2] - view[2] * above[1],
        view[2] * above[0] - view[0] * above[2],
        view[0] * above[1] - view[1] * above[0],
    ];
    let squared = |v: [f64; 3]| v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    // A sine of the angle below 1e-6 leaves no direction to the right that f32 can hold.
    if squared(side) <= 1e-12 * squared(view) * squared(above) {
        let (field, reason) = match values.find("up") {
            Some(field) => (field, "'up' is parallel to the view direction"),
            None => (
                values.need("target")?,
                "the view is parallel to the default up 0,0,1; give 'up', such as up=0,1,0",
            ),
        };
        return Err(field.value[0].pos.error(reason));
    }
    Ok(Camera {
        eye,
        target,
        fov,
        up,
    })
}

fn item(values: &Values) -> Result<Item, SceneError> {
    Ok(match values.record.kind {
        Kind::Material => Item::Material(material(values)?),
        Kind::Shape => Item::Shape(shape(values)?),
        Kind::Curve | Kind::Surface => Item::Guide(guide(values)?),
        Kind::Profile => Item::Profile(profile(values)?),
        Kind::Camera => Item::Camera(camera(values)?),
        Kind::Light => Item::Light(Light {
            dir: direction(values.need("dir")?)?,
            rgb: values.optional("rgb", [1.0; 3], |f| Values::vector(f, intensity))?,
        }),
    })
}

/// Checks a scene file and returns its records.
pub(super) fn parse(source: &[u8]) -> Result<Spec, SceneError> {
    build(&records(source)?, lex::end_of(source))
}

/// Checks the values of every line and what spans them. `end` is where a missing
/// definition belongs.
pub(super) fn build(records: &[Record], end: Pos) -> Result<Spec, SceneError> {
    let mut names = HashMap::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        if let Some(first) = names.insert(record.name.text, index) {
            let first = records[first].name.pos;
            let reason = format!(
                "duplicate name {} (first defined at line {}, column {})",
                quote(record.name.text),
                first.line,
                first.column
            );
            return Err(record.name.pos.error(reason));
        }
    }
    let mut definitions = Vec::with_capacity(records.len());
    let mut light = None;
    for record in records {
        if record.kind == Kind::Light {
            if let Some(first) = light.replace(record.name.pos) {
                let reason = format!("a scene has one light, already on line {}", first.line);
                return Err(record.op.pos.error(reason));
            }
        }
        let values = Values {
            record,
            names: &names,
            records,
        };
        definitions.push(Definition {
            name: record.name.text.to_owned(),
            pos: record.name.pos,
            op_pos: record.op.pos,
            item: item(&values)?,
        });
    }
    let spec = Spec { definitions };
    graph::check(&spec, end)?;
    Ok(spec)
}
