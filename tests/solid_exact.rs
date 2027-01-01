//! Compares the rays of [symplect3d::solid] with a reference in whole numbers.
//!
//! Every coordinate here is a multiple of 2^-20 m and every component of a direction one of
//! 2^-20. So `i128` holds the formulas of planes and balls without rounding, and only the last
//! quotient and the last root are rounded, to less than 2^-39 m. Places that are met at once stay
//! equal. Between the places, the reference asks the whole tree again, without any shortcut.

use rayon::prelude::*;
use symplect3d::glam::{DVec3, Vec3};
use symplect3d::math::Ray;
use symplect3d::solid::{PartId, Parts};

/// One in the units of coordinates and of directions.
const ONE: i128 = 1 << 20;
/// Distances on a ray are multiples of 2^-60 m.
const PLACE: u32 = 60;

type Point = [i128; 3];

fn meters(t: i128) -> f64 {
    t as f64 / (1_u64 << PLACE) as f64
}

/// The `f32` of a coordinate, which has to be exact.
fn float(x: i128) -> f32 {
    let value = x as f32 / ONE as f32;
    assert_eq!((f64::from(value) * ONE as f64) as i128, x, "{x} is no f32");
    value
}

fn floats(p: Point) -> Vec3 {
    Vec3::from_array(p.map(float))
}

fn add(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|i| a[i] + b[i])
}

fn minus(a: Point, b: Point) -> Point {
    [0, 1, 2].map(|i| a[i] - b[i])
}

fn dot(a: Point, b: Point) -> i128 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

/// The largest whole number whose square is at most `x`.
fn root(x: i128) -> i128 {
    let mut root = (x as f64).sqrt() as i128;
    for _ in 0..3 {
        root = (root + x / root.max(1)) / 2;
    }
    while root * root > x {
        root -= 1;
    }
    while (root + 1) * (root + 1) <= x {
        root += 1;
    }
    root
}

#[derive(Clone, Copy, Debug)]
enum Form {
    Ball(i128),
    /// Half of the size.
    Cuboid(Point),
}

#[derive(Debug)]
struct Shape {
    center: Point,
    form: Form,
}

/// A ray in the units above.
struct Line {
    origin: Point,
    dir: Point,
}

/// Where a line is in a shape, seen from eight lines next to it. Bit `i` of their number puts
/// them a little above or below on axis `i`. This only matters in the plane of a face.
type Chords = [Option<(i128, i128)>; 8];

impl Shape {
    fn plane(&self, line: &Line, axis: usize, at: i128) -> i128 {
        let way = self.center[axis] + at - line.origin[axis];
        // With a divisor above zero, this rounds down, as it does for balls.
        let dir = line.dir[axis];
        ((way * dir.signum()) << PLACE).div_euclid(dir.abs())
    }

    fn chords(&self, line: &Line) -> Chords {
        match self.form {
            Form::Ball(radius) => {
                let o = minus(line.origin, self.center);
                let (a, b) = (dot(line.dir, line.dir), dot(o, line.dir));
                let under = b * b - a * (dot(o, o) - radius * radius);
                if under <= 0 {
                    return [None; 8];
                }
                let root = root(under);
                let at = |x: i128| (x << PLACE).div_euclid(a);
                [Some((at(-b - root), at(-b + root))); 8]
            }
            Form::Cuboid(half) => {
                let (mut near, mut far) = (i128::MIN, i128::MAX);
                let mut open = [true; 8];
                for (i, &half) in half.iter().enumerate() {
                    if line.dir[i] == 0 {
                        let o = line.origin[i] - self.center[i];
                        for (bits, open) in open.iter_mut().enumerate() {
                            let above = (bits >> i) & 1 == 1;
                            let inside = if above {
                                -half <= o && o < half
                            } else {
                                -half < o && o <= half
                            };
                            *open &= inside;
                        }
                    } else {
                        let [a, b] = [-half, half].map(|at| self.plane(line, i, at));
                        near = near.max(a.min(b));
                        far = far.min(a.max(b));
                    }
                }
                open.map(|open| (open && near < far).then_some((near, far)))
            }
        }
    }
}

