//! Where a ray enters or leaves a solid, from the formulas of its shapes.
//!
//! One walk over the parts collects the places where the ray goes through a shape. In their
//! order, each place switches one shape on or off, and only the parts above it follow. So a ray
//! costs one formula and one sort entry per shape, and at most [super::MAX_DEPTH] steps per place.
//!
//! Every place carries a bound of its rounding error. Places that the errors cannot put in
//! order belong to one group and switch together, so what lies between them never counts.

use std::ops::{Add, Mul};

use glam::{DVec3, Vec3};

use super::{PartId, Parts, Shape, SolidError, DEPTH_TOLERANCE, FIRST_SURFACE};
use crate::math::{Aabb, Ray};
use crate::sdf::Hit;

/// Bound of the rounding error of a place as a fraction of it. The formulas need 2^-51.
const PLACE_ERROR: f64 = 1.0 / (1_u64 << 50) as f64;
/// Bound of the rounding error of the number below the root of a ball, as a fraction of the
/// squares that it comes from. An operation on [Pair] errs by up to 2^-103, and the formula adds
/// up to less than 2^-100.
const SQUARE_ERROR: f64 = 1.0 / (1_u128 << 99) as f64;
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

/// A ray along a face has the solid on one side, on both or on none. So each part is looked at
/// from eight rays, one bit each, which pass the faces on either side. Bit `i` of their number
/// puts them above or below on axis `i`, closer than any two numbers can be.
type Sides = u8;
const NONE: Sides = 0;
const ALL: Sides = 0xff;
/// The rays above the face, for each axis.
const ABOVE: [Sides; 3] = [0b1010_1010, 0b1100_1100, 0b1111_0000];

/// A place on the ray, and how far its rounded distance may be off.
#[derive(Clone, Copy)]
struct Place {
    t: f64,
    error: f64,
}

impl Place {
    fn new(t: f64, error: f64) -> Self {
        Self {
            t,
            error: t.abs() * PLACE_ERROR + error,
        }
    }

    fn from(self) -> f64 {
        self.t - self.error
    }

    fn to(self) -> f64 {
        self.t + self.error
    }
}

/// An input of a gate.
#[derive(Clone, Copy)]
struct Slot {
    gate: u32,
    second: bool,
}

/// A boolean that the ray may change.
struct Gate {
    shape: Shape,
    /// Where the result goes. The first gate passes it to the outside.
    slot: Slot,
    inputs: [Sides; 2],
    /// The inputs before the last group that changed one of them, and the number of that group.
    before: [Sides; 2],
    group: u32,
}

impl Gate {
    fn output(&self) -> Sides {
        let [a, b] = self.inputs;
        match self.shape {
            Shape::Difference(..) => a & !b,
            Shape::Intersection(..) => a & b,
            _ => a | b,
        }
    }
}

/// A shape on the way of the ray.
struct Leaf {
    shape: Shape,
    origin: Origin,
    slot: Slot,
    surface_id: u16,
    sides: Sides,
}

/// The ray goes into a shape or out of it.
struct Switch {
    place: Place,
    leaf: u32,
    enters: bool,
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
    margin: f64,
    gates: Vec<Gate>,
    leaves: Vec<Leaf>,
    switches: Vec<Switch>,
    group: u32,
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
) -> Result<Option<Hit>, SolidError> {
    Sweep::new(parts, root, ray, t_min, t_max).run::<PRUNE>(root, ray)
}

/// Like [trace], but returns how many parts and gates it looked at.
#[cfg(test)]
pub(super) fn count_steps(parts: &Parts, root: PartId, ray: &Ray, t_max: f32) -> usize {
    let mut sweep = Sweep::new(parts, root, ray, 0.0, t_max);
    sweep.run::<true>(root, ray).unwrap();
    sweep.steps
}

