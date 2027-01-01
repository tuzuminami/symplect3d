//! Solids built from named parts with hard booleans.
//!
//! [Parts] holds shapes, moved copies and their union, difference and intersection. A moved copy
//! refers to its part, so one shape can stand in many places. [Parts::solid] selects a part to
//! measure or to draw.
//!
//! A boolean of exact distances is in general not a distance itself. [Field] therefore keeps
//! the number that defines the shape apart from the length that a ray may travel: `value` is
//! negative inside and positive outside, and [Field::clearance] turns it into a distance that
//! holds no surface. Use `value` to combine shapes and never the clearance.
//!
//! [Solid::trace] finds the first surface on a ray. It neither takes the end of its steps for a
//! miss nor a small value for a hit. It looks for a change between outside and inside, and
//! covers the way up to it with bounds that leave room for none. The bounds follow from an
//! analysis of the rounding errors, which tests check but no formal proof covers.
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

use glam::{DVec3, Vec3};

use crate::math::{max, Aabb, Ray};
use crate::sdf::{sd_box, sd_sphere, Hit, SdfSample};

/// Largest coordinate in m of a point, a ray origin or any place that a solid reaches.
pub const MAX_COORDINATE: f32 = 1_048_576.0;
/// Smallest edge of a box and smallest radius in m.
pub const MIN_SIZE: f32 = 1e-6;
/// A hit is at most this far in m from the crossing, before its distance is rounded to `f32`.
pub const DEPTH_TOLERANCE: f64 = 1e-6;

/// Largest number of nested parts. It bounds the recursion and the rounding errors.
const MAX_DEPTH: u8 = 64;
/// Identifier 0 stands for a miss.
const FIRST_SURFACE: u16 = 1;
/// Half the distance between 1 and the next `f32`.
const ROUNDOFF: f32 = f32::EPSILON / 2.0;
/// More than the squares lose below the smallest normal `f32`.
const UNDERFLOW: f32 = f32::from_bits(0x1c80_0000); // 2^-70
/// The ray lengths in `f64` are exact to this fraction of the coordinates. Rounding takes up
/// to 2^-45.8 of them in [MAX_DEPTH] nested parts.
const CONTACT: f64 = 1.0 / (1_u64 << 44) as f64;
/// Shorter steps than this in m leave the field for intervals of the ray.
const SHORTEST_STRIDE: f64 = 1e-3;
/// Steps and intervals before a ray counts as unresolved.
const MAX_STEPS: u32 = 1 << 14;

/// Why a part, a point or a ray was refused.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum SolidError {
    /// A size is not finite, below [MIN_SIZE] or reaches beyond [MAX_COORDINATE].
    Size,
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
    /// It took too many steps to tell whether the ray enters or leaves the solid near `t`,
    /// where `surface_id` is the nearest surface. Never treat this as a miss.
    Unresolved { t: f32, surface_id: u16 },
}

impl fmt::Display for SolidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Size => write!(f, "size outside {MIN_SIZE} to {MAX_COORDINATE} m"),
            Self::Offset => write!(f, "offset beyond {MAX_COORDINATE} m"),
            Self::UnknownPart => f.write_str("unknown part"),
            Self::Empty => f.write_str("the boolean leaves no volume"),
            Self::Depth => write!(f, "parts nested more than {MAX_DEPTH} deep"),
            Self::Surfaces => f.write_str("more than 65535 surfaces"),
            Self::Point => write!(f, "point beyond {MAX_COORDINATE} m"),
            Self::Ray => f.write_str("invalid ray or range"),
            Self::Unresolved { t, surface_id } => {
                write!(f, "ray unresolved at {t} m near surface {surface_id}")
            }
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

/// A part of [Parts].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartId(u32);

#[derive(Debug, Clone, Copy)]
enum Shape {
    Cuboid { half: Vec3 },
    Sphere { radius: f32 },
    Moved { part: PartId, offset: Vec3 },
    Union(PartId, PartId),
    Difference(PartId, PartId),
    Intersection(PartId, PartId),
}

#[derive(Debug, Clone)]
struct Node {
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
    /// Shapes counted once for each place where they are used.
    surfaces: u16,
    depth: u8,
}

