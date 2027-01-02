//! What is around a ray that runs along the surface of a solid.
//!
//! Such a ray is in the solid if the solid fills everything next to it, except for surfaces
//! between two parts that touch. So this looks at F of the whole solid on short ways that leave
//! the ray at a place: first in every direction across the ray, with the slope of F on that way.
//! Where the slope has a zero, the way is in a surface. There it looks at ways that leave in this
//! direction but are bent, with the second derivative of F. Like this, it sees the gap between two
//! cylinders that touch in a line, but none between a cylinder and its hole.
//!
//! Directions are searched as [super::Search] does with the places of a ray: interval arithmetic
//! bounds F for a whole range of them, so that no sector is missed, however narrow it is.

use glam::DVec3;

use super::super::super::{Boolean, PartId, Shape, FIRST_SURFACE};
use super::super::{moved, Change, Holds, Origin, Pair, IN_A, IN_B, NO_AXIS};
use super::{from_side, Close, Function, Jet, Near, Number, Range};

/// A slope across the ray is zero up to this value. The errors of `f64` are smaller.
const LEVEL: f64 = 1.0 / (1_u64 << 46) as f64;
/// The same for the second derivative, as a fraction of the bend of the way. Bent ways start in a
/// direction that is only known to some levels, so that their slopes are zero up to this as well.
const BEND_LEVEL: f64 = 1.0 / (1_u64 << 40) as f64;
/// A range of ways is a single one if it is this many times as wide as the level.
const SINGLE: f64 = 16.0;
/// F can only be zero for a whole range of ways if it is wider than this.
const WIDE: f64 = 1.0 / (1_u64 << 20) as f64;
/// No surface bends more than this. It is one divided by a radius in m.
const MOST_BEND: f64 = (1_u64 << 40) as f64;
/// If a surface turns around the ray by more than this between two places, those in between are
/// looked at as well.
const TURN: f64 = 1.0 / 16.0;
/// How far the ways beside another one are from it, as a fraction of its number. All of this is much
/// more than the levels. The smaller steps are for narrow gaps.
const BESIDE: [f64; 5] = {
    const WIDE: f64 = 1.0 / (1_u64 << 10) as f64;
    const SMALL: f64 = 1.0 / (1_u64 << 30) as f64;
    [0.0, WIDE, -WIDE, SMALL, -SMALL]
};
/// More than any slope.
const STEEPEST: f64 = 1e100;

/// Ways that leave a place of the ray, by the distance r from it: r times the first vector plus r²
/// times the second one. Both are bounds for a range of ways, with their slopes in that range.
#[derive(Clone, Copy)]
struct Ways {
    at: Pair,
    first: [Jet; 3],
    second: [Jet; 3],
    smooth: [Smooth; 3],
    levels: [f64; 2],
}

/// The factors of r and r² for a smooth surface. They are sums of powers of x, which is the number
/// of a way as seen from the middle of its range. The first one has no square. So what is equal in
/// two surfaces goes away in their difference, which plain bounds cannot see.
#[derive(Clone, Copy)]
struct Smooth {
    /// Those of 1 and x in the first factor, then those of 1, x and x² in the second one.
    terms: [Range; 5],
    /// How far x goes to both sides.
    half: f64,
}

impl Smooth {
    const ZERO: Self = Self {
        terms: [Range::ZERO; 5],
        half: 0.0,
    };

    fn each(self, by: impl Fn(Range) -> Range) -> Self {
        Self {
            terms: self.terms.map(by),
            half: self.half,
        }
    }

    fn plus(mut self, other: Self) -> Self {
        for (a, b) in self.terms.iter_mut().zip(other.terms) {
            *a = a.plus(b);
        }
        self.half = self.half.max(other.half);
        self
    }

    /// Bounds of both factors in the whole range.
    fn bounds(&self) -> [Jet; 2] {
        let x = Range::within(self.half);
        let [a, b, c, d, e] = self.terms;
        let first = Jet {
            value: a.plus(b.times(x)),
            slope: b,
        };
        let second = Jet {
            value: c.plus(d.times(x)).plus(e.times(x.square())),
            slope: d.plus(e.times(x).scaled(2.0)),
        };
        [first, second]
    }
}

