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
//! gap nor a film. If the surface goes on along the ray, the place belongs to what is next to it,
//! on the [Side] that the sweep asks for.
//!
//! The blocks follow from the ray and the part alone. The range of the ray only leaves some of
//! them out.

use glam::DVec3;

use super::super::{Boolean, Edge, PartId, Parts, Shape};
use super::{goes_in, moved, Change, Faces, Origin, Pair, Side, PLACES};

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

    /// The value of a shape that holds no straight line.
    fn bent(self) -> Self {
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
            let (a, b) = (value.low.abs(), value.high.abs());
            let least = if value.is_below().is_some() {
                a.min(b)
            } else {
                0.0
            };
            let most = a.max(b);
            square = square.plus(Range::rounded(least * least, most * most));
            along = along.plus(value.times(*slope));
            steepest += slope.largest() * slope.largest();
        }
        let value = Range::rounded(square.low.max(0.0).sqrt(), square.high.sqrt());
        // By the inequality of Cauchy and Schwarz.
        let steepest = steepest.sqrt() * (1.0 + 4.0 * WIDER);
        let bound = Range {
            low: -steepest,
            high: steepest,
        };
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

/// F right behind a place on the ray and, from there, closer still to one [Side] of the ray. Each
/// number only matters if all of those before it are zero. So two values differ if they do so
/// anywhere on this way, however short it is.
#[derive(Clone, Copy)]
struct Near {
    value: Close,
    /// The first and the second derivative along the ray.
    slope: Close,
    bend: Close,
    /// The gradient of F as seen from the side.
    aside: [f64; 2],
}

/// A place on the ray, and the side to look at.
#[derive(Clone, Copy)]
struct Beside {
    at: Pair,
    side: Side,
}

impl Near {
    /// The sign without the one of the side.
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

    /// The gradient of a length, if `of` are the numbers that matter.
    fn turned(parts: &[Self], of: impl Fn(&Self) -> Close, length: Close) -> [f64; 2] {
        [0, 1].map(|i| {
            let along = parts.iter().map(|part| of(part).of.high * part.aside[i]);
            along.sum::<f64>() / length.of.high
        })
    }
}

impl Number for Near {
    type At = Beside;
    const ZERO: Self = Self {
        value: Close::ZERO,
        slope: Close::ZERO,
        bend: Close::ZERO,
        aside: [0.0; 2],
    };

    fn coordinate(origin: Pair, dir: f64, axis: usize, Beside { at, side }: Beside) -> Self {
        let slope = Close::exactly(Pair {
            high: dir,
            low: 0.0,
        });
        Self {
            value: Close::exactly(at).times(slope).plus(Close::exactly(origin)),
            slope,
            bend: Close::ZERO,
            aside: side.seen(DVec3::AXES[axis]),
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            value: self.value.plus(other.value),
            slope: self.slope.plus(other.slope),
            bend: self.bend.plus(other.bend),
            aside: [0, 1].map(|i| self.aside[i] + other.aside[i]),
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
            aside: self.aside.map(|x| x * by.high),
        }
    }

    fn negated(self) -> Self {
        Self {
            value: self.value.negated(),
            slope: self.slope.negated(),
            bend: self.bend.negated(),
            aside: self.aside.map(|x| -x),
        }
    }

    fn larger(self, other: Self) -> Self {
        let apart = self.plus(other.negated());
        let below = apart.is_below().or_else(|| goes_in(apart.aside));
        let mut most = if below == Some(true) { other } else { self };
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
        let Self {
            value,
            slope,
            bend,
            aside,
        } = self;
        value.is_zero() && slope.is_zero() && bend.is_zero() && aside == [0.0; 2]
    }

