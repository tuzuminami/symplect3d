//! Where a ray enters or leaves a solid, from the formulas of its shapes.
//!
//! The ray is looked at in fixed places, which are 2^-40 m (0.9 pm) apart and the same for every
//! solid. A shape holds those between its two crossings, and a boolean works on each of them
//! alone. So the answer follows from the shapes and the booleans as such. It does not depend on
//! the order of equal operations, on parts that change nothing, or on how many faces are close
//! together. In the code, the number of a crossing is that of the first place that is not before
//! it. After that, only whole numbers are compared.
//!
//! This number has no error. A formula gives the crossing with far more digits than the distance
//! between two places needs. Only if it is so close to a place that its error matters, the sign of
//! the polynomial of the shape at that very place decides, in exact arithmetic. So two shapes that
//! touch each other there leave neither a gap nor a film, and are met at once.
//!
//! One walk over the parts builds the answer from the bottom up. Every part returns where the
//! line of the ray goes into it and out of it, in order. A boolean merges the two lists and keeps
//! the crossings where its own state changes.
//!
//! Curved shapes other than balls, and the strips that an [Edge](super::Edge) adds to a boolean,
//! have no such formula. [search] finds their crossings and gives them the same numbers. A boolean
//! with an edge is the hard boolean of its parts, joined to its strip or cut by it. So whatever is
//! not on the strip comes from the same formulas as without an edge.

use std::ops::{Add, Mul, Neg};

use glam::{DVec3, Vec3};

use super::{grown, Boolean, PartId, Parts, Shape, FIRST_SURFACE};
use crate::math::{Aabb, Ray};
use crate::sdf::Hit;
use search::{Function, Search};

mod search;

/// Places per meter. They fit into an `i64`, since no crossing is farther than 2^22 m.
const PLACES: f64 = (1_u64 << 40) as f64;
/// How far the place with the number 0 is from the origin of the ray, as a fraction of the
/// distance between two places. Like this, every place is a number with few digits, which the
/// exact tests need. Faces at plain coordinates are not at a place.
const PHASE: f64 = 0.375;
/// Bound of the error of the number of a crossing, before it is rounded, in places. The quotient
/// errs by up to 2^-99 of up to 2^62 places, and the rest by less.
const PLACE_ERROR: f64 = 1.0 / (1_u64 << 32) as f64;
/// What is this many places out of the range has no influence on what is in it.
const REST: i64 = 8;
/// Bound of the rounding error of the number below the root of a ball, as a fraction of the
/// squares that it comes from. An operation on [Pair] errs by up to 2^-103, and the formula adds
/// up to less than 2^-100.
const SQUARE_ERROR: f64 = 1.0 / (1_u128 << 99) as f64;
/// Plain `f64` tells two planes apart if they differ by this fraction of their distances. It
/// needs 2^-51.
const ROUGH_ERROR: f64 = 1.0 / (1_u64 << 49) as f64;
/// Boxes grow by this fraction of the coordinates and by twice [REST]. That is more than the
/// errors of a crossing and of the comparison with the box.
const BOX_MARGIN: f64 = 1.0 / (1_u64 << 46) as f64;
/// Coordinates below this count as 0. All others are multiples of 2^-83, so that a [Pair] holds
/// every sum of origins and offsets exactly.
const SMALLEST: f32 = 1.0 / (1_u64 << 60) as f32;

/// The same place without coordinates that are too small for the exact sums.
pub(super) fn without_dust(p: Vec3) -> Vec3 {
    Vec3::from_array(
        p.to_array()
            .map(|x| if x.abs() < SMALLEST { 0.0 } else { x }),
    )
}

/// A number as the sum of two `f64`, the second at most half a unit in the last place of the
/// first. This gives about 106 bits. See Joldes, Muller and Popescu, "Tight and rigorous error
/// bounds for basic building blocks of double-word arithmetic" (2017).
#[derive(Clone, Copy)]
struct Pair {
    high: f64,
    low: f64,
}

impl Pair {
    const ZERO: Self = Self {
        high: 0.0,
        low: 0.0,
    };

    /// The exact sum.
    #[inline]
    fn sum(a: f64, b: f64) -> Self {
        let high = a + b;
        let part = high - a;
        let low = (a - (high - part)) + (b - part);
        Self { high, low }
    }

    /// The exact product.
    #[inline]
    fn product(a: f64, b: f64) -> Self {
        // The halves have at most 26 bits, so their products are exact.
        let split = |x: f64| {
            let scaled = x * ((1_u64 << 27) + 1) as f64;
            let high = scaled - (scaled - x);
            (high, x - high)
        };
        let ((a_high, a_low), (b_high, b_low)) = (split(a), split(b));
        let high = a * b;
        let low = ((a_high * b_high - high) + a_high * b_low + a_low * b_high) + a_low * b_low;
        Self { high, low }
    }