/// F on such ways. As in [Near], a number only matters if all of those before it are zero.
#[derive(Clone, Copy)]
struct Around {
    near: Near,
    /// The factors of r and r² in F.
    first: Jet,
    second: Jet,
    /// The same without an edge in the range.
    smooth: Option<Smooth>,
    /// The sign of F where all of this is zero. No shape holds its own surface, so that what is
    /// cut by it does.
    last: f64,
    /// Up to these values, the two factors are zero.
    levels: [f64; 2],
}

impl Jet {
    fn product(self, other: Self) -> Self {
        let (a, b) = (self, other);
        Self {
            value: a.value.times(b.value),
            slope: a.slope.times(b.value).plus(a.value.times(b.slope)),
        }
    }

    fn square(self) -> Self {
        Self {
            value: self.value.square(),
            slope: self.value.times(self.slope).scaled(2.0),
        }
    }

    /// Divided by numbers above zero.
    fn over(self, other: Self) -> Self {
        let value = self.value.over(other.value);
        let along = self.slope.plus(value.times(other.slope).scaled(-1.0));
        Self {
            value,
            slope: along.over(other.value),
        }
    }

    /// Bounds of a number that may jump from one to the other.
    fn or(self, other: Self) -> Self {
        let (a, b) = (self.value, other.value);
        Self {
            value: Range {
                low: a.low.min(b.low),
                high: a.high.max(b.high),
            },
            slope: Range::within(STEEPEST),
        }
    }

    /// Closer bounds from those at the middle of the range, which goes this far to both sides.
    fn closer(self, middle: Self, half: f64) -> Self {
        let value = middle.value.plus(self.slope.times(Range::within(half)));
        Self {
            value: self.value.common(value),
            ..self
        }
    }
}

impl Around {
    /// With the closer bounds of a smooth surface.
    fn new(near: Near, [first, second]: [Jet; 2], smooth: Option<Smooth>) -> Self {
        let common = |a: Jet, b: Jet| Jet {
            value: a.value.common(b.value),
            slope: a.slope.common(b.slope),
        };
        let [first, second] = smooth.map_or([first, second], |smooth| {
            let [a, b] = smooth.bounds();
            [common(first, a), common(second, b)]
        });
        Self {
            near,
            first,
            second,
            smooth,
            ..Self::ZERO
        }
    }

    fn levels_with(&self, other: &Self) -> [f64; 2] {
        [0, 1].map(|i| self.levels[i].max(other.levels[i]))
    }
}

/// The sum of the products with some factors.
fn mixed(parts: &[Around], by: &[f64; 3], of: impl Fn(&Around) -> Jet) -> Jet {
    let products = parts.iter().zip(by).map(|(part, &by)| of(part).scaled(by));
    products.fold(Jet::ZERO, Jet::plus)
}

impl Number for Around {
    type At = Ways;
    const ZERO: Self = Self {
        near: Near::ZERO,
        first: Jet::ZERO,
        second: Jet::ZERO,
        smooth: Some(Smooth::ZERO),
        last: 0.0,
        levels: [0.0; 2],
    };

    fn coordinate(origin: Pair, dir: f64, axis: usize, ways: Ways) -> Self {
        Self {
            near: Near::coordinate(origin, dir, axis, ways.at),
            first: ways.first[axis],
            second: ways.second[axis],
            smooth: Some(ways.smooth[axis]),
            last: 0.0,
            levels: ways.levels,
        }
    }

    fn plus(self, other: Self) -> Self {
        let sums = [self.first.plus(other.first), self.second.plus(other.second)];
        let smooth = self.smooth.zip(other.smooth).map(|(a, b)| a.plus(b));
        let near = self.near.plus(other.near);
        Self {
            last: self.last + other.last,
            levels: self.levels_with(&other),
            ..Self::new(near, sums, smooth)
        }
    }