    fn norm(parts: &[Self]) -> Self {
        let value = Self::root(parts, |part| part.value);
        if parts.iter().any(|part| part.value.is_below().is_some()) {
            let sum =
                |of: &dyn Fn(&Self) -> Close| parts.iter().map(of).fold(Close::ZERO, Close::plus);
            let slope = sum(&|x| x.value.times(x.slope)).over(value);
            let bend = sum(&|x| x.slope.times(x.slope).plus(x.value.times(x.bend)));
            let bend = bend.plus(slope.times(slope).negated()).over(value);
            let aside = Self::turned(parts, |part| part.value, value);
            return Self {
                value,
                slope,
                bend,
                aside,
            };
        }
        // At the corner where all of them are zero, the first numbers that are not count alone.
        let slope = Self::root(parts, |part| part.slope);
        if parts.iter().any(|part| part.slope.is_below().is_some()) {
            return Self {
                value,
                slope,
                bend: Close::ZERO,
                aside: Self::turned(parts, |part| part.slope, slope),
            };
        }
        let bend = Self::root(parts, |part| part.bend);
        if parts.iter().any(|part| part.bend.is_below().is_some()) {
            return Self {
                value,
                slope,
                bend,
                aside: Self::turned(parts, |part| part.bend, bend),
            };
        }
        let [first, second] = [0, 1].map(|i| {
            let squares = parts.iter().map(|part| part.aside[i] * part.aside[i]);
            squares.sum::<f64>().sqrt()
        });
        let product: f64 = parts.iter().map(|part| part.aside[0] * part.aside[1]).sum();
        Self {
            value,
            slope,
            bend,
            aside: if goes_in([first, 0.0]).is_some() {
                [first, product / first]
            } else {
                [0.0, second]
            },
        }
    }

    fn limits(self) -> [f64; 2] {
        let Close { of, error } = self.value;
        [of.high - error, of.high + error]
    }

    fn bent(self) -> Self {
        Self {
            aside: [0.0; 2],
            ..self
        }
    }
}

/// Closer bounds of F in a block, with the digits of [Near]. They tell two faces apart that touch
/// along the ray, and whether F is zero in the whole block.
///
/// Where F is made of the same formulas in the whole block, it is zero everywhere if it is at a few
/// places together with its first two derivatives: no other sum of a few such roots has as many
/// zeros.
#[derive(Clone, Copy)]
struct Steady {
    bounds: Jet,
    /// The first place, the middle and the last place.
    samples: [Near; 3],
    /// The block as seen from its middle.
    around: Range,
    /// Whether the same formulas hold in the whole block.
    smooth: bool,
}

/// A block and three places in it, in m from the origin of the ray.
#[derive(Clone, Copy)]
struct Block {
    whole: Range,
    around: Range,
    places: [Beside; 3],
}

impl Steady {
    fn new(bounds: Jet, samples: [Near; 3], around: Range, smooth: bool) -> Self {
        let [low, high] = samples[1].limits();
        let value = Range::rounded(low, high).plus(bounds.slope.times(around));
        Self {
            bounds: Jet {
                value: bounds.value.common(value),
                ..bounds
            },
            samples,
            around,
            smooth,
        }
    }

    fn each(self, bounds: Jet, of: impl Fn(Near) -> Near) -> Self {
        Self::new(bounds, self.samples.map(of), self.around, self.smooth)
    }

    /// Whether this is zero in the whole block, as far as the errors of [Near] allow.
    fn is_flat(&self) -> bool {
        let zero = |near: &Near| near.is_below().is_none();
        self.smooth && self.samples.iter().all(zero)
    }
}

impl Number for Steady {
    type At = Block;
    const ZERO: Self = Self {
        bounds: Jet::ZERO,
        samples: [Near::ZERO; 3],
        around: Range::ZERO,
        smooth: true,
    };

    fn coordinate(origin: Pair, dir: f64, axis: usize, at: Block) -> Self {
        let bounds = Jet::coordinate(origin, dir, axis, at.whole);
        let samples = at
            .places
            .map(|place| Near::coordinate(origin, dir, axis, place));
        Self::new(bounds, samples, at.around, true)
    }

    fn plus(self, other: Self) -> Self {
        let samples = [0, 1, 2].map(|i| self.samples[i].plus(other.samples[i]));
        // Only the number zero has no block.
        let around = Range {
            low: self.around.low.min(other.around.low),
            high: self.around.high.max(other.around.high),
        };
        let bounds = self.bounds.plus(other.bounds);
        Self::new(bounds, samples, around, self.smooth && other.smooth)
    }

    fn shifted(self, by: f64) -> Self {
        self.each(self.bounds.shifted(by), |near| near.shifted(by))
    }

    fn scaled(self, by: f64) -> Self {
        self.each(self.bounds.scaled(by), |near| near.scaled(by))
    }

    fn times(self, by: Pair) -> Self {
        self.each(self.bounds.times(by), |near| near.times(by))
    }

    fn negated(self) -> Self {
        self.each(self.bounds.negated(), Near::negated)
    }