enum Tree {
    /// The number of a shape. They count from the left, as surfaces do.
    Leaf(usize),
    Union(Box<Tree>, Box<Tree>),
    Difference(Box<Tree>, Box<Tree>),
    Intersection(Box<Tree>, Box<Tree>),
}

impl Tree {
    fn holds(&self, leaf: &dyn Fn(usize) -> bool) -> bool {
        match self {
            Self::Leaf(i) => leaf(*i),
            Self::Union(a, b) => a.holds(leaf) || b.holds(leaf),
            Self::Difference(a, b) => a.holds(leaf) && !b.holds(leaf),
            Self::Intersection(a, b) => a.holds(leaf) && b.holds(leaf),
        }
    }

    /// The shape that changes the tree: the left part if that one changes, as in the field.
    fn changed(&self, from: &dyn Fn(usize) -> bool, to: &dyn Fn(usize) -> bool) -> usize {
        match self {
            Self::Leaf(i) => *i,
            Self::Union(a, b) | Self::Difference(a, b) | Self::Intersection(a, b) => {
                let left = a.holds(from) != a.holds(to);
                if left { a } else { b }.changed(from, to)
            }
        }
    }
}

struct Scene {
    shapes: Vec<Shape>,
    tree: Tree,
}

/// What the reference says about a ray.
enum Answer {
    Miss,
    Hit {
        t: i128,
        leaf: usize,
        enters: bool,
    },
    /// Two places, or a place and an end of the range, are closer than promised.
    Close,
}

impl Scene {
    fn answer(&self, line: &Line, range: [i128; 2], close: i128) -> Answer {
        let chords: Vec<Chords> = self.shapes.iter().map(|s| s.chords(line)).collect();
        let all = chords.iter().flatten().flatten();
        let mut places: Vec<i128> = all.flat_map(|&(near, far)| [near, far]).collect();
        places.extend(range);
        places.sort_unstable();
        places.dedup();
        if places.windows(2).any(|pair| pair[1] - pair[0] < close) {
            return Answer::Close;
        }
        // Whether a shape holds the line just before or just after a place.
        let before = |t: i128, side: usize| {
            let chords = &chords;
            move |i: usize| chords[i][side].is_some_and(|(near, far)| near < t && t <= far)
        };
        let after = |t: i128, side: usize| {
            let chords = &chords;
            move |i: usize| chords[i][side].is_some_and(|(near, far)| near <= t && t < far)
        };
        // Along a face, the line is inside where the solid fills both sides of it.
        let filled_before = |t| (0..8).all(|side| self.tree.holds(&before(t, side)));
        let filled = |t| (0..8).all(|side| self.tree.holds(&after(t, side)));
        let [start, end] = range;
        for t in places {
            if t < start || t > end {
                continue;
            }
            // A start on the surface is outside.
            let changes = match (filled_before(t), filled(t)) {
                (false, true) => true,
                (true, false) => t > start,
                _ => false,
            };
            if changes {
                let sides = (0..8).filter(|&side| {
                    self.tree.holds(&before(t, side)) != self.tree.holds(&after(t, side))
                });
                let leaf = sides.map(|side| self.tree.changed(&before(t, side), &after(t, side)));
                let leaf = leaf.min().unwrap();
                let chords = chords[leaf].iter().flatten();
                let enters = chords.clone().any(|chord| chord.0 == t);
                return Answer::Hit { t, leaf, enters };
            }
        }
        Answer::Miss
    }
}

/// Random numbers, the same everywhere.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A multiple of `step` from `low` to `high`.
    fn pick(&mut self, low: i128, high: i128, step: i128) -> i128 {
        let count = (high - low) / step + 1;
        low + step * i128::from(self.next()).rem_euclid(count)
    }

    fn point(&mut self, size: i128, step: i128) -> Point {
        [0; 3].map(|_| self.pick(-size, size, step))
    }
}

