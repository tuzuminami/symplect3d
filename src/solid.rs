//! Solids built from named parts with booleans, whose edges may be sharp, chamfered or rounded.
//!
//! [Parts] holds shapes, moved copies and their union, difference and intersection. A moved copy
//! refers to its part, so one shape can stand in many places. [Parts::solid] selects a part to
//! measure or to draw. An [Edge] cuts or rounds the edges of a box, or those that a boolean makes.
//!
//! A boolean of exact distances is in general not a distance itself. [Field] therefore keeps
//! the number that defines the shape apart from the length that a ray may travel: `value` is
//! negative inside and positive outside, and [Field::clearance] turns it into a distance that
//! holds no surface. Use `value` to combine shapes and never the clearance.
//!
//! [Solid::trace] finds the first surface on a ray. It does not march: the places where the ray
//! crosses boxes and balls come from their formulas. Those of the other shapes and of edges come
//! from a search that leaves out a piece of the ray only if bounds of F show that it has no
//! surface. A hit is where the solid changes between outside and inside. So a ray cannot run out
//! of steps or take a small value for a hit. The bounds of all errors follow from an analysis of
//! the rounding, which tests check but no formal proof covers.
//!
//! ```
//! use symplect3d::glam::Vec3;
//! use symplect3d::math::Ray;
//! use symplect3d::solid::{FaceKind, Parts};
//!
//! let mut parts = Parts::new();
//! let block = parts.cuboid("block", Vec3::splat(2.0))?;
//! let ball = parts.sphere("ball", 0.5)?;
//! let cutter = parts.moved("cutter", ball, Vec3::Z)?;
//! let dented = parts.difference("dented", block, cutter)?;
//! let solid = parts.solid(dented)?;
//!
//! let ray = Ray::new(Vec3::new(0.0, 0.0, 4.0), Vec3::NEG_Z);
//! let hit = solid.trace(&ray, 0.0, 100.0)?.expect("the block is in the way");
//! assert!((hit.t - 3.5).abs() < 1e-5);
//! let face = solid.provenance(hit.surface_id).expect("every hit has a source");
//! assert_eq!((face.definition, face.part, face.kind), ("dented", "ball", FaceKind::Cut));
//! # Ok::<(), symplect3d::solid::SolidError>(())
//! ```

use std::error::Error;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};

use glam::Vec3;

use crate::math::{max, min, Aabb, Ray};
use crate::sdf::{sd_box, sd_capsule, sd_cylinder_y, sd_sphere, sd_torus_y, Hit, SdfSample};

mod crossing;

/// Largest coordinate in m of a point, a ray origin or any place that a solid reaches. It counts
/// from the origin to either side, so the edges of a box may be twice as long.
pub const MAX_COORDINATE: f32 = 1_048_576.0;
/// Smallest edge of a box, smallest radius, height or width in m.
pub const MIN_SIZE: f32 = 1e-6;
/// A hit is at most this far in m along the ray from the crossing, before its distance is
/// rounded to `f32`. The distance itself is closer than 1 pm. The rest is for what one computes
/// from it, like the position of a hit far from the origin of its ray.
pub const DEPTH_TOLERANCE: f64 = 1e-8;

/// Largest number of nested parts. It bounds the recursion and the rounding errors.
const MAX_DEPTH: u8 = 64;
/// Least square of the length of the axis of a capsule in m², as in [sd_capsule].
const MIN_AXIS_SQUARED: f32 = 1e-8;
/// Identifier 0 stands for a miss.
const FIRST_SURFACE: u16 = 1;
/// Half the distance between 1 and the next `f32`.
const ROUNDOFF: f32 = f32::EPSILON / 2.0;
/// More than the squares lose below the smallest normal `f32`.
const UNDERFLOW: f32 = f32::from_bits(0x1c80_0000); // 2^-70

/// Why a part, a point or a ray was refused.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum SolidError {
    /// A size is not finite, an edge or a radius is below [MIN_SIZE], or the shape reaches beyond
    /// [MAX_COORDINATE]. That limit holds for a radius and for half of an edge. This is also the
    /// answer to a capsule shorter than 0.1 mm between its ends and to a torus whose tube is as
    /// wide as its ring.
    Size,
    /// The width or the radius of an [Edge] is not finite, below [MIN_SIZE] or beyond
    /// [MAX_COORDINATE], or at least half of the shortest edge of the box. This is also the answer
    /// if an edge is asked for between a part and itself.
    Edge,
    /// An offset is not finite or moves the part beyond [MAX_COORDINATE].
    Offset,
    /// The part does not belong to these [Parts].
    UnknownPart,
    /// The boolean leaves no volume: the parts of an intersection do not overlap, or a part is
    /// subtracted from itself. A cutter that swallows the whole part is not detected.
    Empty,
    /// The parts are nested more than 64 deep.
    Depth,
    /// The solid shows more surfaces than a `u16` can tell apart.
    Surfaces,
    /// A point is not finite or lies beyond [MAX_COORDINATE].
    Point,
    /// The origin lies beyond [MAX_COORDINATE], the direction is not a unit vector, or the
    /// range is not `0 <= t_min <= t_max`.
    Ray,
}