    fn larger(self, other: Self) -> Self {
        let apart = self.plus(other.negated());
        if let Some(below) = apart.bounds.value.is_below() {
            return if below { other } else { self };
        }
        let samples = [0, 1, 2].map(|i| self.samples[i].larger(other.samples[i]));
        // Two equal formulas are as good as one.
        let (same, a, b) = (apart.is_flat(), self.bounds, other.bounds);
        let bounds = if same {
            Jet {
                value: a.value.common(b.value),
                slope: a.slope.common(b.slope),
            }
        } else {
            a.larger(b)
        };
        Self::new(bounds, samples, apart.around, same)
    }

    fn is_zero(self) -> bool {
        self.bounds.is_zero() && self.samples.into_iter().all(Near::is_zero)
    }

    fn norm(parts: &[Self]) -> Self {
        // There are at most three.
        let count = parts.len().min(3);
        let (mut bounds, mut samples) = ([Jet::ZERO; 3], [[Near::ZERO; 3]; 3]);
        for (i, part) in parts.iter().enumerate() {
            bounds[i] = part.bounds;
            for (sample, near) in samples.iter_mut().zip(part.samples) {
                sample[i] = near;
            }
        }
        let bounds = Jet::norm(&bounds[..count]);
        // A length has a corner where it is zero, unless it stays zero.
        let smooth = bounds.value.low > 0.0 || parts.iter().all(Self::is_flat);
        Self::new(
            bounds,
            samples.map(|sample| Near::norm(&sample[..count])),
            parts[0].around,
            smooth && parts.iter().all(|part| part.smooth),
        )
    }

    fn limits(self) -> [f64; 2] {
        self.bounds.limits()
    }