/// How the rays and shapes of a case lie.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Fine coordinates, where nothing meets on purpose.
    Loose,
    /// Whole coordinates and ratios, where faces touch and places meet.
    Contact,
    /// Rays nearly in the plane of a face.
    Shallow,
    /// Rays that touch a ball, or miss that by a little.
    Tangent,
}

const KINDS: [Kind; 4] = [Kind::Loose, Kind::Contact, Kind::Shallow, Kind::Tangent];
/// Places of the scene. The last two are far from the origin.
const SHIFTS: [Point; 4] = [
    [0; 3],
    [-7 * ONE, 11 * ONE, 3 * ONE],
    [4096 * ONE, -65_536 * ONE, 1024 * ONE],
    [-262_144 * ONE, 524_288 * ONE, 524_288 * ONE],
];
/// Half of the size of a box that stands for a half space.
const WIDE: i128 = 131_072 * ONE;

/// A small direction, scaled by a whole number to a length of almost one. This keeps the ratios
/// of its components.
fn scaled(way: Point) -> Point {
    let length = root(dot(way, way) * ONE * ONE);
    way.map(|x| x * (ONE * ONE / length))
}

/// The direction of almost the same way with a length of almost one.
fn rounded(way: Point) -> Point {
    let length = root(dot(way, way));
    way.map(|x| x * ONE / length)
}

struct Builder<'a> {
    parts: Parts,
    random: &'a mut Random,
    kind: Kind,
    shapes: Vec<Shape>,
    /// The ball of a tangent.
    radius: i128,
}

impl Builder<'_> {
    fn shape(&mut self, shift: Point) -> PartId {
        let fine = self.kind != Kind::Contact;
        let step = if fine { 2 } else { ONE };
        let first = self.shapes.is_empty();
        let mut center = self.random.point(2 * ONE, step);
        let mut extra = [0; 3];
        let form = match self.random.next() % 5 {
            _ if first && self.kind == Kind::Tangent => {
                // The top of the ball is at y = 0.
                center = [0; 3];
                extra = [0, -self.radius, 0];
                Form::Ball(self.radius)
            }
            0 | 1 if !fine => Form::Ball([ONE, 5 * ONE][self.random.next() as usize % 2]),
            0 | 1 => Form::Ball(self.random.pick(ONE / 2, 5 * ONE, 1)),
            2 => {
                // Only the face at `center` is near.
                let axis = self.random.next() as usize % 3;
                extra[axis] = [-WIDE, WIDE][self.random.next() as usize % 2];
                Form::Cuboid([WIDE; 3])
            }
            _ => Form::Cuboid([0; 3].map(|_| self.random.pick(ONE / 2, 4 * ONE, step / 2))),
        };
        let part = match form {
            Form::Ball(radius) => self.parts.sphere("ball", float(radius)),
            Form::Cuboid(half) => self.parts.cuboid("box", floats(half) * 2.0),
        };
        // No single f32 holds the place of the shape.
        let mut part = part.unwrap();
        for offset in [center, extra, shift] {
            part = self.parts.moved("moved", part, floats(offset)).unwrap();
        }
        let center = add(add(center, extra), shift);
        self.shapes.push(Shape { center, form });
        part
    }

    fn tree(&mut self, count: usize, shift: Point) -> (PartId, Tree) {
        if count == 1 {
            let part = self.shape(shift);
            return (part, Tree::Leaf(self.shapes.len() - 1));
        }
        let (a, left) = self.tree(count - count / 2, shift);
        let (b, right) = self.tree(count / 2, shift);
        let (left, right) = (Box::new(left), Box::new(right));
        match self.random.next() % 3 {
            0 => {
                // This fails if the boxes of the parts are apart.
                if let Ok(both) = self.parts.intersection("both", a, b) {
                    return (both, Tree::Intersection(left, right));
                }
            }
            1 => {
                let rest = self.parts.difference("rest", a, b).unwrap();
                return (rest, Tree::Difference(left, right));
            }
            _ => {}
        }
        let all = self.parts.union("all", a, b).unwrap();
        (all, Tree::Union(left, right))
    }
}