impl<'a> Sweep<'a> {
    fn new(parts: &'a Parts, root: PartId, ray: &Ray, t_min: f32, t_max: f32) -> Self {
        let dir = ray.dir.as_dvec3();
        let largest = ray.origin.abs().max_element();
        let square = |x: f64| Pair::product(x, x);
        let margin = (f64::from(largest) + f64::from(parts.node(root).extent)) * BOX_MARGIN;
        let outside = Gate {
            shape: Shape::Union(root, root),
            slot: Slot {
                gate: 0,
                second: false,
            },
            inputs: [NONE; 2],
            before: [NONE; 2],
            group: 0,
        };
        let mut gates = Vec::with_capacity(4);
        gates.push(outside);
        Self {
            parts,
            dir,
            inverse: DVec3::ONE / dir,
            square: square(dir.x) + square(dir.y) + square(dir.z),
            start: f64::from(t_min),
            end: f64::from(t_max),
            margin,
            gates,
            leaves: Vec::new(),
            switches: Vec::new(),
            group: 0,
            #[cfg(test)]
            steps: 0,
        }
    }

    fn run<const PRUNE: bool>(
        &mut self,
        root: PartId,
        ray: &Ray,
    ) -> Result<Option<Hit>, SolidError> {
        let origin = without_dust(ray.origin).to_array();
        let origin = origin.map(|x| Pair::ZERO + f64::from(x));
        let slot = self.gates[0].slot;
        if !self.visit::<PRUNE>(root, origin, FIRST_SURFACE, slot) {
            return Ok(None);
        }
        let mut switches = std::mem::take(&mut self.switches);
        let order = |a: &Switch, b: &Switch| a.place.from().total_cmp(&b.place.from());
        switches.sort_unstable_by(order);

        // The start is a place without an error and begins the first group.
        let (mut from, mut to) = (self.start, self.start);
        let filled = self.gates[0].output() == ALL;
        let mut inside = false;
        let mut next = 0;
        loop {
            self.group += 1;
            let first = next;
            while let Some(switch) = switches.get(next).filter(|s| s.place.from() <= to) {
                let leaf = &self.leaves[switch.leaf as usize];
                let sides = if switch.enters { leaf.sides } else { NONE };
                let slot = leaf.slot;
                self.set(slot, sides);
                to = to.max(switch.place.to());
                next += 1;
            }
            let group = &switches[first..next];
            if to - from > DEPTH_TOLERANCE {
                return Err(SolidError::Unresolved {
                    t: from as f32,
                    surface_id: self.leaves[group[0].leaf as usize].surface_id,
                });
            }
            let now = self.gates[0].output();
            if self.group == 1 {
                // A start on the surface is outside.
                inside = filled && now == ALL;
            }
            // Along a face, both of its sides have to change.
            if !group.is_empty() && now == if inside { NONE } else { ALL } {
                return Ok(self.hit(ray, group, inside));
            }
            let Some(switch) = switches.get(next) else {
                return Ok(None);
            };
            (from, to) = (switch.place.from(), switch.place.to());
        }
    }

