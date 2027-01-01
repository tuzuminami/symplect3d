//! Checks that span definitions: cycles, depth, sizes after expansion and what a
//! scene needs. Nothing is expanded, so a limit costs no memory.

use super::lex::{quote, Pos};
use super::record::*;
use super::{SceneError, MAX_DEPTH, MAX_SURFACES, MAX_TRIANGLES};

/// The references that shape the geometry. A material is not one of them.
fn references(item: &Item) -> std::borrow::Cow<'_, [Ref]> {
    let Item::Shape(shape) = item else {
        return Default::default();
    };
    match &shape.geometry {
        Geometry::Boolean { a, b, .. } | Geometry::SmoothUnion { a, b, .. } => vec![*a, *b].into(),
        Geometry::Loft { sections, .. } => sections.into(),
        Geometry::Sweep { profile, path, .. } => vec![*profile, *path].into(),
        Geometry::Place { part, on, .. } => vec![*part, *on].into(),
        Geometry::Sphere { .. }
        | Geometry::Box { .. }
        | Geometry::Cylinder { .. }
        | Geometry::Capsule { .. }
        | Geometry::Torus { .. } => Default::default(),
    }
}

/// The definitions with every one after those that it refers to. Fails on a cycle and
/// on a chain that is too long. It keeps its own stack, so no file can overflow that
/// of the thread.
fn order(spec: &Spec) -> Result<Vec<usize>, SceneError> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        /// With the length of its longest chain.
        Done(u32),
    }
    let all = &spec.definitions;
    let mut state = vec![State::New; all.len()];
    let mut order = Vec::with_capacity(all.len());
    for root in 0..all.len() {
        if state[root] != State::New {
            continue;
        }
        state[root] = State::Open;
        // Each entry is a definition, its references and the next one to follow.
        let mut stack = vec![(root, references(&all[root].item), 0)];
        while let Some((index, children, next)) = stack.last_mut() {
            if let Some(&child) = children.get(*next) {
                *next += 1;
                match state[child.index] {
                    State::New => {
                        state[child.index] = State::Open;
                        stack.push((child.index, references(&all[child.index].item), 0));
                    }
                    State::Open => return Err(cycle(spec, &stack, child)),
                    State::Done(_) => {}
                }
                continue;
            }
            let (mut depth, mut deepest) = (1, None);
            for &child in children.iter() {
                if let State::Done(below) = state[child.index] {
                    if below >= depth {
                        (depth, deepest) = (below + 1, Some(child.pos));
                    }
                }
            }
            if depth > MAX_DEPTH {
                let reason = format!("more than {MAX_DEPTH} definitions in a chain of references");
                return Err(deepest.unwrap_or(all[*index].pos).error(reason));
            }
            state[*index] = State::Done(depth);
            order.push(*index);
            stack.pop();
        }
    }
    Ok(order)
}

/// Names the definitions of a cycle that `back` closes.
fn cycle(spec: &Spec, stack: &[(usize, impl Sized, usize)], back: Ref) -> SceneError {
    let start = stack
        .iter()
        .position(|&(index, ..)| index == back.index)
        .unwrap_or(0);
    let mut names: Vec<_> = stack[start..]
        .iter()
        .map(|&(index, ..)| index)
        .chain([back.index])
        .map(|index| spec.definitions[index].name.as_str())
        .collect();
    if names.len() > 8 {
        names.splice(4..names.len() - 3, ["..."]);
    }
    back.pos
        .error(format!("cyclic reference: {}", names.join(" -> ")))
}

/// What a shape becomes when every reference and placement is expanded. Both are lower
/// bounds: the geometry decides how many faces an edge adds, and how many copies a
/// spacing gives.
#[derive(Clone, Copy, Default)]
struct Size {
    surfaces: u64,
    triangles: u64,
}