    /// `a / b`, where `inverse` is `1 / b` in `f64`. It errs by less than 2^-99 of the quotient.
    #[inline]
    fn quotient(a: Self, b: Self, inverse: f64) -> Self {
        let high = a.high * inverse;
        // What is left of `a`. The first difference is exact.
        let back = Self::product(high, -b.high);
        let rest = (a.high + back.high) + (back.low + a.low - high * b.low);
        let low = rest * inverse;
        Self { high, low }
    }

    /// The number of the first place that is not before this crossing, which errs by less than
    /// `error` places. If that leaves two numbers, `reached` tells whether a place is at the
    /// crossing or behind it.
    #[inline]
    fn place(self, error: f64, reached: impl FnOnce(Self) -> bool) -> i64 {
        let high = self.high * PLACES;
        let whole = high as i64;
        // The difference is exact, and `low` may be many places far from the origin.
        let rest = (high - whole as f64) + self.low * PLACES + (0.5 - PHASE);
        let below = rest as i64;
        let below = below - i64::from(rest < below as f64);
        // From the nearest place to the crossing.
        let (nearest, more) = (whole + below, rest - below as f64 - 0.5);
        let before = if more.abs() < error {
            !reached(Self::at_place(nearest))
        } else {
            more > 0.0
        };
        nearest + i64::from(before)
    }

    /// The square root of a number that is not below zero. It errs by less than 2^-100 of it.
    fn root(self) -> Self {
        if self.high <= 0.0 {
            return Self::ZERO;
        }
        let root = self.high.sqrt();
        let back = Self::product(root, -root);
        let rest = (self.high + back.high) + (back.low + self.low);
        Self::sum(root, rest * 0.5 / root)
    }

    /// The exact distance of a place from the origin of the ray.
    fn at_place(number: i64) -> Self {
        let high = number as f64;
        let low = (number - high as i64) as f64 + PHASE;
        Self {
            high: high / PLACES,
            low: low / PLACES,
        }
    }
}

impl From<f32> for Pair {
    fn from(x: f32) -> Self {
        Self {
            high: f64::from(x),
            low: 0.0,
        }
    }
}

impl Neg for Pair {
    type Output = Self;

    #[inline]
    fn neg(self) -> Self {
        Self {
            high: -self.high,
            low: -self.low,
        }
    }
}

impl Add for Pair {
    type Output = Self;

    #[inline]
    fn add(self, other: Self) -> Self {
        let (high, low) = (
            Self::sum(self.high, other.high),
            Self::sum(self.low, other.low),
        );
        let sum = Self::sum(high.high, high.low + low.high);
        Self::sum(sum.high, sum.low + low.low)
    }
}

impl Add<f64> for Pair {
    type Output = Self;

    #[inline]
    fn add(self, other: f64) -> Self {
        let sum = Self::sum(self.high, other);
        Self::sum(sum.high, sum.low + self.low)
    }
}

impl Mul for Pair {
    type Output = Self;

    #[inline]
    fn mul(self, other: Self) -> Self {
        let product = Self::product(self.high, other.high);
        let rest = self.high * other.low + self.low * other.high;
        Self::sum(product.high, product.low + rest)
    }
}

impl Mul<f64> for Pair {
    type Output = Self;

    #[inline]
    fn mul(self, other: f64) -> Self {
        let product = Self::product(self.high, other);
        Self::sum(product.high, product.low + self.low * other)
    }
}

/// The origin of the ray as seen from a part. It is exact.
type Origin = [Pair; 3];

/// A number as the exact sum of `f64` whose digits do not overlap, the smallest first. See
/// Shewchuk, "Adaptive Precision Floating-Point Arithmetic and Fast Robust Geometric Predicates"
/// (1997).
#[derive(Default)]
struct Exact(Vec<f64>);

impl Exact {
    fn add(&mut self, mut x: f64) {
        self.0.retain_mut(|part| {
            let sum = Pair::sum(x, *part);
            (x, *part) = (sum.high, sum.low);
            *part != 0.0
        });
        if x != 0.0 {
            self.0.push(x);
        }
    }

    fn add_product(&mut self, a: f64, b: f64) {
        let Pair { high, low } = Pair::product(a, b);
        self.add(low);
        self.add(high);
    }

    /// A number with the same sign.
    fn sign(&self) -> f64 {
        self.0.last().copied().unwrap_or(0.0)
    }

    /// The same number with a relative error of less than 2^-100.
    fn rounded(&self) -> Pair {
        self.0.iter().fold(Pair::ZERO, |sum, &part| sum + part)
    }
}

