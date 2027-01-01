//! Where a ray enters or leaves a solid, from the formulas of its shapes.
//!
//! One walk over the parts builds the answer from the bottom up. Every part returns the places
//! where the line of the ray goes into it and out of it, in order. A boolean merges the places of
//! its two parts and keeps those where its own state changes. So a part that changes nothing
//! leaves no trace, and nothing outside of a part has any influence on its places.
//!
//! A place is a sum of two `f64` with a bound of its error. Two places that the errors cannot
//! put in order count as one. This is only ever decided for two places at a time: a third one
//! never joins them.

use std::ops::{Add, Mul, Neg};

use glam::{DVec3, Vec3};

use super::{PartId, Parts, Shape, FIRST_SURFACE};
use crate::math::{Aabb, Ray};
use crate::sdf::Hit;

/// Bound of the rounding error of a quotient as a fraction of it. The formula needs 2^-100, and
/// the rest covers the comparison of two places.
const PLACE_ERROR: f64 = 1.0 / (1_u128 << 99) as f64;
/// Bound of the rounding error of the number below the root of a ball, as a fraction of the
/// squares that it comes from. An operation on [Pair] errs by up to 2^-103, and the formula adds
/// up to less than 2^-100.
const SQUARE_ERROR: f64 = 1.0 / (1_u128 << 99) as f64;
/// Plain `f64` tells two planes apart if they differ by this fraction of their distances. It
/// needs 2^-51.
const ROUGH_ERROR: f64 = 1.0 / (1_u64 << 49) as f64;
/// Boxes grow by this fraction of the coordinates, which is more than all errors of a place.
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

/// A place on the line of the ray, and how far it may be off.
#[derive(Clone, Copy)]
struct Place {
    t: Pair,
    error: f64,
}

impl Place {
    /// A number without an error.
    fn exact(t: f64) -> Self {
        Self {
            t: Pair { high: t, low: 0.0 },
            error: 0.0,
        }
    }

    /// `a / b`, where `inverse` is `1 / b` in `f64`.
    #[inline]
    fn quotient(a: Pair, b: Pair, inverse: f64) -> Self {
        let high = a.high * inverse;
        // What is left of `a`. The first difference is exact.
        let back = Pair::product(high, -b.high);
        let rest = (a.high + back.high) + (back.low + a.low - high * b.low);
        let low = rest * inverse;
        Self {
            t: Pair { high, low },
            error: high.abs() * PLACE_ERROR,
        }
    }

    /// How far this place is behind another one, and how far that may be off.
    #[inline]
    fn gap(&self, other: &Self) -> (f64, f64) {
        let gap = (self.t.high - other.t.high) + (self.t.low - other.t.low);
        (gap, self.error + other.error)
    }

    /// Whether this place is surely behind another one.
    #[inline]
    fn is_after(&self, other: &Self) -> bool {
        let (gap, error) = self.gap(other);
        gap > error
    }
}

/// The line goes into a part or out of it.
#[derive(Clone, Copy)]
struct Change {
    place: Place,
    surface_id: u16,
    /// The axis across the face of a box.
    axis: u8,
    /// Whether it goes into the part. In a list, every other change does, beginning with the
    /// first, and the last one goes out.
    enters: bool,
    /// Whether it goes into the shape of the surface. A cut turns this around.
    enters_shape: bool,
}

/// Where the line goes through the surface of a shape, and the axis across it for a box.
type Crossing = (Place, u8);

struct Sweep<'a> {
    parts: &'a Parts,
    dir: DVec3,
    /// One divided by each component of `dir`.
    inverse: DVec3,
    /// The squared length of `dir`.
    square: Pair,
    start: f64,
    end: f64,
    margin: f64,
    /// A ray in the plane of a face passes it above if the bit of that axis is set, and below
    /// otherwise, closer than any two numbers can be.
    above: u8,
    /// The axes across which the ray has been in the plane of a face.
    along: u8,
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