/// The step of the `f32` coordinates near a place, or of the whole numbers.
fn step(place: Point) -> i128 {
    let largest = place.iter().map(|x| x.abs()).max().unwrap() + 16 * ONE;
    ((largest as u128).next_power_of_two() as i128 >> 24).max(1)
}

fn line(random: &mut Random, kind: Kind, shift: Point, shapes: &[Shape]) -> Line {
    let step = step(shift);
    // Some rays come from far away.
    let far = random.next() % 4 == 0;
    let back = if far { random.pick(1, 8, 1) * 4096 } else { 0 };
    let (origin, dir) = match kind {
        Kind::Loose => {
            let origin = random.point(8 * ONE, step);
            let target = random.point(2 * ONE, step);
            let dir = rounded(minus(target, origin));
            (minus(origin, dir.map(|x| x * back)), dir)
        }
        Kind::Contact => {
            let mut way = random.point(3, 1);
            if random.next() % 2 == 0 {
                way[random.next() as usize % 3] = 0;
            }
            if way == [0; 3] {
                way = [1, 0, 0];
            }
            let mut target = random.point(4 * ONE, ONE / 2);
            // Often toward a point of a ball with whole coordinates, where boxes have faces too.
            let shape = &shapes[random.next() as usize % shapes.len()];
            if let Form::Ball(radius) = shape.form {
                let mut point = [[3, 4, 0], [0, 0, 5]][random.next() as usize % 2];
                point.rotate_left(random.next() as usize % 3);
                let point = point.map(|x| x * [-radius, radius][random.next() as usize % 2] / 5);
                target = add(minus(shape.center, shift), point);
            }
            let back = random.pick(0, 3, 1) + back;
            (minus(target, way.map(|x| x * back * ONE)), scaled(way))
        }
        Kind::Shallow | Kind::Tangent => {
            // Along x, with a slope of 2^-20 and more or none.
            let most = [0, 1, 16, 4096][random.next() as usize % 4];
            let slope = random.pick(-most, most, 1);
            let height = match kind {
                Kind::Tangent => random.pick(-2, 2, 1) * step,
                _ => random.pick(-4 * ONE, 4 * ONE, step),
            };
            let origin = [random.pick(-8 * ONE, 0, step), height, 0];
            (origin, [ONE, slope, 0])
        }
    };
    let origin = add(shift, origin);
    let step = self::step(origin);
    let origin = origin.map(|x| x.div_euclid(step) * step);
    Line { origin, dir }
}

/// The range of a ray: all of it, or from and to places next to the crossings or at them.
fn range(random: &mut Random, scene: &Scene, line: &Line) -> [f32; 2] {
    let chords = scene.shapes.iter().flat_map(|shape| shape.chords(line));
    let places: Vec<i128> = chords.flatten().flat_map(|(a, b)| [a, b]).collect();
    let mut near = |other: f32| {
        if places.is_empty() || random.next() % 3 != 0 {
            return other;
        }
        let t = meters(places[random.next() as usize % places.len()]) as f32;
        if !(1e-3..1e6).contains(&t) {
            return other;
        }
        f32::from_bits(t.to_bits() + random.next() as u32 % 3 - 1)
    };
    let (start, end) = (near(0.0), near(1e6));
    [start, end.max(start)]
}

#[derive(Clone, Copy, Debug, Default)]
struct Count {
    hits: usize,
    misses: usize,
    close: usize,
    /// Hits where other shapes are met at the same place.
    ties: usize,
    /// Ties of a ball and a box.
    mixed: usize,
    /// Hits that leave the solid.
    leaving: usize,
    /// Hits after a start other than 0, and hits exactly at the start.
    started: usize,
    at_start: usize,
    /// Rays that run in the plane of a face, or touch a ball in one point.
    along: usize,
    touching: usize,
}

impl Count {
    fn add(mut self, other: Self) -> Self {
        self.hits += other.hits;
        self.misses += other.misses;
        self.close += other.close;
        self.ties += other.ties;
        self.mixed += other.mixed;
        self.leaving += other.leaving;
        self.started += other.started;
        self.at_start += other.at_start;
        self.along += other.along;
        self.touching += other.touching;
        self
    }
}

