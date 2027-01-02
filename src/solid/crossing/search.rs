//! Where a ray is in a part that has no formula for its crossings: a curved shape other than a
//! ball, or the strip that an [Edge] puts between two parts.
//!
//! The part is given by the function F of [super::super::Field]. The places of the ray are cut
//! into blocks. For a block, interval arithmetic bounds F and its slope along the ray. If F keeps
//! its sign, the block is done. If the slope does, F is zero at most once, and Newton's method
//! finds that place. Otherwise the block is cut in half. So nothing is stepped over, however thin
//! it is, and a ray that only grazes the part takes a few blocks more for each halving.
//!
//! Plain `f64` is enough for most places. Where its error leaves the sign open, F is computed again
//! with the digits of [Pair] and bounds of their errors, see [Near]. A place on the surface belongs
//! to what is behind it on the ray, as for planes and balls, so parts that touch leave neither a
//! gap nor a film. If the surface goes on along the ray, this part alone does not tell where the
//! place belongs. It is left open here, and [around] looks at the whole solid.
//!
//! The blocks follow from the ray and the part alone. The range of the ray only leaves some of
//! them out.

use glam::DVec3;

use super::super::{Boolean, Edge, PartId, Parts, Shape};
use super::{coordinate, from_sphere, moved, Change, Origin, Pair, NO_AXIS, PLACES};

pub(super) mod around;

/// More than twice the rounding error of one operation in `f64`, as a fraction of its result.
const WIDER: f64 = 1.0 / (1_u64 << 51) as f64;
/// More than the rounding error of one operation on [Pair], as a fraction of its result.
const PAIR_ERROR: f64 = 1.0 / (1_u128 << 99) as f64;
/// A ray runs along a face if F stays below this fraction of the coordinates, and its slope below
/// [FLAT]. Both limits grow with the errors of `f64` at that place.
const LEVEL: f64 = 1.0 / (1_u64 << 46) as f64;
/// At the largest ball, a slope below this is less than 1e-8 m of the ray.
const FLAT: f64 = 1.0 / (1_u64 << 47) as f64;
/// The limit of the slope never grows by more than this. Where two faces meet, the bounds of the
/// slope are far apart even at a single point, and that is no sign of a flat ray.
const STEEP: f64 = 1.0 / (1_u64 << 20) as f64;
/// The same for a formula without a corner in the block. Then [Near] has the digits for far smaller
/// values.
const FINE_LEVEL: f64 = 1.0 / (1_u128 << 80) as f64;
/// The bounds of a strip lose the most if its two parts cancel each other out. This shows if F in
/// the middle is below this fraction of them.
const CANCELED: f64 = 1.0 / 32.0;
/// The largest block has 2 to the power of this many places.
const LARGEST_BLOCK: u32 = 61;

/// Every kind of number that F is computed with, by the same formulas.
trait Number: Copy {
    /// Where on the ray, in m from the start of the block.
    type At: Copy;
    const ZERO: Self;

    fn coordinate(origin: Pair, dir: f64, axis: usize, at: Self::At) -> Self;
    fn plus(self, other: Self) -> Self;
    fn shifted(self, by: f64) -> Self;
    fn scaled(self, by: f64) -> Self;
    fn times(self, by: Pair) -> Self;
    /// The first one on a tie.
    fn larger(self, other: Self) -> Self;
    fn is_zero(self) -> bool;
    /// The root of the sum of the squares of at least two numbers.
    fn norm(parts: &[Self]) -> Self;
    /// The least and the largest value.
    fn limits(self) -> [f64; 2];

    fn negated(self) -> Self {
        self.scaled(-1.0)
    }

    fn smaller(self, other: Self) -> Self {
        self.negated().larger(other.negated()).negated()
    }

    fn size(self) -> Self {
        self.larger(self.negated())
    }

    /// The same number next to the surface of a shape with a formula. If its errors leave the
    /// side open, `exact` gives the value and the slope at a place with all of their digits.
    fn exactly_at(self, _: Self::At, _exact: impl FnOnce(Pair) -> [Pair; 2]) -> Self {
        self
    }

    /// Sets the sign of what is exactly zero in all directions.
    fn at_zero(self, _: f64) -> Self {
        self
    }
}

#[derive(Clone, Copy)]
struct Range {
    low: f64,
    high: f64,
}

impl Range {
    const ZERO: Self = Self::exactly(0.0);

    const fn exactly(x: f64) -> Self {
        Self { low: x, high: x }
    }

    fn rounded(low: f64, high: f64) -> Self {
        Self {
            low: low - low.abs() * WIDER,
            high: high + high.abs() * WIDER,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self::rounded(self.low + other.low, self.high + other.high)
    }

    fn scaled(self, by: f64) -> Self {
        let (a, b) = (self.low * by, self.high * by);
        if by == -1.0 {
            Self { low: b, high: a }
        } else {
            Self::rounded(a.min(b), a.max(b))
        }
    }

    fn times(self, other: Self) -> Self {
        let (a, b) = (self.low * other.low, self.low * other.high);
        let (c, d) = (self.high * other.low, self.high * other.high);
        Self::rounded(a.min(b).min(c.min(d)), a.max(b).max(c.max(d)))
    }

    /// Divided by a range above zero.
    fn over(self, other: Self) -> Self {
        let low = self.low
            / if self.low < 0.0 {
                other.low
            } else {
                other.high
            };
        let high = self.high
            / if self.high < 0.0 {
                other.high
            } else {
                other.low
            };
        Self::rounded(low, high)
    }

    fn common(self, other: Self) -> Self {
        Self {
            low: self.low.max(other.low),
            high: self.high.min(other.high),
        }
    }

    fn largest(self) -> f64 {
        self.high.max(-self.low)
    }

    fn width(self) -> f64 {
        self.high - self.low
    }

    /// Every number up to this size.
    fn within(size: f64) -> Self {
        Self {
            low: -size,
            high: size,
        }
    }

    /// The range of the squares.
    fn square(self) -> Self {
        let (a, b) = (self.low.abs(), self.high.abs());
        let least = if self.is_below().is_some() {
            a.min(b)
        } else {
            0.0
        };
        let most = a.max(b);
        Self::rounded(least * least, most * most)
    }

    /// Whether all of it is below zero, or nothing if neither side of zero holds all of it.
    fn is_below(self) -> Option<bool> {
        (self.low > 0.0 || self.high < 0.0).then_some(self.high < 0.0)
    }
}

/// Bounds of F and of its slope along the ray in a block. Every difference of two values of F is
/// that slope times the distance, also across an edge.
#[derive(Clone, Copy)]
struct Jet {
    value: Range,
    slope: Range,
}

impl Number for Jet {
    type At = Range;
    const ZERO: Self = Self {
        value: Range::ZERO,
        slope: Range::ZERO,
    };