impl<'a> Sweep<'a> {
    fn new(parts: &'a Parts, root: PartId, ray: &Ray, t_min: f32, t_max: f32) -> Self {
        let dir = ray.dir.as_dvec3();
        let largest = ray.origin.abs().max_element();
        let square = |x: f64| Pair::product(x, x);
        Self {
            parts,
            dir,
            inverse: DVec3::ONE / dir,
            square: square(dir.x) + square(dir.y) + square(dir.z),
            start: f64::from(t_min),
            end: f64::from(t_max),
            margin: (f64::from(largest) + f64::from(parts.node(root).extent)) * BOX_MARGIN,
            above: 0,
            along: 0,
            changes: Vec::new(),
            #[cfg(test)]
            steps: 0,
        }
    }

    fn run<const PRUNE: bool>(&mut self, root: PartId, ray: &Ray) -> Option<Hit> {
        let origin = without_dust(ray.origin).to_array();
        let origin = origin.map(|x| Pair::ZERO + f64::from(x));
        self.visit::<PRUNE>(root, origin, FIRST_SURFACE);
        // Along a face, the ray is inside where the solid fills both sides of it. An axis that
        // is not in `along` makes no difference to what has been visited.
        for above in 1..8 {
            if above & !self.along == 0 {
                self.above = above;
                let second = self.changes.len();
                self.visit::<PRUNE>(root, origin, FIRST_SURFACE);
                self.merge(0, second, |a, b| a && b);
            }
        }

        // The state at the start follows from all that is before it. A start on the surface is
        // outside, so leaving there does not count.
        let (start, end) = (Place::exact(self.start), Place::exact(self.end));
        let counts = |change: &&Change| {
            change.place.is_after(&start) || (change.enters && !start.is_after(&change.place))
        };
        let change = self.changes.iter().find(counts)?;
        if change.place.is_after(&end) {
            return None;
        }
        let t = change.place.t.high.max(self.start).min(self.end);
        Some(Hit {
            t: t as f32,
            position: (ray.origin.as_dvec3() + self.dir * t).as_vec3(),
            // Adding zero removes the sign of a negated zero.
            normal: self.normal(root, origin, change).as_vec3() + Vec3::ZERO,
            surface_id: change.surface_id,
        })
    }

    /// Appends the changes of a part. Those that are out of the range may be missing, together
    /// with the change on the other side of the same piece.
    fn visit<const PRUNE: bool>(&mut self, id: PartId, origin: Origin, first: u16) {
        #[cfg(test)]
        {
            self.steps += 1;
        }
        let node = self.parts.node(id);
        let (a, b, holds): (_, _, fn(bool, bool) -> bool) = match node.shape {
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
            Shape::Union(a, b) => (a, b, |a, b| a || b),
            Shape::Difference(a, b) => (a, b, |a, b| a && !b),
            Shape::Intersection(a, b) => (a, b, |a, b| a && b),
        };
        if PRUNE && self.misses(&node.bounds, origin) {
            return;
        }
        let from = self.changes.len();
        self.visit::<PRUNE>(a, origin, first);
        let second = self.changes.len();
        // Without its left part, only a union has something left.
        if !PRUNE || second > from || holds(false, true) {
            self.visit::<PRUNE>(b, origin, first + self.parts.node(a).surfaces);
            self.merge(from, second, holds);
        }
    }