fn check(case: usize, rays: usize) -> Count {
    let mut random = Random(50_000 + case as u64);
    let kind = KINDS[case % 4];
    let shift = SHIFTS[case / 4 % 4];
    // The largest balls that fit at each place.
    let largest = [500_000, 196_608][usize::from(shift != [0; 3])];
    let radius = [1, 300, 65_536, largest][case / 16 % 4] * ONE;
    let mut builder = Builder {
        parts: Parts::new(),
        random: &mut random,
        kind,
        shapes: Vec::new(),
        radius,
    };
    let (root, tree) = builder.tree(1 + case / 64 % 6, shift);
    let (parts, shapes) = (builder.parts, builder.shapes);
    let solid = parts.solid(root).unwrap();
    let scene = Scene { shapes, tree };
    let mut count = Count::default();
    for _ in 0..rays {
        let line = line(&mut random, kind, shift, &scene.shapes);
        let limits = range(&mut random, &scene, &line);
        let ray = Ray {
            origin: floats(line.origin),
            dir: floats(line.dir),
        };
        let what = || format!("case {case}, {kind:?}, {ray:?}, {limits:?}");
        // The reference is sure to 2 pm. A ray along the top of a ball does not tell apart what
        // is closer than the documented limit.
        let reach = f64::from(ray.origin.abs().max_element());
        let bounds = solid.bounds();
        let extent = f64::from(bounds.min.abs().max(bounds.max.abs()).max_element());
        let balls = scene.shapes.iter().any(|s| matches!(s.form, Form::Ball(_)));
        let limit = (reach + extent) / (1_u64 << 47) as f64;
        let close = 1e-11 + if balls { limit } else { 0.0 };
        let exact = |t: f32| (f64::from(t) * (1_u64 << PLACE) as f64) as i128;
        let close = (close * (1_u64 << PLACE) as f64) as i128;
        let range = limits.map(exact);
        let hit = solid.trace(&ray, limits[0], limits[1]);
        let hit = hit.unwrap_or_else(|error| panic!("{}: {error}", what()));
        let (t, leaf, enters) = match (scene.answer(&line, range, close), hit) {
            (Answer::Close, _) => {
                count.close += 1;
                continue;
            }
            (Answer::Miss, None) => {
                count.misses += 1;
                count.touching += usize::from(scene.touches(&line));
                continue;
            }
            (Answer::Hit { t, leaf, enters }, Some(_)) => (t, leaf, enters),
            (Answer::Hit { t, leaf, .. }, None) => {
                panic!("{}: a miss for {leaf} at {}", what(), meters(t))
            }
            (Answer::Miss, Some(hit)) => panic!("{}: {hit:?} for a miss", what()),
        };
        let hit = hit.unwrap();
        let place = meters(t);
        // The documented error and the rounding to an f32.
        let error = (f64::from(hit.t) - place).abs();
        let allowed = 1e-8 + place * f64::from(f32::EPSILON) * 0.5;
        assert!(error <= allowed, "{}: {} for {place}", what(), hit.t);
        assert_eq!(usize::from(hit.surface_id), leaf + 1, "{}", what());

        let shape = &scene.shapes[leaf];
        let dir = DVec3::from_array(line.dir.map(|x| x as f64 / ONE as f64));
        let outward = match shape.form {
            Form::Ball(radius) => {
                let o = minus(line.origin, shape.center).map(|x| x as f64 / ONE as f64);
                (DVec3::from_array(o) + dir * place) / (radius as f64 / ONE as f64)
            }
            Form::Cuboid(half) => {
                let normal = hit.normal.as_dvec3();
                let axis = (0..3).find(|&i| normal[i] != 0.0).unwrap();
                assert_eq!(normal.abs().element_sum(), 1.0, "{}", what());
                let side = if (line.dir[axis] > 0) == enters {
                    -half[axis]
                } else {
                    half[axis]
                };
                assert_eq!(shape.plane(&line, axis, side), t, "{}", what());
                let mut outward = DVec3::ZERO;
                outward[axis] = side.signum() as f64;
                outward
            }
        };
        // A normal out of the solid is against the ray if that enters, whatever the shape does.
        let start_inside = scene.leaves(&line, t);
        let facing = if start_inside == enters { -1.0 } else { 1.0 };
        let normal = hit.normal.as_dvec3();
        assert!(
            (normal - outward * facing).length() < 1e-5,
            "{}: {normal} for {}",
            what(),
            outward * facing
        );

        let met = |shape: &Shape| {
            let mut chords = shape.chords(&line).into_iter().flatten();
            chords.any(|(near, far)| near == t || far == t)
        };
        let ball = |shape: &Shape| matches!(shape.form, Form::Ball(_));
        let other = scene.shapes.iter().enumerate().filter(|(i, _)| *i != leaf);
        let mut other = other.map(|(_, shape)| shape).filter(|shape| met(shape));
        let mixed = other.clone().any(|other| ball(other) != ball(shape));
        count.hits += 1;
        count.ties += usize::from(other.next().is_some());
        count.mixed += usize::from(mixed);
        count.leaving += usize::from(start_inside);
        count.started += usize::from(limits[0] > 0.0);
        count.at_start += usize::from(t == range[0]);
        count.along += usize::from(scene.along(&line));
    }
    count
}