    fn coordinate(origin: Pair, dir: f64, _: usize, at: Range) -> Self {
        let origin = Range::rounded(origin.high + origin.low, origin.high + origin.low);
        Self {
            value: origin.plus(at.scaled(dir)),
            slope: Range::exactly(dir),
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            value: self.value.plus(other.value),
            slope: self.slope.plus(other.slope),
        }
    }

    fn shifted(self, by: f64) -> Self {
        Self {
            value: self.value.plus(Range::exactly(by)),
            ..self
        }
    }

    fn scaled(self, by: f64) -> Self {
        Self {
            value: self.value.scaled(by),
            slope: self.slope.scaled(by),
        }
    }

    fn times(self, by: Pair) -> Self {
        let by = Range::rounded(by.high + by.low, by.high + by.low);
        Self {
            value: self.value.times(by),
            slope: self.slope.times(by),
        }
    }

    fn larger(self, other: Self) -> Self {
        if self.value.low >= other.value.high {
            self
        } else if other.value.low >= self.value.high {
            other
        } else {
            let (a, b) = (self.slope, other.slope);
            Self {
                value: Range {
                    low: self.value.low.max(other.value.low),
                    high: self.value.high.max(other.value.high),
                },
                slope: Range {
                    low: a.low.min(b.low),
                    high: a.high.max(b.high),
                },
            }
        }
    }

    fn is_zero(self) -> bool {
        self.value.largest() == 0.0 && self.slope.largest() == 0.0
    }

    fn norm(parts: &[Self]) -> Self {
        let (mut square, mut along) = (Range::ZERO, Range::ZERO);
        let mut steepest = 0.0;
        for Self { value, slope } in parts {
            square = square.plus(value.square());
            along = along.plus(value.times(*slope));
            steepest += slope.largest() * slope.largest();
        }
        let value = Range::rounded(square.low.max(0.0).sqrt(), square.high.sqrt());
        // By the inequality of Cauchy and Schwarz.
        let steepest = steepest.sqrt() * (1.0 + 4.0 * WIDER);
        let bound = Range::within(steepest);
        let slope = if value.low > 0.0 {
            along.over(value).common(bound)
        } else {
            bound
        };
        Self { value, slope }
    }

    fn limits(self) -> [f64; 2] {
        [self.value.low, self.value.high]
    }
}

impl Number for Pair {
    type At = Pair;
    const ZERO: Self = Pair::ZERO;

    fn coordinate(origin: Pair, dir: f64, _: usize, at: Pair) -> Self {
        origin + at * dir
    }

    fn plus(self, other: Self) -> Self {
        self + other
    }

    fn shifted(self, by: f64) -> Self {
        self + by
    }

    fn scaled(self, by: f64) -> Self {
        if by == -1.0 {
            -self
        } else {
            self * by
        }
    }

    fn times(self, by: Pair) -> Self {
        self * by
    }

    fn larger(self, other: Self) -> Self {
        if (self + -other).high >= 0.0 {
            self
        } else {
            other
        }
    }

    fn is_zero(self) -> bool {
        self.high == 0.0
    }

    fn norm(parts: &[Self]) -> Self {
        let square = parts.iter().fold(Pair::ZERO, |sum, &x| sum + x * x);
        square.root()
    }

    fn limits(self) -> [f64; 2] {
        [self.high; 2]
    }
}

/// F at a point and its gradient there. At an edge, it is that of the first face.
#[derive(Clone, Copy)]
struct Gradient {
    value: f64,
    slope: DVec3,
}

impl Number for Gradient {
    type At = Pair;
    const ZERO: Self = Self {
        value: 0.0,
        slope: DVec3::ZERO,
    };

    fn coordinate(origin: Pair, dir: f64, axis: usize, at: Pair) -> Self {
        Self {
            // Far from a small part, almost all digits of the product cancel.
            value: (origin + at * dir).high,
            slope: DVec3::AXES[axis],
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            value: self.value + other.value,
            slope: self.slope + other.slope,
        }
    }

    fn shifted(self, by: f64) -> Self {
        Self {
            value: self.value + by,
            ..self
        }
    }

    fn scaled(self, by: f64) -> Self {
        Self {
            value: self.value * by,
            slope: self.slope * by,
        }
    }

    fn times(self, by: Pair) -> Self {
        self.scaled(by.high)
    }

    fn larger(self, other: Self) -> Self {
        if self.value >= other.value {
            self
        } else {
            other
        }
    }

    fn is_zero(self) -> bool {
        self.value == 0.0 && self.slope == DVec3::ZERO
    }

    fn norm(parts: &[Self]) -> Self {
        let square: f64 = parts.iter().map(|x| x.value * x.value).sum();
        let value = square.sqrt();
        let along: DVec3 = parts.iter().map(|x| x.slope * x.value).sum();
        Self {
            value,
            slope: if value > 0.0 {
                along / value
            } else {
                DVec3::ZERO
            },
        }
    }

    fn limits(self) -> [f64; 2] {
        [self.value; 2]
    }
}

/// A number with a bound of its error.
#[derive(Clone, Copy)]
struct Close {
    of: Pair,
    error: f64,
}

impl Close {
    const ZERO: Self = Self::exactly(Pair::ZERO);

    const fn exactly(of: Pair) -> Self {
        Self { of, error: 0.0 }
    }