    fn bent(self) -> Self {
        self.each(self.bounds, Near::bent)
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

/// The union of two parts with an edge.
fn join<N: Number>(edge: Edge, a: N, b: N) -> N {
    let strip = strip(edge, a, b);
    let hard = a.smaller(b);
    match edge {
        Edge::Chamfer(_) => hard.smaller(strip),
        // Past the radius, the strip has the value of the radius.
        Edge::Bevel(radius) => strip.plus(N::ZERO.larger(hard.shifted(-f64::from(radius)))),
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

    fn of<N: Number>(&self, id: PartId, origin: Origin, at: N::At) -> N {
        let point = || [0, 1, 2].map(|i| N::coordinate(origin[i], self.dir[i], i, at));
        let sizes = |half: glam::Vec3| half.as_dvec3().to_array();
        match self.parts.node(id).shape {
            Shape::Cuboid { half } => {
                let (p, half) = (point(), sizes(half));
                corner([0, 1, 2].map(|i| p[i].size().shifted(-half[i])))
            }
            Shape::EdgedCuboid { half, edge } => {
                let (p, half) = (point(), sizes(half));
                let q = [0, 1, 2].map(|i| p[i].size().shifted(-half[i]));
                match edge {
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
                }
            }
            Shape::Sphere { radius } => length(point()).shifted(-f64::from(radius)),
            Shape::Cylinder { radius, half } => {
                let [x, y, z] = point();
                corner([
                    length([x, y]).shifted(-f64::from(radius)),
                    z.size().shifted(-f64::from(half)),
                ])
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
                length(nearest).shifted(-f64::from(radius))
            }
            Shape::Torus { major, minor } => {
                let [x, y, z] = point();
                let ring = length([x, y]).shifted(-f64::from(major));
                length([ring, z]).shifted(-f64::from(minor)).bent()
            }
            Shape::Moved { part, offset } => self.of(part, moved(origin, offset), at),
            Shape::Union(a, b) => {
                let a: N = self.of(a, origin, at);
                if self.least::<N>(b, origin, at) > a.limits()[1] {
                    return a;
                }
                a.smaller(self.of(b, origin, at))
            }
            Shape::Difference(a, b) => {
                let a: N = self.of(a, origin, at);
                a.larger(self.of::<N>(b, origin, at).negated())
            }
            Shape::Intersection(a, b) => {
                let a: N = self.of(a, origin, at);
                a.larger(self.of(b, origin, at))
            }
            Shape::Edged(boolean, a, b, edge) => {
                let a: N = self.of(a, origin, at);
                if boolean == Boolean::Union {
                    let apart = a.limits()[1].max(0.0) + f64::from(edge.size());
                    if self.least::<N>(b, origin, at) > apart {
                        return a;
                    }
                }
                let b = self.of(b, origin, at);
                as_union(boolean, a, b, |a, b| join(edge, a, b))
            }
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

/// Every boolean is a union, if what is outside of some parts counts as inside.
fn as_union<N: Number>(boolean: Boolean, a: N, b: N, union: impl Fn(N, N) -> N) -> N {
    match boolean {
        Boolean::Union => union(a, b),
        Boolean::Difference => union(a.negated(), b).negated(),
        Boolean::Intersection => union(a.negated(), b.negated()).negated(),
    }
}

/// Looks at the blocks of one part in order.
pub(super) struct Search<'a> {
    pub function: Function<'a>,
    pub surface_id: u16,
    /// Blocks without one of the places between these two are left out. What surrounds them
    /// then has the state of the last block.
    pub useful: [i64; 2],
    pub changes: &'a mut Vec<Change>,
    pub side: Side,
    pub faces: &'a mut Faces,
    /// The origin of the ray, and where it is at the first place of the block, as seen from the
    /// part.
    start: Origin,
    origin: Origin,
    /// The number of that place.
    base: i64,
    /// No coordinate in the block is larger.
    largest: f64,
    lipschitz: f64,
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
        side: Side,
        faces: &'a mut Faces,
    ) -> Self {
        let node = function.parts.node(function.part);
        Self {
            function,
            surface_id,
            useful,
            changes,
            side,
            faces,
            start: origin,
            origin,
            base: 0,
            largest: 0.0,
            lipschitz: f64::from(node.lipschitz),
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
            self.changes.push(Change {
                place: self.base + place,
                surface_id: self.surface_id,
                axis: 0,
                enters: inside,
                enters_shape: inside,
            });
        }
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
        if first == last {
            let (inside, _) = self.holds(first);
            return self.turn(first, inside);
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
        let (mut slope, mut along) = (whole.slope, false);
        let is_open = |range: Range| range.is_below().is_none();
        // Where faces touch or cancel each other out, the digits of `f64` leave everything open.
        if is_open(slope) && is_open(point.value) && is_open(point.slope) {
            let closer = self.steady([first, middle, last]);
            if let Some(inside) = closer.bounds.value.is_below() {
                return self.turn(first, inside);
            }
            slope = slope.common(closer.bounds.slope);
            along = closer.is_flat();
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
        let level = self.largest * self.lipschitz * LEVEL + 4.0 * point.value.width();
        let flat = self.lipschitz * FLAT + (4.0 * point.slope.width()).min(STEEP);
        if along || (value.largest() <= level && slope.largest() <= flat) {
            // The ray may leave the face slowly, or the face may turn around the ray.
            let (inside, normal) = self.holds(middle);
            let ends = [first, last].map(|place| self.holds(place));
            if ends.iter().all(|end| end.0 == inside) {
                if let Some(normal) = normal {
                    self.faces
                        .note_along(normal, ends.map(|end| end.1), last - first);
                }
                return self.turn(first, inside);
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
        let (side, [first, middle, last]) = (self.side, places);
        let places = places.map(|place| Beside {
            at: Pair::at_place(self.base + place),
            side,
        });
        let block = Block {
            whole: Range::rounded(places[0].at.high, places[2].at.high),
            around: Range {
                low: (first - middle) as f64 / PLACES,
                high: (last - middle) as f64 / PLACES,
            },
            places,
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
                if self.holds(at).0 == falls {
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
            if self.holds(at).0 == falls {
                high = at;
            } else {
                low = at + 1;
            }
        }
        low
    }

    /// Whether the part holds a place. One on the surface counts if the ray goes in there. If it
    /// runs along the surface, the side decides, and the normal is returned as well.
    fn holds(&mut self, place: i64) -> (bool, Option<DVec3>) {
        let jet = self.jet(place, place);
        if let Some(inside) = jet.value.is_below() {
            return (inside, None);
        }
        let (at, side) = (Pair::at_place(self.base + place), self.side);
        let near: Near = self.function.value(self.start, Beside { at, side });
        if let Some(inside) = near.is_below() {
            return (inside, None);
        }
        let inside = goes_in(near.aside);
        let normal = inside.map(|_| side.direction(near.aside).normalize());
        (inside == Some(true), normal)
    }
}