/// The line goes into a part or out of it.
#[derive(Clone, Copy)]
struct Change {
    place: i64,
    surface_id: u16,
    /// The axis across the face of a box.
    axis: u8,
    /// Whether it goes into the part. In a list, every other change does, beginning with the
    /// first, and the last one goes out.
    enters: bool,
    /// Whether it goes into the shape of the surface. A cut turns this around.
    enters_shape: bool,
}

/// A boolean of two parts: the bit with the number of a state is set if it holds such a place.
#[derive(Clone, Copy)]
struct Holds(u8);

/// The states of a place add up from these: in the left part, and in the right one.
const IN_A: u8 = 1;
const IN_B: u8 = 2;

impl Holds {
    const EITHER: Self = Self((1 << IN_A) | (1 << IN_B) | (1 << (IN_A | IN_B)));
    const BOTH: Self = Self(1 << (IN_A | IN_B));
    const FIRST_ONLY: Self = Self(1 << IN_A);

    #[inline]
    fn in_state(self, state: u8) -> bool {
        (self.0 >> state) & 1 != 0
    }
}

/// More than the errors of a direction in `f64`.
const TILT: f64 = 1.0 / (1_u64 << 30) as f64;

/// One side of the ray. It is a direction across the ray, turned by less than any angle between two
/// faces towards the second direction. So it is never in a face that the ray runs along.
#[derive(Clone, Copy)]
struct Side {
    toward: DVec3,
    then: DVec3,
}

impl Side {
    /// Both directions have the length 1.
    fn new(ray: DVec3, toward: DVec3) -> Self {
        Self {
            toward,
            then: ray.cross(toward),
        }
    }

    fn opposite(self) -> Self {
        Self {
            toward: -self.toward,
            then: -self.then,
        }
    }

    /// A direction across the ray as [goes_in] needs it, and back.
    fn seen(&self, direction: DVec3) -> [f64; 2] {
        [self.toward, self.then].map(|side| direction.dot(side))
    }

    fn direction(&self, [toward, then]: [f64; 2]) -> DVec3 {
        self.toward * toward + self.then * then
    }

    /// Whether this side is behind a face with this normal.
    fn is_behind(&self, normal: DVec3) -> bool {
        goes_in(self.seen(normal)) == Some(true)
    }
}

/// Whether a side goes against the normal of a face, or nothing without a normal.
fn goes_in(normal: [f64; 2]) -> Option<bool> {
    let part = normal.into_iter().find(|part| part.abs() > TILT)?;
    Some(part < 0.0)
}

/// The faces that the ray has run along.
#[derive(Default)]
struct Faces {
    /// The normals of the flat ones, without parallel ones.
    normals: Vec<DVec3>,
    /// Whether the normal of another one turns along the ray, as where a strip holds a straight
    /// line but is not flat.
    turns: bool,
}

impl Faces {
    /// More flat faces than any plain solid has in one line. This bounds the work.
    const MOST: usize = 8;
    /// The normal of a flat face never differs by more than this, as the sine of the angle.
    const TURN: f64 = 1.0 / (1_u64 << 44) as f64;
    /// On a shorter piece of the ray, a slow turn does not show.
    const SHORTEST: i64 = 1 << 10;

    /// Adds the normal of a flat face.
    fn note(&mut self, normal: DVec3) {
        let same = |other: &DVec3| other.cross(normal).length_squared() < TILT * TILT;
        if self.normals.len() < Self::MOST && !self.normals.iter().any(same) {
            self.normals.push(normal);
        }
    }

    /// Adds a face that the ray runs along for some places. At both ends of them, it has the
    /// normals in `ends`.
    fn note_along(&mut self, normal: DVec3, ends: [Option<DVec3>; 2], places: i64) {
        let same = |end: Option<DVec3>| {
            end.is_some_and(|end| end.cross(normal).length_squared() < Self::TURN * Self::TURN)
        };
        if !ends.into_iter().all(same) {
            self.turns = true;
        } else if places >= Self::SHORTEST {
            self.note(normal);
        }
    }
}

struct Sweep<'a> {
    parts: &'a Parts,
    dir: DVec3,
    /// One divided by each component of `dir`.
    inverse: DVec3,
    /// The squared length of `dir`.
    square: Pair,
    start: f64,
    end: f64,
    /// The start and the end, rounded down to the multiples of 2^-40 m that stand for crossings.
    limits: [i64; 2],
    margin: f64,
    /// A ray along a face passes it on this side, closer than any two numbers can be.
    side: Side,
    faces: Faces,
    /// The lists of the parts that wait for their boolean, one after the other.
    changes: Vec<Change>,
    #[cfg(test)]
    steps: usize,
}