    fn rounded(of: Pair, error: f64) -> Self {
        let error = error + of.high.abs() * PAIR_ERROR;
        Self { of, error }
    }

    fn negated(self) -> Self {
        Self {
            of: -self.of,
            ..self
        }
    }

    fn plus(self, other: Self) -> Self {
        Self::rounded(self.of + other.of, self.error + other.error)
    }

    fn times(self, other: Self) -> Self {
        let (a, b) = (self.of.high.abs(), other.of.high.abs());
        let error = a * other.error + b * self.error + self.error * other.error;
        Self::rounded(self.of * other.of, error)
    }

    /// Divided by a number above zero with a small error.
    fn over(self, other: Self) -> Self {
        let inverse = 1.0 / other.of.high;
        let of = Pair::quotient(self.of, other.of, inverse);
        let error = (self.error + of.high.abs() * other.error) * inverse * 2.0;
        Self::rounded(of, error)
    }

    /// The root of a number that is not below zero.
    fn root(self) -> Self {
        let root = self.of.root();
        let error = if root.high > 0.0 {
            self.error / root.high
        } else {
            self.error.sqrt()
        };
        Self::rounded(root, error)
    }

    /// Nothing if this is zero, as far as its error allows.
    fn is_below(self) -> Option<bool> {
        (self.of.high.abs() > self.error).then_some(self.of.high < 0.0)
    }

    fn is_zero(self) -> bool {
        self.of.high == 0.0 && self.error == 0.0
    }
}

/// F right behind a place on the ray. Each number only matters if all of those before it are zero.
#[derive(Clone, Copy)]
struct Near {
    value: Close,
    /// The first and the second derivative along the ray.
    slope: Close,
    bend: Close,
}

impl Near {
    /// Nothing if F stays zero, so that the ray runs along the surface.
    fn is_below(self) -> Option<bool> {
        let bend = || self.bend.is_below();
        self.value
            .is_below()
            .or_else(|| self.slope.is_below())
            .or_else(bend)
    }

    /// The root of the sum of some squares.
    fn root(parts: &[Self], of: impl Fn(&Self) -> Close) -> Close {
        let squares = parts.iter().map(|part| of(part).times(of(part)));
        squares.fold(Close::ZERO, Close::plus).root()
    }
}

impl Number for Near {
    type At = Pair;
    const ZERO: Self = Self {
        value: Close::ZERO,
        slope: Close::ZERO,
        bend: Close::ZERO,
    };

    fn coordinate(origin: Pair, dir: f64, _: usize, at: Pair) -> Self {
        let slope = Close::exactly(Pair {
            high: dir,
            low: 0.0,
        });
        Self {
            value: Close::exactly(at).times(slope).plus(Close::exactly(origin)),
            slope,
            bend: Close::ZERO,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            value: self.value.plus(other.value),
            slope: self.slope.plus(other.slope),
            bend: self.bend.plus(other.bend),
        }
    }

    fn shifted(self, by: f64) -> Self {
        Self {
            value: Close::rounded(self.value.of + by, self.value.error),
            ..self
        }
    }

    fn scaled(self, by: f64) -> Self {
        self.times(Pair { high: by, low: 0.0 })
    }

    fn times(self, by: Pair) -> Self {
        let factor = Close::exactly(by);
        Self {
            value: self.value.times(factor),
            slope: self.slope.times(factor),
            bend: self.bend.times(factor),
        }
    }

    fn negated(self) -> Self {
        Self {
            value: self.value.negated(),
            slope: self.slope.negated(),
            bend: self.bend.negated(),
        }
    }

    fn larger(self, other: Self) -> Self {
        let apart = self.plus(other.negated());
        let below = apart.is_below() == Some(true);
        let mut most = if below { other } else { self };
        // Of two values that are equal within their errors, either may be the larger one.
        if apart.value.is_below().is_none() {
            let of = if apart.value.of.high < 0.0 {
                other.value.of
            } else {
                self.value.of
            };
            let error = self.value.error.max(other.value.error);
            most.value = Close { of, error };
        }
        most
    }

    fn is_zero(self) -> bool {
        self.value.is_zero() && self.slope.is_zero() && self.bend.is_zero()
    }

    fn norm(parts: &[Self]) -> Self {
        let value = Self::root(parts, |part| part.value);
        if parts.iter().any(|part| part.value.is_below().is_some()) {
            let sum =
                |of: &dyn Fn(&Self) -> Close| parts.iter().map(of).fold(Close::ZERO, Close::plus);
            let slope = sum(&|x| x.value.times(x.slope)).over(value);
            let bend = sum(&|x| x.slope.times(x.slope).plus(x.value.times(x.bend)));
            let bend = bend.plus(slope.times(slope).negated()).over(value);
            return Self { value, slope, bend };
        }
        // At the corner where all of them are zero, the first numbers that are not count alone.
        let slope = Self::root(parts, |part| part.slope);
        let bend = if parts.iter().any(|part| part.slope.is_below().is_some()) {
            Close::ZERO
        } else {
            Self::root(parts, |part| part.bend)
        };
        Self { value, slope, bend }
    }

    fn limits(self) -> [f64; 2] {
        // Right behind a zero, the number may have either sign.
        let Close { of, error } = self.value;
        let error = error.max(f64::MIN_POSITIVE);
        [of.high - error, of.high + error]
    }
}

/// How many terms a [Series] has before its rest. With 16, a block may be a few times shorter than
/// the distance to a part, even if two roots cancel each other out up to their last digits.
const TERMS: usize = 16;

/// F as a sum of powers of x, which goes from -1 to 1 in a block. So what is equal in two numbers
/// goes away in their difference, which plain bounds cannot see.
#[derive(Clone, Copy)]
struct Series {
    /// The factors of x^0, x^1 and so on, from the middle of the block.
    near: [Close; TERMS],
    /// Bounds of the same factors as seen from any place in the block. By the formula of Taylor,
    /// the last one bounds what is missing in the sum.
    wide: [Range; TERMS + 1],
}

impl Series {
    const ZERO: Self = Self {
        near: [Close::ZERO; TERMS],
        wide: [Range::ZERO; TERMS + 1],
    };