    fn shifted(self, by: f64) -> Self {
        Self {
            near: self.near.shifted(by),
            ..self
        }
    }

    fn scaled(self, by: f64) -> Self {
        Self {
            near: self.near.scaled(by),
            first: self.first.scaled(by),
            second: self.second.scaled(by),
            smooth: self.smooth.map(|x| x.each(|x| x.scaled(by))),
            last: self.last * by,
            ..self
        }
    }

    fn times(self, by: Pair) -> Self {
        let wide = Range::rounded(by.high, by.high);
        Self {
            near: self.near.times(by),
            first: self.first.times(by),
            second: self.second.times(by),
            smooth: self.smooth.map(|x| x.each(|x| x.times(wide))),
            last: self.last * by.high,
            ..self
        }
    }

    fn negated(self) -> Self {
        Self {
            near: self.near.negated(),
            first: self.first.negated(),
            second: self.second.negated(),
            smooth: self.smooth.map(|x| x.each(|x| x.scaled(-1.0))),
            last: -self.last,
            ..self
        }
    }

    fn larger(self, other: Self) -> Self {
        let apart = self.plus(other.negated());
        let near = self.near.larger(other.near);
        let (first, second) = (apart.first.value, apart.second.value);
        let levels = apart.levels;
        let below = apart.near.is_below().or_else(|| side(first, levels[0]));
        if let Some(below) = below {
            let most = if below { other } else { self };
            return Self {
                near,
                levels,
                ..most
            };
        }
        // The first numbers are equal, or the range of ways is too long to tell.
        let (most, last) = if !is_zero(first, levels[0]) {
            (self.second.or(other.second), None)
        } else {
            let last =
                side(second, levels[1]).map(|below| if below { other.last } else { self.last });
            (self.second.larger(other.second), last)
        };
        // Two equal surfaces are as good as one.
        let is_same = is_zero(first, levels[0]) && is_zero(second, levels[1]);
        Self {
            near,
            first: self.first.larger(other.first),
            second: most,
            smooth: self.smooth.filter(|_| is_same && other.smooth.is_some()),
            last: last.unwrap_or(self.last.max(other.last)),
            levels,
        }
    }

    fn is_zero(self) -> bool {
        self.near.is_zero() && self.first.is_zero() && self.second.is_zero()
    }

    fn norm(parts: &[Self]) -> Self {
        // There are at most three.
        let parts = &parts[..parts.len().min(3)];
        let mut nears = [Near::ZERO; 3];
        for (near, part) in nears.iter_mut().zip(parts) {
            *near = part.near;
        }
        let near = Near::norm(&nears[..parts.len()]);
        let levels = parts.iter().fold([0.0; 2], |most, part| {
            [0, 1].map(|i| part.levels[i].max(most[i]))
        });
        // The first of these numbers that is not zero everywhere gives the direction.
        let kinds: [fn(&Near) -> Close; 3] = [|x| x.value, |x| x.slope, |x| x.bend];
        let kind = kinds
            .into_iter()
            .position(|of| nears.iter().any(|near| of(near).is_below().is_some()));
        if let Some(kind) = kind {
            let (of, length) = (kinds[kind], kinds[kind](&near).of.high);
            let toward = nears.map(|near| of(&near).of.high / length);
            let first = mixed(parts, &toward, |x| x.first);
            let mut second = mixed(parts, &toward, |x| x.second);
            let mut smooth =
                parts
                    .iter()
                    .zip(&toward)
                    .try_fold(Smooth::ZERO, |sum, (part, &by)| {
                        let part = part.smooth?;
                        Some(sum.plus(part.each(|x| x.scaled(by))))
                    });
            if kind == 0 {
                // What goes across this direction adds half its square over the length.
                let by = 0.5 / length;
                for i in 0..parts.len() {
                    for j in 0..i {
                        let [a, b] = [(i, toward[j]), (j, -toward[i])];
                        let across = [a, b].map(|(i, by)| parts[i].first.scaled(by));
                        let square = across[0].plus(across[1]).square();
                        second = second.plus(square.scaled(by));
                        let Some(smooth) = &mut smooth else { continue };
                        let across = [a, b].map(|(i, by)| {
                            let terms = parts[i].smooth.unwrap_or(Smooth::ZERO).terms;
                            [terms[0].scaled(by), terms[1].scaled(by)]
                        });
                        let [a, b] = [0, 1].map(|i| across[0][i].plus(across[1][i]));
                        let square = [a.square(), a.times(b).scaled(2.0), b.square()];
                        for (sum, x) in smooth.terms[2..].iter_mut().zip(square) {
                            *sum = sum.plus(x.scaled(by));
                        }
                    }
                }
            }
            return Self {
                levels,
                ..Self::new(near, [first, second], smooth)
            };
        }
        let (mut firsts, mut seconds) = ([Jet::ZERO; 3], [Jet::ZERO; 3]);
        for (i, part) in parts.iter().enumerate() {
            (firsts[i], seconds[i]) = (part.first, part.second);
        }
        let first = Jet::norm(&firsts);
        let most = Jet::norm(&seconds);
        let second = if first.value.low > levels[0] {
            let sum = firsts.into_iter().zip(seconds);
            let sum = sum.map(|(a, b)| a.product(b)).fold(Jet::ZERO, Jet::plus);
            sum.over(first)
        } else if is_zero(first.value, levels[0]) {
            most
        } else {
            Jet {
                value: Range::within(most.value.largest()),
                slope: Range::within(STEEPEST),
            }
        };
        Self {
            near,
            first,
            second,
            smooth: None,
            last: 0.0,
            levels,
        }
    }