/// See [super::Solid::trace]. The arguments are valid. Without `PRUNE` this looks at every shape,
/// with the same result.
pub(super) fn trace<const PRUNE: bool>(
    parts: &Parts,
    root: PartId,
    ray: &Ray,
    t_min: f32,
    t_max: f32,
) -> Option<Hit> {
    Sweep::new(parts, root, ray, t_min, t_max).run::<PRUNE>(root, ray)
}

/// Like [trace], but returns how many parts and changes it looked at.
#[cfg(test)]
pub(super) fn count_steps(parts: &Parts, root: PartId, ray: &Ray, t_max: f32) -> usize {
    let mut sweep = Sweep::new(parts, root, ray, 0.0, t_max);
    sweep.run::<true>(root, ray);
    sweep.steps
}

/// The number and the surface of every crossing of a part, as its boolean gets them.
#[cfg(test)]
pub(super) fn crossings<const PRUNE: bool>(
    parts: &Parts,
    part: PartId,
    ray: &Ray,
    t_max: f32,
) -> Vec<(i64, u16)> {
    let mut sweep = Sweep::new(parts, part, ray, 0.0, t_max);
    sweep.visit_all::<PRUNE>(part, without_dust(ray.origin).to_array().map(Pair::from));
    let changes = sweep.changes.iter();
    changes
        .map(|change| (change.place, change.surface_id))
        .collect()
}

/// Like [crossings], but by [search], also for a part with a formula.
#[cfg(test)]
pub(super) fn searched(parts: &Parts, part: PartId, ray: &Ray) -> Vec<(i64, u16)> {
    let mut sweep = Sweep::new(parts, part, ray, 0.0, f32::INFINITY);
    let origin = without_dust(ray.origin).to_array().map(Pair::from);
    let (bounds, all) = (parts.node(part).bounds, [i64::MIN, i64::MAX]);
    sweep.search::<false>(part, &[bounds], origin, FIRST_SURFACE, all);
    let changes = sweep.changes.iter();
    changes
        .map(|change| (change.place, change.surface_id))
        .collect()
}

impl<'a> Sweep<'a> {
    fn new(parts: &'a Parts, root: PartId, ray: &Ray, t_min: f32, t_max: f32) -> Self {
        let dir = ray.dir.as_dvec3();
        let along = dir.normalize();
        let largest = ray.origin.abs().max_element();
        let square = |x: f64| Pair::product(x, x);
        let (start, end) = (f64::from(t_min), f64::from(t_max));
        Self {
            parts,
            dir,
            inverse: DVec3::ONE / dir,
            square: square(dir.x) + square(dir.y) + square(dir.z),
            start,
            end,
            limits: [start, end].map(|t| (t * PLACES) as i64),
            margin: (f64::from(largest) + f64::from(parts.node(root).extent)) * BOX_MARGIN
                + (2 * REST) as f64 / PLACES,
            side: Side::new(along, along.any_orthonormal_vector()),
            faces: Faces::default(),
            changes: Vec::new(),
            #[cfg(test)]
            steps: 0,
        }
    }

    fn run<const PRUNE: bool>(&mut self, root: PartId, ray: &Ray) -> Option<Hit> {
        let origin = without_dust(ray.origin).to_array().map(Pair::from);
        self.visit_all::<PRUNE>(root, origin);

        // The state at the start follows from all that is before it. A start on the surface is
        // outside, so leaving there does not count.
        let [start, end] = self.limits;
        let exact = start as f64 == self.start * PLACES;
        let counts = |change: &&Change| {
            change.place > start || (change.place == start && exact && change.enters)
        };
        let change = self.changes.iter().find(counts)?;
        if change.place > end {
            return None;
        }
        let t = change.place as f64 / PLACES;
        Some(Hit {
            // This is in the range, and rounding keeps it there, since both ends are an `f32`. It
            // is rounded once. By way of `t`, it would be twice.
            t: change.place as f32 / PLACES as f32,
            position: (ray.origin.as_dvec3() + self.dir * t).as_vec3(),
            // Adding zero removes the sign of a negated zero.
            normal: self.normal(root, origin, change).as_vec3() + Vec3::ZERO,
            surface_id: change.surface_id,
        })
    }

    /// Collects the changes of the whole solid.
    fn visit_all<const PRUNE: bool>(&mut self, root: PartId, origin: Origin) {
        self.visit::<PRUNE>(root, origin, FIRST_SURFACE);
        // Along a face, the ray is inside where the solid fills both sides of it. Where more faces
        // meet in the ray, they cut what is around it into sectors, and all of them count.
        let mut seen = vec![self.side];
        while let Some(side) = self.next_side(&seen) {
            self.visit_side::<PRUNE>(root, origin, side);
            seen.push(side);
        }
        // Two opposite sides are on both sides of a face, however it turns.
        if self.faces.turns {
            for side in seen {
                self.visit_side::<PRUNE>(root, origin, side.opposite());
            }
        }
    }