impl fmt::Display for SolidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size => write!(
                f,
                "size below {MIN_SIZE} m, or radius or half edge beyond {MAX_COORDINATE} m"
            ),
            Self::Edge => f.write_str("the chamfer or bevel does not fit the part"),
            Self::Offset => write!(f, "offset beyond {MAX_COORDINATE} m"),
            Self::UnknownPart => f.write_str("unknown part"),
            Self::Empty => f.write_str("the boolean leaves no volume"),
            Self::Depth => write!(f, "parts nested more than {MAX_DEPTH} deep"),
            Self::Surfaces => f.write_str("more than 65535 surfaces"),
            Self::Point => write!(f, "point beyond {MAX_COORDINATE} m"),
            Self::Ray => f.write_str("invalid ray or range"),
        }
    }
}

impl Error for SolidError {}

/// A solid at one point.
///
/// Let F be the function that defines the shape for the stored sizes and offsets, without any
/// rounding. It is negative inside, zero on the surface and positive outside.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Field {
    /// F in `f32`. This is the distance to the surface only for a single shape.
    pub value: f32,
    /// F changes by at most this much per meter, anywhere.
    pub lipschitz: f32,
    /// Upper bound of `|value - F|`.
    pub error: f32,
    /// The surface that decides `value`, see [Solid::provenance].
    pub surface_id: u16,
}

impl Field {
    /// A distance in m within which there is no surface, or 0 if the signs of `value`
    /// and F may differ. It is rounded down and says nothing about how close a surface is.
    #[inline]
    pub fn clearance(&self) -> f32 {
        let sure = add_down(self.value.abs(), -self.error);
        if sure > 0.0 && sure.is_finite() && self.lipschitz > 0.0 {
            div_down(sure, self.lipschitz)
        } else {
            0.0
        }
    }
}

/// The next smaller `f32`. `f32::next_down` needs Rust 1.86.
#[inline]
fn next_down(x: f32) -> f32 {
    if x.is_nan() || x == f32::NEG_INFINITY {
        x
    } else if x == 0.0 {
        -f32::from_bits(1)
    } else if x > 0.0 {
        f32::from_bits(x.to_bits() - 1)
    } else {
        f32::from_bits(x.to_bits() + 1)
    }
}

/// The largest `f32` that is not above the exact sum.
#[inline]
fn add_down(a: f32, b: f32) -> f32 {
    let sum = a + b;
    // The rounding error of a sum is itself a number of that format.
    let part = sum - a;
    let error = (a - (sum - part)) + (b - part);
    if error < 0.0 {
        next_down(sum)
    } else {
        sum
    }
}

/// The smallest `f32` that is not below the exact sum.
#[inline]
fn add_up(a: f32, b: f32) -> f32 {
    -add_down(-a, -b)
}

/// The largest `f32` that is not above `a / b`, for `a >= 0` and `b > 0`.
#[inline]
fn div_down(a: f32, b: f32) -> f32 {
    let quotient = a / b;
    // An f64 holds the product of two f32 exactly.
    if f64::from(quotient) * f64::from(b) > f64::from(a) {
        next_down(quotient)
    } else {
        quotient
    }
}

/// A part of [Parts]. It also holds for a clone of them, and for no other [Parts].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartId {
    index: u32,
    /// Differs for every part that the process adds. No result depends on it.
    stamp: usize,
}

/// What replaces a sharp edge, with its size in m.
///
/// Let a and b be the values of the two faces or parts that meet there, with the sign that makes
/// them negative inside of a union. A chamfer of width w is where a + b = w, and a bevel of
/// radius r where (r - a)² + (r - b)² = r². So the size counts along the two values. Between two
/// faces at a right angle it is a length on the solid: the chamfer starts w away from the edge on
/// both faces and is √2 w wide, and the bevel is a quarter of a circle with the radius r. At any
/// other angle, or where the value of a part is not its distance, the size on the solid differs.
///
/// ```
/// use symplect3d::glam::Vec3;
/// use symplect3d::math::Ray;
/// use symplect3d::solid::{Edge, FaceKind, Parts};
///
/// let mut parts = Parts::new();
/// let plate = parts.cuboid_with_edge("plate", Vec3::new(4.0, 4.0, 1.0), Edge::Bevel(0.1))?;
/// let boss = parts.cylinder("boss", 1.0, 2.0)?;
/// let body = parts.union_with_edge("body", plate, boss, Edge::Bevel(0.25))?;
/// let drill = parts.cylinder("drill", 0.5, 3.0)?;
/// let bushing = parts.difference_with_edge("bushing", body, drill, Edge::Chamfer(0.125))?;
/// let solid = parts.solid(bushing)?;
///
/// // The chamfer takes 0.125 m off the rim of the bore, so halfway it is 0.0625 m deep.
/// let ray = Ray::new(Vec3::new(0.5625, 0.0, 3.0), Vec3::NEG_Z);
/// let hit = solid.trace(&ray, 0.0, 100.0)?.expect("the rim is in the way");
/// assert!((hit.position.z - 0.9375).abs() < 1e-6);
/// let face = solid.provenance(hit.surface_id).expect("every hit has a source");
/// assert_eq!((face.kind, face.between), (FaceKind::Chamfer, Some(["body", "drill"])));
/// # Ok::<(), symplect3d::solid::SolidError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Edge {
    /// A slanted face of this width.
    Chamfer(f32),
    /// A round face of this radius.
    Bevel(f32),
}

impl Edge {
    #[inline]
    fn size(self) -> f32 {
        match self {
            Self::Chamfer(size) | Self::Bevel(size) => size,
        }
    }

    fn kind(self) -> FaceKind {
        match self {
            Self::Chamfer(_) => FaceKind::Chamfer,
            Self::Bevel(_) => FaceKind::Bevel,
        }
    }