    fn limits(self) -> [f64; 2] {
        self.near.limits()
    }

    fn exactly_at(mut self, ways: Ways, exact: impl FnOnce(Pair) -> [Pair; 2]) -> Self {
        if self.near.value.is_below().is_none() {
            let [value, slope] = exact(ways.at).map(|x| Close::rounded(x, 0.0));
            (self.near.value, self.near.slope) = (value, slope);
        }
        self
    }

    fn at_zero(self, last: f64) -> Self {
        Self { last, ..self }
    }
}

/// A line of ways. Its number s in a range gives the way `base + s * step`.
#[derive(Clone, Copy)]
pub(in super::super) struct Line {
    first: [DVec3; 2],
    second: [DVec3; 2],
}

impl Line {
    fn ways(&self, at: Pair, [low, high]: [f64; 2]) -> Ways {
        let range = Range { low, high };
        let jets = |[base, step]: [DVec3; 2]| {
            [0, 1, 2].map(|i| Jet {
                value: Range::exactly(base[i]).plus(range.scaled(step[i])),
                slope: Range::exactly(step[i]),
            })
        };
        let middle = low + (high - low) / 2.0;
        let smooth = [0, 1, 2].map(|i| {
            let terms = |[base, step]: [DVec3; 2]| {
                let middle = Range::exactly(middle).scaled(step[i]);
                [
                    Range::exactly(base[i]).plus(middle),
                    Range::exactly(step[i]),
                ]
            };
            let [c, d] = terms(self.second);
            let [a, b] = terms(self.first);
            Smooth {
                terms: [a, b, c, d, Range::ZERO],
                half: (high - middle).max(middle - low),
            }
        });
        Ways {
            at,
            first: jets(self.first),
            second: jets(self.second),
            smooth,
            levels: self.levels([low, high]),
        }
    }

    /// Up to these values, the slopes and the second derivatives on a range of ways are zero.
    fn levels(&self, [low, high]: [f64; 2]) -> [f64; 2] {
        if self.is_bent() {
            [BEND_LEVEL, BEND_LEVEL * (1.0 + high.max(-low))]
        } else {
            [LEVEL, BEND_LEVEL]
        }
    }

    /// That of the number of a way.
    fn level(&self, range: [f64; 2]) -> f64 {
        self.levels(range)[usize::from(self.is_bent())]
    }

    fn is_bent(&self) -> bool {
        self.second[1] != DVec3::ZERO
    }
}

