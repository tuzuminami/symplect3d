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
//! miss nor a small value for a hit. Bounds of F cover the way where there is no surface. In
//! the rest, the places where the ray crosses the shapes come from their formulas, and a hit is
//! where the solid changes between outside and inside. The bounds follow from an analysis of
//! the rounding errors, which tests check but no formal proof covers.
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
/// The points of a ray in `f64` are exact to this fraction of the coordinates. Rounding takes
/// up to 2^-45.8 of them in [MAX_DEPTH] nested parts. It is also the shortest part of a ray
/// that counts as inside or outside.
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

/// A part of [Parts]. It also holds for a clone of them, and for no other [Parts].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartId {
    index: u32,
    /// Differs for every part that the process adds. No result depends on it.
    stamp: usize,
}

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
    /// Shapes counted once for each place where they are used.
    surfaces: u16,
    depth: u8,
}

impl Node {
    fn shape(shape: Shape, half: Vec3) -> Self {
        let bounds = Aabb::new(-half, half);
        Self {
            stamp: 0,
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
            stamp: 0,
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
    /// Without `PRUNE` it visits every shape, with the same result.
    fn least<const PRUNE: bool>(&self, id: PartId, piece: Piece) -> f64 {
        let least = |id| self.least::<PRUNE>(id, piece);
        match self.node(id).shape {
            Shape::Cuboid { half } => piece.nearest_slab(half.as_dvec3()).max_element(),
            Shape::Sphere { radius } => piece.nearest_to_origin() - f64::from(radius),
            Shape::Moved { part, offset } => self.least::<PRUNE>(part, piece.moved(offset)),
            Shape::Union(a, b) => {
                let gap = |id| piece.gap(&self.node(id).reach);
                let (near, far) = if PRUNE && gap(b) < gap(a) {
                    (b, a)
                } else {
                    (a, b)
                };
                let value = least(near);
                if PRUNE && gap(far) >= value {
                    value
                } else {
                    value.min(least(far))
                }
            }
            Shape::Difference(a, b) => least(a).max(-self.most::<PRUNE>(b, piece)),
            Shape::Intersection(a, b) => least(a).max(least(b)),
        }
    }

    /// Upper bound of F on a piece of a ray, and F itself on a point.
    fn most<const PRUNE: bool>(&self, id: PartId, piece: Piece) -> f64 {
        // The distance to a convex shape is greatest at one of the ends.
        let ends = |distance: &dyn Fn(DVec3) -> f64| distance(piece.from).max(distance(piece.to));
        match self.node(id).shape {
            Shape::Cuboid { half } => ends(&|p| {
                let q = p.abs() - half.as_dvec3();
                q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
            }),
            Shape::Sphere { radius } => ends(&|p| p.length() - f64::from(radius)),
            Shape::Moved { part, offset } => self.most::<PRUNE>(part, piece.moved(offset)),
            Shape::Union(a, b) => self
                .most::<PRUNE>(a, piece)
                .min(self.most::<PRUNE>(b, piece)),
            Shape::Difference(a, b) => self
                .most::<PRUNE>(a, piece)
                .max(-self.least::<PRUNE>(b, piece)),
            Shape::Intersection(a, b) => self
                .most::<PRUNE>(a, piece)
                .max(self.most::<PRUNE>(b, piece)),
        }
    }

    /// The places where the line enters or leaves a shape within its piece. They need not be
    /// in order, and the part itself need not change there.
    fn crossings<const PRUNE: bool>(&self, id: PartId, line: &Line, places: &mut Vec<f64>) {
        let node = self.node(id);
        if PRUNE && line.misses(node) {
            return;
        }
        match node.shape {
            Shape::Cuboid { .. } | Shape::Sphere { .. } => {
                // The sides move no crossing, they only tell whether there is one.
                for sides in line.sides() {
                    let (near, far) = line.chord(node.shape, sides);
                    if near < far {
                        places.extend([near, far]);
                        return;
                    }
                }
            }
            Shape::Moved { part, offset } => {
                self.crossings::<PRUNE>(part, &line.moved(offset), places);
            }
            Shape::Union(a, b) | Shape::Difference(a, b) | Shape::Intersection(a, b) => {
                self.crossings::<PRUNE>(a, line, places);
                self.crossings::<PRUNE>(b, line, places);
            }
        }
    }

    /// Whether the line is in the part right behind `t`.
    fn holds<const PRUNE: bool>(&self, id: PartId, line: &Line, sides: DVec3, t: f64) -> bool {
        let node = self.node(id);
        if PRUNE && line.misses(node) {
            return false;
        }
        let holds = |id| self.holds::<PRUNE>(id, line, sides, t);
        match node.shape {
            Shape::Cuboid { .. } | Shape::Sphere { .. } => {
                let (near, far) = line.chord(node.shape, sides);
                near <= t && t < far
            }
            Shape::Moved { part, offset } => {
                self.holds::<PRUNE>(part, &line.moved(offset), sides, t)
            }
            Shape::Union(a, b) => holds(a) || holds(b),
            Shape::Difference(a, b) => holds(a) && !holds(b),
            Shape::Intersection(a, b) => holds(a) && holds(b),
        }
    }

    /// Whether the line is in the part right behind each of two places. If that differs, this
    /// finds the first shape that makes the difference.
    fn change<const PRUNE: bool>(
        &self,
        id: PartId,
        line: &Line,
        sides: DVec3,
        places: [f64; 2],
        first: u16,
    ) -> ([bool; 2], Option<Face>) {
        let node = self.node(id);
        if PRUNE && line.misses(node) {
            return ([false; 2], None);
        }
        let (a, b) = match node.shape {
            Shape::Cuboid { .. } | Shape::Sphere { .. } => {
                let (near, far) = line.chord(node.shape, sides);
                let holds = places.map(|t| near <= t && t < far);
                let face = (holds[0] != holds[1]).then(|| {
                    let along = if holds[1] {
                        -line.normal(node.shape, near)
                    } else {
                        line.normal(node.shape, far)
                    };
                    Face {
                        along,
                        surface_id: first,
                    }
                });
                return (holds, face);
            }
            Shape::Moved { part, offset } => {
                return self.change::<PRUNE>(part, &line.moved(offset), sides, places, first);
            }
            Shape::Union(a, b) | Shape::Difference(a, b) | Shape::Intersection(a, b) => (a, b),
        };
        let second = first + self.node(a).surfaces;
        let (left, left_face) = self.change::<PRUNE>(a, line, sides, places, first);
        let (right, right_face) = self.change::<PRUNE>(b, line, sides, places, second);
        let holds = [0, 1].map(|i| match node.shape {
            Shape::Union(..) => left[i] || right[i],
            Shape::Difference(..) => left[i] && !right[i],
            _ => left[i] && right[i],
        });
        // If the whole changes, one of the two does, and it changes in the same way.
        let face = if left[0] != left[1] {
            left_face
        } else {
            right_face
        };
        (holds, face.filter(|_| holds[0] != holds[1]))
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

/// Where the line goes through the surface of a shape.
struct Face {
    /// The normal on the side to which the line goes, whether it enters or leaves.
    along: DVec3,
    surface_id: u16,
}

/// A ray as seen from a part, and the piece of it that matters.
#[derive(Clone, Copy)]
struct Line {
    origin: DVec3,
    /// What rounding took from `origin`. With it, the same plane has the same place on the ray
    /// through any chain of moved parts.
    rest: DVec3,
    dir: DVec3,
    from: f64,
    to: f64,
    contact: f64,
}

/// The rounded sum and its rounding error.
#[inline]
fn two_sum(a: DVec3, b: DVec3) -> (DVec3, DVec3) {
    let sum = a + b;
    let part = sum - a;
    (sum, (a - (sum - part)) + (b - part))
}

impl Line {
    fn moved(&self, offset: Vec3) -> Self {
        let (origin, rest) = two_sum(self.origin, -offset.as_dvec3());
        let (origin, rest) = two_sum(origin, rest + self.rest);
        Self {
            origin,
            rest,
            ..*self
        }
    }

    /// Whether the piece stays outside the box of a part, and so outside the part.
    fn misses(&self, node: &Node) -> bool {
        // A single shape costs no more than its box.
        node.surfaces > 1 && self.piece().gap(&node.bounds) > 0.0
    }

    fn at(&self, t: f64) -> DVec3 {
        self.origin + self.dir * t
    }

    fn piece(&self) -> Piece {
        Piece {
            from: self.at(self.from),
            to: self.at(self.to),
            contact: self.contact,
        }
    }

    /// A line along a face has the solid on one side, on both or on none. So each axis that it
    /// keeps its place on gives two lines, which pass the face on either side. They are as close
    /// as can be and differ only for a box whose face lies exactly there.
    fn sides(&self) -> impl Iterator<Item = DVec3> {
        let kept = [0, 1, 2].map(|i| self.dir[i] == 0.0);
        (0..8_u32).filter_map(move |bits| {
            let side = [0, 1, 2].map(|i| (bits >> i) & 1 == 1);
            let needed = (0..3).all(|i| kept[i] || !side[i]);
            needed.then(|| DVec3::from_array(side.map(|up| if up { 1.0 } else { -1.0 })))
        })
    }

    /// Where the line enters and leaves the space between two planes at `-half` and `half`.
    fn slab(&self, axis: usize, half: f64, side: f64) -> (f64, f64) {
        let (origin, rest, dir) = (self.origin[axis], self.rest[axis], self.dir[axis]);
        if dir == 0.0 {
            let (origin, rest) = if origin < 0.0 {
                (-origin, -rest)
            } else {
                (origin, rest)
            };
            let above = (origin - half) + rest;
            let inward = (self.origin[axis] < 0.0) == (side > 0.0);
            return if above < 0.0 || (above == 0.0 && inward) {
                (f64::NEG_INFINITY, f64::INFINITY)
            } else {
                (f64::INFINITY, f64::NEG_INFINITY)
            };
        }
        let plane = |plane: f64| {
            let (way, error) = two_sum(DVec3::splat(plane), DVec3::splat(-origin));
            (way.x + (error.x - rest)) / dir
        };
        let (below, above) = (plane(-half), plane(half));
        (below.min(above), below.max(above))
    }

    /// Where the line enters and leaves a shape. If it does not, the first is not the smaller.
    fn chord(&self, shape: Shape, sides: DVec3) -> (f64, f64) {
        match shape {
            Shape::Cuboid { half } => {
                let slab = |i: usize| self.slab(i, f64::from(half[i]), sides[i]);
                let (x, y, z) = (slab(0), slab(1), slab(2));
                (x.0.max(y.0).max(z.0), x.1.min(y.1).min(z.1))
            }
            Shape::Sphere { radius } => {
                let radius = f64::from(radius);
                let square = self.dir.length_squared();
                // Go to a place near the center first. An f64 holds the product of two f32
                // exactly, so what is left has the rounding of the sphere and not of the ray.
                let middle = f64::from((-self.origin.dot(self.dir) / square) as f32);
                let (near, error) = two_sum(self.origin, self.dir * middle);
                let near = near + (error + self.rest);
                let further = -near.dot(self.dir) / square;
                let nearest = (near + self.dir * further).length();
                // A tangent has to stay a miss when the distance is rounded.
                if radius - nearest <= radius * (8.0 * f64::EPSILON) {
                    return (f64::INFINITY, f64::NEG_INFINITY);
                }
                let root = ((radius - nearest) * (radius + nearest) / square).sqrt();
                (middle + (further - root), middle + (further + root))
            }
            _ => unreachable!("only shapes have a chord"),
        }
    }

    /// The normal of a shape where its chord begins or ends at `t`.
    fn normal(&self, shape: Shape, t: f64) -> DVec3 {
        let p = self.at(t) + self.rest;
        let Shape::Cuboid { half } = shape else {
            return p.normalize_or_zero();
        };
        // The first of the planes that the line meets there, on the side where it does.
        let on = |i: &usize| {
            let (near, far) = self.slab(*i, f64::from(half[*i]), 1.0);
            near == t || far == t
        };
        let axis = [0, 1, 2].into_iter().find(on).unwrap_or(0);
        let mut normal = DVec3::ZERO;
        normal[axis] = if p[axis] < 0.0 { -1.0 } else { 1.0 };
        normal
    }
}

/// The straight line between two points.
#[derive(Clone, Copy)]
struct Piece {
    from: DVec3,
    to: DVec3,
    /// More than the rounding of any distance here.
    contact: f64,
}

impl Piece {
    fn moved(self, offset: Vec3) -> Self {
        let offset = offset.as_dvec3();
        Self {
            from: self.from - offset,
            to: self.to - offset,
            ..self
        }
    }

    /// For each axis the least distance to the slab of this half width, negative inside.
    fn nearest_slab(self, half: DVec3) -> DVec3 {
        let (a, b) = (self.from, self.to);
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
        let way = self.to - self.from;
        let length_squared = way.length_squared();
        let along = if length_squared > 0.0 {
            (-self.from.dot(way) / length_squared).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (self.from + way * along).length()
    }

    /// Positive if one axis separates the line from the box by more than rounding can, and then
    /// less than their distance.
    fn gap(self, bounds: &Aabb) -> f64 {
        let below = bounds.min.as_dvec3() - self.from.max(self.to);
        let above = self.from.min(self.to) - bounds.max.as_dvec3();
        below.max(above).max_element() - self.contact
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
            let name = &*parts.names[id.index as usize];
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
    /// that only touches the solid or runs along a face of it misses it. Where two parts share
    /// that face and fill both sides, the ray is inside. A way through the solid or through a gap
    /// that is shorter than about 2 pm in a scene of 10 m, or 0.4 µm at the largest coordinates,
    /// does not count, and neither does a ball that the ray dips into by 2e-15 of its radius.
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
        let line = |from: f64, to: f64| Line {
            origin,
            rest: DVec3::ZERO,
            dir,
            from,
            to,
            contact,
        };
        // A start on the surface is outside.
        let inside = {
            let start = line(t - contact, t + contact);
            let holds = |t| {
                let mut sides = start.sides();
                sides.all(|sides| self.parts.holds::<PRUNE>(self.root, &start, sides, t))
            };
            holds(start.from) && holds(start.to)
        };

        let mut width = SHORTEST_STRIDE;
        for _ in 0..MAX_STEPS {
            if t >= end {
                return Ok(None);
            }
            // Far from the surface, one distance clears more of the ray than an interval.
            let p = (origin + dir * t).as_vec3();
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
            let far = (t + width).min(end);
            let piece = line(t, far).piece();
            // F on the side where the ray starts is positive in `least` and `-most`.
            let margin = if inside {
                -self.parts.most::<PRUNE>(self.root, piece)
            } else {
                self.parts.least::<PRUNE>(self.root, piece)
            };
            if margin <= contact {
                // Look a little further, to see how long a change at the end lasts.
                let line = line(t - 2.0 * contact, far + 2.0 * contact);
                if let Some(places) = self.first_change::<PRUNE>(&line, t, far, inside) {
                    match self.hit::<PRUNE>(&line, places, inside) {
                        Some(hit) => return Ok(Some(hit)),
                        None => break,
                    }
                }
            }
            t = far;
            width *= 2.0;
        }
        Err(SolidError::Unresolved {
            t: t as f32,
            surface_id: self
                .field_at::<PRUNE>((origin + dir * t).as_vec3())
                .surface_id,
        })
    }

    /// The first place from `start` to `end` where the line goes to the other side of the surface
    /// for longer than a contact. Along a face, both of its sides have to change. Returns a place
    /// right before it as well.
    fn first_change<const PRUNE: bool>(
        &self,
        line: &Line,
        start: f64,
        end: f64,
        inside: bool,
    ) -> Option<[f64; 2]> {
        let (parts, root) = (self.parts, self.root);
        let mut places = vec![start, line.to];
        parts.crossings::<PRUNE>(root, line, &mut places);
        places.retain(|t| (start..=line.to).contains(t));
        places.sort_unstable_by(f64::total_cmp);
        // Nothing changes between one place and the next.
        let changed = |t| {
            let mut sides = line.sides();
            sides.all(|sides| parts.holds::<PRUNE>(root, line, sides, t) != inside)
        };
        // Where the line changed sides and where it was before, and since when it is back.
        let mut change: Option<(f64, f64)> = None;
        let mut back = start;
        let mut before = start - line.contact;
        for pair in places.windows(2) {
            let &[t, next] = pair else { break };
            if t == next {
                continue;
            }
            if changed(t) {
                let (since, before) = *change.get_or_insert((t, before));
                if since > end {
                    return None;
                }
                if next - since > line.contact {
                    return Some([before, since]);
                }
                back = next;
            } else if next - back > line.contact {
                change = None;
            }
            before = t;
        }
        None
    }

    /// The hit where the line changes sides between two places, at the second of them.
    fn hit<const PRUNE: bool>(&self, line: &Line, places: [f64; 2], inside: bool) -> Option<Hit> {
        let faces = line.sides().filter_map(|sides| {
            let change = self
                .parts
                .change::<PRUNE>(self.root, line, sides, places, FIRST_SURFACE);
            change.1
        });
        let face = faces.min_by_key(|face| face.surface_id)?;
        let normal = if inside { face.along } else { -face.along };
        Some(Hit {
            t: places[1] as f32,
            position: line.at(places[1]).as_vec3(),
            // Adding zero removes the sign of a negated zero.
            normal: normal.as_vec3() + Vec3::ZERO,
            surface_id: face.surface_id,
        })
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