    /// Keeps what is inside from this side as well.
    fn visit_side<const PRUNE: bool>(&mut self, root: PartId, origin: Origin, side: Side) {
        self.side = side;
        let second = self.changes.len();
        self.visit::<PRUNE>(root, origin, FIRST_SURFACE);
        self.merge(0, second, Holds::BOTH);
    }

    /// A side in a sector without any of these. A later visit may find more faces.
    fn next_side(&self, seen: &[Side]) -> Option<Side> {
        let ray = self.dir.normalize();
        // Every sector begins at one end of a face, as seen along the ray.
        let ends = self.faces.normals.iter().flat_map(|&normal| {
            let end = ray.cross(normal);
            [end, -end].map(|end| Side::new(ray, end))
        });
        let mut sides = ends.filter(|side| {
            let same = |other: &Side| {
                let normals = self.faces.normals.iter();
                normals
                    .copied()
                    .all(|n| side.is_behind(n) == other.is_behind(n))
            };
            !seen.iter().any(same)
        });
        sides.next()
    }

    /// Appends the changes of a part. Those that are out of the range may be missing, together
    /// with the change on the other side of the same piece.
    fn visit<const PRUNE: bool>(&mut self, id: PartId, origin: Origin, first: u16) {
        #[cfg(test)]
        {
            self.steps += 1;
        }
        let node = self.parts.node(id);
        let boolean = |boolean| match boolean {
            Boolean::Union => Holds::EITHER,
            Boolean::Difference => Holds::FIRST_ONLY,
            Boolean::Intersection => Holds::BOTH,
        };
        let (a, b, holds) = match node.shape {
            Shape::Moved { part, offset } => {
                return self.visit::<PRUNE>(part, moved(origin, offset), first);
            }
            Shape::Cuboid { half } => return self.cuboid::<PRUNE>(half, origin, first),
            Shape::Sphere { radius } => {
                // The box costs a fraction of the formula.
                if !(PRUNE && self.misses(&node.bounds, origin)) {
                    self.sphere::<PRUNE>(radius, origin, first);
                }
                return;
            }
            Shape::EdgedCuboid { .. }
            | Shape::Cylinder { .. }
            | Shape::Capsule { .. }
            | Shape::Torus { .. } => {
                if !(PRUNE && self.misses(&node.bounds, origin)) {
                    let all = [i64::MIN, i64::MAX];
                    self.search::<PRUNE>(id, &[node.bounds], origin, first, all);
                }
                return;
            }
            Shape::Union(a, b) => (a, b, boolean(Boolean::Union)),
            Shape::Difference(a, b) => (a, b, boolean(Boolean::Difference)),
            Shape::Intersection(a, b) => (a, b, boolean(Boolean::Intersection)),
            Shape::Edged(kind, a, b, _) => (a, b, boolean(kind)),
        };
        if PRUNE && self.misses(&node.bounds, origin) {
            return;
        }
        let from = self.changes.len();
        self.visit::<PRUNE>(a, origin, first);
        let second = self.changes.len();
        // Without its left part, only a union has something left.
        if !PRUNE || second > from || holds.in_state(IN_B) {
            self.visit::<PRUNE>(b, origin, first + self.parts.node(a).surfaces);
            self.merge(from, second, holds);
        }
        let Shape::Edged(boolean, a, b, edge) = node.shape else {
            return;
        };
        let (a, b) = (self.parts.node(a), self.parts.node(b));
        let strip = first + a.surfaces + b.surfaces;
        let second = self.changes.len();
        if boolean == Boolean::Union {
            // Farther from one of the parts than its size, the edge adds nothing.
            let near = [a, b].map(|part| grown(part.reach, edge.size()));
            self.search::<PRUNE>(id, &near, origin, strip, [i64::MIN, i64::MAX]);
            self.merge(from, second, Holds::EITHER);
        } else {
            // The edge only takes away from what the hard boolean has left.
            let left = self.changes[from..].first().zip(self.changes.last());
            let left = left.map(|(near, far)| [near.place, far.place]);
            if let Some(left) = left.or((!PRUNE).then_some([i64::MIN, i64::MAX])) {
                self.search::<PRUNE>(id, &[node.bounds], origin, strip, left);
                self.merge(from, second, Holds::BOTH);
            }
        }
    }