/// A single way.
pub(in super::super) type Way = (Line, f64);

/// The state of a part at two places, and the change of a shape between them that this comes from.
struct Turn {
    inside: [bool; 2],
    change: Option<Change>,
}

impl Turn {
    /// That of a boolean, by the rule of [super::super::Sweep::merge].
    fn joined(self, other: Self, holds: Holds) -> Self {
        let inside = [0, 1].map(|i| {
            let state = (u8::from(self.inside[i]) * IN_A) | (u8::from(other.inside[i]) * IN_B);
            holds.in_state(state)
        });
        let change = self.change.or(other.change).map(|change| Change {
            enters: inside[1],
            ..change
        });
        Self {
            inside,
            change: change.filter(|_| inside[0] != inside[1]),
        }
    }
}

/// The places next to one where the ray runs along the surface.
enum Look {
    /// All of them are in the solid. The directions of its inner surfaces are numbers from 0 to 8.
    Inside(Vec<f64>),
    /// This way is not in the solid.
    Outside(Way),
}

/// The state of some places in a row.
#[derive(Clone, Copy)]
pub(in super::super) enum Side {
    Inside,
    /// With a way that is not in the solid at any of these places, if the ray runs along a surface.
    Outside(Option<Way>),
}

/// Looks at the places where the surfaces of the parts leave it open whether the ray is inside.
pub(in super::super) struct Surroundings<'a> {
    /// F of the whole solid.
    pub function: Function<'a>,
    pub origin: Origin,
    /// Whether a surface may turn around the ray. Only that of a strip does.
    pub turns: bool,
    #[cfg(test)]
    pub steps: usize,
}