    /// Replaces the two lists from `from` and from `second` on by the one of their boolean.
    fn merge(&mut self, from: usize, second: usize, holds: fn(bool, bool) -> bool) {
        let end = self.changes.len();
        // The loop would do the same.
        if second == end {
            if !holds(true, false) {
                self.changes.truncate(from);
            }
            return;
        }
        if from == second {
            if !holds(false, true) {
                self.changes.truncate(from);
            }
            return;
        }
        if holds(true, false) && holds(false, true) && self.joins(from, second) {
            return;
        }
        let (mut i, mut j) = (from, second);
        let (mut in_a, mut in_b, mut inside) = (false, false, false);
        while i < second || j < end {
            #[cfg(test)]
            {
                self.steps += 1;
            }
            let (takes_a, takes_b) = if i == second {
                (false, true)
            } else if j == end {
                (true, false)
            } else {
                let (gap, error) = self.changes[j].place.gap(&self.changes[i].place);
                (gap >= -error, gap <= error)
            };
            // If both change at once, the surface is that of the left part.
            let (a, b) = (i, j);
            let left =
                takes_a && !(takes_b && self.changes[b].surface_id < self.changes[a].surface_id);
            let change = self.changes[if left { a } else { b }];
            if takes_a {
                in_a = !in_a;
                i += 1;
            }
            if takes_b {
                in_b = !in_b;
                j += 1;
            }
            if holds(in_a, in_b) != inside {
                inside = !inside;
                self.push(
                    end,
                    Change {
                        enters: inside,
                        ..change
                    },
                );
            }
        }
        self.changes.drain(from..end);
    }

    /// The union of two parts of which one ends before the other begins, or where it does. This is
    /// common and needs no walk over the lists, which are not empty. Returns false, and changes
    /// nothing, if the parts are not like that.
    fn joins(&mut self, from: usize, second: usize) -> bool {
        let end = self.changes.len();
        let place = |i: usize| &self.changes[i].place;
        let in_order = place(second).gap(place(second - 1));
        let (behind, error, turned) = if in_order.0 >= -in_order.1 {
            (in_order.0, in_order.1, false)
        } else {
            let (behind, error) = place(from).gap(place(end - 1));
            (behind, error, true)
        };
        let touches = behind <= error;
        // The way through the first part has to begin before the second part surely does.
        let (next, begin) = if turned {
            (from, end - 2)
        } else {
            (second, second - 2)
        };
        if behind < -error || (touches && !place(next).is_after(place(begin))) {
            return false;
        }
        #[cfg(test)]
        {
            self.steps += end - from;
        }
        let mut seam = second;
        if turned {
            self.changes[from..].rotate_left(second - from);
            seam = from + end - second;
        }
        if touches {
            // Both change there at once, so the union does not.
            self.changes.copy_within(seam + 1.., seam - 1);
            self.changes.truncate(end - 2);
        }
        true
    }

    /// Appends a change to the list from `from` on. If the last one may be at the same place,
    /// nothing is between the two, and both go.
    fn push(&mut self, from: usize, change: Change) {
        match self.changes[from..].last() {
            Some(last) if !change.place.is_after(&last.place) => {
                self.changes.pop();
            }
            _ => self.changes.push(change),
        }
    }