    fn check(self) -> Result<(), SolidError> {
        let fits = (MIN_SIZE..=MAX_COORDINATE).contains(&self.size());
        fits.then_some(()).ok_or(SolidError::Edge)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Boolean {
    Union,
    Difference,
    Intersection,
}

#[derive(Debug, Clone, Copy)]
enum Shape {
    Cuboid {
        half: Vec3,
    },
    EdgedCuboid {
        half: Vec3,
        edge: Edge,
    },
    Sphere {
        radius: f32,
    },
    Cylinder {
        radius: f32,
        half: f32,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f32,
    },
    Torus {
        major: f32,
        minor: f32,
    },
    Moved {
        part: PartId,
        offset: Vec3,
    },
    Union(PartId, PartId),
    Difference(PartId, PartId),
    Intersection(PartId, PartId),
    /// Its surfaces are those of both parts and then the one of the edge.
    Edged(Boolean, PartId, PartId, Edge),
}

#[derive(Debug, Clone)]
struct Node {
    /// The stamp of its [PartId].
    stamp: usize,
    shape: Shape,
    /// Holds every point where F is not positive.
    bounds: Aabb,
    /// F is at least the distance to this box. That does not hold for `bounds`: outside the
    /// corner that two parts share, the distance to the corner is longer than both of theirs.
    reach: Aabb,
    lipschitz: f32,
    /// No coordinate of a point grows by more than this on the way to the shapes.
    extent: f32,
    /// Rounding error of the value per meter of the largest coordinate.
    slope: f32,
    /// The value itself is at most this, per meter of the largest coordinate and `extent`.
    growth: f32,
    /// Shapes counted once for each place where they are used.
    surfaces: u16,
    depth: u8,
}

impl Node {
    fn shape(shape: Shape, half: Vec3) -> Self {
        Self::within(shape, Aabb::new(-half, half))
    }

    fn within(shape: Shape, bounds: Aabb) -> Self {
        // Roundoffs of the value. In sd_box and sd_sphere they are at most 6.1. The rest covers
        // the evaluation of the bound itself.
        let roundoffs = match shape {
            Shape::Capsule { .. } => 40.0,
            Shape::Cylinder { .. } | Shape::Torus { .. } | Shape::EdgedCuboid { .. } => 16.0,
            _ => 8.0,
        };
        Self {
            stamp: 0,
            shape,
            bounds,
            reach: bounds,
            lipschitz: 1.0,
            extent: bounds.min.abs().max(bounds.max.abs()).max_element(),
            slope: roundoffs * ROUNDOFF,
            growth: 2.0,
            surfaces: 1,
            depth: 1,
        }
    }

    /// Upper bound of the rounding error at a point with this largest coordinate.
    #[inline]
    fn error(&self, largest: f32) -> f32 {
        self.slope * (largest + self.extent) + UNDERFLOW
    }

    /// Lower bound of the rounded value at `p`. Inside the box there is none.
    #[inline]
    fn least_value(&self, p: Vec3) -> f32 {
        let Aabb { min, max } = self.reach;
        let gap = (min - p).max(p - max).max(Vec3::ZERO).length();
        if gap > 0.0 {
            gap * (1.0 - 16.0 * ROUNDOFF) - self.error(p.abs().max_element())
        } else {
            f32::NEG_INFINITY
        }
    }
}

/// A box with this much more on every side.
fn grown(b: Aabb, by: f32) -> Aabb {
    let corner = |p: Vec3, add: fn(f32, f32) -> f32, by: f32| {
        Vec3::from_array(p.to_array().map(|x| add(x, by)))
    };
    Aabb::new(corner(b.min, add_down, -by), corner(b.max, add_up, by))
}

fn join(a: Aabb, b: Aabb) -> Aabb {
    Aabb::new(a.min.min(b.min), a.max.max(b.max))
}

fn overlap_of(a: Aabb, b: Aabb) -> Aabb {
    Aabb::new(a.min.max(b.min), a.max.min(b.max))
}

fn has_volume(b: Aabb) -> bool {
    b.min.cmplt(b.max).all()
}

/// Named shapes and what is made of them. Lengths are in m.
///
/// Names are for [Solid::provenance]. They need not differ, but equal ones cannot be told apart.
#[derive(Debug, Clone, Default)]
pub struct Parts {
    nodes: Vec<Node>,
    names: Vec<Box<str>>,
}

impl Parts {
    pub fn new() -> Self {
        Self::default()
    }

    fn node(&self, id: PartId) -> &Node {
        &self.nodes[id.index as usize]
    }

    fn get(&self, id: PartId) -> Result<&Node, SolidError> {
        let node = self.nodes.get(id.index as usize);
        node.filter(|node| node.stamp == id.stamp)
            .ok_or(SolidError::UnknownPart)
    }

    fn add(&mut self, name: &str, node: Node) -> Result<PartId, SolidError> {
        static STAMPS: AtomicUsize = AtomicUsize::new(0);
        if node.depth > MAX_DEPTH {
            return Err(SolidError::Depth);
        }
        let index = u32::try_from(self.nodes.len()).map_err(|_| SolidError::Surfaces)?;
        let stamp = STAMPS.fetch_add(1, Ordering::Relaxed);
        self.nodes.push(Node { stamp, ..node });
        self.names.push(name.into());
        Ok(PartId { index, stamp })
    }

    /// A box with its center at the origin and edges of the lengths `size`. Half of an edge, which
    /// is the largest coordinate of the box, may be up to [MAX_COORDINATE].
    pub fn cuboid(&mut self, name: &str, size: Vec3) -> Result<PartId, SolidError> {
        let half = size * 0.5;
        if !(size.cmpge(Vec3::splat(MIN_SIZE)).all() && half.max_element() <= MAX_COORDINATE) {
            return Err(SolidError::Size);
        }
        self.add(name, Node::shape(Shape::Cuboid { half }, half))
    }

    /// A box as in [Self::cuboid] with an edge of this kind everywhere. The faces stay where they
    /// are. Corners of a bevel are parts of a ball. The size has to be below half of the shortest
    /// edge. The whole box counts as one surface.
    pub fn cuboid_with_edge(
        &mut self,
        name: &str,
        size: Vec3,
        edge: Edge,
    ) -> Result<PartId, SolidError> {
        let half = size * 0.5;
        if !(size.cmpge(Vec3::splat(MIN_SIZE)).all() && half.max_element() <= MAX_COORDINATE) {
            return Err(SolidError::Size);
        }
        edge.check()?;
        if edge.size() >= half.min_element() {
            return Err(SolidError::Edge);
        }
        self.add(name, Node::shape(Shape::EdgedCuboid { half, edge }, half))
    }

    /// A cylinder along the Z axis with its center at the origin. `height` is the whole height.
    pub fn cylinder(&mut self, name: &str, radius: f32, height: f32) -> Result<PartId, SolidError> {
        let half = height * 0.5;
        let fits = (MIN_SIZE..=MAX_COORDINATE).contains(&radius)
            && height >= MIN_SIZE
            && half <= MAX_COORDINATE;
        if !fits {
            return Err(SolidError::Size);
        }
        let shape = Shape::Cylinder { radius, half };
        self.add(name, Node::shape(shape, Vec3::new(radius, radius, half)))
    }

    /// Everything within `radius` of the line from `a` to `b`, which has to be at least 0.1 mm
    /// long. Coordinates below 2^-60 m count as 0.
    pub fn capsule(
        &mut self,
        name: &str,
        a: Vec3,
        b: Vec3,
        radius: f32,
    ) -> Result<PartId, SolidError> {
        let (a, b) = (crossing::without_dust(a), crossing::without_dust(b));
        // So the order of the ends does not change a bit.
        let (a, b) = if a.to_array() <= b.to_array() {
            (a, b)
        } else {
            (b, a)
        };
        let bounds = grown(Aabb::new(a.min(b), a.max(b)), radius);
        let fits = a.is_finite()
            && b.is_finite()
            && (MIN_SIZE..=MAX_COORDINATE).contains(&radius)
            && (b - a).length_squared() >= MIN_AXIS_SQUARED
            && bounds.min.min_element() >= -MAX_COORDINATE
            && bounds.max.max_element() <= MAX_COORDINATE;
        if !fits {
            return Err(SolidError::Size);
        }
        self.add(name, Node::within(Shape::Capsule { a, b, radius }, bounds))
    }

    /// A ring around the Z axis with its center at the origin. `major` is the radius of the circle
    /// in the middle of the tube, and `minor` is that of the tube and has to be smaller.
    pub fn torus(&mut self, name: &str, major: f32, minor: f32) -> Result<PartId, SolidError> {
        let around = add_up(major, minor);
        if !(minor >= MIN_SIZE && minor < major && around <= MAX_COORDINATE) {
            return Err(SolidError::Size);
        }
        let shape = Shape::Torus { major, minor };
        self.add(name, Node::shape(shape, Vec3::new(around, around, minor)))
    }

    /// A ball with its center at the origin.
    pub fn sphere(&mut self, name: &str, radius: f32) -> Result<PartId, SolidError> {
        if !(MIN_SIZE..=MAX_COORDINATE).contains(&radius) {
            return Err(SolidError::Size);
        }
        let shape = Shape::Sphere { radius };
        self.add(name, Node::shape(shape, Vec3::splat(radius)))
    }

    /// `part` in another place. The part itself is shared and not copied.
    /// Coordinates of `offset` below 2^-60 m count as 0.
    pub fn moved(&mut self, name: &str, part: PartId, offset: Vec3) -> Result<PartId, SolidError> {
        let node = self.get(part)?;
        let offset = crossing::without_dust(offset);
        let largest = offset.abs().max_element();
        let extent = add_up(node.extent, largest);
        if !(offset.is_finite() && extent <= MAX_COORDINATE) {
            return Err(SolidError::Offset);
        }
        let shift = |b: Aabb| {
            let corner = |p: Vec3, add: fn(f32, f32) -> f32| {
                Vec3::from_array([0, 1, 2].map(|i| add(p[i], offset[i])))
            };
            Aabb::new(corner(b.min, add_down), corner(b.max, add_up))
        };
        let node = Node {
            shape: Shape::Moved { part, offset },
            bounds: shift(node.bounds),
            reach: shift(node.reach),
            extent,
            // The subtraction adds at most 1.74 roundoffs.
            slope: node.slope + 2.0 * ROUNDOFF,
            depth: node.depth + 1,
            ..*node
        };
        self.add(name, node)
    }

    /// Everything in `a` or `b`. Where their surfaces coincide, the surface is that of `a`.
    pub fn union(&mut self, name: &str, a: PartId, b: PartId) -> Result<PartId, SolidError> {
        self.combine(name, Shape::Union(a, b), a, b, |a, b| {
            Some((join(a.bounds, b.bounds), join(a.reach, b.reach)))
        })
    }

    /// `a` without `b`. The faces that `b` leaves behind count as [FaceKind::Cut].
    pub fn difference(&mut self, name: &str, a: PartId, b: PartId) -> Result<PartId, SolidError> {
        self.combine(name, Shape::Difference(a, b), a, b, |left, _| {
            (a != b).then_some((left.bounds, left.reach))
        })
    }

    /// Everything in both `a` and `b`. Where their surfaces coincide, the surface is that of `a`.
    pub fn intersection(&mut self, name: &str, a: PartId, b: PartId) -> Result<PartId, SolidError> {
        self.combine(name, Shape::Intersection(a, b), a, b, |a, b| {
            let bounds = overlap_of(a.bounds, b.bounds);
            // F is at least each of the two distances. Keep the one that grows sooner.
            let size = |b: Aabb| (b.max - b.min).max_element();
            let reach = if size(a.reach) <= size(b.reach) {
                a.reach
            } else {
                b.reach
            };
            has_volume(bounds).then_some((bounds, reach))
        })
    }

    /// Like [Self::union], with an edge that fills the corner where the two parts meet. It is a
    /// surface of its own, see [FaceKind].
    ///
    /// The edge fills every place that is close enough to both parts. So where a face of `a` and
    /// one of `b` lie in the same plane, side by side, it stands out from that plane as a low ridge
    /// along the seam. Let one part reach into the other instead.
    pub fn union_with_edge(
        &mut self,
        name: &str,
        a: PartId,
        b: PartId,
        edge: Edge,
    ) -> Result<PartId, SolidError> {
        self.edged(name, Boolean::Union, a, b, edge)
    }

    /// Like [Self::difference], with an edge that takes more of `a` where `b` cuts through its
    /// surface. It is a surface of its own, see [FaceKind].
    pub fn difference_with_edge(
        &mut self,
        name: &str,
        a: PartId,
        b: PartId,
        edge: Edge,
    ) -> Result<PartId, SolidError> {
        self.edged(name, Boolean::Difference, a, b, edge)
    }

    /// Like [Self::intersection], with an edge that takes more where the surfaces of the two parts
    /// meet. It is a surface of its own, see [FaceKind].
    pub fn intersection_with_edge(
        &mut self,
        name: &str,
        a: PartId,
        b: PartId,
        edge: Edge,
    ) -> Result<PartId, SolidError> {
        self.edged(name, Boolean::Intersection, a, b, edge)
    }

    /// Adds the hard boolean and turns it into one with an edge.
    fn edged(
        &mut self,
        name: &str,
        boolean: Boolean,
        a: PartId,
        b: PartId,
        edge: Edge,
    ) -> Result<PartId, SolidError> {
        let (left, right) = (self.get(a)?.clone(), self.get(b)?.clone());
        edge.check()?;
        if a == b {
            return Err(SolidError::Edge);
        }
        let hard = match boolean {
            Boolean::Union => self.union(name, a, b),
            Boolean::Difference => self.difference(name, a, b),
            Boolean::Intersection => self.intersection(name, a, b),
        }?;
        let node = self.node(hard).clone();
        self.nodes.pop();
        self.names.pop();

        let size = edge.size();
        let surfaces = node.surfaces.checked_add(1).ok_or(SolidError::Surfaces)?;
        let (mut bounds, mut reach) = (node.bounds, node.reach);
        if boolean == Boolean::Union {
            // At a distance of D from both parts, F is at least D - w/2 for a chamfer and
            // D - (√2 - 1) r for a bevel. And the edge adds only what is closer than its size to
            // both parts.
            reach = grown(join(left.reach, right.reach), size * 0.5);
            let near = [&left, &right].map(|part| grown(part.reach, size));
            let strip = overlap_of(overlap_of(near[0], near[1]), reach);
            if has_volume(strip) {
                bounds = join(bounds, strip);
            }
        }
        let farthest = bounds.min.abs().max(bounds.max.abs()).max_element();
        let extent = max(node.extent, max(size, farthest));
        if extent > MAX_COORDINATE {
            return Err(SolidError::Edge);
        }
        // `extent` is at least the size, so the size counts once in each sum. The factors leave
        // room for the rounding of these bounds.
        let (x, y) = (left.slope, right.slope);
        let (slope, growth, lipschitz) = match edge {
            Edge::Chamfer(_) => {
                let largest = left.growth + right.growth + 1.0;
                let slope = (x + y) * 0.5 + (largest + 1.0) * ROUNDOFF;
                (slope, largest * 0.5, 1.0)
            }
            Edge::Bevel(_) => {
                // Roundoffs: the root has 4.5 of its value at most, and the last difference one.
                let root = (Vec3::new(left.growth, right.growth, 0.0) + Vec3::ONE).length();
                let slope = (x * x + y * y).sqrt() + (6.0 * root + 1.0) * ROUNDOFF;
                let steep = Vec3::new(left.lipschitz, right.lipschitz, 0.0).length();
                (slope, root + 1.0, steep * (1.0 + 8.0 * ROUNDOFF))
            }
        };
        let node = Node {
            shape: Shape::Edged(boolean, a, b, edge),
            bounds,
            reach,
            lipschitz: max(node.lipschitz, lipschitz),
            extent,
            slope: max(node.slope, slope * (1.0 + 16.0 * ROUNDOFF)),
            growth: max(node.growth, growth),
            surfaces,
            ..node
        };
        self.add(name, node)
    }

    /// Adds a boolean. `boxes` returns its bounds and reach, or nothing if it has no volume.
    fn combine(
        &mut self,
        name: &str,
        shape: Shape,
        a: PartId,
        b: PartId,
        boxes: impl FnOnce(&Node, &Node) -> Option<(Aabb, Aabb)>,
    ) -> Result<PartId, SolidError> {
        let (a, b) = (self.get(a)?, self.get(b)?);
        let surfaces = a.surfaces.checked_add(b.surfaces);
        let surfaces = surfaces.ok_or(SolidError::Surfaces)?;
        let (bounds, reach) = boxes(a, b).ok_or(SolidError::Empty)?;
        let node = Node {
            stamp: 0,
            shape,
            bounds,
            reach,
            lipschitz: max(a.lipschitz, b.lipschitz),
            extent: max(a.extent, b.extent),
            slope: max(a.slope, b.slope),
            growth: max(a.growth, b.growth),
            surfaces,
            depth: a.depth.max(b.depth) + 1,
        };
        self.add(name, node)
    }

    /// The solid that `root` describes.
    pub fn solid(&self, root: PartId) -> Result<Solid<'_>, SolidError> {
        self.get(root)?;
        Ok(Solid { parts: self, root })
    }

    /// The value of a part and the surface that decides it. `first` is the identifier of the
    /// first surface of the part. Without `PRUNE` it visits every shape, with the same result.
    fn sample<const PRUNE: bool>(&self, id: PartId, p: Vec3, first: u16) -> SdfSample {
        let node = self.node(id);
        match node.shape {
            Shape::Cuboid { half } => SdfSample::new(sd_box(p, half), first),
            Shape::EdgedCuboid { half, edge } => SdfSample::new(sd_edged_box(p, half, edge), first),
            Shape::Sphere { radius } => SdfSample::new(sd_sphere(p, radius), first),
            Shape::Cylinder { radius, half } => {
                SdfSample::new(sd_cylinder_y(upright(p), radius, half), first)
            }
            Shape::Capsule { a, b, radius } => SdfSample::new(sd_capsule(p, a, b, radius), first),
            Shape::Torus { major, minor } => {
                SdfSample::new(sd_torus_y(upright(p), major, minor), first)
            }
            Shape::Moved { part, offset } => self.sample::<PRUNE>(part, p - offset, first),
            Shape::Union(a, b) => {
                let (left, right) = (self.node(a), self.node(b));
                let second = first + left.surfaces;
                // The distance to the box of one or two shapes costs as much as they do.
                let least = |node: &Node| {
                    if PRUNE && node.surfaces > 2 {
                        node.least_value(p)
                    } else {
                        f32::NEG_INFINITY
                    }
                };
                let (least_a, least_b) = (least(left), least(right));
                if least_a > least_b {
                    let b = self.sample::<PRUNE>(b, p, second);
                    // The left part wins a tie, so only a smaller value can skip it.
                    return if b.dist < least_a {
                        b
                    } else {
                        self.sample::<PRUNE>(a, p, first).union(b)
                    };
                }
                let a = self.sample::<PRUNE>(a, p, first);
                a.union_bounded(least_b, || self.sample::<PRUNE>(b, p, second))
            }
            Shape::Difference(a, b) => {
                let second = first + self.node(a).surfaces;
                let a = self.sample::<PRUNE>(a, p, first);
                let b = self.sample::<PRUNE>(b, p, second);
                overlap(a, SdfSample::new(-b.dist, b.surface_id))
            }
            Shape::Intersection(a, b) => {
                let second = first + self.node(a).surfaces;
                let a = self.sample::<PRUNE>(a, p, first);
                overlap(a, self.sample::<PRUNE>(b, p, second))
            }
            Shape::Edged(boolean, a, b, edge) => {
                let (left, right) = (self.node(a), self.node(b));
                let second = first + left.surfaces;
                let a = self.sample::<PRUNE>(a, p, first);
                if PRUNE && boolean == Boolean::Union && right.surfaces > 2 {
                    // Farther away than this, the right part has no influence, even with the
                    // rounding of the three terms.
                    let apart = (max(a.dist, 0.0) + edge.size()) * (1.0 + 64.0 * ROUNDOFF);
                    if right.least_value(p) * (1.0 - 64.0 * ROUNDOFF) > apart {
                        return a;
                    }
                }
                let b = self.sample::<PRUNE>(b, p, second);
                edged(boolean, a, b, edge, second + right.surfaces)
            }
        }
    }
}

/// The functions of [crate::sdf] have their axis along Y and not along Z.
#[inline]
fn upright(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.z, p.y)
}