impl Scene {
    /// Whether the line leaves the solid at `t`.
    fn leaves(&self, line: &Line, t: i128) -> bool {
        let chords: Vec<Chords> = self.shapes.iter().map(|s| s.chords(line)).collect();
        !(0..8).all(|side| {
            let holds = |i: usize| {
                let chord: Option<(i128, i128)> = chords[i][side];
                chord.is_some_and(|(near, far)| near <= t && t < far)
            };
            self.tree.holds(&holds)
        })
    }

    fn along(&self, line: &Line) -> bool {
        let mut chords = self.shapes.iter().map(|shape| shape.chords(line));
        chords.any(|c| c.iter().any(Option::is_some) && c.iter().any(Option::is_none))
    }

    fn touches(&self, line: &Line) -> bool {
        self.shapes.iter().any(|shape| {
            let Form::Ball(radius) = shape.form else {
                return false;
            };
            let o = minus(line.origin, shape.center);
            let b = dot(o, line.dir);
            b * b == dot(line.dir, line.dir) * (dot(o, o) - radius * radius)
        })
    }
}

#[test]
fn rays_match_a_reference_in_whole_numbers() {
    const CASES: usize = 1536;
    const RAYS: usize = 40;
    let counts: Vec<(usize, Count)> = (0..CASES)
        .into_par_iter()
        .map(|case| (case, check(case, RAYS)))
        .collect();
    let total = |choose: &dyn Fn(usize) -> bool| {
        let chosen = counts.iter().filter(|(case, _)| choose(*case));
        chosen.fold(Count::default(), |sum, (_, count)| sum.add(*count))
    };
    let all = total(&|_| true);
    let [loose, contact, shallow, tangent] = [0, 1, 2, 3].map(|i| total(&|case| case % 4 == i));
    let far = total(&|case| case / 4 % 4 == 3);
    // The seeds are fixed, so these only fail if the rays stop reaching what they are for.
    for (name, count, least) in [
        ("loose", loose.hits, 8000),
        ("contact", contact.hits, 5500),
        ("shallow", shallow.hits, 6000),
        ("tangent", tangent.hits, 6000),
        ("far from the origin", far.hits, 6000),
        ("out of the solid", all.leaving, 10_000),
        ("from a later start", all.started, 5000),
        ("at the start", all.at_start, 300),
        ("two shapes at once", all.ties, 200),
        ("a ball and a box at once", all.mixed, 50),
        ("along a face", all.along, 200),
    ] {
        assert!(count > least, "{name}: {count} hits");
    }
    assert!(all.touching > 1500, "{} tangents", all.touching);
    assert!(all.close < CASES * RAYS / 100, "{} left out", all.close);
}
