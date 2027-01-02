//! Scene files: a line-oriented text format that names every object.
//!
//! [`check`] reads a file and verifies its syntax, names, types, value ranges,
//! references and limits. It builds no geometry and renders nothing, so it cannot
//! tell whether the shapes themselves are sound, for example whether a profile is
//! convex or placed copies fit on their guide.
//!
//! ```
//! let text = "schema_version 1\n\
//!             ball sphere r=20 show=1\n\
//!             cam camera eye=0,-300,0 target=0,0,0 fov=35\n\
//!             sun light dir=-2,3,1\n";
//! let summary = symplect3d::scene_text::check(text.as_bytes()).unwrap();
//! assert_eq!(summary.cameras, ["cam"]);
//!
//! let error = symplect3d::scene_text::check(b"schema_version 1\nball ball r=2\n").unwrap_err();
//! assert_eq!((error.line, error.column), (2, 6));
//! ```
//!
//! # Format
//!
//! The first line that is not blank is `schema_version 1`. Every other line is blank
//! or defines one object as `name op key=value ...`, with no spaces inside a value
//! and `,` between the elements of a list. There are no comments, expressions or
//! includes. A name can be used before the line that defines it.
//!
//! Coordinates are right-handed with Z up, and the front of a scene is seen from -Y.
//! Lengths are in millimetres, angles in degrees and colors linear RGB. Conversion to
//! metres belongs to the output that needs it, such as the planned `scene evidence`.
//! The default `up` of a camera is `0,0,1`.
//!
//! A name is `[a-z][a-z0-9_]{0,63}`. The name `ground` is reserved for the ground of
//! the scene, which has to be a shape. The limit on how high the ground may reach is
//! not checked yet.

use std::fmt;

mod graph;
mod lex;
mod parse;
mod record;

/// Most bytes of a scene file.
pub const MAX_FILE_BYTES: usize = 1 << 20;
/// Most bytes of a line, without its line break.
const MAX_LINE_BYTES: usize = 16 << 10;
/// Most bytes of a name.
const MAX_NAME_BYTES: usize = 64;
const MAX_DEFINITIONS: usize = 4096;
/// Most definitions in a chain of references, such as a union of a union of a box.
const MAX_DEPTH: u32 = 64;
const MAX_PROFILE_VERTICES: usize = 256;
/// Most surfaces after every reference and placement is expanded.
const MAX_SURFACES: u64 = 65_535;
/// Most triangles of lofts after every reference and placement is expanded.
const MAX_TRIANGLES: u64 = 262_144;

/// The first fault of a scene file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SceneError {
    /// Line, counted from 1.
    pub line: u32,
    /// Byte of the line, counted from 1.
    pub column: u32,
    /// What is wrong there. The wording may change.
    pub reason: String,
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}:{} {}", self.line, self.column, self.reason)
    }
}

impl std::error::Error for SceneError {}

/// What a valid scene file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SceneSummary {
    /// Number of defined objects.
    pub definitions: usize,
    /// Names of the shapes with `show=1`, sorted.
    pub shown: Vec<String>,
    /// Names of the cameras, sorted.
    pub cameras: Vec<String>,
}

/// Checks the text of a scene file. The input may be any bytes.
///
/// Syntax faults come first, in the order of the lines, then faults of values and
/// references, then those of the scene as a whole.
///
/// # Errors
///
/// The first fault that is found, with its line and column.
pub fn check(source: &[u8]) -> Result<SceneSummary, SceneError> {
    let spec = parse::parse(source)?;
    let sorted = |keep: fn(&record::Item) -> bool| {
        let mut names: Vec<String> = spec
            .definitions
            .iter()
            .filter(|d| keep(&d.item))
            .map(|d| d.name.clone())
            .collect();
        names.sort_unstable();
        names
    };
    Ok(SceneSummary {
        definitions: spec.definitions.len(),
        shown: sorted(|item| matches!(item, record::Item::Shape(shape) if shape.show)),
        cameras: sorted(|item| matches!(item, record::Item::Camera(_))),
    })
}

#[cfg(test)]
mod tests;