    /// Appends the changes of a shape without a formula or of the strip of an edge. Only those
    /// inside of all `boxes` and between the two places of `useful` matter.
    fn search<const PRUNE: bool>(
        &mut self,
        part: PartId,
        boxes: &[Aabb],
        origin: Origin,
        surface_id: u16,
        useful: [i64; 2],
    ) {
        let line = (f64::NEG_INFINITY, f64::INFINITY);
        let (near, far) = boxes
            .iter()
            .fold(line, |(near, far), b| self.within(b, origin, near, far));
        if near > far {
            return;
        }
        let whole = [
            ((near - self.margin) * PLACES) as i64,
            ((far + self.margin) * PLACES) as i64,
        ];
        let [start, end] = self.limits;
        let useful = if PRUNE {
            let end = end.saturating_add(REST);
            [useful[0].max(start - REST), useful[1].min(end)]
        } else {
            useful
        };
        let function = Function {
            parts: self.parts,
            dir: self.dir,
            part,
            prune: PRUNE,
        };
        let (changes, faces) = (&mut self.changes, &mut self.faces);
        let mut search = Search::new(
            function, origin, surface_id, useful, changes, self.side, faces,
        );
        search.run(whole);
        #[cfg(test)]
        {
            self.steps += search.steps;
        }
    }

    /// Replaces the two lists from `from` and from `second` on by the one of their boolean.
    fn merge(&mut self, from: usize, second: usize, holds: Holds) {
        let end = self.changes.len();
        let (mut i, mut j) = (from, second);
        let (mut state, mut inside) = (0, false);
        while i < second && j < end {
            #[cfg(test)]
            {
                self.steps += 1;
            }
            let (a, b) = (self.changes[i], self.changes[j]);
            let (takes_a, takes_b) = (a.place <= b.place, b.place <= a.place);
            // If both change at once, the surface is that of the left part.
            let left = takes_a && !(takes_b && b.surface_id < a.surface_id);
            i += usize::from(takes_a);
            j += usize::from(takes_b);
            state ^= (u8::from(takes_a) * IN_A) | (u8::from(takes_b) * IN_B);
            if holds.in_state(state) != inside {
                inside = !inside;
                self.changes.push(Change {
                    enters: inside,
                    ..if left { a } else { b }
                });
            }
        }
        // One of the lists is at its end and outside. The other one goes on alone, or not at all.
        let (rest, alone) = if i < second {
            (i..second, IN_A)
        } else {
            (j..end, IN_B)
        };
        if holds.in_state(alone) {
            if from == second || second == end {
                return;
            }
            self.changes.extend_from_within(rest);
        }
        self.changes.drain(from..end);
    }

    /// Appends the two changes of a shape, each with its axis, if a place is between them.
    #[inline]
    fn add<const PRUNE: bool>(&mut self, surface_id: u16, near: (i64, u8), far: (i64, u8)) {
        let [start, end] = self.limits;
        if PRUNE && (far.0 < start - REST || near.0 > end.saturating_add(REST)) {
            return;
        }
        if near.0 < far.0 {
            let change = |(place, axis), enters| Change {
                place,
                surface_id,
                axis,
                enters,
                enters_shape: enters,
            };
            self.changes
                .extend([change(near, true), change(far, false)]);
        }
    }

    /// Whether the range of the ray surely stays outside of a box.
    #[inline]
    fn misses(&self, bounds: &Aabb, origin: Origin) -> bool {
        let (near, far) = (self.start - self.margin, self.end + self.margin);
        let (near, far) = self.within(bounds, origin, near, far);
        near > far
    }