    fn each(self, near: impl Fn(Close) -> Close, wide: impl Fn(Range) -> Range) -> Self {
        Self {
            near: self.near.map(near),
            wide: self.wide.map(wide),
        }
    }

    fn plus(mut self, other: Self) -> Self {
        for (a, b) in self.near.iter_mut().zip(other.near) {
            *a = a.plus(b);
        }
        for (a, b) in self.wide.iter_mut().zip(other.wide) {
            *a = a.plus(b);
        }
        self
    }

    /// Whether F is zero in the whole block, as far as the errors of [Close] allow. No sum of a few
    /// roots begins with this many zeros otherwise.
    fn is_flat(&self) -> bool {
        self.near.iter().all(|x| x.is_below().is_none())
    }

    /// The bounds in a block with half this length.
    fn bounds(&self, half: f64) -> Jet {
        let most = |x: &Close| x.of.high.abs() + x.error;
        let rest = self.wide[TERMS].largest();
        let (mut value, mut slope) = (rest, rest * TERMS as f64);
        // The smallest ones come first.
        for (i, x) in self.near.iter().enumerate().skip(1).rev() {
            value += most(x);
            if i > 1 {
                slope += most(x) * i as f64;
            }
        }
        let around = |x: &Close, by: f64| {
            let by = (by + x.error) * (1.0 + 64.0 * WIDER);
            Range::rounded(x.of.high - by, x.of.high + by)
        };
        Jet {
            value: around(&self.near[0], value),
            slope: around(&self.near[1], slope).scaled(1.0 / half),
        }
    }

    /// The root of the sum of the squares. The sum is above zero in the whole block.
    fn norm(parts: &[Self]) -> Option<Self> {
        let mut root = Self::ZERO;
        let two = Close::exactly(Pair {
            high: 2.0,
            low: 0.0,
        });
        for i in 0..=TERMS {
            // All products of two factors that belong to this power, each pair once.
            let pairs = |from: usize| (from..i.div_ceil(2)).map(move |j| (j, i - j));
            let half = (i % 2 == 0).then_some(i / 2);
            if i < TERMS {
                let add = |x: &Self, from: usize| {
                    let products = pairs(from).map(|(j, k)| x.near[j].times(x.near[k]));
                    let sum = products.fold(Close::ZERO, Close::plus).times(two);
                    let half = half.filter(|&j| j >= from);
                    half.map_or(sum, |j| sum.plus(x.near[j].times(x.near[j])))
                };
                let sum = parts.iter().map(|x| add(x, 0));
                let sum = sum.fold(Close::ZERO, Close::plus);
                root.near[i] = if i == 0 {
                    if sum.is_below() != Some(false) {
                        return None;
                    }
                    sum.root()
                } else {
                    let rest = sum.plus(add(&root, 1).negated());
                    rest.over(root.near[0].times(two))
                };
            }
            let add = |x: &Self, from: usize| {
                let products = pairs(from).map(|(j, k)| x.wide[j].times(x.wide[k]));
                let sum = products.fold(Range::ZERO, Range::plus).scaled(2.0);
                let half = half.filter(|&j| j >= from);
                half.map_or(sum, |j| sum.plus(x.wide[j].square()))
            };
            let sum = parts.iter().map(|x| add(x, 0));
            let sum = sum.fold(Range::ZERO, Range::plus);
            root.wide[i] = if i == 0 {
                if sum.low <= 0.0 {
                    return None;
                }
                Range::rounded(sum.low.sqrt(), sum.high.sqrt())
            } else {
                let rest = sum.plus(add(&root, 1).scaled(-1.0));
                rest.over(root.wide[0].scaled(2.0))
            };
        }
        Some(root)
    }
}

/// Closer bounds of F in a block, with the digits of [Near]. They tell two faces apart that touch
/// along the ray, and whether F is zero in the whole block.
#[derive(Clone, Copy)]
struct Steady {
    bounds: Jet,
    middle: Near,
    /// This is missing if F has a corner in the block.
    series: Option<Series>,
    /// The block as seen from its middle.
    around: Range,
}

/// A block, in m from the origin of the ray.
#[derive(Clone, Copy)]
struct Block {
    whole: Range,
    around: Range,
    middle: Pair,
}

impl Steady {
    fn new(bounds: Jet, middle: Near, series: Option<Series>, around: Range) -> Self {
        let [low, high] = middle.limits();
        let value = Range::rounded(low, high).plus(bounds.slope.times(around));
        let mut bounds = Jet {
            value: bounds.value.common(value),
            ..bounds
        };
        // Only the number zero has no block.
        if let Some(series) = series.filter(|_| around.high > 0.0) {
            let closer = series.bounds(around.high);
            bounds = Jet {
                value: bounds.value.common(closer.value),
                slope: bounds.slope.common(closer.slope),
            };
        }
        Self {
            bounds,
            middle,
            series,
            around,
        }
    }

    fn is_flat(&self) -> bool {
        self.series.as_ref().is_some_and(Series::is_flat)
    }
}

impl Number for Steady {
    type At = Block;
    const ZERO: Self = Self {
        bounds: Jet::ZERO,
        middle: Near::ZERO,
        series: Some(Series::ZERO),
        around: Range::ZERO,
    };

    fn coordinate(origin: Pair, dir: f64, axis: usize, at: Block) -> Self {
        let bounds = Jet::coordinate(origin, dir, axis, at.whole);
        let middle = Near::coordinate(origin, dir, axis, at.middle);
        let mut series = Series::ZERO;
        let step = Pair::product(dir, at.around.high);
        (series.near[0], series.near[1]) = (middle.value, Close::exactly(step));
        (series.wide[0], series.wide[1]) = (bounds.value, Range::rounded(step.high, step.high));
        Self::new(bounds, middle, Some(series), at.around)
    }

