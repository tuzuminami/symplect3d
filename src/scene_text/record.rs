//! The typed records of a checked scene. Lengths stay in millimetres and angles in
//! degrees, with `-0` stored as `0`.
//!
//! The checks of this module read only some fields. The others are for the code that
//! builds the geometry.
#![allow(dead_code)]

use super::lex::Pos;

// The changes of unit of the geometry. The checks compare the results, so the builder
// has to use these functions too, or what was accepted can collapse there.

pub(super) fn metres(millimetres: f32) -> f32 {
    millimetres * 0.001
}

pub(super) fn radians(degrees: f32) -> f32 {
    degrees * (std::f32::consts::PI / 180.0)
}

#[derive(Debug)]
pub(super) struct Spec {
    /// In the order of the file.
    pub definitions: Vec<Definition>,
}

#[derive(Debug)]
pub(super) struct Definition {
    /// Unique in the file. It is the identity of the object, not the line or the index.
    pub name: String,
    /// The place of the name.
    pub pos: Pos,
    /// The place of the operation.
    pub op_pos: Pos,
    pub item: Item,
}

/// A reference to another definition, already known to have a fitting kind.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ref {
    /// Index in [`Spec::definitions`].
    pub index: usize,
    pub pos: Pos,
}

#[derive(Debug)]
pub(super) enum Item {
    Material(Material),
    Shape(Shape),
    Guide(Guide),
    /// Corners of a polygon in the XY plane.
    Profile(Vec<[f32; 2]>),
    Camera(Camera),
    Light(Light),
}

#[derive(Debug)]
pub(super) struct Material {
    pub rgb: [f32; 3],
    pub rough: f32,
    pub metal: f32,
    pub spec: f32,
}

#[derive(Debug)]
pub(super) struct Shape {
    pub geometry: Geometry,
    pub pos: [f32; 3],
    /// Turns about X, Y and Z, applied in that order.
    pub rot: [f32; 3],
    pub scale: f32,
    pub material: Option<Ref>,
    pub show: bool,
}

/// How an edge is cut, with its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Edge {
    Chamfer(f32),
    Bevel(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Boolean {
    Union,
    Difference,
    Intersection,
}

#[derive(Debug)]
pub(super) enum Geometry {
    Sphere {
        r: f32,
    },
    Box {
        size: [f32; 3],
        edge: Option<Edge>,
    },
    Cylinder {
        r: f32,
        h: f32,
    },
    Capsule {
        a: [f32; 3],
        b: [f32; 3],
        r: f32,
    },
    Torus {
        major: f32,
        minor: f32,
    },
    Boolean {
        op: Boolean,
        a: Ref,
        b: Ref,
        edge: Option<Edge>,
    },
    SmoothUnion {
        a: Ref,
        b: Ref,
        k: f32,
    },
    Loft {
        sections: Vec<Ref>,
        heights: Vec<f32>,
        twist: f32,
        end_scale: f32,
        /// The place of the `sections` key.
        pos: Pos,
    },
    Sweep {
        profile: Ref,
        path: Ref,
        twist: f32,
        end_scale: f32,
    },
    Place {
        part: Ref,
        on: Ref,
        repeat: Repeat,
        /// One gap along a curve, or two across a surface.
        seam: Vec<f32>,
    },
}

/// One value along a curve, or two across a surface.
#[derive(Debug)]
pub(super) enum Repeat {
    Count(Vec<u32>),
    Spacing(Vec<f32>),
}

#[derive(Debug)]
pub(super) struct Guide {
    pub path: GuidePath,
    pub rot: [f32; 3],
}

#[derive(Debug)]
pub(super) enum GuidePath {
    Line {
        a: [f32; 3],
        b: [f32; 3],
        normal: Option<[f32; 3]>,
    },
    Polyline {
        points: Vec<[f32; 3]>,
        normal: [f32; 3],
    },
    Arc {
        center: [f32; 3],
        r: f32,
        start: f32,
        angle: f32,
    },
    Patch {
        center: [f32; 3],
        size: [f32; 2],
    },
    Band {
        center: [f32; 3],
        r: f32,
        start: f32,
        angle: f32,
        h: f32,
    },
}

#[derive(Debug)]
pub(super) struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    /// Vertical field of view.
    pub fov: f32,
    pub up: [f32; 3],
}

#[derive(Debug)]
pub(super) struct Light {
    /// Towards the sun, not normalized.
    pub dir: [f32; 3],
    pub rgb: [f32; 3],
}