/// Distance to a box with edges, or a lower bound of it outside of a chamfered corner.
fn sd_edged_box(p: Vec3, half: Vec3, edge: Edge) -> f32 {
    match edge {
        Edge::Chamfer(width) => {
            let q = p.abs() - half;
            let cut = max(q.x + q.y, max(q.y + q.z, q.x + q.z));
            max(sd_box(p, half), (cut + width) * 0.5)
        }
        Edge::Bevel(radius) => {
            let q = (p.abs() - half) + Vec3::splat(radius);
            let outside = q.max(Vec3::ZERO).length();
            (outside + min(max(q.x, max(q.y, q.z)), 0.0)) - radius
        }
    }
}

/// A boolean with an edge, which has the surface `strip`. A difference and an intersection are
/// unions of what is outside.
fn edged(boolean: Boolean, a: SdfSample, b: SdfSample, edge: Edge, strip: u16) -> SdfSample {
    let (hard, x, y, sign) = match boolean {
        Boolean::Union => (a.union(b), a.dist, b.dist, 1.0),
        Boolean::Difference => {
            let hard = overlap(a, SdfSample::new(-b.dist, b.surface_id));
            (hard, -a.dist, b.dist, -1.0)
        }
        Boolean::Intersection => (overlap(a, b), -a.dist, -b.dist, -1.0),
    };
    let value = match edge {
        Edge::Chamfer(width) => {
            // Half of the sum, as its slope is twice that of the distance.
            let value = ((x + y) - width) * 0.5;
            (value < min(x, y)).then_some(value)
        }
        Edge::Bevel(radius) => (x < radius && y < radius).then(|| {
            let (x, y) = (radius - x, radius - y);
            radius - (x * x + y * y).sqrt()
        }),
    };
    value.map_or(hard, |value| SdfSample::new(sign * value, strip))
}