    fn plus(self, other: Self) -> Self {
        let around = Range {
            low: self.around.low.min(other.around.low),
            high: self.around.high.max(other.around.high),
        };
        let series = self.series.zip(other.series).map(|(a, b)| a.plus(b));
        let (bounds, middle) = (
            self.bounds.plus(other.bounds),
            self.middle.plus(other.middle),
        );
        Self::new(bounds, middle, series, around)
    }

    fn shifted(self, by: f64) -> Self {
        let series = self.series.map(|mut series| {
            series.near[0] = series.near[0].plus(Close::exactly(Pair { high: by, low: 0.0 }));
            series.wide[0] = series.wide[0].plus(Range::exactly(by));
            series
        });
        let (bounds, middle) = (self.bounds.shifted(by), self.middle.shifted(by));
        Self::new(bounds, middle, series, self.around)
    }

    fn scaled(self, by: f64) -> Self {
        self.times(Pair { high: by, low: 0.0 })
    }

    fn times(self, by: Pair) -> Self {
        let (near, wide) = (Close::exactly(by), Range::rounded(by.high, by.high));
        let series = self
            .series
            .map(|series| series.each(|x| x.times(near), |x| x.times(wide)));
        let (bounds, middle) = (self.bounds.times(by), self.middle.times(by));
        Self::new(bounds, middle, series, self.around)
    }

    fn negated(self) -> Self {
        let negated = |series: Series| series.each(Close::negated, |x| x.scaled(-1.0));
        Self {
            bounds: self.bounds.negated(),
            middle: self.middle.negated(),
            series: self.series.map(negated),
            ..self
        }
    }

    fn larger(self, other: Self) -> Self {
        let apart = self.plus(other.negated());
        if let Some(below) = apart.bounds.value.is_below() {
            return if below { other } else { self };
        }
        let middle = self.middle.larger(other.middle);
        let (a, b) = (self.bounds, other.bounds);
        if !apart.is_flat() {
            return Self::new(a.larger(b), middle, None, apart.around);
        }
        // Two equal formulas are as good as one.
        let bounds = Jet {
            value: a.value.common(b.value),
            slope: a.slope.common(b.slope),
        };
        let series = self.series.zip(other.series).map(|(mut series, other)| {
            for (x, y) in series.near.iter_mut().zip(other.near) {
                x.error += y.error;
            }
            series
        });
        Self::new(bounds, middle, series, apart.around)
    }

    fn is_zero(self) -> bool {
        self.bounds.is_zero() && self.middle.is_zero()
    }

    fn norm(parts: &[Self]) -> Self {
        // There are at most three.
        let count = parts.len().min(3);
        let (mut bounds, mut middle) = ([Jet::ZERO; 3], [Near::ZERO; 3]);
        let mut series = [Series::ZERO; 3];
        let mut smooth = true;
        for (i, part) in parts.iter().enumerate() {
            (bounds[i], middle[i]) = (part.bounds, part.middle);
            match part.series {
                Some(part) => series[i] = part,
                None => smooth = false,
            }
        }
        let bounds = Jet::norm(&bounds[..count]);
        let (middle, series) = (Near::norm(&middle[..count]), &series[..count]);
        // A length has a corner where it is zero, unless it stays zero.
        let series = if !smooth {
            None
        } else if bounds.value.low > 0.0 {
            Series::norm(series)
        } else if series.iter().all(Series::is_flat) {
            let mut flat = Series::ZERO;
            for part in series {
                for (sum, x) in flat.near.iter_mut().zip(part.near) {
                    sum.error += x.error;
                }
                for (sum, x) in flat.wide.iter_mut().zip(part.wide) {
                    *sum = sum.plus(Range::within(x.largest()));
                }
            }
            Some(flat)
        } else {
            None
        };
        Self::new(bounds, middle, series, parts[0].around)
    }

    fn limits(self) -> [f64; 2] {
        self.bounds.limits()
    }
}

/// The length of a vector. Zeros in it cost no digits.
fn length<N: Number, const K: usize>(parts: [N; K]) -> N {
    let (mut rest, mut count) = (parts, 0);
    for part in parts {
        if !part.is_zero() {
            rest[count] = part;
            count += 1;
        }
    }
    match count {
        0 => N::ZERO,
        1 => rest[0].size(),
        _ => N::norm(&rest[..count]),
    }
}

/// The distance to a corner where every number in `q` is zero. All of them are negative inside.
fn corner<N: Number, const K: usize>(q: [N; K]) -> N {
    let most = q.into_iter().reduce(N::larger).unwrap_or(N::ZERO);
    // Across a single face there is no corner, and the sum below would only hide the slope.
    if q.iter().filter(|q| q.limits()[1] > 0.0).count() <= 1 {
        return most;
    }
    let outside = length(q.map(|q| N::ZERO.larger(q)));
    outside.plus(most.smaller(N::ZERO))
}

/// What an edge adds to the union of two parts with the values `a` and `b`.
fn strip<N: Number>(edge: Edge, a: N, b: N) -> N {
    match edge {
        Edge::Chamfer(width) => a.plus(b).shifted(-f64::from(width)).scaled(0.5),
        Edge::Bevel(radius) => {
            let radius = f64::from(radius);
            let inward = |x: N| N::ZERO.larger(x.negated().shifted(radius));
            let reached = length([inward(a), inward(b)]);
            reached.negated().shifted(radius)
        }
    }
}

/// The union of two parts with an edge. Where the strip is exactly zero, it has the sign `at_zero`.
fn join<N: Number>(edge: Edge, a: N, b: N, at_zero: f64) -> N {
    let strip = strip(edge, a, b).at_zero(at_zero);
    let hard = a.smaller(b);
    match edge {
        Edge::Chamfer(_) => hard.smaller(strip),
        // Past the radius, the strip has the value of the radius.
        Edge::Bevel(radius) => strip.plus(N::ZERO.larger(hard.shifted(-f64::from(radius)))),
    }
}

/// F of a boolean of two parts with the values `a` and `b`.
#[inline(never)]
fn combined<N: Number>(boolean: Boolean, edge: Option<Edge>, a: &N, b: &N) -> N {
    let (a, b) = (*a, *b);
    match (boolean, edge) {
        (_, Some(edge)) => {
            // A difference is the outside of such a union.
            let at_zero = if boolean == Boolean::Union { 1.0 } else { -1.0 };
            as_union(boolean, a, b, |a, b| join(edge, a, b, at_zero))
        }
        (Boolean::Union, None) => a.smaller(b),
        (Boolean::Difference, None) => a.larger(b.negated()),
        (Boolean::Intersection, None) => a.larger(b),
    }
}

/// F of a part or of a strip on a ray.
#[derive(Clone, Copy)]
pub(super) struct Function<'a> {
    pub parts: &'a Parts,
    pub dir: DVec3,
    pub part: PartId,
    /// Whether to leave out what is too far away to matter. This does not change F.
    pub prune: bool,
}