impl Size {
    fn plus(self, other: Self) -> Self {
        Self {
            surfaces: self.surfaces.saturating_add(other.surfaces),
            triangles: self.triangles.saturating_add(other.triangles),
        }
    }

    fn times(self, copies: u64) -> Self {
        Self {
            surfaces: self.surfaces.saturating_mul(copies),
            triangles: self.triangles.saturating_mul(copies),
        }
    }

    fn limit(self, pos: Pos, what: &str) -> Result<(), SceneError> {
        let (limit, unit) = if self.surfaces > MAX_SURFACES {
            (MAX_SURFACES, "surfaces")
        } else if self.triangles > MAX_TRIANGLES {
            (MAX_TRIANGLES, "triangles")
        } else {
            return Ok(());
        };
        Err(pos.error(format!("{what} expands to more than {limit} {unit}")))
    }
}

fn corners(spec: &Spec, profile: Ref) -> usize {
    match &spec.definitions[profile.index].item {
        Item::Profile(corners) => corners.len(),
        _ => 0,
    }
}

fn size(spec: &Spec, shape: &Shape, done: &[Size]) -> Result<Size, SceneError> {
    let one = Size {
        surfaces: 1,
        triangles: 0,
    };
    let of = |r: &Ref| done[r.index];
    Ok(match &shape.geometry {
        Geometry::Boolean { a, b, edge, .. } => {
            let added = if edge.is_some() { one } else { Size::default() };
            of(a).plus(of(b)).plus(added)
        }
        Geometry::SmoothUnion { a, b, .. } => of(a).plus(of(b)).plus(one),
        Geometry::Loft { sections, .. } => {
            let count = corners(spec, sections[0]);
            if let Some(other) = sections.iter().find(|&&s| corners(spec, s) != count) {
                let reason = format!(
                    "section has {} corners but the first has {count}",
                    corners(spec, *other)
                );
                return Err(other.pos.error(reason));
            }
            // Two triangles per side between sections, and a fan at both ends.
            let (count, steps) = (count as u64, sections.len() as u64 - 1);
            Size {
                surfaces: 1,
                triangles: 2 * count * steps + 2 * (count - 2),
            }
        }
        Geometry::Place { part, repeat, .. } => {
            let copies = match repeat {
                Repeat::Count(counts) => counts
                    .iter()
                    .fold(1u64, |all, &n| all.saturating_mul(u64::from(n))),
                Repeat::Spacing(_) => 1,
            };
            of(part).times(copies)
        }
        Geometry::Sphere { .. }
        | Geometry::Box { .. }
        | Geometry::Cylinder { .. }
        | Geometry::Capsule { .. }
        | Geometry::Torus { .. }
        | Geometry::Sweep { .. } => one,
    })
}

/// `end` is where a missing definition belongs.
pub(super) fn check(spec: &Spec, end: Pos) -> Result<(), SceneError> {
    let mut sizes = vec![Size::default(); spec.definitions.len()];
    for index in order(spec)? {
        let definition = &spec.definitions[index];
        if let Item::Shape(shape) = &definition.item {
            let size = size(spec, shape, &sizes)?;
            size.limit(definition.op_pos, &quote(&definition.name))?;
            sizes[index] = size;
        }
    }
    let mut shown = Size::default();
    let mut any_shown = false;
    let mut camera = false;
    let mut light = false;
    for (definition, &size) in spec.definitions.iter().zip(&sizes) {
        match &definition.item {
            Item::Shape(shape) if shape.show => {
                any_shown = true;
                shown = shown.plus(size);
                shown.limit(definition.pos, "the shown scene")?;
            }
            Item::Camera(_) => camera = true,
            Item::Light(_) => light = true,
            _ => {}
        }
    }
    let missing = if !any_shown {
        "no shape has show=1"
    } else if !camera {
        "the scene has no camera"
    } else if !light {
        "the scene has no light"
    } else {
        return Ok(());
    };
    Err(end.error(missing))
}