    /// Collects the shapes of a part that the ray meets in its range. `slot` is where the part
    /// belongs. Returns false if there are none, and then nothing has changed.
    fn visit<const PRUNE: bool>(
        &mut self,
        id: PartId,
        origin: Origin,
        first: u16,
        slot: Slot,
    ) -> bool {
        #[cfg(test)]
        {
            self.steps += 1;
        }
        let node = self.parts.node(id);
        let (a, b) = match node.shape {
            Shape::Moved { part, offset } => {
                let offset = offset.as_dvec3();
                let origin = [0, 1, 2].map(|i| origin[i] + -offset[i]);
                return self.visit::<PRUNE>(part, origin, first, slot);
            }
            Shape::Cuboid { .. } => return self.meet(node.shape, origin, first, slot),
            Shape::Sphere { .. } => {
                // The box costs a fraction of the formula.
                return !(PRUNE && self.misses(&node.bounds, origin))
                    && self.meet(node.shape, origin, first, slot);
            }
            Shape::Union(a, b) | Shape::Difference(a, b) | Shape::Intersection(a, b) => (a, b),
        };
        if PRUNE && self.misses(&node.bounds, origin) {
            return false;
        }
        let gate = self.gates.len();
        let kept = (self.leaves.len(), self.switches.len());
        self.gates.push(Gate {
            shape: node.shape,
            slot,
            inputs: [NONE; 2],
            before: [NONE; 2],
            group: 0,
        });
        let input = |second| Slot {
            gate: gate as u32,
            second,
        };
        let second = first + self.parts.node(a).surfaces;
        let left = self.visit::<PRUNE>(a, origin, first, input(false));
        // Without its left part, only a union has something left.
        let right = (left || matches!(node.shape, Shape::Union(..)))
            && self.visit::<PRUNE>(b, origin, second, input(true));
        let any = match node.shape {
            Shape::Intersection(..) => right,
            _ => left || right,
        };
        if !any {
            // The gate has stayed off, so no other gate has seen a change.
            self.gates.truncate(gate);
            self.leaves.truncate(kept.0);
            self.switches.truncate(kept.1);
        }
        any
    }

    /// Adds a shape if the ray is in it somewhere in its range.
    fn meet(&mut self, shape: Shape, origin: Origin, surface_id: u16, slot: Slot) -> bool {
        let Some((near, far, sides)) = self.chord(shape, origin) else {
            return false;
        };
        // Of two places in one group, the second may lie a little behind the end.
        let end = self.end + self.margin;
        if far.to() < self.start || near.from() > end || far.from() <= near.to() {
            return false;
        }
        let leaf = self.leaves.len() as u32;
        self.leaves.push(Leaf {
            shape,
            origin,
            slot,
            surface_id,
            sides,
        });
        if near.to() < self.start {
            self.set(slot, sides);
        } else {
            self.switches.push(Switch {
                place: near,
                leaf,
                enters: true,
            });
        }
        if far.from() <= end {
            self.switches.push(Switch {
                place: far,
                leaf,
                enters: false,
            });
        }
        true
    }

    /// Changes an input, and everything that depends on it.
    fn set(&mut self, mut slot: Slot, mut sides: Sides) {
        loop {
            #[cfg(test)]
            {
                self.steps += 1;
            }
            let gate = &mut self.gates[slot.gate as usize];
            if gate.group != self.group {
                (gate.before, gate.group) = (gate.inputs, self.group);
            }
            let output = gate.output();
            gate.inputs[usize::from(slot.second)] = sides;
            sides = gate.output();
            if sides == output || slot.gate == 0 {
                return;
            }
            slot = gate.slot;
        }
    }

    /// The hit where a group changes the whole solid.
    fn hit(&self, ray: &Ray, group: &[Switch], inside: bool) -> Option<Hit> {
        // If a gate changes, one of its inputs does, and in the same way. So some of the shapes
        // change every gate on their way to the outside. The first of them is the surface: in
        // each boolean the left part, if that one changes.
        let changed = |slot: Slot| {
            let gate = &self.gates[slot.gate as usize];
            let i = usize::from(slot.second);
            if gate.group == self.group {
                gate.inputs[i] ^ gate.before[i]
            } else {
                NONE
            }
        };
        let decides = |mut slot: Slot| {
            let mut sides = changed(slot);
            while slot.gate != 0 && sides != NONE {
                slot = self.gates[slot.gate as usize].slot;
                sides &= changed(slot);
            }
            sides != NONE
        };
        let leaf = |switch: &Switch| &self.leaves[switch.leaf as usize];
        let deciding = group.iter().filter(|switch| decides(leaf(switch).slot));
        let switch = deciding.min_by_key(|switch| leaf(switch).surface_id)?;
        let Place { t, error } = switch.place;
        if t > self.end {
            return None;
        }
        let t = if t > self.start { t } else { self.start };
        let along = self.normal(leaf(switch), t, error, switch.enters);
        let normal = if inside { along } else { -along };
        Some(Hit {
            t: t as f32,
            position: (ray.origin.as_dvec3() + self.dir * t).as_vec3(),
            // Adding zero removes the sign of a negated zero.
            normal: normal.as_vec3() + Vec3::ZERO,
            surface_id: leaf(switch).surface_id,
        })
    }