/// The larger of two values. Like [SdfSample::union], this keeps the first surface on a tie.
#[inline]
fn overlap(a: SdfSample, b: SdfSample) -> SdfSample {
    if a.dist >= b.dist {
        a
    } else {
        b
    }
}

/// How a surface came about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FaceKind {
    /// The outside of a shape.
    Shape,
    /// Left behind by a shape that a difference took away.
    Cut,
    /// The slanted face that a boolean with [Edge::Chamfer] puts between two parts.
    Chamfer,
    /// The round face that a boolean with [Edge::Bevel] puts between two parts.
    Bevel,
}

/// Where a surface comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Provenance<'a> {
    /// The part that made the face: the shape itself or, for a cut, the difference. Of several
    /// nested ones this is the outermost.
    pub definition: &'a str,
    /// The shape that the face follows. For the face of an edge, this is the boolean that made it.
    pub part: &'a str,
    /// Where a difference takes away a part with an edge, the face of that edge is a cut too. Then
    /// only `between` tells it apart.
    pub kind: FaceKind,
    /// The two parts on either side of the face of an edge, the left one first.
    pub between: Option<[&'a str; 2]>,
    /// The names from the solid down to the shape. It tells several uses of a shape apart.
    pub path: Vec<&'a str>,
}

/// One of the [Parts] as a solid.
///
/// All results depend only on the arguments, so any number of threads can share it.
#[derive(Debug, Clone, Copy)]
pub struct Solid<'a> {
    parts: &'a Parts,
    root: PartId,
}