impl Surroundings<'_> {
    /// Adds the first place to `sides` and each one after it where the answer may change, with
    /// what is there. Between the two places, the ray runs along the same surfaces. `near` is a way
    /// that is not in the solid somewhere close to them.
    ///
    /// Pieces out of the range are left out. Apart from that, the range has no influence: the
    /// answer for a piece only depends on the two places that all of this began with.
    pub fn settle(
        &mut self,
        [first, last]: [i64; 2],
        near: Option<Way>,
        range: [i64; 2],
        sides: &mut Vec<(i64, Side)>,
    ) {
        if last < range[0] || first > range[1] {
            return;
        }
        let middle = first + (last - first) / 2;
        let ends = [first, last];
        if let Some(way) = near {
            // In a surface, this way alone would not tell.
            let mut leaves = |place| sign(&self.value(place, &way.0, [way.1; 2])) == Some(false);
            if [first, middle, last].into_iter().all(&mut leaves) {
                sides.push((first, Side::Outside(near)));
                return;
            }
        }
        let (side, near) = match self.look(middle) {
            // A bent way starts in a surface, and only does at its own place. Elsewhere, the level
            // for it would hide that the surface has turned.
            Look::Outside(way) if way.0.is_bent() => {
                let mut ends = ends.into_iter().filter(|&place| place != middle);
                let side = ends
                    .all(|place| matches!(self.look(place), Look::Outside(_)))
                    .then_some(Side::Outside(Some(way)));
                (side, near)
            }
            Look::Outside(way) => {
                let side = ends
                    .into_iter()
                    .all(|place| !self.holds(place, &way))
                    .then_some(Side::Outside(Some(way)));
                (side, Some(way))
            }
            Look::Inside(surfaces) => {
                let side = ends
                    .into_iter()
                    .all(|place| {
                        !self.turns
                            || place == middle
                            || matches!(self.look(place), Look::Inside(x) if same(&x, &surfaces))
                    })
                    .then_some(Side::Inside);
                (side, near)
            }
        };
        // A single place always has an answer.
        if let Some(side) = side {
            sides.push((first, side));
        } else if first < last {
            self.settle([first, middle], near, range, sides);
            self.settle([middle + 1, last], near, range, sides);
        }
    }

    /// The shape that lets the ray go into the solid or out of it at a place. If several shapes do,
    /// it is the one that a boolean of their changes keeps.
    ///
    /// Up to `limit` on the inner side, no shape begins or ends. So what changes up to there is a
    /// shape that begins or ends at this very place, or a strip that the ray runs along and that
    /// turns around it. `way` is not in the solid on the outer side.
    pub fn change(
        &mut self,
        [place, limit]: [i64; 2],
        enters: bool,
        way: Option<Way>,
    ) -> Option<Change> {
        let (outer, inward) = if enters { (place - 1, 1) } else { (place, -1) };
        // The closest way is the best one.
        let way = match self.look(outer) {
            Look::Outside(way) => Some(way),
            Look::Inside(_) => way,
        };
        let (root, origin) = (self.function.part, self.origin);
        if let Some((line, middle)) = way {
            // Behind the change, this way may be in a face between two parts that touch. Neither of
            // them holds it there, but one holds a way right beside it.
            let beside = BESIDE.map(|by| (line, middle + by * (1.0 + middle.abs())));
            let is_open = |way: &Way| !self.holds(outer, way);
            let ways: Vec<Way> = beside.into_iter().filter(is_open).collect();
            // It may take some places until a surface has turned past these ways.
            let most = outer.abs_diff(limit);
            for k in 0..i64::BITS - 1 {
                let inner = outer + inward * most.min(1 << k) as i64;
                let places = [outer.min(inner), outer.max(inner)];
                let change = ways.iter().find_map(|way| {
                    let change = self.turn(root, origin, FIRST_SURFACE, places, way).change;
                    change.filter(|change| change.enters == enters)
                });
                if change.is_some() {
                    return change;
                }
                if most <= 1 << k {
                    break;
                }
            }
        }
        // The gap is too narrow up to the limit. Only a strip can open one so slowly.
        let (_, surface_id) = self.touching(root, origin, FIRST_SURFACE, place)?;
        Some(Change {
            place,
            surface_id,
            axis: NO_AXIS,
            enters,
            enters_shape: enters,
        })
    }

    /// A surface that the ray runs along at a place, and whether it is that of a strip. Strips go
    /// before shapes.
    fn touching(
        &mut self,
        id: PartId,
        origin: Origin,
        first: u16,
        place: i64,
    ) -> Option<(bool, u16)> {
        let parts = self.function.parts;
        let touches = |this: &mut Self| {
            #[cfg(test)]
            {
                this.steps += 1;
            }
            let function = Function {
                part: id,
                ..this.function
            };
            let value: Near = function.value(origin, Pair::at_place(place));
            value.value.is_below().is_none()
        };
        let (a, b) = match parts.node(id).shape {
            Shape::Moved { part, offset } => {
                return self.touching(part, moved(origin, offset), first, place);
            }
            Shape::Union(a, b)
            | Shape::Difference(a, b)
            | Shape::Intersection(a, b)
            | Shape::Edged(_, a, b, _) => (a, b),
            _ => return touches(self).then_some((false, first)),
        };
        let second = first + parts.node(a).surfaces;
        let found = [(a, first), (b, second)].map(|(id, at)| self.touching(id, origin, at, place));
        let strip = |found: &Option<(bool, u16)>| found.is_some_and(|(is_strip, _)| is_strip);
        if let Some(strip) = found.into_iter().find(strip) {
            return strip;
        }
        if matches!(parts.node(id).shape, Shape::Edged(..)) && touches(self) {
            return Some((true, second + parts.node(b).surfaces));
        }
        found[0].or(found[1])
    }

    /// What changes for a way between two places.
    fn turn(
        &mut self,
        id: PartId,
        origin: Origin,
        first: u16,
        places: [i64; 2],
        way: &Way,
    ) -> Turn {
        let node = self.function.parts.node(id);
        let (a, b, holds) = match node.shape {
            Shape::Moved { part, offset } => {
                return self.turn(part, moved(origin, offset), first, places, way);
            }
            Shape::Union(a, b) => (a, b, Holds::EITHER),
            Shape::Difference(a, b) => (a, b, Holds::FIRST_ONLY),
            Shape::Intersection(a, b) => (a, b, Holds::BOTH),
            Shape::Edged(kind, a, b, _) => (a, b, kind.into()),
            _ => return self.turn_of_shape(id, origin, first, places, way),
        };
        let second = first + self.function.parts.node(a).surfaces;
        let hard = self.turn(a, origin, first, places, way);
        let hard = hard.joined(self.turn(b, origin, second, places, way), holds);
        if let Shape::Edged(kind, ..) = node.shape {
            // Only an edge has this surface. Without one, there may be no such number.
            let third = second + self.function.parts.node(b).surfaces;
            let strip = self.turn_of_shape(id, origin, third, places, way);
            let adds = kind == Boolean::Union;
            return hard.joined(strip, if adds { Holds::EITHER } else { Holds::BOTH });
        }
        hard
    }

    /// The same for a shape or a strip.
    fn turn_of_shape(
        &mut self,
        id: PartId,
        origin: Origin,
        surface_id: u16,
        places: [i64; 2],
        way: &Way,
    ) -> Turn {
        let inside = places.map(|place| {
            #[cfg(test)]
            {
                self.steps += 1;
            }
            let ways = way.0.ways(Pair::at_place(place), [way.1; 2]);
            let function = Function {
                part: id,
                ..self.function
            };
            is_inside(&function.value(origin, ways))
        });
        let enters = inside[1];
        // At an edge of a box, the first of the axes counts.
        let axis = match self.function.parts.node(id).shape {
            Shape::Cuboid { half } if inside[0] != inside[1] => (0..3).find(|&i| {
                let [before, after] = places.map(|place| {
                    let ways = way.0.ways(Pair::at_place(place), [way.1; 2]);
                    let (dir, half) = (self.function.dir[i], f64::from(half[i]));
                    let side = Around::coordinate(origin[i], dir, i, ways).size();
                    let side = side.shifted(-half);
                    let side = side.exactly_at(ways, |t| from_side(half, origin[i], dir, t));
                    is_inside(&side.at_zero(1.0))
                });
                before != after
            }),
            _ => None,
        };
        let change = Change {
            place: places[1],
            surface_id,
            axis: axis.unwrap_or(0) as u8,
            enters,
            enters_shape: enters,
        };
        Turn {
            inside,
            change: (inside[0] != inside[1]).then_some(change),
        }
    }

    fn value(&mut self, place: i64, line: &Line, range: [f64; 2]) -> Around {
        #[cfg(test)]
        {
            self.steps += 1;
        }
        let ways = line.ways(Pair::at_place(place), range);
        self.function.of(self.function.part, self.origin, ways)
    }

    /// Whether the solid holds a way.
    fn holds(&mut self, place: i64, way: &Way) -> bool {
        is_inside(&self.value(place, &way.0, [way.1; 2]))
    }

    fn look(&mut self, place: i64) -> Look {
        let ray = self.function.dir.normalize();
        let (x, y) = ray.any_orthonormal_pair();
        let mut surfaces = Vec::new();
        // The directions are the points of a square around the ray, one side after the other.
        for (side, (middle, step)) in [(x, y), (y, -x), (-x, -y), (-y, x)].into_iter().enumerate() {
            let line = Line {
                first: [middle, step],
                second: [DVec3::ZERO; 2],
            };
            let mut single = Vec::new();
            if let Some(s) = self.find_outside(place, &line, [-1.0, 1.0], &mut single) {
                return Look::Outside((line, s));
            }
            for s in single {
                let line = Line {
                    first: [middle + step * s, DVec3::ZERO],
                    second: [DVec3::ZERO, step - middle * s],
                };
                let all = [-MOST_BEND, MOST_BEND];
                if let Some(bend) = self.find_outside(place, &line, all, &mut Vec::new()) {
                    return Look::Outside((line, bend));
                }
                surfaces.push((2 * side) as f64 + 1.0 + s);
            }
        }
        Look::Inside(surfaces)
    }

    /// The number of a way in a range that is not in the solid. Single ways in a surface that has
    /// the solid on both sides do not count, but are added to `single`.
    fn find_outside(
        &mut self,
        place: i64,
        line: &Line,
        all: [f64; 2],
        single: &mut Vec<f64>,
    ) -> Option<f64> {
        let mut open = vec![all];
        while let Some([low, high]) = open.pop() {
            let mut whole = self.value(place, line, [low, high]);
            let middle = low + (high - low) / 2.0;
            if whole.smooth.is_none() && sign(&whole).is_none() {
                // From the middle, the slope gives closer bounds.
                let point = self.value(place, line, [middle; 2]);
                let half = (high - middle).max(middle - low);
                whole.first = whole.first.closer(point.first, half);
                whole.second = whole.second.closer(point.second, half);
            }
            match sign(&whole) {
                Some(true) => continue,
                Some(false) => return Some(middle),
                None => {}
            }
            let [flat, curved] = whole.levels;
            if high - low <= line.level([low, high]) * SINGLE {
                single.push(middle);
                continue;
            }
            let is_flat = is_zero(whole.first.value, flat);
            if is_flat && is_zero(whole.second.value, curved) {
                // F is zero on all of these ways. If no bend of the way matters, the solid has an
                // edge here, and the directions next to this one decide.
                let wide = high - low > WIDE / BEND_LEVEL * curved;
                if !wide || (line.is_bent() && [low, high] == all) {
                    single.push(middle);
                } else if whole.last >= 0.0 {
                    return Some(middle);
                }
                continue;
            }
            // From both ends, the slope tells how far F surely stays below zero. A way where it
            // only just reaches zero is not left out.
            let mut left = [low, high];
            let slope = if is_flat {
                whole.second.slope
            } else {
                whole.first.slope
            };
            for (i, rise) in [slope.high, -slope.low].into_iter().enumerate() {
                let end = [low, high][i];
                let value = self.value(place, line, [end; 2]);
                if sign(&value) == Some(false) {
                    return Some(end);
                }
                let (value, level) = if is_flat {
                    (value.second, curved)
                } else {
                    (value.first, flat)
                };
                let below = (-value.value.high - level).max(0.0);
                let safe = if rise > 0.0 { below / rise } else { high - low };
                let safe = if below > 0.0 { safe } else { 0.0 };
                left[i] += if i == 0 { safe } else { -safe };
            }
            let [near, far] = left;
            if near >= far {
                continue;
            }
            if far - near > (high - low) / 2.0 {
                let middle = near + (far - near) / 2.0;
                open.extend([[near, middle], [middle, far]]);
            } else {
                open.push(left);
            }
        }
        None
    }
}

