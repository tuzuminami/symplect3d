//! Checks the curved shapes, chamfers and bevels of [symplect3d::solid] against a second
//! description in `f64`. It knows no formula for a crossing: it walks along the ray by the
//! distance that the value leaves free, in steps of at least [STEP].

use std::f64::consts::{PI, SQRT_2};

use rayon::prelude::*;
use symplect3d::glam::{DVec3, Vec3};
use symplect3d::math::{portable, Ray};
use symplect3d::sdf::Hit;
use symplect3d::solid::{
    Edge, FaceKind, PartId, Parts, Solid, SolidError, DEPTH_TOLERANCE, MAX_COORDINATE, MIN_SIZE,
};

/// The walk may miss a piece of the ray that is shorter than this.
const STEP: f64 = 2e-5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Union,
    Difference,
    Intersection,
}

/// The same solid without [Parts]. The numbers are those of the `f32` arguments.
enum Truth {
    Cuboid(DVec3, Option<Edge>),
    Ball(f64),
    Cylinder(f64, f64),
    Capsule(DVec3, DVec3, f64),
    Torus(f64, f64),
    Moved(DVec3, Box<Truth>),
    Boolean(Op, Box<Truth>, Box<Truth>, Option<Edge>),
}

/// Of two numbers as a vector.
fn length(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

fn box_value(q: DVec3) -> f64 {
    q.max(DVec3::ZERO).length() + q.max_element().min(0.0)
}

impl Truth {
    fn value(&self, p: DVec3) -> f64 {
        self.sample(p).0
    }

    /// The value and the number of its surface, from 0.
    fn sample(&self, p: DVec3) -> (f64, u16) {
        let value = match self {
            Self::Cuboid(half, None) => box_value(p.abs() - *half),
            Self::Cuboid(half, Some(Edge::Chamfer(w))) => {
                let q = p.abs() - *half;
                // The distance to the planes through the edges, times √2, and half of that.
                let sums = [q.x + q.y, q.y + q.z, q.z + q.x];
                let cut = sums.map(|sum| (sum + f64::from(*w)) / 2.0);
                cut.into_iter().fold(box_value(q), f64::max)
            }
            Self::Cuboid(half, Some(Edge::Bevel(r))) => {
                box_value(p.abs() - (*half - f64::from(*r))) - f64::from(*r)
            }
            Self::Cuboid(_, Some(_)) => unreachable!(),
            Self::Ball(r) => p.length() - r,
            Self::Cylinder(r, half) => {
                box_value(DVec3::new(length(p.x, p.y) - r, p.z.abs() - half, -1e30))
            }
            Self::Capsule(a, b, r) => {
                let axis = *b - *a;
                let along = ((p - *a).dot(axis) / axis.length_squared()).clamp(0.0, 1.0);
                p.distance(a.lerp(*b, along)) - r
            }
            Self::Torus(major, minor) => length(length(p.x, p.y) - major, p.z) - minor,
            Self::Moved(offset, part) => return part.sample(p - *offset),
            Self::Boolean(op, a, b, edge) => {
                let (left, right) = (a.surfaces(), b.surfaces());
                let (a, b) = (a.sample(p), b.sample(p));
                let (x, y, sign) = match op {
                    Op::Union => (a.0, b.0, 1.0),
                    Op::Difference => (-a.0, b.0, -1.0),
                    Op::Intersection => (-a.0, -b.0, -1.0),
                };
                let hard = if x <= y { (x, a.1) } else { (y, left + b.1) };
                let strip = match edge {
                    Some(Edge::Chamfer(w)) => (x + y - f64::from(*w)) / 2.0,
                    Some(Edge::Bevel(r)) if x.max(y) < f64::from(*r) => {
                        let r = f64::from(*r);
                        r - length(r - x, r - y)
                    }
                    _ => f64::INFINITY,
                };
                let (value, id) = if strip < hard.0 {
                    (strip, left + right)
                } else {
                    hard
                };
                return (sign * value, id);
            }
        };
        (value, 0)
    }

    fn surfaces(&self) -> u16 {
        match self {
            Self::Moved(_, part) => part.surfaces(),
            Self::Boolean(_, a, b, edge) => a.surfaces() + b.surfaces() + u16::from(edge.is_some()),
            _ => 1,
        }
    }

    fn steepest(&self) -> f64 {
        match self {
            Self::Moved(_, part) => part.steepest(),
            Self::Boolean(_, a, b, Some(Edge::Bevel(_))) => length(a.steepest(), b.steepest()),
            Self::Boolean(_, a, b, _) => a.steepest().max(b.steepest()),
            _ => 1.0,
        }
    }

    /// The first place where the sign of the value changes.
    fn first_change(&self, origin: DVec3, dir: DVec3, t_max: f64) -> Option<f64> {
        let value = |t: f64| self.value(origin + dir * t);
        let inside = value(0.0) < 0.0;
        let free = 1.0 / (self.steepest() * dir.length());
        let (mut t, mut before) = (0.0, 0.0);
        while (value(t) < 0.0) == inside {
            if t >= t_max {
                return None;
            }
            before = t;
            t = (t + (value(t).abs() * free).max(STEP)).min(t_max);
        }
        while t - before > 1e-13 * (1.0 + t) {
            let middle = (t + before) / 2.0;
            if (value(middle) < 0.0) == inside {
                before = middle;
            } else {
                t = middle;
            }
        }
        Some(t)
    }

    /// The direction in which the value grows, if the surface is smooth there.
    fn slope(&self, p: DVec3) -> Option<DVec3> {
        let h = 1e-6;
        let side = |h: f64| DVec3::AXES.map(|axis| (self.value(p + axis * h) - self.value(p)) / h);
        let (ahead, behind) = (DVec3::from_array(side(h)), DVec3::from_array(side(-h)));
        (ahead.distance(behind) < 1e-3)
            .then(|| ahead + behind)?
            .try_normalize()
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

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * ((self.next() >> 40) as f32 / (1_u32 << 24) as f32)
    }

    fn vector(&mut self, size: f32) -> Vec3 {
        Vec3::from_array([0; 3].map(|_| self.range(-size, size)))
    }

    fn direction(&mut self) -> Vec3 {
        loop {
            let v = self.vector(1.0);
            if (0.1..1.0).contains(&v.length()) {
                return v.normalize();
            }
        }
    }

    fn edge(&mut self, most: f32) -> Edge {
        let size = self.range(most * 0.1, most);
        if self.next() % 2 == 0 {
            Edge::Chamfer(size)
        } else {
            Edge::Bevel(size)
        }
    }
}

type Made = (PartId, Truth);

/// How many kinds of shapes [shape] makes.
const KINDS: u64 = 7;

/// A random shape of this kind at the origin.
fn shape(parts: &mut Parts, random: &mut Random, kind: u64) -> Made {
    let mut size = || random.range(0.15, 0.9);
    match kind {
        0 | 1 => {
            let size = Vec3::new(size(), size(), size()) * 2.0;
            let half = size.as_dvec3() * 0.5;
            if kind == 0 {
                let part = parts.cuboid("box", size).unwrap();
                return (part, Truth::Cuboid(half, None));
            }
            let edge = random.edge(size.min_element() * 0.49);
            let part = parts.cuboid_with_edge("soft box", size, edge).unwrap();
            (part, Truth::Cuboid(half, Some(edge)))
        }
        2 => {
            let r = size();
            (parts.sphere("ball", r).unwrap(), Truth::Ball(f64::from(r)))
        }
        3 | 4 => {
            let (r, height) = (size(), size() * 2.0);
            let part = parts.cylinder("cylinder", r, height).unwrap();
            (part, Truth::Cylinder(f64::from(r), f64::from(height) * 0.5))
        }
        5 => {
            let r = size() * 0.5;
            let (a, b) = (random.vector(0.8), random.vector(0.8));
            let part = parts.capsule("capsule", a, b, r).unwrap();
            let truth = Truth::Capsule(a.as_dvec3(), b.as_dvec3(), f64::from(r));
            (part, truth)
        }
        _ => {
            let major = size();
            let minor = major * random.range(0.1, 0.9);
            let part = parts.torus("torus", major, minor).unwrap();
            (part, Truth::Torus(f64::from(major), f64::from(minor)))
        }
    }
}

fn moved(parts: &mut Parts, (part, truth): Made, offset: Vec3) -> Made {
    let part = parts.moved("moved", part, offset).unwrap();
    (part, Truth::Moved(offset.as_dvec3(), Box::new(truth)))
}

/// A boolean, or an error if that is refused.
fn boolean(
    parts: &mut Parts,
    op: Op,
    (a, left): Made,
    (b, right): Made,
    edge: Option<Edge>,
) -> Result<Made, SolidError> {
    let part = match (op, edge) {
        (Op::Union, None) => parts.union("all", a, b),
        (Op::Union, Some(edge)) => parts.union_with_edge("all", a, b, edge),
        (Op::Difference, None) => parts.difference("rest", a, b),
        (Op::Difference, Some(edge)) => parts.difference_with_edge("rest", a, b, edge),
        (Op::Intersection, None) => parts.intersection("both", a, b),
        (Op::Intersection, Some(edge)) => parts.intersection_with_edge("both", a, b, edge),
    }?;
    let (left, right) = (Box::new(left), Box::new(right));
    Ok((part, Truth::Boolean(op, left, right, edge)))
}

/// A random solid of `count` shapes near `center`. Two of three booleans have an edge.
fn tangle(parts: &mut Parts, random: &mut Random, center: Vec3, count: u32) -> Made {
    if count == 1 {
        let kind = random.next() % KINDS;
        let made = shape(parts, random, kind);
        let offset = center + random.vector(0.8);
        return moved(parts, made, offset);
    }
    let a = tangle(parts, random, center, count - count / 2);
    let b = tangle(parts, random, center, count / 2);
    let edge = (random.next() % 3 != 0).then(|| random.edge(0.4));
    let op = match random.next() % 4 {
        0 if parts.clone().intersection("both", a.0, b.0).is_ok() => Op::Intersection,
        1 => Op::Difference,
        _ => Op::Union,
    };
    boolean(parts, op, a, b, edge).unwrap()
}

/// How far a hit may be from the crossing.
fn tolerance(t: f64) -> f64 {
    DEPTH_TOLERANCE + t * f64::from(f32::EPSILON)
}

/// Compares a ray with the walk. Returns what it hit.
fn check_ray(solid: &Solid, truth: &Truth, ray: &Ray, t_max: f32) -> Option<Hit> {
    let (origin, dir) = (ray.origin.as_dvec3(), ray.dir.as_dvec3());
    let hit = solid.trace(ray, 0.0, t_max).unwrap();
    let first = truth.first_change(origin, dir, f64::from(t_max));
    let t = hit.map_or(f64::INFINITY, |hit| f64::from(hit.t));
    if let Some(first) = first {
        let late = t - first;
        assert!(late <= tolerance(first), "{ray:?}: {t} is past {first}");
        if late >= -tolerance(first) {
            let hit = hit?;
            check_face(solid, truth, ray, &hit);
            return Some(hit);
        }
    }
    // The walk has missed this, so it is short. But it has to be there.
    let hit = hit?;
    let inside = truth.value(origin) < 0.0;
    let near = (-200..=400).map(|i| t + tolerance(t) * f64::from(i) / 200.0);
    let changes = near.map(|t| truth.value(origin + dir * t));
    let least = changes.map(|value| if inside { -value } else { value });
    let least = least.fold(f64::INFINITY, f64::min);
    assert!(
        least < 1e-14 * (1.0 + origin.length()),
        "{ray:?}: {least} left at {t}, not {first:?}"
    );
    Some(hit)
}

/// Compares the normal and, near the origin, the surface.
fn check_face(solid: &Solid, truth: &Truth, ray: &Ray, hit: &Hit) {
    let (p, n) = (hit.position.as_dvec3(), hit.normal.as_dvec3());
    assert!((n.length() - 1.0).abs() < 1e-6, "{ray:?}: {n}");
    assert!((1..=solid.surface_count()).contains(&hit.surface_id));
    let inside = truth.value(ray.origin.as_dvec3()) < 0.0;
    let facing = n.dot(ray.dir.as_dvec3()) * if inside { -1.0 } else { 1.0 };
    assert!(facing < 1e-6, "{ray:?}: {n} faces the wrong way");
    if p.length() > 50.0 {
        return;
    }
    if let Some(slope) = truth.slope(p) {
        assert!(n.distance(slope) < 5e-3, "{ray:?}: {n} for {slope}");
        // A bevel goes on into the faces without a corner.
        let around = [-1e-5, 0.0, 1e-5];
        let mut ids = around
            .into_iter()
            .flat_map(|h| DVec3::AXES.map(|axis| truth.sample(p + axis * h).1 + 1));
        assert!(
            ids.any(|id| id == hit.surface_id),
            "{ray:?}: surface {}",
            hit.surface_id
        );
    }
}

/// Aims at a place near the center, from a distance of a few meters or from nearby.
fn aimed(random: &mut Random, center: Vec3) -> Ray {
    let reach = random.range(0.0, 4.0);
    let origin = center + random.direction() * reach;
    let target = center + random.vector(1.0);
    let way = target - origin;
    let dir = if way.length() > 0.1 {
        way.normalize()
    } else {
        random.direction()
    };
    Ray { origin, dir }
}

#[test]
fn rays_stop_at_the_first_crossing_of_every_shape() {
    (0..KINDS).into_par_iter().for_each(|kind| {
        let mut random = Random(100 + kind);
        let mut hits = 0;
        for case in 0..12 {
            let mut parts = Parts::new();
            let center = random.vector([0.0, 1.0, 100.0, 1e5][case % 4]);
            let made = shape(&mut parts, &mut random, kind);
            let (part, truth) = moved(&mut parts, made, center);
            let solid = parts.solid(part).unwrap();
            for _ in 0..60 {
                let ray = aimed(&mut random, center);
                hits += u32::from(check_ray(&solid, &truth, &ray, 9.0).is_some());
            }
        }
        assert!(hits > 120, "kind {kind}: {hits} hits");
    });
}

#[test]
fn rays_stop_at_the_first_crossing_of_random_solids() {
    let counts = (0..64_u32).into_par_iter().map(|case| {
        let mut random = Random(200 + u64::from(case));
        let mut parts = Parts::new();
        let center = random.vector([0.0, 1.0, 100.0, 1e5][case as usize % 4]);
        let (part, truth) = tangle(&mut parts, &mut random, center, 2 + case % 7);
        let solid = parts.solid(part).unwrap();
        let (mut hits, mut edges) = (0, 0);
        for _ in 0..50 {
            let ray = aimed(&mut random, center);
            if let Some(hit) = check_ray(&solid, &truth, &ray, 9.0) {
                hits += 1;
                let source = solid.provenance(hit.surface_id).unwrap();
                edges += u32::from(source.between.is_some());
            }
        }
        (hits, edges)
    });
    let (hits, edges) = counts.reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    assert!(hits > 1000 && edges > 250, "{hits} hits, {edges} on edges");
}

#[test]
fn field_stays_within_its_error_and_slope() {
    (0..96_u32).into_par_iter().for_each(|case| {
        let mut random = Random(300 + u64::from(case));
        let mut parts = Parts::new();
        let center = random.vector([0.0, 1.0, 100.0, 1e5][case as usize % 4]);
        let made = if case < 28 {
            let made = shape(&mut parts, &mut random, u64::from(case) / 4);
            moved(&mut parts, made, center)
        } else {
            tangle(&mut parts, &mut random, center, 2 + case % 7)
        };
        let (part, truth) = made;
        let solid = parts.solid(part).unwrap();
        for i in 0..300 {
            let p = center + random.vector([1.5, 6.0, 300.0][i % 3]);
            let field = solid.field(p).unwrap();
            let value = truth.value(p.as_dvec3());
            let error = (f64::from(field.value) - value).abs();
            assert!(error <= f64::from(field.error), "{p}: {error} in {field:?}");
            let steepest = f64::from(field.lipschitz);
            assert!(steepest < truth.steepest() * 1.00001);

            // Nothing is within the clearance, in any direction.
            let free = f64::from(field.clearance()) * (1.0 - 1e-9);
            let slope = truth.slope(p.as_dvec3()).unwrap_or(DVec3::X);
            let others = [0; 4].map(|_| random.direction().as_dvec3().normalize());
            for dir in [slope, -slope].into_iter().chain(others) {
                let other = truth.value(p.as_dvec3() + dir * free);
                assert!(free == 0.0 || (other < 0.0) == (value < 0.0), "{p}: {free}");
                let small = f64::from(random.range(1e-3, 0.5));
                let rise = truth.value(p.as_dvec3() + dir * small) - value;
                let most = small * steepest + 1e-14 * (1.0 + p.as_dvec3().length());
                assert!(rise.abs() <= most, "{p}: {rise} over {small}");
            }
        }
    });
}

#[test]
fn steps_by_the_clearance_neither_pass_a_surface_nor_stop_before_it() {
    let arrived: u32 = (0..48_u32)
        .into_par_iter()
        .map(|case| {
            let mut random = Random(400 + u64::from(case));
            let mut parts = Parts::new();
            let (part, truth) = tangle(&mut parts, &mut random, Vec3::ZERO, 1 + case % 6);
            let solid = parts.solid(part).unwrap();
            let mut arrived = 0;
            for _ in 0..40 {
                let Ray { origin, dir } = aimed(&mut random, Vec3::ZERO);
                let (o, d) = (origin.as_dvec3(), dir.as_dvec3());
                let first = truth.first_change(o, d, 9.0);
                let mut t = 0.0_f64;
                let mut steps = 0;
                let close = loop {
                    let p = (o + d * t).as_vec3();
                    let free = f64::from(solid.field(p).unwrap().clearance());
                    // The point is rounded, too.
                    if free < 1e-5 || t > 9.0 {
                        break free < 1e-5;
                    }
                    t += free - 1e-6;
                    steps += 1;
                    assert!(steps < 20_000, "{origin} {dir}: stuck at {t}");
                    let end = first.unwrap_or(f64::INFINITY);
                    assert!(t <= end + 1e-6, "{origin} {dir}: {t} is past {end}");
                };
                if close {
                    let left = truth.value(o + d * t).abs();
                    assert!(
                        left < 4e-5 * truth.steepest(),
                        "{origin} {dir}: {left} left"
                    );
                    arrived += 1;
                } else {
                    assert_eq!(first, None, "{origin} {dir}");
                }
            }
            arrived
        })
        .sum();
    assert!(arrived > 400, "{arrived}");
}

/// A solid with an edge along Y at `x` and `z`, as it has to be next to the plane y = 0.
struct Corner {
    part: PartId,
    x: f32,
    z: f32,
    /// On which side of `z` the edge is. It is always above `x` for a concave corner and for a
    /// hole, and below for a convex one.
    along_x: f32,
    along_z: f32,
    /// The direction of a ray in x that meets the edge.
    dir_x: f32,
    size: f32,
    round: bool,
    kind: FaceKind,
}

/// Measures an edge from above and from the side.
fn measure(parts: &Parts, corner: &Corner) {
    let solid = parts.solid(corner.part).unwrap();
    let size = f64::from(corner.size);
    // How far the surface is from one face, at this distance from the other.
    let depth = |s: f64| {
        if s >= size {
            0.0
        } else if corner.round {
            size - (size * size - (size - s) * (size - s)).sqrt()
        } else {
            size - s
        }
    };
    let kind = |hit: &Hit| solid.provenance(hit.surface_id).unwrap().kind;
    let from_above = |s: f64| {
        let x = corner.x + corner.along_x * s as f32;
        let ray = Ray::new(Vec3::new(x, 0.0, 3.0), Vec3::NEG_Z);
        solid.trace(&ray, 0.0, 9.0).unwrap().unwrap()
    };
    let from_side = |s: f64| {
        let z = corner.z + corner.along_z * s as f32;
        let x = corner.x - 0.5 * corner.dir_x;
        let ray = Ray::new(Vec3::new(x, 0.0, z), Vec3::X * corner.dir_x);
        solid.trace(&ray, 0.0, 9.0).unwrap().unwrap()
    };
    let faces = [
        kind(&from_above(size * 1.01)),
        kind(&from_side(size * 1.01)),
    ];
    for i in 1..120 {
        // It goes from one end of the edge to the other and a bit on.
        let s = size * f64::from(i) / 100.0;
        for (hit, side) in [(from_above(s), 0), (from_side(s), 1)] {
            let p = hit.position.as_dvec3();
            let x = (p.x - f64::from(corner.x)) * f64::from(corner.along_x);
            let z = (p.z - f64::from(corner.z)) * f64::from(corner.along_z);
            let (s, other) = if side == 0 { (x, z) } else { (z, x) };
            assert!(
                (other - depth(s)).abs() < 3e-6,
                "{s}: {other} for {}",
                depth(s)
            );
            if i == 100 {
                continue;
            }
            let expected = if i < 100 { corner.kind } else { faces[side] };
            assert_eq!(kind(&hit), expected, "{s} of {size}");
            if i < 100 && corner.round {
                // The radius, and a normal through the axis of the circle.
                let arm = DVec3::new(size - x, 0.0, size - z);
                assert!((arm.length() - size).abs() < 3e-6, "{}", arm.length());
                let along = DVec3::new(f64::from(corner.along_x), 0.0, f64::from(corner.along_z));
                let turn = (arm * along / size).dot(hit.normal.as_dvec3());
                assert!((turn.abs() - 1.0).abs() < 1e-5, "{turn}");
            } else if i < 100 {
                let n = hit.normal.as_dvec3().abs();
                assert!(n.distance(DVec3::new(1.0, 0.0, 1.0) / SQRT_2) < 1e-6);
            }
        }
    }
    if corner.kind != FaceKind::Shape {
        // The width of the face, from the first and the last place that belong to it.
        let end = |at: &dyn Fn(f64) -> Hit| {
            let (mut on, mut off) = (size * 0.5, size * 1.5);
            for _ in 0..30 {
                let middle = (on + off) / 2.0;
                if kind(&at(middle)) == corner.kind {
                    on = middle;
                } else {
                    off = middle;
                }
            }
            at(on).position.as_dvec3()
        };
        let chord = end(&from_above).distance(end(&from_side));
        // A chamfer is as wide as the chord of a bevel. Close to the end of a bevel, the two
        // surfaces are hardly apart.
        let error = if corner.round { 2e-3 * size } else { 1e-6 };
        assert!((chord - SQRT_2 * size).abs() < error, "{chord}");
    }
}

#[test]
fn edges_have_the_size_that_was_asked_for() {
    for (size, round) in [(0.25, false), (0.25, true), (0.02, false), (0.02, true)] {
        let (edge, kind) = if round {
            (Edge::Bevel(size), FaceKind::Bevel)
        } else {
            (Edge::Chamfer(size), FaceKind::Chamfer)
        };
        let mut parts = Parts::new();
        let plate = parts.cuboid("plate", Vec3::new(4.0, 4.0, 1.0)).unwrap();
        let post = parts.cuboid("post", Vec3::new(1.0, 1.0, 3.0)).unwrap();
        let slab = parts.cuboid("slab", Vec3::new(1.0, 4.0, 4.0)).unwrap();
        let union = parts.union_with_edge("union", plate, post, edge).unwrap();
        let hole = parts
            .difference_with_edge("hole", plate, post, edge)
            .unwrap();
        let both = parts
            .intersection_with_edge("both", plate, slab, edge)
            .unwrap();
        let block = parts
            .cuboid_with_edge("block", Vec3::new(1.0, 4.0, 1.0), edge)
            .unwrap();
        for (part, along_x, along_z, dir_x, kind) in [
            (union, 1.0, 1.0, -1.0, kind),
            (hole, 1.0, -1.0, 1.0, kind),
            (both, -1.0, -1.0, -1.0, kind),
            (block, -1.0, -1.0, -1.0, FaceKind::Shape),
        ] {
            let corner = Corner {
                part,
                x: 0.5,
                z: 0.5,
                along_x,
                along_z,
                dir_x,
                size,
                round,
                kind,
            };
            measure(&parts, &corner);
        }
    }
}

#[test]
fn a_round_box_has_balls_for_corners_and_a_chamfered_one_has_points() {
    let size = Vec3::new(1.0, 1.5, 2.0);
    let mut parts = Parts::new();
    let round = parts
        .cuboid_with_edge("round", size, Edge::Bevel(0.2))
        .unwrap();
    let flat = parts
        .cuboid_with_edge("flat", size, Edge::Chamfer(0.2))
        .unwrap();
    let mut random = Random(5);
    for _ in 0..200 {
        let signs = Vec3::from_array([0; 3].map(|_| [-1.0, 1.0][random.next() as usize % 2]));
        let out = random.direction().abs().max(Vec3::splat(0.01)).normalize() * signs;
        let center = (size * 0.5 - Vec3::splat(0.2)) * signs;
        let hit = parts.solid(round).unwrap();
        let hit = hit.trace(&Ray::new(center + out * 2.0, -out), 0.0, 4.0);
        let hit = hit.unwrap().unwrap();
        assert!((hit.t - 1.8).abs() < 1e-6, "{hit:?}");
        assert!(hit.normal.distance(out) < 1e-5, "{hit:?}");
    }
    // The three slanted faces of a corner meet half of the width below each of its faces.
    let dir = Vec3::splat(-1.0).normalize();
    let hit = parts.solid(flat).unwrap();
    let hit = hit.trace(&Ray::new(size * 0.5 - dir * 2.0, dir), 0.0, 4.0);
    let tip = hit.unwrap().unwrap().position;
    assert!(tip.distance(size * 0.5 - Vec3::splat(0.1)) < 1e-6, "{tip}");
}

/// With this many, exact lengths would give the volumes of the tests to 0.5 %, and those of the
/// edges to 0.2 %.
const COLUMNS: u32 = 79;

/// The lengths of the solids on the same rays along Z, times the area for which each ray stands.
fn volumes<const K: usize>(parts: &Parts, ids: [PartId; K], half: f32, columns: u32) -> [f64; K] {
    let width = 2.0 * half / columns as f32;
    let middle = |i: u32| (i as f32 + 0.5) * width - half;
    let length = |id: PartId, i: u32| {
        let origin = Vec3::new(middle(i % columns), middle(i / columns), -half);
        let ray = Ray::new(origin, Vec3::Z);
        let solid = parts.solid(id).unwrap();
        let (mut from, mut entered, mut length) = (0.0, None, 0.0);
        while let Some(hit) = solid.trace(&ray, from, 2.0 * half).unwrap() {
            entered = match entered {
                None => Some(hit.t),
                Some(near) => {
                    length += f64::from(hit.t - near);
                    None
                }
            };
            from = hit.t + 1e-6;
        }
        assert_eq!(entered, None, "the cube holds the whole solid");
        length
    };
    ids.map(|id| {
        // The order of the sum does not depend on the threads.
        let all: Vec<f64> = (0..columns * columns)
            .into_par_iter()
            .map(|i| length(id, i))
            .collect();
        all.iter().sum::<f64>() * f64::from(width) * f64::from(width)
    })
}

/// Bounds of the volume from the clearance alone.
fn volume_bounds(solid: &Solid, center: Vec3, half: f32, levels: u32) -> (f64, f64) {
    let field = solid.field(center).unwrap();
    let side = 2.0 * f64::from(half);
    let volume = side * side * side;
    // 1.7321 is more than the square root of three.
    if field.clearance() > half * 1.7321 {
        let inside = if field.value < 0.0 { volume } else { 0.0 };
        return (inside, inside);
    }
    if levels == 0 {
        return (0.0, volume);
    }
    let quarter = half * 0.5;
    (0..8).fold((0.0, 0.0), |sum, corner: u32| {
        let side = |bit: u32| quarter * (((corner >> bit) & 1) as f32 * 2.0 - 1.0);
        let center = center + Vec3::new(side(0), side(1), side(2));
        let (least, most) = volume_bounds(solid, center, quarter, levels - 1);
        (sum.0 + least, sum.1 + most)
    })
}

#[test]
fn volumes_of_shapes_match_their_formulas() {
    let mut parts = Parts::new();
    let size = Vec3::new(1.0, 1.5, 1.25);
    let (a, b, c) = (1.0, 1.5, 1.25);
    let (w, r, h) = (f64::from(0.26_f32), 0.3125_f64, 1.5_f64);
    let chamfered = parts.cuboid_with_edge("chamfered", size, Edge::Chamfer(0.26));
    let round = parts.cuboid_with_edge("round", size, Edge::Bevel(0.3125));
    let ends = Vec3::new(0.25, 0.5, 0.375);
    let length = 2.0 * ends.as_dvec3().length();
    // Around the box without its border: plates, quarters of cylinders and eighths of balls.
    let (x, y, z) = (a - 2.0 * r, b - 2.0 * r, c - 2.0 * r);
    let shells = x * y * z + 2.0 * r * (x * y + y * z + z * x);
    let ball = 4.0 / 3.0 * PI * (r * r * r);
    let solids = [
        (
            chamfered,
            a * b * c - 2.0 * w * w * (a + b + c) + 6.0 * (w * w * w),
        ),
        (round, shells + PI * r * r * (x + y + z) + ball),
        (parts.cylinder("cylinder", 0.3125, 1.5), PI * r * r * h),
        (
            parts.capsule("capsule", -ends, ends, 0.3125),
            PI * r * r * length + ball,
        ),
        (
            parts.torus("torus", 0.5, 0.3125),
            2.0 * PI * PI * 0.5 * r * r,
        ),
    ];
    for (i, (part, volume)) in solids.into_iter().enumerate() {
        let part = part.unwrap();
        // The columns of an even number end at the faces of the boxes.
        let columns = COLUMNS + u32::from(i < 2);
        let [rays] = volumes(&parts, [part], 1.0, columns);
        assert!((rays / volume - 1.0).abs() < 6e-3, "{rays} for {volume}");
        let solid = parts.solid(part).unwrap();
        let (least, most) = volume_bounds(&solid, Vec3::ZERO, 1.0, 5);
        assert!(
            least < volume && volume < most,
            "{least} to {most} for {volume}"
        );
        assert!(most - least < volume, "{least} to {most}");
    }
}

#[test]
fn volumes_of_edges_match_their_formulas() {
    let mut parts = Parts::new();
    let plate = parts.cuboid("plate", Vec3::new(8.0, 8.0, 0.75)).unwrap();
    let post = parts.cylinder("post", 0.5, 1.75).unwrap();
    let size = 0.25_f64;
    let radius = 0.5_f64;
    // The area between the faces and the edge, and how far its middle is from either face.
    let triangle = (size * size / 2.0, size / 3.0);
    let (square, quarter) = (size * size, PI / 4.0 * size * size);
    let area = square - quarter;
    let middle = size - 4.0 * size / (3.0 * PI);
    let round = (area, (square * size / 2.0 - quarter * middle) / area);
    for (edge, (area, middle)) in [(Edge::Chamfer(0.25), triangle), (Edge::Bevel(0.25), round)] {
        // Two rings around the post. They lie outside of it unless the post itself is cut.
        let outside = 4.0 * PI * area * (radius + middle);
        let inside = 4.0 * PI * area * (radius - middle);
        let hard = [
            parts.union("union", plate, post).unwrap(),
            parts.difference("difference", plate, post).unwrap(),
            parts.intersection("intersection", plate, post).unwrap(),
        ];
        let soft = [
            parts.union_with_edge("union", plate, post, edge).unwrap(),
            parts
                .difference_with_edge("difference", plate, post, edge)
                .unwrap(),
            parts
                .intersection_with_edge("intersection", plate, post, edge)
                .unwrap(),
        ];
        for (i, change) in [outside, -outside, -inside].into_iter().enumerate() {
            let [without, with] = volumes(&parts, [hard[i], soft[i]], 1.0, COLUMNS);
            let measured = with - without;
            assert!(
                (measured / change - 1.0).abs() < 4e-3,
                "{measured} for {change} in boolean {i} with {edge:?}"
            );
        }
    }
}

/// The distance, the normal and the name of the part that a ray has to meet.
fn expect(solid: &Solid, origin: Vec3, dir: Vec3, hit: Option<(f64, Vec3)>) {
    let ray = Ray::new(origin, dir);
    let found = solid.trace(&ray, 0.0, 99.0).unwrap();
    match (found, hit) {
        (None, None) => {}
        (Some(found), Some((t, normal))) => {
            assert!(
                (f64::from(found.t) - t).abs() <= tolerance(t),
                "{ray:?}: {found:?}"
            );
            assert!(found.normal.distance(normal) < 1e-6, "{ray:?}: {found:?}");
        }
        (found, hit) => panic!("{ray:?}: {found:?} for {hit:?}"),
    }
}

#[test]
fn rays_along_axes_meet_shapes_where_their_formulas_say() {
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let mut parts = Parts::new();
    let cylinder = parts.cylinder("cylinder", 0.5, 2.0).unwrap();
    let solid = parts.solid(cylinder).unwrap();
    expect(&solid, 4.0 * x, -x, Some((3.5, x)));
    expect(&solid, -4.0 * y, y, Some((3.5, -y)));
    expect(&solid, 4.0 * z, -z, Some((3.0, z)));
    expect(&solid, Vec3::ZERO, z, Some((1.0, z)));
    expect(&solid, Vec3::ZERO, y, Some((0.5, y)));
    expect(
        &solid,
        Vec3::new(0.3, 4.0, 0.9),
        -y,
        Some((3.6, Vec3::new(0.6, 0.8, 0.0))),
    );
    // Along the side, along an end, and past each of them by one number.
    let below = |x: f32| f32::from_bits(x.to_bits() - 1);
    let above = |x: f32| f32::from_bits(x.to_bits() + 1);
    expect(&solid, 0.5 * x + 4.0 * z, -z, None);
    expect(&solid, Vec3::new(0.3, 0.375, 4.0), -z, Some((3.0, z)));
    expect(&solid, below(0.5) * x + 4.0 * z, -z, Some((3.0, z)));
    expect(&solid, above(0.5) * x + 4.0 * z, -z, None);
    expect(&solid, 4.0 * x + z, -x, None);
    expect(&solid, 4.0 * x + below(1.0) * z, -x, Some((3.5, x)));
    expect(&solid, 4.0 * x + above(1.0) * z, -x, None);
    expect(&solid, 0.5 * x + 4.0 * y, -y, None);

    let torus = parts.torus("torus", 1.0, 0.25).unwrap();
    let solid = parts.solid(torus).unwrap();
    expect(&solid, 4.0 * x, -x, Some((2.75, x)));
    // From the hole, and through it.
    expect(&solid, Vec3::ZERO, y, Some((0.75, -y)));
    expect(&solid, 4.0 * z, -z, None);
    expect(&solid, x + 4.0 * z, -z, Some((3.75, z)));
    expect(&solid, x, x, Some((0.25, x)));
    expect(&solid, 0.25 * z + 4.0 * x, -x, None);
    expect(&solid, 0.75 * x + 4.0 * z, -z, None);
    expect(&solid, 1.25 * x + 4.0 * y, -y, None);

    let capsule = parts.capsule("capsule", -z, 2.0 * z, 0.5).unwrap();
    let solid = parts.solid(capsule).unwrap();
    expect(&solid, 5.0 * z, -z, Some((2.5, z)));
    expect(&solid, -5.0 * z, z, Some((3.5, -z)));
    expect(&solid, 4.0 * x + z, -x, Some((3.5, x)));
    expect(&solid, 0.5 * x + 4.0 * z, -z, None);
    expect(&solid, z, z, Some((1.5, z)));

    for edge in [Edge::Chamfer(0.25), Edge::Bevel(0.25)] {
        let block = parts
            .cuboid_with_edge("block", Vec3::new(2.0, 3.0, 4.0), edge)
            .unwrap();
        let solid = parts.solid(block).unwrap();
        expect(&solid, 4.0 * x, -x, Some((3.0, x)));
        expect(&solid, Vec3::new(0.5, 4.0, 1.5), -y, Some((2.5, y)));
        expect(&solid, Vec3::ZERO, -z, Some((2.0, -z)));
        // Along a face, and past an edge that is gone.
        expect(&solid, x + 4.0 * z, -z, None);
        expect(&solid, Vec3::new(0.95, 1.45, 4.0), -z, None);
    }
}

#[test]
fn the_shape_of_a_cut_or_a_filling_is_the_same_as_the_part() {
    let mut random = Random(6);
    for case in 0..KINDS * 4 {
        let mut parts = Parts::new();
        let (part, _) = if case < KINDS * 2 {
            shape(&mut parts, &mut random, case % KINDS)
        } else {
            tangle(&mut parts, &mut random, Vec3::ZERO, 2)
        };
        // The same place by two ways.
        let there = Vec3::new(1.5, -0.25, 0.375);
        let once = parts.moved("once", part, there).unwrap();
        let halfway = parts.moved("halfway", part, there * 0.5).unwrap();
        let twice = parts.moved("twice", halfway, there * 0.5).unwrap();
        let nothing = parts.difference("nothing", once, twice).unwrap();
        let block = parts.cuboid("block", Vec3::splat(12.0)).unwrap();
        let hollow = parts.difference("hollow", block, once).unwrap();
        let filled = parts.union("filled", hollow, twice).unwrap();
        for i in 0..60 {
            let origin = there + random.vector(1.5);
            let dir = if i % 4 == 0 {
                Vec3::AXES[i / 4 % 3]
            } else {
                random.direction()
            };
            let ray = Ray { origin, dir };
            let hit = parts.solid(nothing).unwrap().trace(&ray, 0.0, 9.0);
            assert_eq!(hit.unwrap().map(|hit| hit.t), None, "{case}: {ray:?}");
            let hit = parts.solid(filled).unwrap().trace(&ray, 0.0, 99.0);
            let hit = hit.unwrap().unwrap();
            // Only the outside of the block is left.
            assert_eq!(hit.surface_id, 1, "{case}: {ray:?} {hit:?}");
        }
    }
}

#[test]
fn edges_leave_no_film_in_a_bore_and_no_seam_under_a_boss() {
    let mut parts = Parts::new();
    let plate = parts.cuboid("plate", Vec3::new(4.0, 4.0, 0.5)).unwrap();
    // The cutter ends in the faces of the plate.
    let drill = parts.cylinder("drill", 0.5, 0.5).unwrap();
    let boss = parts.cylinder("boss", 0.5, 0.5).unwrap();
    let boss = parts.moved("boss", boss, Vec3::Z * 0.5).unwrap();
    for edge in [Edge::Chamfer(0.125), Edge::Bevel(0.125)] {
        let bore = parts
            .difference_with_edge("bore", plate, drill, edge)
            .unwrap();
        let knob = parts.union_with_edge("knob", plate, boss, edge).unwrap();
        let (bore, knob) = (parts.solid(bore).unwrap(), parts.solid(knob).unwrap());
        for i in 0..200 {
            let angle = i as f32 * 0.7;
            let (sin, cos) = (portable::sin(angle), portable::cos(angle));
            let p = Vec3::new(cos, sin, 0.0) * (i as f32 * 0.0024);
            for (from, dir) in [
                (p + Vec3::Z * 2.0, Vec3::NEG_Z),
                (p - Vec3::Z * 2.0, Vec3::Z),
                (p, Vec3::new(sin * 0.05, cos * 0.05, 1.0).normalize()),
            ] {
                let hit = bore.trace(&Ray::new(from, dir), 0.0, 9.0).unwrap();
                let wall = (from + dir * (0.25 - from.z) / dir.z).truncate().length() > 0.5;
                assert!(hit.is_none() || wall, "{from} {dir}: {hit:?}");
            }
            // From inside of the plate up to the top of the boss.
            for dir in [Vec3::Z, Vec3::new(sin * 0.02, cos * 0.02, 1.0).normalize()] {
                let from = p * 0.9 - Vec3::Z * 0.1;
                let hit = knob.trace(&Ray::new(from, dir), 0.0, 9.0).unwrap();
                let top = hit.unwrap().position.z;
                assert!((top - 0.75).abs() < 1e-6, "{from} {dir}: {top}");
            }
        }
        // Along the common face of plate and boss, both sides are filled up to the edge.
        let hit = knob.trace(&Ray::new(Vec3::Z * 0.25, Vec3::X), 0.0, 9.0);
        let hit = hit.unwrap().unwrap();
        assert!((hit.t - 0.625).abs() < 1e-5, "{hit:?}");
    }
}

#[test]
fn an_edge_next_to_hard_parts_does_not_move_them() {
    let mut parts = Parts::new();
    let plate = parts.cuboid("plate", Vec3::new(4.0, 4.0, 0.5)).unwrap();
    let post = parts.sphere("post", 0.5).unwrap();
    let hard = parts.union("hard", plate, post).unwrap();
    let edge = Edge::Bevel(0.125);
    let soft = parts.union_with_edge("soft", plate, post, edge).unwrap();
    let (hard, soft) = (parts.solid(hard).unwrap(), parts.solid(soft).unwrap());
    let mut random = Random(8);
    let (mut same, mut others) = (0, 0);
    for _ in 0..2000 {
        let origin = random.direction() * 3.0;
        let target = random.vector(1.0);
        let ray = Ray::new(origin, (target - origin).normalize());
        let hits = [hard, soft].map(|solid| solid.trace(&ray, 0.0, 9.0).unwrap());
        let Some(soft) = hits[1] else {
            assert!(hits[0].is_none(), "{ray:?}");
            continue;
        };
        if soft.surface_id == 3 {
            others += 1;
            let later = hits[0].map_or(f32::INFINITY, |hit| hit.t);
            assert!(soft.t <= later, "{ray:?}");
        } else {
            same += 1;
            let hard = hits[0].unwrap();
            let bits = |hit: Hit| {
                let [x, y, z] = hit.normal.to_array();
                ([hit.t, x, y, z].map(f32::to_bits), hit.surface_id)
            };
            assert_eq!(bits(soft), bits(hard), "{ray:?}");
        }
    }
    assert!(same > 1000 && others > 50, "{same} {others}");
}

#[test]
fn ranges_side_by_side_lose_no_crossing() {
    let mut random = Random(9);
    let mut found = 0;
    for case in 0..24 {
        let mut parts = Parts::new();
        let (part, _) = tangle(&mut parts, &mut random, Vec3::ZERO, 1 + case % 5);
        let solid = parts.solid(part).unwrap();
        for _ in 0..40 {
            let ray = aimed(&mut random, Vec3::ZERO);
            let Some(whole) = solid.trace(&ray, 0.0, 9.0).unwrap() else {
                continue;
            };
            found += 1;
            let cuts = [whole.t, random.range(0.0, 9.0), random.range(0.0, whole.t)];
            for cut in cuts {
                let first = solid.trace(&ray, 0.0, cut).unwrap();
                let hit = first.or_else(|| solid.trace(&ray, cut, 9.0).unwrap());
                let hit = hit.unwrap_or_else(|| panic!("{ray:?}: lost at {cut}"));
                assert!((hit.t - whole.t).abs() <= 1e-6, "{ray:?}: {cut} {hit:?}");
                assert_eq!(hit.surface_id, whole.surface_id, "{ray:?}: {cut}");
            }
        }
    }
    assert!(found > 300, "{found}");
}

#[test]
fn the_order_of_two_parts_hides_no_crossing_at_a_bevel() {
    // At x = 1/2, the bevel of the two smaller boxes has a value far below the distance to the
    // sides of their box, so that distance tells nothing about it.
    let mut parts = Parts::new();
    let a = parts.cuboid("a", Vec3::splat(2.25)).unwrap();
    let [left, right] = [(); 2].map(|()| parts.cuboid("half", Vec3::splat(2.0)).unwrap());
    let b = parts
        .union_with_edge("b", left, right, Edge::Bevel(0.125))
        .unwrap();
    let c = parts.cuboid("c", Vec3::new(2.0, 2.0, 0.25)).unwrap();
    for (first, second) in [(a, b), (b, a)] {
        let both = parts.union("both", first, second).unwrap();
        let rest = parts
            .difference_with_edge("rest", both, c, Edge::Chamfer(1.0))
            .unwrap();
        let solid = parts.solid(rest).unwrap();
        // The value of the bevel is 1/8 - √2 (1/8 + 1/2), and the chamfer ends where that is 1
        // below the distance to the small box, z - 1/8.
        let z = 1.25 - 0.625 * SQRT_2;
        let normal = Vec3::new(2.0_f32.sqrt(), 0.0, -1.0).normalize();
        expect(&solid, 0.5 * Vec3::X, Vec3::Z, Some((z, normal)));
        let inside = solid.field(Vec3::new(0.5, 0.0, 0.45)).unwrap();
        let value = (z - 0.45) / 2.0;
        assert!((f64::from(inside.value) - value).abs() < 1e-6, "{inside:?}");
    }
}

#[test]
fn a_long_capsule_has_exact_ends_in_both_orders() {
    let bits = |hit: Option<Hit>| {
        hit.map(|hit| {
            let all = [hit.position, hit.normal].map(|v| v.to_array().map(f32::to_bits));
            (hit.t.to_bits(), all)
        })
    };
    // The end differs from zero by less than the difference of the ends can tell in `f64`. The
    // ray goes through the ball there, in a chord of 5 µm.
    let small = 1.0 / (1_u64 << 35) as f32;
    let (far, near) = (Vec3::X * 1e6, Vec3::X * -small);
    let mut parts = Parts::new();
    let capsules = [(far, near), (near, far)]
        .map(|(a, b)| parts.capsule("capsule", a, b, 0.125).unwrap())
        .map(|part| parts.solid(part).unwrap());
    let ray = Ray::new(Vec3::new(-0.125, -0.5, 0.0), Vec3::Y);
    let depth = f64::from(small);
    let half = (depth * (0.25 - depth)).sqrt();
    for solid in capsules {
        let hit = solid.trace(&ray, 0.0, 9.0).unwrap().unwrap();
        assert!((f64::from(hit.t) - (0.5 - half)).abs() < 1e-7, "{hit:?}");
    }

    // No order of the ends changes a bit, for axes of any length and direction.
    let mut random = Random(12);
    let mut hits = 0;
    for case in 0..60 {
        let mut parts = Parts::new();
        let (a, b) = (random.vector(1.0), random.vector([1.0, 1e3, 1e6][case % 3]));
        let radius = random.range(0.05, 0.5);
        let [one, other] =
            [(a, b), (b, a)].map(|(a, b)| parts.capsule("capsule", a, b, radius).unwrap());
        let (one, other) = (parts.solid(one).unwrap(), parts.solid(other).unwrap());
        for i in 0..40 {
            let ray = aimed(&mut random, if i % 2 == 0 { a } else { b });
            let found = [one, other].map(|solid| solid.trace(&ray, 0.0, 9.0).unwrap());
            assert_eq!(bits(found[0]), bits(found[1]), "{ray:?}");
            hits += u32::from(found[0].is_some());
            let fields = [one, other].map(|solid| solid.field(ray.origin).unwrap());
            assert_eq!(fields[0], fields[1], "{ray:?}");
        }
    }
    assert!(hits > 500, "{hits}");
}

#[test]
fn a_chord_just_below_a_side_counts() {
    // The depth is far below the numbers that a ray can have, but the chord is not.
    let tiny = |digits: u32| 1.0 / (1_u128 << digits) as f32;
    let mut parts = Parts::new();
    let size = Vec3::splat(2.0);
    let shapes = [
        parts.cylinder("cylinder", 1.0, 2.0).unwrap(),
        parts.capsule("capsule", Vec3::NEG_Z, Vec3::Z, 1.0).unwrap(),
        parts.torus("torus", 0.75, 0.25).unwrap(),
        parts.sphere("ball", 1.0).unwrap(),
    ];
    for part in shapes {
        for (depth, steps) in [
            (tiny(66), vec![tiny(60) + tiny(66), -tiny(60)]),
            (tiny(50), vec![tiny(50)]),
            (0.0, vec![tiny(60), -tiny(60)]),
            (-tiny(66), vec![-tiny(60) - tiny(66), tiny(60)]),
        ] {
            let part = steps.iter().fold(part, |part, &step| {
                parts.moved("moved", part, Vec3::Y * step).unwrap()
            });
            let solid = parts.solid(part).unwrap();
            let ray = Ray::new(Vec3::new(-1.0, 1.0, 0.0), Vec3::X);
            let hit = solid.trace(&ray, 0.0, 9.0).unwrap();
            assert_eq!(hit.is_some(), depth > 0.0, "{depth}: {hit:?}");
            if let Some(hit) = hit {
                let half = f64::from(depth * 2.0).sqrt();
                let first = 1.0 - half;
                assert!(
                    (f64::from(hit.t) - first).abs() <= tolerance(1.0),
                    "{hit:?}"
                );
            }
        }
    }

    // A flat side has no chord: the ray is inside for the whole length, or not at all.
    for edge in [None, Some(Edge::Chamfer(0.25)), Some(Edge::Bevel(0.25))] {
        let part = match edge {
            None => parts.cuboid("box", size).unwrap(),
            Some(edge) => parts.cuboid_with_edge("box", size, edge).unwrap(),
        };
        for depth in [tiny(66), 0.0, -tiny(66)] {
            let back = parts.moved("there", part, Vec3::Y * (depth + tiny(60)));
            let part = parts.moved("back", back.unwrap(), Vec3::Y * -tiny(60));
            let solid = parts.solid(part.unwrap()).unwrap();
            let hit = (depth > 0.0).then_some((2.0, Vec3::NEG_X));
            let corner = f64::from(edge.map_or(0.0, |_| 0.25_f32));
            let ray = Ray::new(Vec3::new(-3.0, 1.0, 0.0), Vec3::X);
            let found = solid.trace(&ray, 0.0, 9.0).unwrap();
            assert_eq!(
                found.is_some(),
                hit.is_some(),
                "{edge:?} {depth}: {found:?}"
            );
            if let Some(found) = found {
                let late = f64::from(found.t) - 2.0;
                assert!((late - corner).abs() < 1e-6, "{edge:?}: {found:?}");
            }
        }
    }
}

#[test]
fn a_ray_in_a_slanted_face_is_inside_if_both_sides_are_filled() {
    let mut parts = Parts::new();
    let edge = Edge::Chamfer(0.5);
    let block = parts
        .cuboid_with_edge("block", Vec3::splat(2.0), edge)
        .unwrap();
    let other = parts
        .moved("other", block, Vec3::new(1.5, 1.5, 0.0))
        .unwrap();
    let ray = Ray::new(
        Vec3::new(0.0, 1.5, 0.0),
        Vec3::new(1.0, -1.0, 0.0).normalize(),
    );
    for (a, b) in [(block, other), (other, block)] {
        let all = parts.union("all", a, b).unwrap();
        let solid = parts.solid(all).unwrap();
        let hit = solid.trace(&ray, 0.0, 9.0).unwrap().unwrap();
        assert!((f64::from(hit.t) - 0.5 * SQRT_2).abs() < 1e-7, "{hit:?}");
        // And out again, where the face ends.
        let hit = solid.trace(&ray, 1.0, 9.0).unwrap().unwrap();
        assert!((f64::from(hit.t) - SQRT_2).abs() < 1e-6, "{hit:?}");
    }
    for part in [block, other] {
        let solid = parts.solid(part).unwrap();
        assert!(solid.trace(&ray, 0.0, 9.0).unwrap().is_none());
    }
}

#[test]
fn a_ray_that_touches_a_block_on_a_short_piece_stays_outside() {
    let mut parts = Parts::new();
    let block = parts
        .cuboid_with_edge("block", Vec3::splat(2.0), Edge::Chamfer(0.5))
        .unwrap();
    let diagonals = [
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(-1.0, -1.0, 0.0),
    ];
    // The ray is in the plane of a face and goes through a corner of it, or past that by less
    // than a picometer.
    for exponent in 20..=45 {
        let off = (0..exponent).fold(1.0_f32, |x, _| x * 0.5);
        for (offset, axis) in [
            (off, 0),
            (-off, 0),
            (off, 1),
            (-off, 1),
            (off, 2),
            (-off, 2),
        ] {
            let part = parts.moved("moved", block, Vec3::AXES[axis] * offset);
            let solid = parts.solid(part.unwrap()).unwrap();
            for dir in diagonals {
                // The sum or the difference of both coordinates is 1.
                let middle = Vec3::new(dir.y, -dir.x, 0.0) * 0.5;
                for z in [-1.0, 1.0] {
                    let (origin, dir) = (middle - dir * 0.5 + Vec3::Z * z, dir.normalize());
                    // The block moves across the plane, into the ray or away from it.
                    let meets = axis == 2 && offset * z > 0.0;
                    let hit = solid.trace(&Ray::new(origin, dir), 0.0, 9.0).unwrap();
                    assert!(
                        hit.is_none() || meets,
                        "{offset:e} {axis} {origin} {dir}: {hit:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn round_parts_that_touch_along_a_line_leave_a_gap_next_to_it() {
    let v = Vec3::new;
    let mut parts = Parts::new();
    let mut post = |radius: f32, x: f32| {
        let post = parts.cylinder("post", radius, 2.0).unwrap();
        parts.moved("moved", post, Vec3::X * x).unwrap()
    };
    let (left, right, small) = (post(1.0, -1.0), post(1.0, 1.0), post(0.5, 0.5));
    let wall = parts.cuboid("wall", v(2.0, 4.0, 2.0)).unwrap();
    let wall = parts.moved("wall", wall, -Vec3::X).unwrap();
    let block = parts.cuboid("block", v(4.0, 4.0, 2.0)).unwrap();
    let side = parts.cuboid("side", v(1.0, 1.0, 2.0)).unwrap();
    let above = parts.moved("above", side, 0.5 * Vec3::Y).unwrap();
    let below = parts.moved("below", side, -0.5 * Vec3::Y).unwrap();
    let bore = parts.difference("bore", block, right).unwrap();
    let ray = Ray::new(-2.0 * Vec3::Z, Vec3::Z);
    let all = |parts: &mut Parts, of: &[PartId]| {
        let first = of[0];
        let all = of[1..].iter();
        all.fold(first, |a, &b| parts.union("all", a, b).unwrap())
    };
    for (of, filled) in [
        (vec![left], false),
        (vec![right], false),
        (vec![wall], false),
        (vec![bore], false),
        // Two cylinders, or one and a wall, touch only in the line of the ray.
        (vec![left, right], false),
        (vec![wall, right], false),
        (vec![small, left], false),
        // A cylinder in a bore of the same size fills it, but a smaller one does not.
        (vec![bore, right], true),
        (vec![bore, small], false),
        // Something that fills the gap on one side is not enough.
        (vec![left, right, above], false),
        (vec![left, right, below], false),
        (vec![left, right, above, below], true),
        (vec![bore, small, above], false),
        (vec![bore, small, above, below], true),
    ] {
        for turned in [false, true] {
            let mut of = of.clone();
            if turned {
                of.reverse();
            }
            let part = all(&mut parts, &of);
            let solid = parts.solid(part).unwrap();
            let hit = solid.trace(&ray, 0.0, 9.0).unwrap().map(|hit| hit.t);
            assert_eq!(hit, filled.then_some(1.0), "{of:?}");
        }
    }
}

/// Shapes whose faces go through the points of a grid, straight or at 45°.
fn grid_shape(parts: &mut Parts, random: &mut Random) -> Made {
    let mut steps = |most: u64| (1 + random.next() % most) as f32 * 0.5;
    let size = Vec3::new(steps(4), steps(4), steps(4));
    let (half, least) = (size.as_dvec3() * 0.5, size.min_element());
    let made = match random.next() % 8 {
        0..=2 => {
            let edge = Edge::Chamfer(least * 0.25);
            let part = parts.cuboid_with_edge("block", size, edge).unwrap();
            (part, Truth::Cuboid(half, Some(edge)))
        }
        3 => {
            let edge = Edge::Bevel(least * 0.25);
            let part = parts.cuboid_with_edge("block", size, edge).unwrap();
            (part, Truth::Cuboid(half, Some(edge)))
        }
        4 => {
            let part = parts.cylinder("cylinder", size.x * 0.5, size.z).unwrap();
            (part, Truth::Cylinder(half.x, half.z))
        }
        5 => {
            let axis = Vec3::new(size.x, size.y, 0.0) * 0.5;
            let part = parts.capsule("capsule", -axis, axis, 0.5).unwrap();
            (part, Truth::Capsule(-axis.as_dvec3(), axis.as_dvec3(), 0.5))
        }
        _ => (
            parts.cuboid("box", size).unwrap(),
            Truth::Cuboid(half, None),
        ),
    };
    let offset = [0; 3].map(|_| (random.next() % 9) as f32 * 0.25 - 1.0);
    moved(parts, made, Vec3::from_array(offset))
}

/// Two blocks that share a face, or a chamfer, and the middle of what they share.
fn neighbors(parts: &mut Parts, random: &mut Random) -> (Made, Vec3) {
    let size = Vec3::from_array([0; 3].map(|_| (2 + random.next() % 3) as f32 * 0.5));
    let width = 0.25 * (1 + random.next() % 2) as f32 * size.min_element() * 0.5;
    let edge = Edge::Chamfer(width);
    let part = parts.cuboid_with_edge("block", size, edge).unwrap();
    let i = (random.next() % 3) as usize;
    let mut step = Vec3::ZERO;
    if random.next() % 2 == 0 {
        step[i] = size[i];
    } else {
        // Each of the two faces is moved by less, so that the chamfer between them meets itself.
        let j = (i + 1) % 3;
        step[i] = size[i] - width;
        step[j] = size[j] - width;
        if random.next() % 2 == 0 {
            step[j] = -step[j];
        }
    }
    let one = (part, Truth::Cuboid(size.as_dvec3() * 0.5, Some(edge)));
    let two = (part, Truth::Cuboid(size.as_dvec3() * 0.5, Some(edge)));
    let two = moved(parts, two, step);
    let both = boolean(parts, Op::Union, one, two, None).unwrap();
    (both, step * 0.5)
}

#[test]
fn rays_in_faces_are_inside_where_all_sides_are_filled() {
    const COUNT: usize = 24;
    let counts = (0..240_u32).into_par_iter().map(|case| {
        let mut random = Random(1300 + u64::from(case));
        let mut parts = Parts::new();
        let (mut all, shared) = if case % 2 == 0 {
            neighbors(&mut parts, &mut random)
        } else {
            (grid_shape(&mut parts, &mut random), Vec3::ZERO)
        };
        for _ in 0..case % 5 {
            let next = grid_shape(&mut parts, &mut random);
            let edge = (random.next() % 4 == 0).then_some(Edge::Chamfer(0.25));
            let op = match random.next() % 6 {
                0 => Op::Difference,
                1 if parts.intersection("both", all.0, next.0).is_ok() => Op::Intersection,
                _ => Op::Union,
            };
            all = boolean(&mut parts, op, all, next, edge).unwrap();
        }
        let solid = parts.solid(all.0).unwrap();
        let (mut along, mut filled) = (0, 0);
        for ray in 0..40 {
            let mut steps = |most: u64| (random.next() % (2 * most + 1)) as f32 - most as f32;
            let dir = Vec3::new(steps(1), steps(1), steps(1));
            let origin = Vec3::new(steps(8), steps(8), steps(8)) * 0.25;
            if dir == Vec3::ZERO {
                continue;
            }
            // Every other ray goes through the middle of a shared face.
            let origin = if ray % 2 == 0 {
                shared - dir * (random.next() % 9) as f32 * 0.5
            } else {
                origin
            };
            let ray = Ray::new(origin, dir.normalize());
            let (o, d) = (ray.origin.as_dvec3(), ray.dir.as_dvec3());
            let side = d.any_orthonormal_vector();
            let other = d.cross(side);
            // No face has one of these directions.
            let sides = [(); COUNT].map({
                let mut i = 0.0;
                move |()| {
                    i += 1.0;
                    let angle = (i * 2.0 * PI / COUNT as f64 + 0.07) as f32;
                    let (sin, cos) = (portable::sin(angle), portable::cos(angle));
                    (side * f64::from(cos) + other * f64::from(sin)) * 1e-5
                }
            });
            // Whether all sides are inside at a place, or nothing close to an edge.
            let state = |t: f64| {
                let p = o + d * t;
                let values = sides.map(|side| all.1.value(p + side));
                let clear = values.iter().all(|value| value.abs() > 1e-7);
                clear.then(|| values.iter().all(|&value| value < 0.0))
            };
            let (mut touches, mut inside_it) = (false, false);
            // From one crossing to the next. What is closer to a crossing than this is left out,
            // since a ray leaves a face slowly where it turns into a bevel.
            const NEAR: f64 = 5e-3;
            let next = |from: f64| solid.trace(&ray, from as f32, 9.0).unwrap();
            let mut from = 0.0;
            for _ in 0..8 {
                let hit = next(from);
                let end = hit.map_or(9.0, |hit| f64::from(hit.t));
                let start = state(from + 1e-4);
                // A start in a face is outside. What is inside right behind it is a hit there.
                if end > from + 2e-4 {
                    for i in 0..45 {
                        let t = f64::from(i) * 0.2 + 0.003;
                        if t < from + NEAR || t > end - NEAR {
                            continue;
                        }
                        let inside = state(t);
                        let same = inside.is_none() || start.is_none() || inside == start;
                        assert!(same, "{case}: {ray:?}: changes before {t}, not at {end}");
                        let touch = all.1.value(o + d * t).abs() < 1e-12;
                        touches |= touch;
                        inside_it |= touch && inside == Some(true);
                    }
                    if hit.is_some() && end < 8.9 {
                        let after = state(end + NEAR);
                        let alone = next(end + 1e-6).map_or(9.0, |hit| f64::from(hit.t));
                        let same = after.is_some() && after == start && alone > end + NEAR;
                        assert!(!same, "{case}: {ray:?}: no change at {end}");
                    }
                }
                from = end + NEAR;
                if from > 8.9 {
                    break;
                }
            }
            along += u32::from(touches);
            filled += u32::from(inside_it);
        }
        (along, filled)
    });
    let (along, filled) = counts.reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    assert!(
        along > 500 && filled > 50,
        "{along} along faces, {filled} inside"
    );
}

#[test]
fn a_ray_in_a_face_that_turns_is_inside_if_both_sides_are_filled() {
    for turned in [false, true] {
        let mut parts = Parts::new();
        // The distances to both posts are equal at y = 0. There, the chamfer between them has the
        // value 3/8 and a gradient whose length changes along x. So the second chamfer holds the
        // whole line at z = 1/8, but its normal turns around that.
        let mut post = |y: f32| {
            let post = parts.cylinder("post", 0.75, 2.0).unwrap();
            parts.moved("moved", post, Vec3::Y * y).unwrap()
        };
        let (left, right) = (post(-0.5), post(0.5));
        let (one, other) = if turned { (right, left) } else { (left, right) };
        let one = parts
            .difference_with_edge("one", one, other, Edge::Chamfer(0.75))
            .unwrap();
        let plate = parts.cuboid("plate", Vec3::new(6.0, 6.0, 1.0)).unwrap();
        let plate = parts.moved("plate", plate, -0.5 * Vec3::Z).unwrap();
        let all = parts
            .union_with_edge("all", one, plate, Edge::Chamfer(0.5))
            .unwrap();
        let block = parts.cuboid("block", Vec3::splat(4.0)).unwrap();
        let rest = parts.difference("rest", block, all).unwrap();
        let both = parts.union("both", all, rest).unwrap();
        for dir in [Vec3::X, Vec3::NEG_X] {
            let ray = Ray::new(0.125 * Vec3::Z - dir, dir);
            let hit = |part| parts.solid(part).unwrap().trace(&ray, 0.0, 9.0).unwrap();
            assert!(hit(all).is_none(), "{:?}", hit(all));
            // The sides that the chamfer leaves open are filled, up to the face of the block.
            assert_eq!(hit(both).map(|hit| hit.t), Some(3.0));
        }
    }
}

#[test]
fn a_face_that_turns_opens_a_gap_along_the_ray() {
    let v = Vec3::new;
    for side in [1.0, -1.0] {
        let mut parts = Parts::new();
        // As in the test before, a chamfer holds the line at z = 1/8. Next to it, it fills what is
        // below a slope of 0.5 / sqrt(x² + 1/4).
        let mut post = |y: f32| {
            let post = parts.cylinder("post", 0.75, 2.0).unwrap();
            parts.moved("moved", post, Vec3::Y * y).unwrap()
        };
        let (one, other) = (post(-0.5 * side), post(0.5 * side));
        let one = parts
            .difference_with_edge("one", one, other, Edge::Chamfer(0.75))
            .unwrap();
        let plate = parts.cuboid("plate", v(6.0, 6.0, 1.0)).unwrap();
        let plate = parts.moved("plate", plate, -0.5 * Vec3::Z).unwrap();
        let strip = parts
            .union_with_edge("strip", one, plate, Edge::Chamfer(0.5))
            .unwrap();
        // The rod touches the line and fills what is above a slope of 3/4. The block fills the
        // other side of the line.
        let center = |x: f32| v(x, 0.375 * side, 0.625);
        let rod = parts
            .capsule("rod", center(-4.0), center(4.0), 0.625)
            .unwrap();
        let block = parts.cuboid("block", v(8.0, 3.0, 8.0)).unwrap();
        let block = parts.moved("block", block, -1.5 * side * Vec3::Y).unwrap();
        let all = parts.union("all", strip, rod).unwrap();
        let all = parts.union("all", block, all).unwrap();
        let solid = parts.solid(all).unwrap();
        // So there is a gap where the chamfer is steeper than the rod, up to these places.
        let gap = 7.0_f32.sqrt() / 6.0;
        // The chamfer ends here.
        let end = (1.125_f32 * 1.125 - 0.25).sqrt();
        for dir in [Vec3::X, Vec3::NEG_X] {
            for (from, length, to) in [
                (-0.75, 9.0, Some(-gap)),
                // No surface starts or ends in this range, and its middle is inside.
                (-0.5, 0.1, Some(-gap)),
                (-0.5, 0.05, None),
                // Here, the middle is outside.
                (-0.45, 0.1, Some(-gap)),
                (-0.4, 9.0, Some(gap)),
                (0.0, 0.4, None),
                (0.5, 9.0, Some(end)),
            ] {
                let ray = Ray::new(0.125 * Vec3::Z + dir * from, dir);
                let hit = solid.trace(&ray, 0.0, length).unwrap().map(|hit| hit.t);
                let expected = to.map(|to| to - from);
                let close = match (hit, expected) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-6,
                    (a, b) => a == b,
                };
                assert!(close, "{side} {dir} {from}: {hit:?}, not {expected:?}");
            }
        }
    }
}

#[test]
fn a_gap_in_a_slanted_face_counts() {
    let mut parts = Parts::new();
    let mut block = |min: Vec3, max: Vec3, edge: Option<Edge>| {
        let size = max - min;
        let part = match edge {
            None => parts.cuboid("block", size),
            Some(edge) => parts.cuboid_with_edge("block", size, edge),
        };
        let center = 0.5 * (min + max);
        parts.moved("moved", part.unwrap(), center).unwrap()
    };
    let v = Vec3::new;
    let floor = block(v(-5.0, -1.0, -1.0), v(5.0, 1.0, 0.0), None);
    let wall = block(v(-5.0, -1.0, -1.0), v(5.0, 0.0, 1.0), None);
    // The slot takes the floor away from the chamfer on a short piece of it.
    let slot = block(v(0.125, -2.0, -2.0), v(0.375, 2.0, 2.0), None);
    // This fills the other side of the chamfer.
    let edge = Edge::Chamfer(0.125);
    let other = block(v(-5.0, 0.0, 0.0), v(5.0, 1.0, 1.0), Some(edge));
    let floor = parts.difference("floor", floor, slot).unwrap();
    let all = parts.union_with_edge("all", floor, wall, edge).unwrap();
    let both = parts.union("both", all, other).unwrap();
    let solid = parts.solid(both).unwrap();
    let ray = Ray::new(v(0.0, 0.0625, 0.0625), Vec3::X);
    let hits = [0.0, 0.25, 0.5].map(|from| {
        let hit = solid.trace(&ray, from, 9.0).unwrap().unwrap();
        hit.t
    });
    assert_eq!(hits, [0.1875, 0.3125, 4.9375]);
}

#[test]
fn the_error_of_a_bevel_holds_the_errors_of_its_two_parts() {
    // Every move adds to the error of a part.
    let mut parts = Parts::new();
    let mut far = |offset: Vec3| {
        let part = parts.cuboid("box", Vec3::splat(2.0)).unwrap();
        (0..60).fold(part, |part, i| {
            let offset = if i % 2 == 0 { offset } else { -offset };
            parts.moved("moved", part, offset).unwrap()
        })
    };
    let (a, b) = (far(Vec3::X), far(Vec3::Y));
    // Halfway between the two faces, F follows both of them with a slope of 1/√2 each.
    let p = Vec3::new(1.0625, 1.0625, 0.0);
    for (kind, sum) in [(Edge::Bevel(0.25), SQRT_2), (Edge::Chamfer(0.25), 1.0)] {
        let all = parts.union_with_edge("all", a, b, kind).unwrap();
        let rest = parts.difference_with_edge("rest", a, b, kind).unwrap();
        let both = parts.intersection_with_edge("both", a, b, kind).unwrap();
        let error = |part| f64::from(parts.solid(part).unwrap().field(p).unwrap().error);
        let most = error(a).min(error(b)) * sum;
        for part in [all, rest, both] {
            assert!(error(part) >= most, "{kind:?}: {} for {most}", error(part));
        }
    }
}

#[test]
fn edges_lead_back_to_the_boolean_and_its_two_parts() {
    let mut parts = Parts::new();
    let plate = parts.cuboid("plate", Vec3::new(4.0, 4.0, 1.0)).unwrap();
    let post = parts.cylinder("post", 0.5, 3.0).unwrap();
    let edge = Edge::Chamfer(0.25);
    let stand = parts.union_with_edge("stand", plate, post, edge).unwrap();
    let drill = parts.cylinder("drill", 0.25, 4.0).unwrap();
    let tube = parts
        .difference_with_edge("tube", stand, drill, Edge::Bevel(0.125))
        .unwrap();
    let solid = parts.solid(tube).unwrap();
    assert_eq!(solid.surface_count(), 5);
    let from = |solid: &Solid, origin: Vec3, dir: Vec3| {
        let hit = solid.trace(&Ray::new(origin, dir), 0.0, 9.0).unwrap();
        let hit = hit.unwrap();
        let source = solid.provenance(hit.surface_id).unwrap();
        // The field gives the same answer.
        let id = solid.field(hit.position).unwrap().surface_id;
        assert_eq!(id, hit.surface_id);
        let names = (source.definition.to_owned(), source.part.to_owned());
        let between = source.between.map(|names| names.join("/"));
        (
            names.0,
            names.1,
            source.kind,
            between,
            source.path.join("/"),
        )
    };
    let face = |definition: &str, part: &str, kind, between: Option<&str>, path: &str| {
        let between = between.map(str::to_owned);
        (
            definition.to_owned(),
            part.to_owned(),
            kind,
            between,
            path.to_owned(),
        )
    };
    let down = Vec3::NEG_Z;
    assert_eq!(
        from(&solid, Vec3::new(1.5, 0.0, 3.0), down),
        face("plate", "plate", FaceKind::Shape, None, "tube/stand/plate")
    );
    assert_eq!(
        from(&solid, Vec3::new(0.6, 0.0, 3.0), down),
        face(
            "stand",
            "stand",
            FaceKind::Chamfer,
            Some("plate/post"),
            "tube/stand"
        )
    );
    assert_eq!(
        from(&solid, Vec3::new(0.3, 0.0, 3.0), down),
        face("tube", "tube", FaceKind::Bevel, Some("stand/drill"), "tube")
    );
    assert_eq!(
        from(&solid, Vec3::ZERO, Vec3::X),
        face("tube", "drill", FaceKind::Cut, None, "tube/drill")
    );
    // As a cutter, the same edge leaves a cut.
    let block = parts.cuboid("block", Vec3::new(6.0, 6.0, 2.0)).unwrap();
    let print = parts.difference("print", block, stand).unwrap();
    let solid = parts.solid(print).unwrap();
    assert_eq!(
        from(&solid, Vec3::new(0.6, 0.0, 0.5), Vec3::new(0.6, 0.0, 0.8)),
        face(
            "print",
            "stand",
            FaceKind::Cut,
            Some("plate/post"),
            "print/stand"
        )
    );
}

#[test]
fn invalid_shapes_and_edges_are_refused() {
    let mut parts = Parts::new();
    let (x, size) = (Vec3::X, Err(SolidError::Size));
    for bad in [
        0.0,
        -1.0,
        MIN_SIZE * 0.5,
        MAX_COORDINATE * 2.1,
        f32::NAN,
        f32::INFINITY,
    ] {
        assert_eq!(parts.cylinder("bad", bad, 1.0), size, "{bad}");
        assert_eq!(parts.cylinder("bad", 1.0, bad), size, "{bad}");
        assert_eq!(parts.capsule("bad", -x, x, bad), size, "{bad}");
        assert_eq!(parts.torus("bad", 1.0, bad), size, "{bad}");
        assert_eq!(parts.torus("bad", bad, 0.5), size, "{bad}");
        let box_size = Vec3::new(1.0, bad, 1.0);
        let edge = Edge::Bevel(0.1);
        assert_eq!(parts.cuboid_with_edge("bad", box_size, edge), size, "{bad}");
    }
    // A point is not a capsule, and a tube as wide as its ring is not a torus.
    assert_eq!(parts.capsule("bad", x, x, 0.5), size);
    assert_eq!(parts.capsule("bad", x, x * 1.00005, 0.5), size);
    assert!(parts.capsule("short", Vec3::ZERO, x * 1.01e-4, 0.5).is_ok());
    assert_eq!(parts.capsule("bad", x, x * MAX_COORDINATE, 1.0), size);
    assert_eq!(parts.capsule("bad", x, x * f32::NAN, 1.0), size);
    assert_eq!(parts.torus("bad", 0.5, 0.5), size);
    assert_eq!(parts.torus("bad", MAX_COORDINATE, 1.0), size);

    let edge = Err(SolidError::Edge);
    let block = parts.cuboid("block", Vec3::splat(1.0)).unwrap();
    let post = parts.cylinder("post", 0.25, 2.0).unwrap();
    for make in [Edge::Chamfer, Edge::Bevel] {
        for bad in [
            0.0,
            -0.1,
            MIN_SIZE * 0.5,
            f32::NAN,
            f32::INFINITY,
            MAX_COORDINATE * 2.0,
        ] {
            let bad = make(bad);
            assert_eq!(
                parts.cuboid_with_edge("bad", Vec3::ONE, bad),
                edge,
                "{bad:?}"
            );
            assert_eq!(
                parts.union_with_edge("bad", block, post, bad),
                edge,
                "{bad:?}"
            );
            assert_eq!(
                parts.difference_with_edge("bad", block, post, bad),
                edge,
                "{bad:?}"
            );
            assert_eq!(
                parts.intersection_with_edge("bad", block, post, bad),
                edge,
                "{bad:?}"
            );
        }
        let half = make(0.5);
        assert_eq!(parts.cuboid_with_edge("bad", Vec3::ONE, half), edge);
        let most = make(f32::from_bits(0.5_f32.to_bits() - 1));
        assert!(parts.cuboid_with_edge("most", Vec3::ONE, most).is_ok());
        let good = make(0.125);
        assert_eq!(parts.union_with_edge("bad", block, block, good), edge);
        assert_eq!(parts.difference_with_edge("bad", block, block, good), edge);
        assert_eq!(
            parts.intersection_with_edge("bad", block, block, good),
            edge
        );
        let far = parts.moved("far", block, x * 3.0).unwrap();
        let none = parts.intersection_with_edge("bad", block, far, good);
        assert_eq!(none, Err(SolidError::Empty));
        let other = Parts::new().cuboid("other", Vec3::ONE).unwrap();
        let unknown = parts.union_with_edge("bad", block, other, good);
        assert_eq!(unknown, Err(SolidError::UnknownPart));
    }
}

#[test]
fn thread_count_does_not_change_a_bit() {
    let mut random = Random(10);
    let mut parts = Parts::new();
    let mut part = tangle(&mut parts, &mut random, Vec3::ZERO, 6).0;
    for _ in 0..3 {
        let other = tangle(&mut parts, &mut random, Vec3::ZERO, 6).0;
        part = parts.union("all", part, other).unwrap();
    }
    let solid = parts.solid(part).unwrap();
    let rays: Vec<Ray> = (0..1200)
        .map(|_| {
            let origin = random.vector(4.0);
            Ray::new(origin, random.vector(1.2) - origin)
        })
        .collect();
    let hash = |threads| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let bits: Vec<[u32; 11]> = pool.install(|| {
            rays.par_iter()
                .map(|ray| {
                    let field = solid.field(ray.origin).unwrap();
                    let hit = solid.trace(ray, 0.0, 20.0).unwrap();
                    let (t, p, n, id) = hit.map_or((-1.0, Vec3::ZERO, Vec3::ZERO, 0), |h| {
                        (h.t, h.position, h.normal, h.surface_id)
                    });
                    let [value, error, t] = [field.value, field.error, t].map(f32::to_bits);
                    let ([a, b, c], [x, y, z]) = (p.to_array(), n.to_array());
                    let [a, b, c, x, y, z] = [a, b, c, x, y, z].map(f32::to_bits);
                    let ids = [field.surface_id, id].map(u32::from);
                    [value, error, t, a, b, c, x, y, z, ids[0], ids[1]]
                })
                .collect()
        });
        let edges = bits.iter().filter(|bits| {
            let source = solid.provenance(bits[10] as u16);
            source.is_some_and(|source| source.between.is_some())
        });
        assert!(edges.count() > 50);
        let bytes = bits.iter().flatten().flat_map(|bits| bits.to_le_bytes());
        crc32fast::hash(&bytes.collect::<Vec<u8>>())
    };
    for threads in [1, 2, 4, 8] {
        assert_eq!(hash(threads), 2_151_939_059, "{threads} threads");
    }
}

/// Runs this with half of the stack that the standard library gives a thread.
fn on_a_small_stack(run: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(1 << 20);
        thread.spawn_scoped(scope, run).unwrap().join().unwrap();
    });
}

#[test]
fn deep_parts_need_little_stack() {
    on_a_small_stack(|| {
        let mut parts = Parts::new();
        let mut post = parts.cylinder("post", 1.0, 2.0).unwrap();
        for _ in 0..32 {
            post = parts.moved("moved", post, Vec3::ZERO).unwrap();
        }
        let hole = parts.cylinder("hole", 0.5, 4.0).unwrap();
        let pipe = parts
            .difference_with_edge("pipe", post, hole, Edge::Chamfer(0.5))
            .unwrap();
        let ray = Ray::new(Vec3::new(0.625, 0.375, 0.0), Vec3::X);
        let hit = parts.solid(pipe).unwrap().trace(&ray, 0.0, 1.0).unwrap();
        assert!(hit.is_none(), "{hit:?}");
    });
}

#[test]
fn the_deepest_parts_need_little_stack() {
    on_a_small_stack(|| {
        let edges = [Edge::Chamfer(0.5), Edge::Bevel(0.5)];
        // Each level adds an offset, a boolean or one with an edge.
        for kind in 0..6 {
            let mut parts = Parts::new();
            let hole = parts.cylinder("hole", 0.5, 4.0).unwrap();
            let far = Vec3::splat(8.0);
            let far = parts.capsule("far", far, far + Vec3::X, 0.25).unwrap();
            let mut post = parts.cylinder("post", 1.0, 2.0).unwrap();
            for i in 0..62 {
                let edge = edges[i % 2];
                post = match kind {
                    0 => parts.moved("all", post, Vec3::ZERO),
                    1 => parts.union("all", post, far),
                    2 => parts.union("all", far, post),
                    3 => parts.difference("all", post, far),
                    4 => parts.union_with_edge("all", post, far, edge),
                    _ => parts.difference_with_edge("all", post, far, edge),
                }
                .unwrap();
            }
            let pipe = parts
                .difference_with_edge("pipe", post, hole, Edge::Chamfer(0.5))
                .unwrap();
            let deeper = parts.moved("deeper", pipe, Vec3::ZERO);
            assert_eq!(deeper, Err(SolidError::Depth));
            let solid = parts.solid(pipe).unwrap();
            // The chamfer is zero on all of the first ray. The others run along a side and an end.
            for (origin, dir) in [
                (Vec3::new(0.625, 0.375, 0.0), Vec3::X),
                (Vec3::new(1.0, 0.0, -3.0), Vec3::Z),
                (Vec3::new(-3.0, 0.0, 1.0), Vec3::X),
            ] {
                let ray = Ray::new(origin, dir);
                let hit = solid.trace(&ray, 0.0, 9.0).unwrap();
                assert!(hit.is_none(), "{kind} {ray:?}: {hit:?}");
            }
        }
    });
}

#[test]
fn a_solid_may_have_as_many_surfaces_as_numbers() {
    let mut parts = Parts::new();
    let mut block = |size: Vec3, center: Vec3| {
        let part = parts.cuboid("block", size).unwrap();
        parts.moved("moved", part, center).unwrap()
    };
    let left = block(Vec3::new(2.0, 2.0, 4.0), Vec3::NEG_X);
    let right = block(Vec3::splat(2.0), Vec3::X);
    let far = block(Vec3::ONE, Vec3::splat(50.0));
    let mut row = vec![left, right];
    row.resize(usize::from(u16::MAX), far);
    while row.len() > 1 {
        let pairs = row.chunks(2);
        row = pairs
            .map(|pair| match *pair {
                [a, b] => parts.union("all", a, b).unwrap(),
                _ => pair[0],
            })
            .collect();
    }
    assert_eq!(parts.union("more", row[0], far), Err(SolidError::Surfaces));
    let solid = parts.solid(row[0]).unwrap();
    // The ray runs between the two blocks, which fill both of its sides up to z = 1.
    let ray = Ray::new(-3.0 * Vec3::Z, Vec3::Z);
    let hit = solid.trace(&ray, 0.0, 10.0).unwrap().unwrap();
    assert_eq!((hit.t, hit.surface_id, hit.normal), (2.0, 2, Vec3::NEG_Z));
}