impl Function<'_> {
    /// F of the shape or, for a boolean with an edge, of its strip alone.
    fn value<N: Number>(&self, origin: Origin, at: N::At) -> N {
        match self.parts.node(self.part).shape {
            Shape::Edged(boolean, a, b, edge) => {
                let (a, b) = (self.of(a, origin, at), self.of(b, origin, at));
                as_union(boolean, a, b, |a, b| strip(edge, a, b))
            }
            _ => self.of(self.part, origin, at),
        }
    }

    /// F of any part. A boolean with an edge comes with its strip.
    ///
    /// Parts may be nested deep, and a number may have a thousand bytes. So nothing but the numbers
    /// that wait for another part is on the stack in this function. All formulas are in others.
    fn of<N: Number>(&self, mut id: PartId, mut origin: Origin, at: N::At) -> N {
        while let Shape::Moved { part, offset } = self.parts.node(id).shape {
            (id, origin) = (part, moved(origin, offset));
        }
        let (boolean, a, b, edge) = match self.parts.node(id).shape {
            Shape::Union(a, b) => (Boolean::Union, a, b, None),
            Shape::Difference(a, b) => (Boolean::Difference, a, b, None),
            Shape::Intersection(a, b) => (Boolean::Intersection, a, b, None),
            Shape::Edged(boolean, a, b, edge) => (boolean, a, b, Some(edge)),
            _ => return self.of_shape(id, origin, at),
        };
        let a: N = self.of(a, origin, at);
        if boolean == Boolean::Union && self.is_past(&a, b, edge, origin, at) {
            return a;
        }
        let b: N = self.of(b, origin, at);
        combined(boolean, edge, &a, &b)
    }

    /// Whether a part is too far away to matter in a union with one that has the value `a`.
    #[inline(never)]
    fn is_past<N: Number>(
        &self,
        a: &N,
        b: PartId,
        edge: Option<Edge>,
        origin: Origin,
        at: N::At,
    ) -> bool {
        let most = a.limits()[1];
        let most = edge.map_or(most, |edge| most.max(0.0) + f64::from(edge.size()));
        self.least::<N>(b, origin, at) > most
    }

    /// F of a shape.
    #[inline(never)]
    fn of_shape<N: Number>(&self, id: PartId, origin: Origin, at: N::At) -> N {
        let point = || [0, 1, 2].map(|i| N::coordinate(origin[i], self.dir[i], i, at));
        let sizes = |half: glam::Vec3| half.as_dvec3().to_array();
        let shape = |value: N| value.at_zero(1.0);
        match self.parts.node(id).shape {
            Shape::Cuboid { half } => {
                let (p, half) = (point(), sizes(half));
                shape(corner([0, 1, 2].map(|i| {
                    let side = p[i].size().shifted(-half[i]);
                    side.exactly_at(at, |t| from_side(half[i], origin[i], self.dir[i], t))
                })))
            }
            Shape::EdgedCuboid { half, edge } => {
                let (p, half) = (point(), sizes(half));
                let q = [0, 1, 2].map(|i| p[i].size().shifted(-half[i]));
                shape(match edge {
                    Edge::Chamfer(width) => {
                        let width = f64::from(width);
                        let cut = |i: usize, j: usize| q[i].plus(q[j]).shifted(width).scaled(0.5);
                        corner(q)
                            .larger(cut(0, 1))
                            .larger(cut(1, 2))
                            .larger(cut(0, 2))
                    }
                    Edge::Bevel(radius) => {
                        let radius = f64::from(radius);
                        corner(q.map(|q| q.shifted(radius))).shifted(-radius)
                    }
                })
            }
            Shape::Sphere { radius } => {
                let value = length(point()).shifted(-f64::from(radius));
                shape(value.exactly_at(at, |t| {
                    // Next to the surface, the sum of the two distances is the whole width.
                    let [outside, slope] = from_sphere(radius, origin, self.dir, t);
                    let inverse = Pair::quotient(
                        Pair::from(1.0),
                        Pair::from(radius),
                        1.0 / f64::from(radius),
                    );
                    [outside.rounded() * 0.5, slope.rounded()].map(|x| x * inverse)
                }))
            }
            Shape::Cylinder { radius, half } => {
                let [x, y, z] = point();
                shape(corner([
                    length([x, y]).shifted(-f64::from(radius)),
                    z.size().shifted(-f64::from(half)),
                ]))
            }
            Shape::Capsule { a, b, radius } => {
                let (p, a, b) = (point(), a.as_dvec3(), b.as_dvec3());
                let from = |end: DVec3| [0, 1, 2].map(|i| p[i].shifted(-end[i]));
                // No `f64` holds the difference of a large number and a small one.
                let axis = [0, 1, 2].map(|i| Pair::sum(b[i], -a[i]));
                let along = |p: [N; 3]| {
                    let [x, y, z] = [0, 1, 2].map(|i| p[i].times(axis[i]));
                    x.plus(y).plus(z)
                };
                let (from_a, from_b) = (from(a), from(b));
                let past_a = along(from_a);
                let nearest = if past_a.limits()[1] <= 0.0 {
                    from_a
                } else if along(from_b).limits()[0] >= 0.0 {
                    from_b
                } else {
                    // An error of this place on the axis has hardly any influence on the distance,
                    // because no other place is closer to the point.
                    let square = axis.iter().fold(Pair::ZERO, |sum, &x| sum + x * x);
                    let inverse = Pair::quotient(Pair::from(1.0), square, 1.0 / square.high);
                    let end = N::ZERO.shifted(1.0);
                    let along = N::ZERO.larger(past_a.times(inverse)).smaller(end);
                    [0, 1, 2].map(|i| from_a[i].plus(along.times(-axis[i])))
                };
                shape(length(nearest).shifted(-f64::from(radius)))
            }
            Shape::Torus { major, minor } => {
                let [x, y, z] = point();
                let ring = length([x, y]).shifted(-f64::from(major));
                shape(length([ring, z]).shifted(-f64::from(minor)))
            }
            Shape::Moved { .. }
            | Shape::Union(..)
            | Shape::Difference(..)
            | Shape::Intersection(..)
            | Shape::Edged(..) => unreachable!("only shapes without other parts get here"),
        }
    }

    /// A lower bound of F in a block, if that costs less than F itself.
    fn least<N: Number>(&self, id: PartId, origin: Origin, at: N::At) -> f64 {
        let node = self.parts.node(id);
        if !self.prune || node.surfaces <= 2 {
            return f64::NEG_INFINITY;
        }
        let gap = (0..3).fold(f64::NEG_INFINITY, |gap, i| {
            let [low, high] = N::coordinate(origin[i], self.dir[i], i, at).limits();
            let (min, max) = (f64::from(node.reach.min[i]), f64::from(node.reach.max[i]));
            let error = (low.abs() + high.abs() + min.abs() + max.abs()) * (4.0 * WIDER);
            gap.max((min - high).max(low - max) - error)
        });
        // In its box, F may be far lower than the distance to the sides of the box.
        if gap > 0.0 {
            gap
        } else {
            f64::NEG_INFINITY
        }
    }

    /// The direction in which F grows at a change, which is between its place and the one before.
    pub(super) fn gradient(&self, origin: Origin, place: i64) -> DVec3 {
        let (before, after) = (Pair::at_place(place - 1), Pair::at_place(place));
        let [a, b] = [before, after].map(|at| self.value::<Pair>(origin, at).high);
        // For a small part, the two places differ.
        let at = if (a < 0.0) != (b < 0.0) {
            before + (a / (a - b) / PLACES)
        } else {
            after
        };
        let gradient: Gradient = self.value(origin, at);
        gradient.slope
    }
}