fn is_inside(value: &Around) -> bool {
    sign(value).unwrap_or(value.last < 0.0)
}

/// Whether all of a range is below zero, or nothing if the level leaves that open.
fn side(range: Range, level: f64) -> Option<bool> {
    (range.low > level || range.high < -level).then_some(range.high < 0.0)
}

/// Whether all of a range is zero as far as the level tells. This reaches further than [side], so
/// that one of the two has an answer for every range that is narrower than the level.
fn is_zero(range: Range, level: f64) -> bool {
    range.largest() <= 2.0 * level
}

/// Whether all of these ways are in the solid, or nothing if they are not all in it or all out.
fn sign(value: &Around) -> Option<bool> {
    let [flat, curved] = value.levels;
    let slope = value.first.value;
    let bent = || is_zero(slope, flat).then(|| side(value.second.value, curved));
    let below = value.near.is_below().or_else(|| side(slope, flat));
    below.or_else(|| bent().flatten())
}

/// Whether two lists of directions are almost the same.
fn same(a: &[f64], b: &[f64]) -> bool {
    let has = |list: &[f64], x: f64| {
        list.iter().any(|y| {
            let apart = (x - y).abs();
            apart.min(8.0 - apart) <= TURN
        })
    };
    a.iter().all(|&x| has(b, x)) && b.iter().all(|&x| has(a, x))
}
