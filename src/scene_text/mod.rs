//! Scene files: a line-oriented text format that names every object.
//!
//! [`check`] reads a file and verifies its syntax, names, types, value ranges,
//! references and limits. [`format()`] writes it in a canonical form and [`diff`] lists
//! the objects that two files define differently. None of them builds geometry
//! or renders anything, so they cannot tell whether the shapes themselves are sound, for example whether a profile is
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

use std::cmp::Ordering;
use std::fmt;

mod canonical;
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

/// Writes a scene file in its canonical form, which depends only on what the file
/// defines: the header, then one line per object in the order of the names, the keys
/// in the order of their letters, one space between words and no blank lines. A key
/// with its default value is left out. A number is the shortest decimal that reads
/// back as the same f32, with an exponent below 1e-6 and from 1e9. `-0` is `0`.
/// Lists keep their order. The result is a valid file that this function does not
/// change.
///
/// ```
/// let text = b"schema_version 1\n\n sun light rgb=1,1,1 dir=-2.0,3,1\n\
///              cam camera fov=35 eye=0,-300,0 target=0,0,0\n\
///              ball sphere show=1 r=2e1\n";
/// assert_eq!(
///     symplect3d::scene_text::format(text).unwrap(),
///     "schema_version 1\n\
///      ball sphere r=20 show=1\n\
///      cam camera eye=0,-300,0 fov=35 target=0,0,0\n\
///      sun light dir=-2,3,1\n"
/// );
/// ```
///
/// # Errors
///
/// The fault that [`check`] finds, or that the canonical form of a file near the size
/// limits would be over them.
pub fn format(source: &[u8]) -> Result<String, SceneError> {
    let mut text = String::from("schema_version 1\n");
    for object in canonical::objects(source)? {
        let line = object.text;
        if line.len() > MAX_LINE_BYTES || text.len() + line.len() >= MAX_FILE_BYTES {
            let pos = lex::Pos {
                line: object.line,
                column: 1,
            };
            let reason = "the canonical form would be longer than a line or a file can be";
            return Err(pos.error(reason));
        }
        text.push_str(&line);
        text.push('\n');
    }
    Ok(text)
}

/// An object that differs between two scenes. Lines are counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
    /// Only the new scene defines the name.
    Added {
        /// Name of the object.
        name: String,
        /// Line in the new file.
        line: u32,
    },
    /// Only the old scene defines the name.
    Removed {
        /// Name of the object.
        name: String,
        /// Line in the old file.
        line: u32,
    },
    /// The operation or a value of the object differs.
    Changed {
        /// Name of the object.
        name: String,
        /// Line in the old file.
        old_line: u32,
        /// Line in the new file.
        new_line: u32,
    },
}

/// Which file of [`diff`] has a fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffError {
    /// The old file.
    Old(SceneError),
    /// The new file.
    New(SceneError),
}

impl fmt::Display for DiffError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            DiffError::Old(e) => write!(f, "old file: {e}"),
            DiffError::New(e) => write!(f, "new file: {e}"),
        }
    }
}

impl std::error::Error for DiffError {}

/// Lists the objects that two scene files define differently, in the order of their
/// names. Objects are compared by their lines in the canonical form of [`format()`], so
/// layout, the order of lines and keys and the way a number is written do not count.
/// A renamed object is removed and added, and changes the objects that refer to it.
///
/// ```
/// use symplect3d::scene_text::{diff, Change};
/// let old = "schema_version 1\nball sphere r=20 show=1\n\
///            cam camera eye=0,-300,0 target=0,0,0 fov=35\nsun light dir=1,1,1\n";
/// let new = old.replace("r=20", "r=25");
/// let changes = diff(old.as_bytes(), new.as_bytes()).unwrap();
/// let ball = Change::Changed { name: "ball".into(), old_line: 2, new_line: 2 };
/// assert_eq!(changes, [ball]);
/// ```
///
/// # Errors
///
/// The first fault of the old file, or else of the new file.
pub fn diff(old: &[u8], new: &[u8]) -> Result<Vec<Change>, DiffError> {
    let old = canonical::objects(old).map_err(DiffError::Old)?;
    let new = canonical::objects(new).map_err(DiffError::New)?;
    // Both are sorted by name, which is unique in a file.
    let (mut old, mut new) = (old.iter().peekable(), new.iter().peekable());
    let mut changes = Vec::new();
    loop {
        let order = match (old.peek(), new.peek()) {
            (Some(a), Some(b)) => a.name.cmp(b.name),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => return Ok(changes),
        };
        let a = old.next_if(|_| order != Ordering::Greater);
        let b = new.next_if(|_| order != Ordering::Less);
        changes.extend(match (a, b) {
            (Some(a), Some(b)) => (a.text != b.text).then(|| Change::Changed {
                name: a.name.to_owned(),
                old_line: a.line,
                new_line: b.line,
            }),
            (Some(a), None) => Some(Change::Removed {
                name: a.name.to_owned(),
                line: a.line,
            }),
            (None, b) => b.map(|b| Change::Added {
                name: b.name.to_owned(),
                line: b.line,
            }),
        });
    }
}

#[cfg(test)]
mod tests;