impl Node {
    fn shape(shape: Shape, half: Vec3) -> Self {
        let bounds = Aabb::new(-half, half);
        Self {
            shape,
            bounds,
            reach: bounds,
            lipschitz: 1.0,
            extent: half.max_element(),
            // At most 6.1 roundoffs in sd_box and sd_sphere. The rest covers the evaluation
            // of the bound itself.
            slope: 8.0 * ROUNDOFF,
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
        &self.nodes[id.0 as usize]
    }

    fn get(&self, id: PartId) -> Result<&Node, SolidError> {
        self.nodes.get(id.0 as usize).ok_or(SolidError::UnknownPart)
    }

    fn add(&mut self, name: &str, node: Node) -> Result<PartId, SolidError> {
        if node.depth > MAX_DEPTH {
            return Err(SolidError::Depth);
        }
        let id = u32::try_from(self.nodes.len()).map_err(|_| SolidError::Surfaces)?;
        self.nodes.push(node);
        self.names.push(name.into());
        Ok(PartId(id))
    }

    /// A box with its center at the origin and edges of the lengths `size`.
    pub fn cuboid(&mut self, name: &str, size: Vec3) -> Result<PartId, SolidError> {
        let half = size * 0.5;
        if !(size.cmpge(Vec3::splat(MIN_SIZE)).all() && half.max_element() <= MAX_COORDINATE) {
            return Err(SolidError::Size);
        }
        self.add(name, Node::shape(Shape::Cuboid { half }, half))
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
    pub fn moved(&mut self, name: &str, part: PartId, offset: Vec3) -> Result<PartId, SolidError> {
        let node = self.get(part)?;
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
        let join = |a: Aabb, b: Aabb| Aabb::new(a.min.min(b.min), a.max.max(b.max));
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
            let bounds = Aabb::new(
                a.bounds.min.max(b.bounds.min),
                a.bounds.max.min(b.bounds.max),
            );
            // F is at least each of the two distances. Keep the one that grows sooner.
            let size = |b: Aabb| (b.max - b.min).max_element();
            let reach = if size(a.reach) <= size(b.reach) {
                a.reach
            } else {
                b.reach
            };
            bounds
                .min
                .cmplt(bounds.max)
                .all()
                .then_some((bounds, reach))
        })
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
            shape,
            bounds,
            reach,
            lipschitz: max(a.lipschitz, b.lipschitz),
            extent: max(a.extent, b.extent),
            slope: max(a.slope, b.slope),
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
            Shape::Sphere { radius } => SdfSample::new(sd_sphere(p, radius), first),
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
        }
    }

    /// Lower bound of F on a piece of a ray, tight enough to have the sign of F on a point.
    fn least(&self, id: PartId, piece: Piece) -> f64 {
        let node = self.node(id);
        match node.shape {
            Shape::Cuboid { half } => piece.nearest_slab(half.as_dvec3()).max_element(),
            Shape::Sphere { radius } => piece.nearest_to_origin() - f64::from(radius),
            Shape::Moved { part, offset } => self.least(part, piece.moved(offset)),
            Shape::Union(a, b) => {
                let least = |id| {
                    let node = self.node(id);
                    let gap = if node.surfaces > 1 {
                        piece.gap(&node.reach)
                    } else {
                        0.0
                    };
                    if gap > 0.0 {
                        gap
                    } else {
                        self.least(id, piece)
                    }
                };
                least(a).min(least(b))
            }
            Shape::Difference(a, b) => self.least(a, piece).max(-self.most(b, piece)),
            Shape::Intersection(a, b) => self.least(a, piece).max(self.least(b, piece)),
        }
    }

    /// Upper bound of F on a piece of a ray, and F itself on a point.
    fn most(&self, id: PartId, piece: Piece) -> f64 {
        // The distance to a convex shape is greatest at one of the ends.
        let ends = |distance: &dyn Fn(DVec3) -> f64| distance(piece.0).max(distance(piece.1));
        match self.node(id).shape {
            Shape::Cuboid { half } => ends(&|p| {
                let q = p.abs() - half.as_dvec3();
                q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
            }),
            Shape::Sphere { radius } => ends(&|p| p.length() - f64::from(radius)),
            Shape::Moved { part, offset } => self.most(part, piece.moved(offset)),
            Shape::Union(a, b) => self.most(a, piece).min(self.most(b, piece)),
            Shape::Difference(a, b) => self.most(a, piece).max(-self.least(b, piece)),
            Shape::Intersection(a, b) => self.most(a, piece).max(self.most(b, piece)),
        }
    }

    /// The face of a part at a point on or near its surface. Values closer than `contact` tie.
    fn face(&self, id: PartId, p: DVec3, first: u16, contact: f64) -> Face {
        let second = |a| first + self.node(a).surfaces;
        match self.node(id).shape {
            Shape::Cuboid { half } => {
                let q = p.abs() - half.as_dvec3();
                let value = q.max_element();
                let axis = [0, 1, 2].into_iter().find(|&i| q[i] == value).unwrap_or(0);
                let mut normal = DVec3::ZERO;
                normal[axis] = if p[axis] < 0.0 { -1.0 } else { 1.0 };
                Face {
                    value,
                    normal,
                    surface_id: first,
                }
            }
            Shape::Sphere { radius } => Face {
                value: p.length() - f64::from(radius),
                normal: p.normalize_or_zero(),
                surface_id: first,
            },
            Shape::Moved { part, offset } => self.face(part, p - offset.as_dvec3(), first, contact),
            Shape::Union(a, b) => {
                // A part whose box is out of touch cannot be the nearest one here.
                let far = |id| {
                    let node = self.node(id);
                    node.surfaces > 1 && Piece(p, p).gap(&node.reach) > 2.0 * contact
                };
                if far(b) {
                    return self.face(a, p, first, contact);
                }
                let right = self.face(b, p, second(a), contact);
                if far(a) {
                    return right;
                }
                let left = self.face(a, p, first, contact);
                if left.value <= right.value + contact {
                    left
                } else {
                    right
                }
            }
            Shape::Difference(a, b) => {
                let right = self.face(b, p, second(a), contact);
                let right = Face {
                    value: -right.value,
                    normal: -right.normal,
                    ..right
                };
                self.face(a, p, first, contact).overlap(right, contact)
            }
            Shape::Intersection(a, b) => {
                let right = self.face(b, p, second(a), contact);
                self.face(a, p, first, contact).overlap(right, contact)
            }
        }
    }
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