    /// Whether the range of the ray surely stays outside of a box.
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

    /// Where the ray reaches the planes at `-half` and `half`, in this order.
    fn planes(&self, half: f32, origin: Pair, axis: usize) -> [f64; 2] {
        [-half, half].map(|plane| distance(plane, origin) / self.dir[axis])
    }

    /// Where the line of the ray enters and leaves a shape, and which of the eight rays do.
    fn chord(&self, shape: Shape, origin: Origin) -> Option<(Place, Place, Sides)> {
        match shape {
            Shape::Cuboid { half } => {
                let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
                let mut sides = ALL;
                for i in 0..3 {
                    if self.dir[i] == 0.0 {
                        let below = distance(-half[i], origin[i]);
                        let above = distance(half[i], origin[i]);
                        if below > 0.0 || above < 0.0 {
                            return None;
                        } else if below == 0.0 {
                            sides &= ABOVE[i];
                        } else if above == 0.0 {
                            sides &= !ABOVE[i];
                        }
                    } else {
                        let [a, b] = self.planes(half[i], origin[i], i);
                        near = near.max(a.min(b));
                        far = far.min(a.max(b));
                    }
                }
                Some((Place::new(near, 0.0), Place::new(far, 0.0), sides))
            }
            Shape::Sphere { radius } => {
                // The places solve t² d·d + 2 t o·d + o·o - r² = 0.
                let [x, y, z] = origin;
                let along = x * self.dir.x + y * self.dir.y + z * self.dir.z;
                let from_center = x * x + y * y + z * z;
                let radius = f64::from(radius) * f64::from(radius);
                let outside = from_center + -radius;
                let under = along * along + outside * self.square * -1.0;
                let square = self.square.high;
                let error = (from_center.high + radius) * square * SQUARE_ERROR;
                // The line only touches the ball, or that cannot be told.
                if under.high <= error {
                    return None;
                }
                let root = under.high.sqrt();
                let error = error / (root * square);
                // Adding numbers of the same sign keeps a place next to the origin exact. The
                // product of the two places gives the other one.
                let (near, far) = if along.high <= 0.0 {
                    let sum = root - along.high;
                    (outside.high / sum, sum / square)
                } else {
                    let sum = -along.high - root;
                    (sum / square, outside.high / sum)
                };
                Some((Place::new(near, error), Place::new(far, error), ALL))
            }
            _ => unreachable!("only shapes have a chord"),
        }
    }

    /// The normal of a shape at a place, on the side to which the ray goes.
    fn normal(&self, leaf: &Leaf, t: f64, error: f64, enters: bool) -> DVec3 {
        let Shape::Cuboid { half } = leaf.shape else {
            let p = [0, 1, 2].map(|i| (leaf.origin[i] + self.dir[i] * t).high);
            let normal = DVec3::from_array(p).normalize_or_zero();
            return if enters { -normal } else { normal };
        };
        // At an edge, the first of the axes counts.
        let on = |i: &usize| {
            let [a, b] = self.planes(half[*i], leaf.origin[*i], *i);
            let place = if enters { a.min(b) } else { a.max(b) };
            self.dir[*i] != 0.0 && (place - t).abs() <= 2.0 * error
        };
        let axis = [0, 1, 2].into_iter().find(on).unwrap_or(0);
        let mut normal = DVec3::ZERO;
        normal[axis] = self.dir[axis].signum();
        normal
    }
}

/// From the origin to a plane across an axis, with a relative error of at most 2^-52: if the
/// plane is so close that `low` matters, the first difference is exact.
fn distance(plane: f32, origin: Pair) -> f64 {
    (f64::from(plane) - origin.high) - origin.low
}