    /// The part of a piece of the ray that is in a box or next to it. It ends before it begins if
    /// there is none.
    #[inline]
    fn within(&self, bounds: &Aabb, origin: Origin, mut near: f64, mut far: f64) -> (f64, f64) {
        for (i, origin) in origin.iter().enumerate() {
            let below = f64::from(bounds.min[i]) - self.margin - origin.high;
            let above = f64::from(bounds.max[i]) + self.margin - origin.high;
            if self.dir[i] == 0.0 {
                if below > 0.0 || above < 0.0 {
                    return (f64::INFINITY, f64::NEG_INFINITY);
                }
            } else {
                let (a, b) = (below * self.inverse[i], above * self.inverse[i]);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        (near, far)
    }

    fn cuboid<const PRUNE: bool>(&mut self, half: Vec3, origin: Origin, surface_id: u16) {
        // The planes that the ray goes through into the box and out of it, one pair per axis.
        let (mut ins, mut outs) = (DVec3::NEG_INFINITY, DVec3::INFINITY);
        let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
        let (mut along, mut open) = ([false; 3], true);
        for i in 0..3 {
            let half = f64::from(half[i]);
            if self.dir[i] == 0.0 {
                let (below, above) = (distance(-half, origin[i]), distance(half, origin[i]));
                if below > 0.0 || above < 0.0 {
                    return;
                }
                if below == 0.0 || above == 0.0 {
                    along[i] = true;
                    // At the lower face, the normal goes against the axis.
                    open &= (above == 0.0) == self.side.is_behind(DVec3::AXES[i]);
                }
            } else {
                let half = half.copysign(self.dir[i]);
                ins[i] = distance(-half, origin[i]) * self.inverse[i];
                outs[i] = distance(half, origin[i]) * self.inverse[i];
                near = near.max(ins[i]);
                far = far.min(outs[i]);
            }
        }
        if near - far > (near.abs() + far.abs()) * ROUGH_ERROR {
            return;
        }
        for (normal, _) in DVec3::AXES.into_iter().zip(along).filter(|x| x.1) {
            self.faces.note(normal);
        }
        if !open {
            return;
        }
        // Only the planes next to the first and the last place need all of the digits. At an
        // edge, the first of the axes counts.
        let first = near - near.abs() * ROUGH_ERROR;
        let last = far + far.abs() * ROUGH_ERROR;
        let (mut enter, mut leave) = ((i64::MIN, 0), (i64::MAX, 0));
        for i in 0..3 {
            let half = f64::from(half[i]).copysign(self.dir[i]);
            let plane = |at: f64| {
                let dir = Pair {
                    high: self.dir[i],
                    low: 0.0,
                };
                Pair::quotient(-origin[i] + at, dir, self.inverse[i])
                    .place(PLACE_ERROR, |t| self.reaches_plane(i, at, origin[i], t))
            };
            if ins[i] >= first {
                let place = plane(-half);
                if place > enter.0 {
                    enter = (place, i as u8);
                }
            }
            if outs[i] <= last {
                let place = plane(half);
                if place < leave.0 {
                    leave = (place, i as u8);
                }
            }
        }
        self.add::<PRUNE>(surface_id, enter, leave);
    }

    fn sphere<const PRUNE: bool>(&mut self, radius: f32, origin: Origin, surface_id: u16) {
        if let Some(([near, far], error)) = self.chord(radius, origin) {
            let near = near.place(error, |t| self.reaches_sphere(false, radius, origin, t));
            let far = far.place(error, |t| self.reaches_sphere(true, radius, origin, t));
            self.add::<PRUNE>(surface_id, (near, 0), (far, 0));
        }
    }

    /// Whether a place on the ray is at a plane across an axis or behind it. This is exact.
    #[cold]
    fn reaches_plane(&self, axis: usize, at: f64, origin: Pair, t: Pair) -> bool {
        let mut past = self.coordinate(axis, origin, t);
        past.add(-at);
        past.sign() * self.dir[axis].signum() >= 0.0
    }

    /// Whether a place on the ray is at the first crossing of a ball or behind it, or at the
    /// second one. The line goes through the ball. This is exact.
    #[cold]
    fn reaches_sphere(&self, second: bool, radius: f32, origin: Origin, t: Pair) -> bool {
        // The squared distance from the center without that of the surface, and half its slope.
        let (mut outside, mut slope) = (Exact::default(), Exact::default());
        outside.add_product(f64::from(radius), -f64::from(radius));
        for (i, origin) in origin.into_iter().enumerate() {
            let p = self.coordinate(i, origin, t);
            for &a in &p.0 {
                slope.add_product(a, self.dir[i]);
                for &b in &p.0 {
                    outside.add_product(a, b);
                }
            }
        }
        let (outside, leaves) = (outside.sign(), slope.sign() >= 0.0);
        if second {
            leaves && outside >= 0.0
        } else {
            leaves || outside <= 0.0
        }
    }

    /// A coordinate of a place on the ray. The digits of all factors are above 2^-200, so that
    /// even the squares are far from the smallest `f64`.
    fn coordinate(&self, axis: usize, origin: Pair, t: Pair) -> Exact {
        let mut sum = Exact::default();
        sum.add(origin.low);
        sum.add(origin.high);
        sum.add_product(self.dir[axis], t.low);
        sum.add_product(self.dir[axis], t.high);
        sum
    }

    /// Where the line goes through a ball, and a bound of the error in places. This is less than
    /// 1/100.
    #[inline]
    fn chord(&self, radius: f32, origin: Origin) -> Option<([Pair; 2], f64)> {
        // The distances solve t² d·d + 2 t o·d + o·o - r² = 0.
        let [x, y, z] = origin;
        let along = x * self.dir.x + y * self.dir.y + z * self.dir.z;
        let from_center = x * x + y * y + z * z;
        let radius = f64::from(radius) * f64::from(radius);
        let outside = from_center + -radius;
        let mut under = along * along + outside * self.square * -1.0;
        let square = self.square.high;
        // This is at least the square of `along` and of the root. So the sum and the quotient
        // below add little to the error.
        let squares = (from_center.high + radius) * square;
        if under.high < -squares * SQUARE_ERROR {
            return None;
        }
        // The error of `under` is divided by the root. Only rays along the top of a ball need more
        // digits.
        let mut error = squares * SQUARE_ERROR;
        if under.high < squares * (squares * 1e-31 + 1e-27) {
            under = self.under(radius, origin);
            error = 0.0;
        }
        // The line misses the ball.
        if under.high <= 0.0 {
            return None;
        }
        let root = under.root();
        let inverse = 1.0 / square;
        let error = PLACE_ERROR + error * PLACES / root.high;
        let ends = [-root, root].map(|root| Pair::quotient(-along + root, self.square, inverse));
        Some((ends, error))
    }

    /// The number below the root of a ball as r² d·d - |o × d|², without an error before the
    /// last rounding.
    #[cold]
    fn under(&self, radius: f64, origin: Origin) -> Pair {
        let mut under = Exact::default();
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let mut cross = Exact::default();
            for (o, d) in [(origin[j], self.dir[k]), (origin[k], -self.dir[j])] {
                cross.add_product(o.high, d);
                cross.add_product(o.low, d);
            }
            for &a in &cross.0 {
                for &b in &cross.0 {
                    under.add_product(a, -b);
                }
            }
            // These squares are exact.
            under.add_product(radius, self.dir[i] * self.dir[i]);
        }
        under.rounded()
    }

    /// The normal at a change of the whole solid, on its outside.
    fn normal(&self, root: PartId, mut origin: Origin, change: &Change) -> DVec3 {
        let (mut id, mut index) = (root, change.surface_id - FIRST_SURFACE);
        loop {
            id = match self.parts.node(id).shape {
                Shape::Moved { part, offset } => {
                    origin = moved(origin, offset);
                    part
                }
                Shape::Union(a, b)
                | Shape::Difference(a, b)
                | Shape::Intersection(a, b)
                | Shape::Edged(_, a, b, _) => {
                    let left = self.parts.node(a).surfaces;
                    if index < left {
                        a
                    } else if index - left < self.parts.node(b).surfaces {
                        index -= left;
                        b
                    } else {
                        return self.slope(id, origin, change);
                    }
                }
                Shape::EdgedCuboid { .. }
                | Shape::Cylinder { .. }
                | Shape::Capsule { .. }
                | Shape::Torus { .. } => return self.slope(id, origin, change),
                Shape::Cuboid { .. } => {
                    let axis = usize::from(change.axis);
                    let along = self.dir[axis].signum();
                    let mut normal = DVec3::ZERO;
                    normal[axis] = if change.enters { -along } else { along };
                    return normal;
                }
                Shape::Sphere { radius } => {
                    // Between two places, the normal of a small ball changes.
                    let chord = self.chord(radius, origin);
                    let [near, far] = chord.map_or([Pair::ZERO; 2], |(ends, _)| ends);
                    let t = if change.enters_shape { near } else { far };
                    // Far from a small ball, almost all digits of the product cancel.
                    let p = [0, 1, 2].map(|i| (origin[i] + t * self.dir[i]).high);
                    let normal = DVec3::from_array(p).normalize_or_zero();
                    let cut = change.enters != change.enters_shape;
                    return if cut { -normal } else { normal };
                }
            };
        }
    }

    /// The normal of a shape without a formula or of the strip of an edge.
    fn slope(&self, part: PartId, origin: Origin, change: &Change) -> DVec3 {
        let function = Function {
            parts: self.parts,
            dir: self.dir,
            part,
            prune: true,
        };
        let slope = function.gradient(origin, change.place).normalize_or_zero();
        let cut = change.enters != change.enters_shape;
        let normal = if cut { -slope } else { slope };
        // The ray goes against the normal where it enters. If it almost runs along the surface,
        // the rounding may turn that around.
        let against = if change.enters { -self.dir } else { self.dir };
        let facing = normal.dot(against);
        if facing > 0.0 {
            return normal;
        }
        let across = normal - against * (facing / self.square.high);
        across.try_normalize().unwrap_or(against)
    }
}

fn moved(origin: Origin, offset: Vec3) -> Origin {
    let offset = offset.as_dvec3();
    [0, 1, 2].map(|i| origin[i] + -offset[i])
}

/// From the origin to a plane across an axis, with a relative error of at most 2^-52: if the
/// plane is so close that `low` matters, the first difference is exact.
fn distance(plane: f64, origin: Pair) -> f64 {
    (plane - origin.high) - origin.low
}