struct Face {
    value: f64,
    normal: DVec3,
    surface_id: u16,
}

impl Face {
    fn overlap(self, other: Self, contact: f64) -> Self {
        if self.value >= other.value - contact {
            self
        } else {
            other
        }
    }
}

/// The straight line between two points.
#[derive(Clone, Copy)]
struct Piece(DVec3, DVec3);

impl Piece {
    fn moved(self, offset: Vec3) -> Self {
        let offset = offset.as_dvec3();
        Self(self.0 - offset, self.1 - offset)
    }

    /// For each axis the least distance to the slab of this half width, negative inside.
    fn nearest_slab(self, half: DVec3) -> DVec3 {
        let Self(a, b) = self;
        let nearest = |i: usize| {
            if (a[i] < 0.0) == (b[i] < 0.0) {
                a[i].abs().min(b[i].abs())
            } else {
                0.0
            }
        };
        DVec3::new(nearest(0), nearest(1), nearest(2)) - half
    }

    fn nearest_to_origin(self) -> f64 {
        let way = self.1 - self.0;
        let length_squared = way.length_squared();
        let along = if length_squared > 0.0 {
            (-self.0.dot(way) / length_squared).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (self.0 + way * along).length()
    }

    /// Positive if one axis separates the line from the box, and then at most their distance.
    fn gap(self, bounds: &Aabb) -> f64 {
        let below = bounds.min.as_dvec3() - self.0.max(self.1);
        let above = self.0.min(self.1) - bounds.max.as_dvec3();
        below.max(above).max_element()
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
}

/// Where a surface comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Provenance<'a> {
    /// The part that made the face: the shape itself or, for a cut, the difference. Of several
    /// nested ones this is the outermost.
    pub definition: &'a str,
    /// The shape that the face follows.
    pub part: &'a str,
    pub kind: FaceKind,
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
            let name = &*parts.names[id.0 as usize];
            path.push(name);
            id = match parts.node(id).shape {
                Shape::Cuboid { .. } | Shape::Sphere { .. } => {
                    return Some(Provenance {
                        definition: cut.unwrap_or(name),
                        part: name,
                        kind: cut.map_or(FaceKind::Shape, |_| FaceKind::Cut),
                        path,
                    });
                }
                Shape::Moved { part, .. } => part,
                Shape::Union(a, b) | Shape::Intersection(a, b) | Shape::Difference(a, b) => {
                    let left = parts.node(a).surfaces;
                    if index < left {
                        a
                    } else {
                        index -= left;
                        if matches!(parts.node(id).shape, Shape::Difference(..)) {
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
    /// `t` is within [DEPTH_TOLERANCE] of the crossing, apart from its rounding to `f32`. A ray
    /// that only touches the solid misses it. This includes rays that dip into it by less than
    /// about 2 pm in a scene of 10 m, and 0.4 µm at the largest coordinates. A gap as thin as
    /// that does not end the inside either.
    pub fn trace(&self, ray: &Ray, t_min: f32, t_max: f32) -> Result<Option<Hit>, SolidError> {
        self.trace_with::<true>(ray, t_min, t_max)
    }

    fn trace_with<const PRUNE: bool>(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
    ) -> Result<Option<Hit>, SolidError> {
        let origin = ray.origin.as_dvec3();
        let dir = ray.dir.as_dvec3();
        let largest = f64::from(ray.origin.abs().max_element());
        // The length is rounded, so allow for a little more.
        let speed = dir.length() * (1.0 + f64::EPSILON * 4.0);
        let valid = ray.is_finite()
            && largest <= f64::from(MAX_COORDINATE)
            && (0.99..1.01).contains(&speed)
            && t_min >= 0.0
            && t_min <= t_max;
        if !valid {
            return Err(SolidError::Ray);
        }
        let node = self.node();
        let extent = f64::from(node.extent);
        let bounds = &node.bounds;
        let Some((mut t, end)) = clip(origin, dir, bounds, t_min, t_max, largest + extent) else {
            return Ok(None);
        };
        let contact = CONTACT * (largest + end * speed + extent);
        let at = |t: f64| origin + dir * t;
        // F on the side where the ray starts is positive in `least` and `-most`.
        let inside = self.parts.most(self.root, Piece(at(t), at(t))) < -contact;
        let margin = |from: f64, to: f64| {
            let piece = Piece(at(from), at(to));
            if inside {
                -self.parts.most(self.root, piece)
            } else {
                self.parts.least(self.root, piece)
            }
        };
        // No crossing on the piece, up to the thickness of a contact.
        let stays = |from: f64, to: f64| margin(from, to) >= -contact;

        let mut steps = 0..MAX_STEPS;
        let mut width = SHORTEST_STRIDE;
        while steps.next().is_some() {
            if t >= end {
                return Ok(None);
            }
            // Far from the surface, one distance clears more of the ray than an interval.
            let p = at(t).as_vec3();
            let field = self.field_at::<PRUNE>(p);
            if (field.value < 0.0) == inside {
                // The field belongs to the rounded point.
                let rounding = f64::from(p.abs().max_element() * (2.0 * ROUNDOFF)) + contact;
                let stride = (f64::from(field.clearance()) - rounding) / speed;
                if stride > SHORTEST_STRIDE {
                    t += stride;
                    width = SHORTEST_STRIDE;
                    continue;
                }
            }
            let mut far = (t + width).min(end);
            if stays(t, far) {
                t = far;
                width *= 2.0;
                continue;
            }
            // Divide the piece and keep the first part that may hold a crossing.
            width = SHORTEST_STRIDE;
            let shortest = 0.25 * contact / f64::from(node.lipschitz);
            let mut beyond = margin(far, far);
            let mut halve = false;
            while steps.next().is_some() {
                let crossed = beyond < -contact && far - t <= DEPTH_TOLERANCE;
                if far - t <= shortest {
                    if crossed {
                        return Ok(Some(self.hit(at(t), t, contact)));
                    }
                    // The value at the start allows no more than a contact on such a piece.
                    t = far;
                    break;
                }
                // This close to most surfaces the value is linear. Where it is not, halving
                // every other time still ends the search.
                let middle = if crossed && !halve {
                    let before = margin(t, t).max(0.0);
                    t + (far - t) * (before / (before - beyond))
                } else {
                    0.5 * (t + far)
                };
                halve = !halve;
                let value = margin(middle, middle);
                if stays(t, middle) {
                    if crossed && value <= contact {
                        return Ok(Some(self.hit(at(middle), middle, contact)));
                    }
                    t = middle;
                } else {
                    (far, beyond) = (middle, value);
                }
            }
        }
        Err(SolidError::Unresolved {
            t: t as f32,
            surface_id: self.field_at::<PRUNE>(at(t).as_vec3()).surface_id,
        })
    }

    fn hit(&self, p: DVec3, t: f64, contact: f64) -> Hit {
        let face = self.parts.face(self.root, p, FIRST_SURFACE, contact);
        Hit {
            t: t as f32,
            position: p.as_vec3(),
            // Adding zero removes the sign of a negated zero.
            normal: face.normal.as_vec3() + Vec3::ZERO,
            surface_id: face.surface_id,
        }
    }
}

/// The part of the range where the ray is in the box or next to it. `size` is the largest
/// coordinate of the origin and the box.
fn clip(
    origin: DVec3,
    dir: DVec3,
    bounds: &Aabb,
    t_min: f32,
    t_max: f32,
    size: f64,
) -> Option<(f64, f64)> {
    // More than the divisions round.
    let margin = size * 16.0 * CONTACT;
    let (mut near, mut far) = (f64::from(t_min), f64::from(t_max));
    for i in 0..3 {
        let below = f64::from(bounds.min[i]) - margin - origin[i];
        let above = f64::from(bounds.max[i]) + margin - origin[i];
        if dir[i] == 0.0 {
            if below > 0.0 || above < 0.0 {
                return None;
            }
        } else {
            let (a, b) = (below / dir[i], above / dir[i]);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
    }
    (near <= far).then_some((near, far))
}

#[cfg(test)]
mod tests;