/// The distance from the two planes across an axis, and its slope along the ray.
fn from_side(half: f64, origin: Pair, dir: f64, t: Pair) -> [Pair; 2] {
    let mut past = coordinate(origin, dir, t);
    let side = 1.0_f64.copysign(past.sign());
    past.add(-half * side);
    let slope = Pair {
        high: dir,
        low: 0.0,
    };
    [past.rounded() * side, slope * side]
}

/// Every boolean is a union, if what is outside of some parts counts as inside.
fn as_union<N: Number>(boolean: Boolean, a: N, b: N, union: impl Fn(N, N) -> N) -> N {
    match boolean {
        Boolean::Union => union(a, b),
        Boolean::Difference => union(a.negated(), b).negated(),
        Boolean::Intersection => union(a.negated(), b.negated()).negated(),
    }
}

/// What to do where the ray runs along a surface.
pub(super) struct Open<'a> {
    /// Whether such places count as inside for now.
    pub counts: bool,
    /// Gets every place where something else may be next to the ray.
    pub breaks: Option<&'a mut Vec<Change>>,
}

/// Looks at the blocks of one part in order.
pub(super) struct Search<'a> {
    pub function: Function<'a>,
    pub surface_id: u16,
    /// Blocks without one of the places between these two are left out. What surrounds them
    /// then has the state of the last block.
    pub useful: [i64; 2],
    pub changes: &'a mut Vec<Change>,
    open: Open<'a>,
    /// Whether there is such a place.
    pub found: bool,
    /// The origin of the ray, and where it is at the first place of the block, as seen from the
    /// part.
    start: Origin,
    origin: Origin,
    /// The number of that place.
    base: i64,
    /// No coordinate in the block is larger.
    largest: f64,
    lipschitz: f64,
    /// Whether the part is a strip, which is made of two others.
    is_strip: bool,
    inside: bool,
    #[cfg(test)]
    pub steps: usize,
}

impl<'a> Search<'a> {
    pub fn new(
        function: Function<'a>,
        origin: Origin,
        surface_id: u16,
        useful: [i64; 2],
        changes: &'a mut Vec<Change>,
        open: Open<'a>,
    ) -> Self {
        let node = function.parts.node(function.part);
        Self {
            function,
            surface_id,
            useful,
            changes,
            open,
            found: false,
            start: origin,
            origin,
            base: 0,
            largest: 0.0,
            lipschitz: f64::from(node.lipschitz),
            is_strip: matches!(node.shape, Shape::Edged(..)),
            inside: false,
            #[cfg(test)]
            steps: 0,
        }
    }

    /// Appends the changes between the two places.
    pub fn run(&mut self, [first, last]: [i64; 2]) {
        let dir = self.function.dir;
        let extent = f64::from(self.function.parts.node(self.function.part).extent);
        let size = (last - first).max(1).ilog2().min(LARGEST_BLOCK - 1) + 1;
        let size = 1_i64 << size;
        let mut base = first.div_euclid(size) * size;
        while base <= last {
            let t = Pair::at_place(base);
            self.base = base;
            self.origin = [0, 1, 2].map(|i| self.start[i] + t * dir[i]);
            self.largest = self
                .origin
                .iter()
                .fold(extent + size as f64 / PLACES, |a, x| a.max(x.high.abs()));
            self.block(0, size - 1);
            base += size;
        }
        self.turn(last - self.base + 1, false);
    }

    fn turn(&mut self, place: i64, inside: bool) {
        if inside != self.inside {
            self.inside = inside;
            let change = self.change(place, inside);
            self.changes.push(change);
            if let Some(breaks) = &mut self.open.breaks {
                breaks.push(change);
            }
        }
    }