impl<'a> Solid<'a> {
    fn node(&self) -> &'a Node {
        self.parts.node(self.root)
    }

    /// A box around the solid. It can be larger than necessary, but never smaller.
    pub fn bounds(&self) -> Aabb {
        self.node().bounds
    }

    /// Number of surfaces. Their identifiers run from 1 to this number.
    pub fn surface_count(&self) -> u16 {
        self.node().surfaces
    }

    /// The source of a surface, or `None` for 0 and for numbers above [Self::surface_count].
    /// The identifiers hold for this solid only. Use the names to compare two versions of it.
    pub fn provenance(&self, surface_id: u16) -> Option<Provenance<'a>> {
        let mut index = surface_id.checked_sub(FIRST_SURFACE)?;
        if index >= self.surface_count() {
            return None;
        }
        let parts = self.parts;
        let mut id = self.root;
        let mut path = Vec::new();
        let mut cut = None;
        loop {
            let name = &*parts.names[id.index as usize];
            path.push(name);
            let source = |kind, between, path| {
                Some(Provenance {
                    definition: cut.unwrap_or(name),
                    part: name,
                    kind: cut.map_or(kind, |_| FaceKind::Cut),
                    between,
                    path,
                })
            };
            let shape = parts.node(id).shape;
            id = match shape {
                Shape::Cuboid { .. }
                | Shape::EdgedCuboid { .. }
                | Shape::Sphere { .. }
                | Shape::Cylinder { .. }
                | Shape::Capsule { .. }
                | Shape::Torus { .. } => return source(FaceKind::Shape, None, path),
                Shape::Edged(_, a, b, edge)
                    if index == parts.node(a).surfaces + parts.node(b).surfaces =>
                {
                    let between = [a, b].map(|part| &*parts.names[part.index as usize]);
                    return source(edge.kind(), Some(between), path);
                }
                Shape::Moved { part, .. } => part,
                Shape::Union(a, b)
                | Shape::Intersection(a, b)
                | Shape::Difference(a, b)
                | Shape::Edged(_, a, b, _) => {
                    let left = parts.node(a).surfaces;
                    if index < left {
                        a
                    } else {
                        index -= left;
                        if matches!(
                            shape,
                            Shape::Difference(..) | Shape::Edged(Boolean::Difference, ..)
                        ) {
                            cut = cut.or(Some(name));
                        }
                        b
                    }
                }
            };
        }
    }

    /// The field at `p`.
    pub fn field(&self, p: Vec3) -> Result<Field, SolidError> {
        if p.is_finite() && p.abs().max_element() <= MAX_COORDINATE {
            Ok(self.field_at::<true>(p))
        } else {
            Err(SolidError::Point)
        }
    }

    #[inline]
    fn field_at<const PRUNE: bool>(&self, p: Vec3) -> Field {
        let node = self.node();
        let sample = self.parts.sample::<PRUNE>(self.root, p, FIRST_SURFACE);
        Field {
            value: sample.dist,
            lipschitz: node.lipschitz,
            error: node.error(p.abs().max_element()),
            surface_id: sample.surface_id,
        }
    }

    /// The first place where `ray` enters the solid between `t_min` and `t_max`, or leaves it
    /// if it starts inside. The normal points out of the solid in both cases.
    ///
    /// This holds for every solid and every ray that is not refused, so with coordinates up to
    /// [MAX_COORDINATE] on either side of the origin and sizes from [MIN_SIZE]. Coordinates of the
    /// origin below 2^-60 m count as 0. `t` is within [DEPTH_TOLERANCE] of the crossing, apart from
    /// its rounding to `f32`.
    ///
    /// A ray that only touches the solid or runs along a face of it misses it. Where parts share
    /// that face, also the slanted one of a chamfer, the ray is inside as long as the solid fills
    /// everything next to it.
    ///
    /// # Surfaces close together
    ///
    /// A ray is looked at in places that are 2^-40 m (0.9 pm) apart and the same for every solid.
    /// Whether a shape holds such a place is decided without an error, apart from the rays in the
    /// next section, and the booleans work on each place alone. This gives three rules:
    ///
    /// - A piece or a gap counts if it holds one of the places, whatever else is close to it. It
    ///   surely does if it is at least 1 pm long along the ray. A shorter one may lie between two
    ///   places, and then it does not count.
    /// - Two surfaces are met at once only if none of the places lies between them. The hit then
    ///   has the identifier and the normal of the left part of a boolean, as in [Self::field].
    /// - The order and the nesting of equal booleans, and parts that do not change the solid on
    ///   the ray, have no influence on whether and where there is a hit. They only change its
    ///   surface if several are met at once there.
    ///
    /// # Rays along a surface
    ///
    /// Next to a ray that runs along a surface is every way that leaves it, in any direction across
    /// it and with any bend. The ray is inside if the solid holds all of them, apart from those
    /// that stay in a surface between two parts. So the gap between two cylinders that touch in a
    /// line counts, but there is none between a cylinder and a hole with the same radius. Neither
    /// the number of surfaces nor the length of the piece matters. This has three limits:
    ///
    /// - Two surfaces count as one if their directions differ by less than about 2^-40, and their
    ///   bends by less than about 2^-40 of one plus the bend in 1/m. What only differs in higher
    ///   orders than the bend is not told apart.
    /// - A surface that turns around the ray, as the strip between two twisted faces may do, is
    ///   looked at again after each turn by 1/16. A gap that opens and closes in between is missed.
    /// - The normal of the hit belongs to one of the surfaces that end there.
    ///
    /// # Rays along a curved shape or an edge
    ///
    /// This is about the shapes that have no formula, which are all but plain boxes and balls, and
    /// about the faces of edges. Where the value of such a shape stays within about 2^-46 of the
    /// largest coordinate around it, which is 0.014 pm per meter, and its slope along the ray
    /// within about 2^-47, the ray counts as running along the face. If both ends and the middle
    /// of such a piece of the ray agree, they decide for all of it. So a film or a gap that is
    /// thinner than that across the face may be missed there, also if the ray is in it for longer
    /// than 1 pm. A place that is exactly on a face belongs to what follows on the ray, as far as
    /// about 100 bits can tell, and to both sides of the face if that goes on along the ray.
    ///
    /// # Ends of the range
    ///
    /// Both ends belong to the range. But a start on the surface is outside, so a ray that leaves
    /// the solid right there goes on. A crossing farther than 1 pm from both ends is surely found
    /// if it lies between them, and surely not if it does not. Closer to an end, it may count as at
    /// that end or as on the other side of it. `t` is never out of the range. Ranges side by side,
    /// from a to b and from b to c, never lose a crossing between them, but both may return it.
    ///
    /// A new ray from a hit needs a distance to the surface, since `position` and `t` are rounded:
    ///
    /// - For a shadow, a reflection or any other direction, move `position` along the normal, or
    ///   against it to go on inside of the solid. The least distance is the largest absolute
    ///   coordinate of `position` times 2^-22, plus [DEPTH_TOLERANCE]. That is 0.24 µm per meter.
    /// - To go on along the same ray, start at `t + t * 2^-22 + DEPTH_TOLERANCE` or later.
    ///
    /// The first step is only enough for the surface that the hit names, and only where that is
    /// smooth. At an edge or a corner, `position` is on other faces too, and the new ray may meet
    /// one of them at once. There, move it until it has the least distance to each of these
    /// faces, on the side where the ray goes on. [Hit] does not list them.
    ///
    /// Either step leaves out whatever is thinner.
    ///
    /// The time grows with the number of shapes on the way of the ray, times their nesting. An
    /// edge measures both of its parts again at each of its own steps. A curved shape or an edge
    /// takes the most steps where the ray almost touches it. A ray along a surface takes some more
    /// to look around it, for each piece between two surfaces that it meets. Its crossings are
    /// looked for on the whole line, so a short range saves less there.
    pub fn trace(&self, ray: &Ray, t_min: f32, t_max: f32) -> Result<Option<Hit>, SolidError> {
        self.trace_with::<true>(ray, t_min, t_max)
    }

    fn trace_with<const PRUNE: bool>(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
    ) -> Result<Option<Hit>, SolidError> {
        let valid = ray.is_finite()
            && ray.origin.abs().max_element() <= MAX_COORDINATE
            && (0.99..1.01).contains(&ray.dir.as_dvec3().length())
            && t_min >= 0.0
            && t_min <= t_max;
        if !valid {
            return Err(SolidError::Ray);
        }
        Ok(crossing::trace::<PRUNE>(
            self.parts, self.root, ray, t_min, t_max,
        ))
    }
}

#[cfg(test)]
mod tests;