    /// Appends the two changes of a shape, each with its axis, if it is surely more than a touch.
    #[inline]
    fn add<const PRUNE: bool>(&mut self, surface_id: u16, near: Crossing, far: Crossing) {
        let (start, end) = (self.start - self.margin, self.end + self.margin);
        if PRUNE && (far.0.t.high < start || near.0.t.high > end) {
            return;
        }
        if far.0.is_after(&near.0) {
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
        let (mut near, mut far) = (self.start - self.margin, self.end + self.margin);
        for (i, origin) in origin.iter().enumerate() {
            let below = f64::from(bounds.min[i]) - self.margin - origin.high;
            let above = f64::from(bounds.max[i]) + self.margin - origin.high;
            if self.dir[i] == 0.0 {
                if below > 0.0 || above < 0.0 {
                    return true;
                }
            } else {
                let (a, b) = (below * self.inverse[i], above * self.inverse[i]);
                near = near.max(a.min(b));
                far = far.min(a.max(b));
            }
        }
        near > far
    }

    fn cuboid<const PRUNE: bool>(&mut self, half: Vec3, origin: Origin, surface_id: u16) {
        // The planes that the ray goes through into the box and out of it, one pair per axis.
        let (mut ins, mut outs) = (DVec3::NEG_INFINITY, DVec3::INFINITY);
        let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
        let (mut along, mut open) = (0, true);
        for i in 0..3 {
            let half = f64::from(half[i]);
            if self.dir[i] == 0.0 {
                let (below, above) = (distance(-half, origin[i]), distance(half, origin[i]));
                if below > 0.0 || above < 0.0 {
                    return;
                }
                if below == 0.0 || above == 0.0 {
                    along |= 1 << i;
                    open &= (below == 0.0) == (self.above & (1 << i) != 0);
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
        self.along |= along;
        if !open {
            return;
        }
        // Only the planes next to the first and the last place need all of the digits. At an
        // edge, the first of the axes counts.
        let first = near - near.abs() * ROUGH_ERROR;
        let last = far + far.abs() * ROUGH_ERROR;
        let (mut enter, mut leave): (Option<Crossing>, Option<Crossing>) = (None, None);
        for i in 0..3 {
            let half = f64::from(half[i]).copysign(self.dir[i]);
            let plane = |at: f64| {
                let dir = Pair {
                    high: self.dir[i],
                    low: 0.0,
                };
                (
                    Place::quotient(-origin[i] + at, dir, self.inverse[i]),
                    i as u8,
                )
            };
            if ins[i] >= first {
                let new = plane(-half);
                if enter.is_none_or(|old| new.0.is_after(&old.0)) {
                    enter = Some(new);
                }
            }
            if outs[i] <= last {
                let new = plane(half);
                if leave.is_none_or(|old| old.0.is_after(&new.0)) {
                    leave = Some(new);
                }
            }
        }
        if let (Some(enter), Some(leave)) = (enter, leave) {
            self.add::<PRUNE>(surface_id, enter, leave);
        }
    }

    fn sphere<const PRUNE: bool>(&mut self, radius: f32, origin: Origin, surface_id: u16) {
        // The places solve t² d·d + 2 t o·d + o·o - r² = 0.
        let [x, y, z] = origin;
        let along = x * self.dir.x + y * self.dir.y + z * self.dir.z;
        let from_center = x * x + y * y + z * z;
        let radius = f64::from(radius) * f64::from(radius);
        let outside = from_center + -radius;
        let under = along * along + outside * self.square * -1.0;
        let square = self.square.high;
        let error = (from_center.high + radius) * square * SQUARE_ERROR;
        // The line misses the ball.
        if under.high <= 0.0 {
            return;
        }
        let root = under.high.sqrt();
        let back = Pair::product(root, -root);
        let rest = (under.high + back.high) + (back.low + under.low);
        let root = Pair::sum(root, rest * 0.5 / root);
        // `from_center + radius` times `square` is at least the square of `along` and of the
        // root. So this also covers what the sum and the quotient add.
        let inverse = 1.0 / square;
        let error = error * inverse / root.high;
        let place = |root| {
            let place = Place::quotient(-along + root, self.square, inverse);
            (Place { error, ..place }, 0)
        };
        let (near, far) = (place(-root), place(root));
        self.add::<PRUNE>(surface_id, near, far);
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
                Shape::Union(a, b) | Shape::Difference(a, b) | Shape::Intersection(a, b) => {
                    let left = self.parts.node(a).surfaces;
                    if index < left {
                        a
                    } else {
                        index -= left;
                        b
                    }
                }
                Shape::Cuboid { .. } => {
                    let axis = usize::from(change.axis);
                    let along = self.dir[axis].signum();
                    let mut normal = DVec3::ZERO;
                    normal[axis] = if change.enters { -along } else { along };
                    return normal;
                }
                Shape::Sphere { .. } => {
                    let Pair { high, low } = change.place.t;
                    let p = [0, 1, 2]
                        .map(|i| (origin[i] + self.dir[i] * high + self.dir[i] * low).high);
                    let normal = DVec3::from_array(p).normalize_or_zero();
                    let cut = change.enters != change.enters_shape;
                    return if cut { -normal } else { normal };
                }
            };
        }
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