    fn change(&self, place: i64, inside: bool) -> Change {
        Change {
            place: self.base + place,
            surface_id: self.surface_id,
            axis: 0,
            enters: inside,
            enters_shape: inside,
        }
    }

    /// Like [Self::turn], or nothing if the ray runs along the surface from this place on.
    fn turn_or_leave_open(&mut self, place: i64, inside: Option<bool>) {
        let counts = inside.unwrap_or(self.open.counts);
        if inside.is_none() {
            self.found = true;
            // The next block may be next to something else.
            let change = Change {
                axis: NO_AXIS,
                ..self.change(place, counts)
            };
            if let Some(breaks) = &mut self.open.breaks {
                breaks.push(change);
            }
        }
        self.turn(place, counts);
    }

    fn jet(&mut self, first: i64, last: i64) -> Jet {
        #[cfg(test)]
        {
            self.steps += 1;
        }
        let at = Range {
            low: first as f64 / PLACES,
            high: last as f64 / PLACES,
        };
        self.function.value(self.origin, at)
    }

    fn block(&mut self, first: i64, last: i64) {
        if self.base + last < self.useful[0] || self.base + first > self.useful[1] {
            return;
        }
        // Without a list for the breaks, all that matters is whether there is such a place.
        if self.found && self.open.breaks.is_none() {
            return;
        }
        if first == last {
            let inside = self.holds(first);
            return self.turn_or_leave_open(first, inside);
        }
        let whole = self.jet(first, last);
        if let Some(inside) = whole.value.is_below() {
            return self.turn(first, inside);
        }
        let middle = first + (last - first) / 2;
        let point = self.jet(middle, middle);
        // From the middle, the slope gives closer bounds if the block is short.
        let around = Range {
            low: (first - middle) as f64 / PLACES,
            high: (last - middle) as f64 / PLACES,
        };
        let value = point.value.plus(whole.slope.times(around));
        let value = value.common(whole.value);
        if let Some(inside) = value.is_below() {
            return self.turn(first, inside);
        }
        let (mut value, mut slope, mut closer) = (value, whole.slope, None);
        let is_open = |range: Range| range.is_below().is_none();
        // Where faces touch or cancel each other out, the digits of `f64` leave everything open.
        let touches = is_open(point.value) && is_open(point.slope);
        let cancels = self.is_strip && point.value.largest() < whole.value.width() * CANCELED;
        if is_open(slope) && (touches || cancels) {
            let steady = self.steady([first, middle, last]);
            value = value.common(steady.bounds.value);
            if let Some(inside) = value.is_below() {
                return self.turn(first, inside);
            }
            slope = slope.common(steady.bounds.slope);
            closer = Some(steady);
        }
        if let Some(falls) = slope.is_below() {
            let place = self.only_change([first, last + 1], falls, slope, point.value);
            if place > first {
                self.turn(first, !falls);
            }
            if place <= last {
                self.turn(place, falls);
            }
            return;
        }
        // Along a face, no block is short enough. The errors of `f64` count, since parts with many
        // others in them have larger ones.
        let size = self.largest * self.lipschitz;
        let level = size * LEVEL + 4.0 * point.value.width();
        let flat = self.lipschitz * FLAT + (4.0 * point.slope.width()).min(STEEP);
        let along = match closer {
            Some(closer) if closer.series.is_some() => {
                closer.is_flat() || value.largest() <= size * FINE_LEVEL
            }
            _ => value.largest() <= level && slope.largest() <= flat,
        };
        if along {
            // The ray may leave the face slowly.
            let inside = self.holds(middle);
            if [first, last].iter().all(|&end| self.holds(end) == inside) {
                return self.turn_or_leave_open(first, inside);
            }
        }
        self.block(first, middle);
        self.block(middle + 1, last);
    }

    /// F between the first and the last of three places, where the second is the middle.
    fn steady(&mut self, places: [i64; 3]) -> Steady {
        #[cfg(test)]
        {
            self.steps += 1;
        }
        let at = |place: i64| Pair::at_place(self.base + place);
        let [first, middle, last] = places;
        let block = Block {
            whole: Range::rounded(at(first).high, at(last).high),
            around: Range {
                low: (first - middle) as f64 / PLACES,
                high: (last - middle) as f64 / PLACES,
            },
            middle: at(middle),
        };
        self.function.value(self.start, block)
    }

    /// The first place behind the only zero of F in a block, or its end. `falls` tells whether F
    /// falls everywhere in the block.
    fn only_change(
        &mut self,
        [mut low, mut high]: [i64; 2],
        falls: bool,
        mut slope: Range,
        mut value: Range,
    ) -> i64 {
        let middle = |low: i64, high: i64| low + (high - 1 - low) / 2;
        // The place is in `low..=high`.
        while high - low > 3 {
            let (from, width) = (middle(low, high), high - low);
            // The zero is where F has gone back from its value to zero.
            let back = if falls {
                value.over(slope.scaled(-1.0))
            } else {
                value.scaled(-1.0).over(slope)
            };
            let near = from.saturating_add((back.low * PLACES - 2.0) as i64);
            let far = from.saturating_add((back.high * PLACES + 2.0) as i64);
            (low, high) = (near.clamp(low, high), far.clamp(low, high));
            if high - low > width / 2 {
                let at = middle(low, high);
                if self.holds(at) != Some(!falls) {
                    high = at;
                } else {
                    low = at + 1;
                }
            }
            if high - low > 3 {
                let at = middle(low, high);
                slope = self.jet(low, high - 1).slope.common(slope);
                value = self.jet(at, at).value;
            }
        }
        while low < high {
            let at = low + (high - low) / 2;
            if self.holds(at) != Some(!falls) {
                high = at;
            } else {
                low = at + 1;
            }
        }
        low
    }

    /// Whether the part holds a place. One on the surface counts if the ray goes in there. There is
    /// no answer if it runs along the surface.
    fn holds(&mut self, place: i64) -> Option<bool> {
        let jet = self.jet(place, place);
        jet.value.is_below().or_else(|| {
            let at = Pair::at_place(self.base + place);
            let near: Near = self.function.value(self.start, at);
            near.is_below()
        })
    }
}
