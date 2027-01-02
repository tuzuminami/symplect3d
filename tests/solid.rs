//! Checks [symplect3d::solid] against shapes that are described a second time in `f64`. Here a
//! ray crosses a shape on an interval that a formula gives, and a boolean works on intervals.

use rayon::prelude::*;
use symplect3d::glam::{DVec3, Vec3};
use symplect3d::math::Ray;
use symplect3d::sdf::Hit;
use symplect3d::solid::{
    FaceKind, PartId, Parts, Solid, SolidError, DEPTH_TOLERANCE, MAX_COORDINATE, MIN_SIZE,
};

/// The same solid without [Parts]. The numbers are those of the `f32` arguments.
enum Truth {
    Cuboid { center: DVec3, half: DVec3 },
    Ball { center: DVec3, radius: f64 },
    Union(Box<Truth>, Box<Truth>),
    Difference(Box<Truth>, Box<Truth>),
    Intersection(Box<Truth>, Box<Truth>),
}

impl Truth {
    fn value(&self, p: DVec3) -> f64 {
        match self {
            Self::Cuboid { center, half } => {
                let q = (p - *center).abs() - *half;
                let outside = q.max(DVec3::ZERO).length();
                if outside > 0.0 {
                    outside
                } else {
                    q.x.max(q.y).max(q.z)
                }
            }
            Self::Ball { center, radius } => (p - *center).length() - radius,
            Self::Union(a, b) => a.value(p).min(b.value(p)),
            Self::Difference(a, b) => a.value(p).max(-b.value(p)),
            Self::Intersection(a, b) => a.value(p).max(b.value(p)),
        }
    }

    /// The pieces of the whole line inside the solid, in order.
    fn inside(&self, origin: DVec3, dir: DVec3) -> Vec<(f64, f64)> {
        match self {
            Self::Cuboid { center, half } => {
                let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
                for i in 0..3 {
                    let o = origin[i] - center[i];
                    if dir[i] == 0.0 {
                        if o.abs() >= half[i] {
                            return Vec::new();
                        }
                    } else {
                        let (a, b) = ((-half[i] - o) / dir[i], (half[i] - o) / dir[i]);
                        near = near.max(a.min(b));
                        far = far.min(a.max(b));
                    }
                }
                Vec::from_iter((near < far).then_some((near, far)))
            }
            Self::Ball { center, radius } => {
                let o = origin - *center;
                let square = dir.length_squared();
                let middle = -o.dot(dir) / square;
                let nearest = (o + dir * middle).length();
                let root = (radius - nearest) * (radius + nearest) / square;
                Vec::from_iter((root > 0.0).then(|| (middle - root.sqrt(), middle + root.sqrt())))
            }
            Self::Union(a, b) => {
                let mut all = a.inside(origin, dir);
                all.extend(b.inside(origin, dir));
                all.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut joined: Vec<(f64, f64)> = Vec::new();
                for (near, far) in all {
                    match joined.last_mut() {
                        Some(last) if near <= last.1 => last.1 = last.1.max(far),
                        _ => joined.push((near, far)),
                    }
                }
                joined
            }
            Self::Intersection(a, b) => common(&a.inside(origin, dir), &b.inside(origin, dir)),
            Self::Difference(a, b) => {
                let mut outside = Vec::new();
                let mut from = f64::NEG_INFINITY;
                for (near, far) in b.inside(origin, dir) {
                    outside.push((from, near));
                    from = far;
                }
                outside.push((from, f64::INFINITY));
                common(&a.inside(origin, dir), &outside)
            }
        }
    }
}

fn common(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let pairs = a.iter().flat_map(|a| b.iter().map(move |b| (a, b)));
    let both = pairs.map(|(a, b)| (a.0.max(b.0), a.1.min(b.1)));
    both.filter(|(near, far)| near < far).collect()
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
}

fn cuboid(parts: &mut Parts, name: &str, center: Vec3, size: Vec3) -> (PartId, Truth) {
    let part = parts.cuboid(name, size).unwrap();
    let truth = Truth::Cuboid {
        center: center.as_dvec3(),
        half: size.as_dvec3() * 0.5,
    };
    (parts.moved(name, part, center).unwrap(), truth)
}

fn ball(parts: &mut Parts, name: &str, center: Vec3, radius: f32) -> (PartId, Truth) {
    let part = parts.sphere(name, radius).unwrap();
    let truth = Truth::Ball {
        center: center.as_dvec3(),
        radius: f64::from(radius),
    };
    (parts.moved(name, part, center).unwrap(), truth)
}

/// A random solid of `count` shapes near `center`.
fn tangle(parts: &mut Parts, random: &mut Random, center: Vec3, count: u32) -> (PartId, Truth) {
    if count == 1 {
        let center = center + random.vector(1.0);
        return if random.next() % 2 == 0 {
            let size = (random.vector(0.9) + Vec3::splat(1.0)).max(Vec3::splat(0.1));
            cuboid(parts, "box", center, size)
        } else {
            let radius = random.range(0.1, 0.9);
            ball(parts, "ball", center, radius)
        };
    }
    let (a, left) = tangle(parts, random, center, count - count / 2);
    let (b, right) = tangle(parts, random, center, count / 2);
    let (left, right) = (Box::new(left), Box::new(right));
    match random.next() % 4 {
        0 => {
            if let Ok(both) = parts.intersection("both", a, b) {
                return (both, Truth::Intersection(left, right));
            }
        }
        1 => {
            let rest = parts.difference("rest", a, b).unwrap();
            return (rest, Truth::Difference(left, right));
        }
        _ => {}
    }
    let all = parts.union("all", a, b).unwrap();
    (all, Truth::Union(left, right))
}

/// How far a hit may be from the crossing.
fn tolerance(t: f64) -> f64 {
    DEPTH_TOLERANCE + t * f64::from(f32::EPSILON)
}

/// Compares a ray with the intervals and with points close together. Returns what it hit.
fn check_ray(solid: &Solid, truth: &Truth, ray: &Ray, t_max: f32) -> Option<Hit> {
    let (origin, dir) = (ray.origin.as_dvec3(), ray.dir.as_dvec3());
    let pieces = truth.inside(origin, dir);
    let hit = solid.trace(ray, 0.0, t_max).unwrap();
    let crossings = pieces.iter().flat_map(|&(near, far)| [near, far]);
    let first = crossings.into_iter().find(|&t| t > 0.0);
    let first = first.filter(|&t| t < f64::from(t_max));
    match (first, &hit) {
        (None, None) => {}
        (Some(t), Some(hit)) => {
            let error = (f64::from(hit.t) - t).abs();
            assert!(error <= tolerance(t), "{ray:?}: {} for {t}", hit.t);
        }
        (first, hit) => panic!("{ray:?}: {hit:?} for {first:?}"),
    }
    let inside = truth.value(origin) < 0.0;
    let end = hit.map_or(f64::from(t_max), |hit| f64::from(hit.t));
    let until = end - if hit.is_some() { tolerance(end) } else { 0.0 };
    const POINTS: u32 = 1000;
    for i in 1..POINTS {
        let t = until * f64::from(i) / f64::from(POINTS);
        let value = truth.value(origin + dir * t);
        let sign = if inside { -value } else { value };
        assert!(
            sign > -1e-9 * (1.0 + origin.length()),
            "{ray:?}: passed a surface at {t}"
        );
    }
    if let Some(hit) = &hit {
        let value = truth.value(origin + dir * end).abs();
        assert!(value <= tolerance(end), "{ray:?}: stopped {value} short");
        let (p, n) = (hit.position.as_dvec3(), hit.normal.as_dvec3());
        assert!((n.length() - 1.0).abs() < 1e-6);
        assert!((1..=solid.surface_count()).contains(&hit.surface_id));
        // The normal points out of the solid, unless the face is narrower than this step.
        let step = 4e-5 * (1.0 + p.length() * 0.01);
        let (out, back) = (truth.value(p + n * step), truth.value(p - n * step));
        assert!(
            out > back || pieces.iter().any(|&(a, b)| b - a < 1e-2),
            "{ray:?}: {n}"
        );
        let facing = n.dot(dir) * if inside { 1.0 } else { -1.0 };
        assert!(facing > -1e-4, "{ray:?}: {n} faces the wrong way");
    }
    hit
}

/// Volume from the signs of the field alone: what is surely inside and what may be.
fn volume_bounds(solid: &Solid, center: Vec3, half: f32, levels: u32) -> (f64, f64) {
    let field = solid.field(center).unwrap();
    let width = f64::from(2.0 * half);
    let volume = width * width * width;
    // 1.7321 is more than the square root of three.
    if field.clearance() > half * 1.7321 {
        return if field.value < 0.0 {
            (volume, volume)
        } else {
            (0.0, 0.0)
        };
    }
    if levels == 0 {
        return (0.0, volume);
    }
    let quarter = half * 0.5;
    (0..8).fold((0.0, 0.0), |sum, corner: u32| {
        let side = |bit: u32| {
            if (corner >> bit) & 1 == 0 {
                -quarter
            } else {
                quarter
            }
        };
        let center = center + Vec3::new(side(0), side(1), side(2));
        let (least, most) = volume_bounds(solid, center, quarter, levels - 1);
        (sum.0 + least, sum.1 + most)
    })
}

/// Volume from rays through the middle of square columns in a cube of this half width.
fn volume_by_rays(solid: &Solid, half: f32, columns: u32) -> f64 {
    let width = 2.0 * half / columns as f32;
    let mut length = 0.0;
    for i in 0..columns * columns {
        let middle = |i: u32| (i as f32 + 0.5) * width - half;
        let origin = Vec3::new(middle(i % columns), middle(i / columns), -half);
        let ray = Ray::new(origin, Vec3::Z);
        let mut from = 0.0;
        let mut entered = None;
        while let Some(hit) = solid.trace(&ray, from, 2.0 * half).unwrap() {
            entered = match entered {
                None => Some(hit.t),
                Some(near) => {
                    length += f64::from(hit.t - near);
                    None
                }
            };
            from = hit.t + 1e-4;
        }
        assert_eq!(entered, None, "the cube holds the whole solid");
    }
    length * f64::from(width) * f64::from(width)
}

#[test]
fn box_volumes_match_their_formulas() {
    let mut parts = Parts::new();
    let (a, _) = cuboid(&mut parts, "a", Vec3::splat(-0.5), Vec3::splat(2.0));
    let (b, _) = cuboid(
        &mut parts,
        "b",
        Vec3::new(0.5, 0.5, 0.25),
        Vec3::new(2.0, 2.0, 1.5),
    );
    // They share 1 x 1 x 1 m, from -0.5 to 0.5 on each axis.
    let union = parts.union("union", a, b).unwrap();
    let difference = parts.difference("difference", a, b).unwrap();
    let reverse = parts.difference("reverse", b, a).unwrap();
    let intersection = parts.intersection("intersection", a, b).unwrap();
    for (part, volume) in [
        (a, 8.0),
        (b, 6.0),
        (union, 13.0),
        (difference, 7.0),
        (reverse, 5.0),
        (intersection, 1.0),
    ] {
        let solid = parts.solid(part).unwrap();
        let (least, most) = volume_bounds(&solid, Vec3::ZERO, 2.0, 7);
        assert!(
            least <= volume && volume <= most,
            "{least} to {most} for {volume}"
        );
        assert!(most - least < 2.5, "{least} to {most} for {volume}");
        let rays = volume_by_rays(&solid, 2.0, 16);
        assert!((rays - volume).abs() < 1e-4, "{rays} for {volume}");
    }
}

#[test]
fn field_stays_within_its_error_and_slope() {
    let mut random = Random(1);
    for case in 0..60 {
        let mut parts = Parts::new();
        let center = random.vector([1.0, 100.0, 1e5][case % 3]);
        let (part, truth) = tangle(&mut parts, &mut random, center, 1 + case as u32 % 7);
        let solid = parts.solid(part).unwrap();
        for _ in 0..500 {
            let p = center + random.vector(3.0);
            let field = solid.field(p).unwrap();
            let value = truth.value(p.as_dvec3());
            let error = (f64::from(field.value) - value).abs();
            assert!(
                error <= f64::from(field.error),
                "{error} above {} at {p}",
                field.error
            );
            // Nothing changes sign within the clearance.
            let clearance = f64::from(field.clearance());
            let q = p.as_dvec3() + random.direction().as_dvec3().normalize() * clearance;
            let tiny = 1e-15 * (1.0 + p.length() as f64);
            assert!(
                truth.value(q) * value.signum() >= -tiny,
                "{clearance} from {p}"
            );
        }
    }
}

#[test]
fn error_covers_the_rounding_of_a_single_shape() {
    let mut random = Random(5);
    let mut largest = 0.0_f64;
    for _ in 0..4000 {
        let mut parts = Parts::new();
        let (radius, size) = (random.range(0.1, 2.0), random.vector(1.0).abs() + Vec3::ONE);
        let shapes = [parts.sphere("ball", radius), parts.cuboid("box", size)];
        let p = random.vector(2.0);
        let truths = [
            Truth::Ball {
                center: DVec3::ZERO,
                radius: f64::from(radius),
            },
            Truth::Cuboid {
                center: DVec3::ZERO,
                half: size.as_dvec3() * 0.5,
            },
        ];
        for (shape, truth) in shapes.into_iter().zip(truths) {
            let field = parts.solid(shape.unwrap()).unwrap().field(p).unwrap();
            let error = (f64::from(field.value) - truth.value(p.as_dvec3())).abs();
            assert!(error <= f64::from(field.error), "{error} at {p}");
            largest = largest.max(error / f64::from(field.error));
        }
    }
    assert!(
        largest > 0.1,
        "the bound is {} times the largest error",
        1.0 / largest
    );
}

#[test]
fn lipschitz_bound_covers_every_slope() {
    let mut random = Random(2);
    let mut steepest = 0.0_f64;
    for case in 0..40 {
        let mut parts = Parts::new();
        let (part, truth) = tangle(&mut parts, &mut random, Vec3::ZERO, 1 + case % 5);
        let solid = parts.solid(part).unwrap();
        for _ in 0..200 {
            let p = random.vector(3.0);
            let lipschitz = f64::from(solid.field(p).unwrap().lipschitz);
            let (p, step) = (p.as_dvec3(), random.direction().as_dvec3() * 0.01);
            let slope = (truth.value(p + step) - truth.value(p)).abs() / step.length();
            assert!(
                slope <= lipschitz * (1.0 + 1e-9),
                "{slope} above {lipschitz}"
            );
            steepest = steepest.max(slope);
        }
    }
    assert!(steepest > 0.999, "no step went straight to a surface");
}

#[test]
fn rays_stop_at_the_first_crossing_of_random_solids() {
    let mut random = Random(3);
    let (mut hits, mut skipped, mut from_inside) = (0, 0, 0);
    for case in 0..120 {
        let mut parts = Parts::new();
        let center = random.vector([1.0, 50.0, 2000.0][case % 3]);
        let (part, truth) = tangle(&mut parts, &mut random, center, 1 + case as u32 % 8);
        let solid = parts.solid(part).unwrap();
        for ray in 0..100 {
            let target = center + random.vector(1.5);
            let distance = random.range(0.0, [0.5, 6.0][ray % 2]);
            let ray = Ray::new(target - random.direction() * distance, random.direction());
            let ray = if random.next() % 4 == 0 {
                ray
            } else {
                Ray::new(ray.origin, target - ray.origin)
            };
            let pieces = truth.inside(ray.origin.as_dvec3(), ray.dir.as_dvec3());
            let ends: Vec<f64> = pieces.iter().flat_map(|p| [p.0, p.1]).collect();
            // Separate tests hold the cases that are too close to tell.
            if ends.windows(2).any(|e| e[1] - e[0] < 1e-6) || ends.iter().any(|e| e.abs() < 1e-6) {
                skipped += 1;
                continue;
            }
            hits += u32::from(check_ray(&solid, &truth, &ray, 20.0).is_some());
            from_inside += u32::from(pieces.iter().any(|p| p.0 < 0.0 && p.1 > 0.0));
        }
    }
    assert!(
        hits > 2000 && from_inside > 400 && skipped < 20,
        "{hits} {from_inside} {skipped}"
    );
}

/// One ray against a formula: distance, normal and name of the face, or nothing for a miss.
fn expect(solid: &Solid, origin: Vec3, dir: Vec3, hit: Option<(f64, Vec3, &str)>) {
    let ray = Ray::new(origin, dir);
    let found = solid.trace(&ray, 0.0, 1e7).unwrap();
    match (&found, hit) {
        (None, None) => {}
        (Some(found), Some((t, normal, part))) => {
            let error = (f64::from(found.t) - t).abs();
            assert!(error <= tolerance(t), "{ray:?}: {} for {t}", found.t);
            assert!(found.normal.distance(normal) < 2e-3, "{ray:?}: {found:?}");
            assert_eq!(
                solid.provenance(found.surface_id).unwrap().part,
                part,
                "{ray:?}"
            );
        }
        (found, hit) => panic!("{ray:?}: {found:?} for {hit:?}"),
    }
}

#[test]
fn head_on_and_grazing_rays_match_their_formulas() {
    let mut parts = Parts::new();
    // These centers put the same solid at negative and at large coordinates.
    for center in [
        Vec3::ZERO,
        Vec3::new(-7.0, -3.0, -11.0),
        Vec3::new(4096.0, -8192.0, 2048.0),
        Vec3::new(-524_288.0, 262_144.0, 524_288.0),
    ] {
        let (block, _) = cuboid(&mut parts, "block", center, Vec3::splat(2.0));
        let (sphere, _) = ball(&mut parts, "sphere", center, 1.0);
        let (top, _) = ball(&mut parts, "top", center + Vec3::Z, 0.5);
        let dented = parts.difference("dented", block, top).unwrap();
        let (block, sphere) = (parts.solid(block).unwrap(), parts.solid(sphere).unwrap());
        let dented = parts.solid(dented).unwrap();
        let from = |x: f32, y: f32, z: f32| center + Vec3::new(x, y, z);

        let entry = Some((3.0, Vec3::NEG_X, "block"));
        expect(&block, from(-4.0, 0.0, 0.0), Vec3::X, entry);
        expect(
            &block,
            from(0.0, 0.0, 0.0),
            Vec3::X,
            Some((1.0, Vec3::X, "block")),
        );
        expect(&block, from(4.0, 0.0, 0.0), Vec3::X, None);
        expect(
            &sphere,
            from(0.0, -4.0, 0.0),
            Vec3::Y,
            Some((3.0, Vec3::NEG_Y, "sphere")),
        );
        expect(
            &sphere,
            from(0.0, 0.0, 0.0),
            Vec3::Y,
            Some((1.0, Vec3::Y, "sphere")),
        );
        expect(
            &dented,
            from(0.0, 0.0, 4.0),
            Vec3::NEG_Z,
            Some((3.5, Vec3::Z, "top")),
        );
        expect(
            &dented,
            from(0.0, 0.0, 0.0),
            Vec3::Z,
            Some((0.5, Vec3::Z, "top")),
        );

        // Along a face: in the plane of it a miss, one step of f32 further in a hit.
        let step = Vec3::Y * ((center.y + 1.0).abs() * f32::EPSILON);
        expect(&block, from(-4.0, 1.0, 0.0), Vec3::X, None);
        expect(&block, from(-4.0, 1.0, 0.0) + step, Vec3::X, None);
        expect(&block, from(-4.0, 1.0, 0.0) - step, Vec3::X, entry);

        // A tangent meets a sphere in one point. Below it the chord gives the distance.
        expect(&sphere, from(-4.0, 1.0, 0.0), Vec3::X, None);
        expect(&sphere, from(-4.0, 1.0, 0.0) + step, Vec3::X, None);
        let height = f64::from((from(0.0, 1.0, 0.0) - step).y) - f64::from(center.y);
        let chord = ((1.0 - height) * (1.0 + height)).sqrt();
        let normal = DVec3::new(-chord, height, 0.0).as_vec3();
        let hit = Some((4.0 - chord, normal, "sphere"));
        expect(&sphere, from(-4.0, 1.0, 0.0) - step, Vec3::X, hit);

        // Through the dent, without touching the block that is left.
        expect(&dented, from(-4.0, 0.0, 1.0), Vec3::X, None);
    }
}

#[test]
fn slanted_tangents_miss_and_the_next_chord_hits() {
    // (3, 4, 0) / 5 in f32 is off by some roundoffs. So take the height from the ray itself.
    let mut parts = Parts::new();
    let dir = Vec3::new(3.0, 4.0, 0.0).normalize();
    for radius in [0.01_f32, 1.0, 300.0] {
        for offset in -40..=40 {
            let unit = parts.sphere("sphere", radius).unwrap();
            let solid = parts.solid(unit).unwrap();
            let side = Vec3::new(-0.8, 0.6, 0.0) * radius * (1.0 + offset as f32 * f32::EPSILON);
            let ray = Ray::new(side - dir * (2.0 * radius), dir);
            let (o, d) = (ray.origin.as_dvec3(), ray.dir.as_dvec3());
            let middle = -o.dot(d) / d.length_squared();
            let depth = f64::from(radius) - (o + d * middle).length();
            let hit = solid.trace(&ray, 0.0, 1e5).unwrap();
            if depth.abs() < 1e-12 * f64::from(radius) {
                continue;
            }
            assert_eq!(hit.is_some(), depth > 0.0, "radius {radius}, depth {depth}");
            if let Some(hit) = hit {
                let root = (depth * (2.0 * f64::from(radius) - depth)).sqrt();
                let t = middle - root / d.length();
                assert!(
                    (f64::from(hit.t) - t).abs() <= tolerance(t),
                    "{} for {t}",
                    hit.t
                );
            }
        }
    }
}

#[test]
fn thin_plates_gaps_and_films_are_told_apart() {
    let mut parts = Parts::new();
    for thickness in [MIN_SIZE, 1e-5, 1e-3] {
        let plate = parts
            .cuboid("plate", Vec3::new(2.0, 2.0, thickness))
            .unwrap();
        let solid = parts.solid(plate).unwrap();
        let half = f64::from(thickness) * 0.5;
        let front = Some((1.0 - half, Vec3::Z, "plate"));
        expect(&solid, Vec3::new(0.3, 0.2, 1.0), Vec3::NEG_Z, front);
        expect(
            &solid,
            Vec3::ZERO,
            Vec3::NEG_Z,
            Some((half, Vec3::NEG_Z, "plate")),
        );
        let slanted = Vec3::new(0.0, 0.6, -0.8);
        let t = (0.5 - half) / f64::from(slanted.normalize().z.abs());
        expect(
            &solid,
            Vec3::new(0.0, 0.0, 0.5),
            slanted,
            Some((t, Vec3::Z, "plate")),
        );
        let edge = Some((1.0, Vec3::NEG_X, "plate"));
        expect(&solid, Vec3::new(-2.0, 0.0, 0.0), Vec3::X, edge);
        expect(&solid, Vec3::new(-2.0, 0.0, thickness), Vec3::X, None);
        // From far away, where an f32 cannot hold the thickness next to the distance.
        let far = Vec3::new(0.0, 0.0, 1000.0);
        expect(
            &solid,
            far,
            Vec3::NEG_Z,
            Some((1000.0 - half, Vec3::Z, "plate")),
        );

        // The same plate as a slit between two blocks.
        let (left, _) = cuboid(&mut parts, "left", Vec3::NEG_X, Vec3::new(2.0, 2.0, 2.0));
        let (right, _) = cuboid(&mut parts, "right", Vec3::X, Vec3::new(2.0, 2.0, 2.0));
        let both = parts.union("both", left, right).unwrap();
        let cutter = parts
            .cuboid("cutter", Vec3::new(thickness, 4.0, 4.0))
            .unwrap();
        let slit = parts.difference("slit", both, cutter).unwrap();
        let slit = parts.solid(slit).unwrap();
        expect(&slit, Vec3::new(0.0, 0.0, 5.0), Vec3::NEG_Z, None);
        let wall = Some((1.0 - half, Vec3::X, "cutter"));
        expect(&slit, Vec3::NEG_X, Vec3::X, wall);
        let wall = Some((half, Vec3::NEG_X, "cutter"));
        expect(&slit, Vec3::ZERO, Vec3::X, wall);
    }
    // Blocks that share a face are one solid without a wall inside.
    let (left, _) = cuboid(&mut parts, "left", Vec3::NEG_X, Vec3::splat(2.0));
    let (right, _) = cuboid(&mut parts, "right", Vec3::X, Vec3::splat(2.0));
    let joined = parts.union("joined", left, right).unwrap();
    let solid = parts.solid(joined).unwrap();
    expect(&solid, Vec3::NEG_X, Vec3::X, Some((3.0, Vec3::X, "right")));
    expect(
        &solid,
        Vec3::new(-3.0, 0.0, 0.0),
        Vec3::X,
        Some((1.0, Vec3::NEG_X, "left")),
    );
    // A cut flush with the surface leaves nothing behind, and no film either.
    let (flush, _) = cuboid(
        &mut parts,
        "flush",
        Vec3::new(-1.0, 0.0, 0.5),
        Vec3::new(2.0, 2.0, 1.0),
    );
    let open = parts.difference("open", left, flush).unwrap();
    let solid = parts.solid(open).unwrap();
    expect(
        &solid,
        Vec3::new(-1.0, 0.3, 5.0),
        Vec3::NEG_Z,
        Some((5.0, Vec3::Z, "flush")),
    );
    expect(&solid, Vec3::new(-5.0, 0.0, 0.5), Vec3::X, None);
    // The whole part taken away leaves nothing to hit.
    let (same, _) = cuboid(&mut parts, "same", Vec3::NEG_X, Vec3::splat(2.0));
    let nothing = parts.difference("nothing", left, same).unwrap();
    let solid = parts.solid(nothing).unwrap();
    for dir in [
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::new(0.3, 0.5, -0.8),
        Vec3::ONE,
    ] {
        expect(&solid, Vec3::NEG_X - dir * 5.0, dir, None);
    }
}

/// A balanced union.
fn joined(parts: &mut Parts, mut row: Vec<PartId>) -> PartId {
    while row.len() > 1 {
        let pairs = row.chunks(2);
        row = pairs
            .map(|pair| match *pair {
                [a, b] => parts.union("row", a, b).unwrap(),
                _ => pair[0],
            })
            .collect();
    }
    row[0]
}

#[test]
fn a_ray_past_the_edges_of_many_blocks_is_a_miss() {
    // The ray touches the edge of every block.
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    let row = (0..2000).map(|i| {
        let place = Vec3::new(1.0, -1.0, 0.0) * (3 * i) as f32;
        parts.moved("place", block, place).unwrap()
    });
    let row = row.collect();
    let root = joined(&mut parts, row);
    let solid = parts.solid(root).unwrap();
    let way = Vec3::new(1.0, -1.0, 0.0);
    expect(&solid, Vec3::new(-2.0, 4.0, 0.0), way, None);
    // A little lower, it goes through the corner of the first one.
    let low = Vec3::new(-2.0, 3.999, 0.0);
    let hit = Some((2.999 * 2.0_f64.sqrt(), Vec3::Y, "block"));
    expect(&solid, low, way, hit);
}

#[test]
fn a_thousand_faces_a_few_nm_apart_keep_their_order() {
    // Plain f64 knows a place to about 2 nm here, which is also the step of the faces.
    let end = MAX_COORDINATE - 2.0;
    let step = 1.0 / (1_u32 << 29) as f32;
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::ONE).unwrap();
    let mut row = |joins: fn(&mut Parts, Vec<PartId>) -> PartId| {
        // The last one comes first.
        let row = (0..1000).rev().map(|i| {
            let part = parts.moved("step", block, Vec3::X * (i as f32 * step));
            parts.moved("far", part.unwrap(), Vec3::X * end).unwrap()
        });
        let row = row.collect();
        joins(&mut parts, row)
    };
    let all = row(joined);
    let common = row(|parts, mut row| {
        while row.len() > 1 {
            let pairs = row.chunks(2);
            let both = |pair: &[PartId]| parts.intersection("row", pair[0], pair[pair.len() - 1]);
            row = pairs.map(both).map(Result::unwrap).collect();
        }
        row[0]
    });
    for from in [-MAX_COORDINATE, end - 2.0] {
        let hit = |part: PartId, start: f32| {
            let ray = Ray::new(Vec3::X * from, Vec3::X);
            let hit = parts.solid(part).unwrap().trace(&ray, start, 1e7);
            let hit = hit.unwrap().unwrap();
            (hit.t, hit.surface_id, hit.normal)
        };
        let place = |offset: f32, i: u32| {
            let exact = f64::from(end) + f64::from(offset) - f64::from(from);
            (exact + f64::from(i) * f64::from(step)) as f32
        };
        let middle = place(0.0, 0);
        assert_eq!(hit(all, 0.0), (place(-0.5, 0), 1000, Vec3::NEG_X));
        assert_eq!(hit(all, middle), (place(0.5, 999), 1, Vec3::X));
        // All of them overlap from the front of the last one to the back of the first one.
        assert_eq!(hit(common, 0.0), (place(-0.5, 999), 1, Vec3::NEG_X));
        assert_eq!(hit(common, middle), (place(0.5, 0), 1000, Vec3::X));
    }
}

#[test]
fn a_start_far_along_the_ray_knows_what_is_behind_it() {
    // The ray starts 0.2 nm behind the front face, half a million meters along.
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    let step = 1.0 / (1_u64 << 32) as f32;
    let mut trace = |offset: f32, t_min: f32, t_max: f32| {
        let part = parts.moved("moved", block, Vec3::X).unwrap();
        let part = parts.moved("moved", part, Vec3::X * offset).unwrap();
        let ray = Ray::new(Vec3::X * -524_288.0, Vec3::X);
        let hit = parts.solid(part).unwrap().trace(&ray, t_min, t_max);
        hit.unwrap().map(|hit| (hit.t, hit.normal))
    };
    let (front, back) = ((524_288.0, Vec3::NEG_X), (524_290.0, Vec3::X));
    assert_eq!(trace(-step, 524_288.0, 6e5), Some(back));
    assert_eq!(trace(-step, 0.0, 524_288.0), Some(front));
    assert_eq!(trace(step, 524_288.0, 6e5), Some(front));
    assert_eq!(trace(step, 0.0, 524_288.0), None);
}

#[test]
fn a_ball_met_at_the_end_of_the_range_counts() {
    // The ray ends at the origin, a point of the ball, whatever its direction.
    let mut parts = Parts::new();
    let ball = parts.sphere("ball", 1.0).unwrap();
    let ball = parts.moved("moved", ball, Vec3::X).unwrap();
    let solid = parts.solid(ball).unwrap();
    let found = Vec3::new(-0.8192096, 0.0073802667, 0.5734467);
    let mut random = Random(17);
    let ways = (0..20_000).map(|_| random.direction());
    for dir in [found].into_iter().chain(ways) {
        if dir.x.abs() < 0.1 {
            continue;
        }
        let ray = Ray { origin: -dir, dir };
        let hit = solid.trace(&ray, 0.0, 1.0).unwrap();
        // Into the ball there, or from inside of it, or out of it after a way through it.
        let first = (1.0 - 2.0 * f64::from(dir.x.abs())).max(0.0);
        match hit {
            Some(hit) if dir.x > 0.0 || first == 0.0 => assert_eq!(hit.t, 1.0, "{dir}"),
            Some(hit) => assert!((f64::from(hit.t) - first).abs() < 1e-6, "{dir}"),
            None => panic!("{dir}"),
        }
    }
}

#[test]
fn places_closer_than_f64_can_tell_keep_their_order() {
    // The ray comes to the origin at a whole power of two, which is exact. The parts have faces
    // there, or off by 15 pm.
    let mut random = Random(23);
    for case in 0..6000 {
        let dir = random.direction();
        if dir.x.abs() < 0.1 || dir.y.abs() < 0.1 {
            continue;
        }
        let t = (1_u32 << (case % 20)) as f32;
        let ray = Ray {
            origin: dir * -t,
            dir,
        };
        let (x, y) = (Vec3::X * dir.x.signum(), Vec3::Y * dir.y.signum());
        let step = [-1.0, 0.0, 1.0][case / 20 % 3] / (1_u64 << 36) as f32;
        let mut parts = Parts::new();
        let block = parts.cuboid("block", Vec3::new(2.0, 2.0, 4.0)).unwrap();
        let wall = parts.cuboid("wall", Vec3::new(2.0, 4.0, 4.0)).unwrap();
        let mut at = |part, place, off| {
            let part = parts.moved("at", part, place).unwrap();
            parts.moved("off", part, off).unwrap()
        };
        let edge = at(block, x + y, y * step);
        let corner = at(block, x - y, y * step);
        let end = at(block, -x - y, y * step);
        let (near, other) = (at(wall, x, x * step), at(wall, x, Vec3::ZERO));
        let behind = at(wall, -x, Vec3::ZERO);
        let size = 1.0 / (1_u64 << 36) as f32;
        let (low, high) = (at(wall, x, x * -2.0 * size), at(wall, -x, -x * size));
        // Each with the normal and the surface at the origin.
        let check = |part, start: f32, expected: Option<(Vec3, u16)>| {
            let hit = parts.solid(part).unwrap().trace(&ray, start, t + 0.5);
            let hit = hit.unwrap();
            if let Some(hit) = &hit {
                assert_eq!(hit.t, t, "{dir} {step}");
            }
            let hit = hit.map(|hit| (hit.normal, hit.surface_id));
            assert_eq!(hit, expected, "{dir} {t} {step}");
        };
        // The later face of an edge lets the ray in. If both are met at once, X comes first.
        check(edge, 0.0, Some((if step > 0.0 { -y } else { -x }, 1)));
        // The ray cuts an edge off, or passes it.
        check(corner, 0.0, (step > 0.0).then_some((-x, 1)));
        // The earlier face lets it out.
        check(end, t - 0.5, Some((if step < 0.0 { y } else { x }, 1)));

        let both = parts.union("both", near, other).unwrap();
        let first = if step > 0.0 { 2 } else { 1 };
        let hit = parts.solid(both).unwrap().trace(&ray, 0.0, t + 0.5);
        let hit = hit.unwrap().unwrap();
        assert_eq!(
            (hit.normal, hit.surface_id),
            (-x, first),
            "{dir} {t} {step}"
        );

        // A thin piece just before the end of a wall changes nothing.
        let piece = parts.intersection("piece", low, high).unwrap();
        for (a, b, surface) in [(behind, piece, 1), (piece, behind, 3)] {
            let all = parts.union("all", a, b).unwrap();
            let hit = parts.solid(all).unwrap().trace(&ray, t - 0.5, t + 0.5);
            let hit = hit.unwrap().unwrap();
            assert_eq!((hit.normal, hit.surface_id), (x, surface), "{dir} {t}");
        }
    }
}

#[test]
fn a_face_right_beside_the_ray_is_not_along_it() {
    // The ray runs along X. A face is in its plane, or so close that an f64 drops the step.
    let size = 1.0 / (1_u64 << 59) as f32;
    for (way, axis) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Z)] {
        for side in [-1.0, 1.0] {
            for (step, hits) in [(-size, true), (0.0, false), (size, false)] {
                let mut parts = Parts::new();
                let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
                let block = parts.moved("moved", block, axis * side).unwrap();
                let block = parts.moved("moved", block, axis * (side * step)).unwrap();
                let ray = Ray::new(way * -3.0, way);
                let hit = parts.solid(block).unwrap().trace(&ray, 0.0, 9.0).unwrap();
                let hit = hit.map(|hit| (hit.t, hit.normal));
                assert_eq!(hit, hits.then_some((2.0, -way)), "{axis} {side} {step}");
            }
        }
    }
}

#[test]
fn a_ball_and_a_wall_met_at_once_are_a_tie_in_any_direction() {
    // Whole numbers of which the sum of the squares is a square. So the origin, which the ray
    // reaches at a power of two, is a point of the ball, but the root in its formula has more
    // digits than an f64.
    let whole = [[1, 2, 2, 3], [2, 3, 6, 7], [1, 4, 8, 9], [2, 6, 9, 11]];
    let mut random = Random(29);
    let mut count = 0;
    for case in 0..6000 {
        let dir = random.direction();
        // The coordinates use up to all 24 bits of an f32.
        let factor = 2 * (random.next() % 762_600) as i32 + 1;
        let [x, y, z, radius] = whole[case % 4].map(|x| (x * factor) as f32 / 32.0);
        let center = Vec3::new(x, y, z) * dir.signum();
        if dir.x.abs() < 0.1 {
            continue;
        }
        let t = (1_u32 << (case % 20)) as f32;
        let ray = Ray {
            origin: dir * -t,
            dir,
        };
        let mut parts = Parts::new();
        let ball = parts.sphere("ball", radius).unwrap();
        let ball = parts.moved("moved", ball, center).unwrap();
        let wall = parts.cuboid("wall", Vec3::new(2.0, 4.0, 4.0)).unwrap();
        let wall = parts.moved("moved", wall, Vec3::X * dir.x.signum());
        let wall = wall.unwrap();
        for (a, b) in [(ball, wall), (wall, ball)] {
            let both = parts.union("both", a, b).unwrap();
            let solid = parts.solid(both).unwrap();
            // The origin also counts as the end of a range and as the start of one.
            for (start, end) in [(0.0, 2.0 * t), (0.0, t), (t, 2.0 * t)] {
                let hit = solid.trace(&ray, start, end).unwrap().unwrap();
                assert_eq!((hit.t, hit.surface_id), (t, 1), "{dir} {center}");
            }
        }
        count += 1;
    }
    assert!(count > 5000, "{count}");
}

#[test]
fn places_apart_do_not_join_through_others_between_them() {
    // A gap of 22 nm between two blocks. The places of 31 other ones lie in it, although the ray
    // does not meet what they stand for. The last parts are far from the gap too.
    let mut parts = Parts::new();
    let size = Vec3::new(2.0, 4.0, 2.0);
    let block = parts.cuboid("block", size).unwrap();
    let step = 3.0 / (1_u64 << 32) as f32;
    let mut row: Vec<PartId> = (1..=32)
        .map(|i| {
            let part = parts.moved("moved", block, Vec3::X).unwrap();
            let offset = Vec3::X * (i as f32 * step);
            parts.moved("moved", part, offset).unwrap()
        })
        .collect();
    let last = row.pop().unwrap();
    let row = joined(&mut parts, row);
    let low = parts.moved("low", block, Vec3::Y * -2.25).unwrap();
    let high = parts.moved("high", block, Vec3::Y * 4.25).unwrap();
    let wide = parts.union("wide", low, high).unwrap();
    let left = parts.moved("left", block, Vec3::NEG_X).unwrap();
    let both = parts.union("both", left, last).unwrap();
    let dir = Vec3::new(1.0, 1.0, 0.0);
    let mut roots = vec![both];
    for cutter in [low, wide] {
        let other = parts.intersection("other", row, cutter).unwrap();
        roots.push(parts.union("root", both, other).unwrap());
    }
    for root in roots {
        let solid = parts.solid(root).unwrap();
        let ray = Ray::new(dir * -524_288.0, dir);
        let hit = solid.trace(&ray, 741_454.0, 1e6).unwrap().unwrap();
        let found = (hit.position.round(), hit.normal, hit.surface_id);
        assert_eq!(found, (Vec3::ZERO, Vec3::X, 1));
        assert!(hit.position.length() < 1e-6, "{hit:?}");
        // Behind the gap comes the other block.
        let after = Ray::new(Vec3::new(1e-8, 0.0, 0.0), Vec3::X);
        let hit = solid.trace(&after, 0.0, 1.0).unwrap().unwrap();
        assert_eq!((hit.normal, hit.surface_id), (Vec3::NEG_X, 2));
    }
}

/// A step of the places in the two tests below, 0.93 nm.
const NANO: f32 = 1.0 / (1_u32 << 30) as f32;

/// Balls of radius 1 that a ray along X at a height of 1 goes through for 24 or 32 steps. Each
/// is a little behind the one before.
fn shallow_balls(parts: &mut Parts, drop: f32, first: f32, step: f32) -> Vec<PartId> {
    let ball = parts.sphere("ball", 1.0).unwrap();
    let ball = parts.moved("lifted", ball, Vec3::Y * drop).unwrap();
    let place = |i: u8| Vec3::X * ((first + step * f32::from(i)) * NANO);
    let balls = (0..59).map(|i| parts.moved("ball", ball, place(i)).unwrap());
    balls.collect()
}

/// What a ray from far away meets in the whole range, and in the two halves around the part.
fn from_afar(parts: &mut Parts, part: PartId) -> [Option<Hit>; 3] {
    let far = MAX_COORDINATE - 8.0;
    let part = parts.moved("far", part, Vec3::X * far).unwrap();
    let solid = parts.solid(part).unwrap();
    let ray = Ray::new(Vec3::new(-MAX_COORDINATE, 1.0, 0.0), Vec3::X);
    let middle = MAX_COORDINATE + far;
    [(0.0, 3e6), (0.0, middle), (middle, 3e6)].map(|(a, b)| solid.trace(&ray, a, b).unwrap())
}

#[test]
fn close_places_do_not_make_a_common_piece() {
    // Ball i holds the ray from 1.25 i - 26 to 1.25 i - 2 steps, so no place is in all of them.
    let drop = 72.0 * NANO * NANO;
    let mut parts = Parts::new();
    let balls = shallow_balls(&mut parts, drop, -14.0, 1.25);
    let mut both = |a, b| parts.intersection("both", a, b).unwrap();
    let from_left = balls[1..].iter().copied().reduce(&mut both).unwrap();
    let from_left = both(balls[0], from_left);
    let from_right = balls.iter().rev().copied().reduce(|a, b| both(b, a));
    for part in [from_left, from_right.unwrap()] {
        assert_eq!(
            from_afar(&mut parts, part).map(|hit| hit.is_some()),
            [false; 3]
        );
    }
}

#[test]
fn close_places_do_not_hide_a_piece() {
    // Ball i holds the ray from 0.875 i - 16 to 0.875 i + 16 steps. The box ends at 12.
    let drop = NANO / (1_u32 << 23) as f32;
    let mut parts = Parts::new();
    let balls = shallow_balls(&mut parts, drop, 0.0, 0.875);
    let all = balls
        .into_iter()
        .reduce(|all, ball| parts.union("all", ball, all).unwrap());
    let block = parts.cuboid("block", Vec3::splat(4.0)).unwrap();
    let block = parts.moved("block", block, Vec3::X * -2.0).unwrap();
    let block = parts
        .moved("block", block, Vec3::X * (12.0 * NANO))
        .unwrap();
    let both = parts.intersection("both", all.unwrap(), block).unwrap();
    let [whole, before, after] = from_afar(&mut parts, both);
    for hit in [whole, before] {
        // The first ball is the last one of the nested unions.
        let hit = hit.expect("26 nm of solid");
        assert_eq!((hit.t, hit.surface_id), (2.0 * MAX_COORDINATE - 8.0, 59));
        assert!(hit.normal.y > 0.999, "{hit:?}");
    }
    // That range begins inside.
    assert_eq!(
        after.map(|hit| (hit.normal, hit.surface_id)),
        Some((Vec3::X, 60))
    );
}

#[test]
fn parts_that_touch_leave_neither_a_seam_nor_a_film() {
    // Two parts touch in one point of the ray. The place of each comes from other planes or from
    // the formula of a ball, so the two differ in their last digits.
    let mut random = Random(11);
    for case in 0..2000 {
        let way = Vec3::from_array([0; 3].map(|_| (1 + random.next() % 7) as f32));
        let scale = (262_144.0 / way.length()).floor() / 262_144.0;
        let sides = Vec3::from_array([0; 3].map(|_| [-1.0, 1.0][random.next() as usize % 2]));
        let far = [Vec3::ZERO, Vec3::new(-262_144.0, 1023.0, 524_288.0)][case / 4 % 2];
        let back = (12 + random.next() % [8, 4096][case / 8 % 2]) as f32;
        let ray = Ray {
            origin: far - way * sides * back,
            dir: way * sides * scale,
        };
        let touch = f64::from(back) / f64::from(scale);

        let mut parts = Parts::new();
        let mut part = |is_ball: bool, side: f32| {
            let (part, offset) = if is_ball {
                let offset = [Vec3::new(3.0, 4.0, 0.0), Vec3::new(0.0, 0.0, 5.0)];
                let offset = offset[random.next() as usize % 2];
                (parts.sphere("ball", 5.0).unwrap(), offset)
            } else {
                let size = Vec3::splat(4.0);
                (parts.cuboid("box", size).unwrap(), size * 0.5)
            };
            let part = parts.moved("part", part, offset * sides * side);
            parts.moved("part", part.unwrap(), far).unwrap()
        };
        let (before, after) = (part(case % 2 == 0, -1.0), part(case / 2 % 2 == 0, 1.0));
        let (all, _) = cuboid(&mut parts, "all", far, Vec3::splat(64.0));
        let mut boolean = |cut: bool, a, b| {
            let part = if cut {
                parts.difference("rest", a, b)
            } else {
                parts.union("both", a, b)
            };
            part.unwrap()
        };
        let both = boolean(false, before, after);
        let others = boolean(true, all, after);
        let common = boolean(true, before, others);
        let hole = boolean(true, all, before);
        let hole = boolean(true, hole, after);
        let trace = |part, start: f64| {
            let solid = parts.solid(part).unwrap();
            solid.trace(&ray, start as f32, 1e6).unwrap()
        };
        let what = format!("case {case}, {ray:?}");
        assert!(trace(common, 0.0).is_none(), "{what}");
        for part in [both, hole] {
            let hit = trace(part, touch - 0.5).expect(&what);
            assert!(f64::from(hit.t) > touch + 1.0, "{what}: {hit:?}");
        }
    }
}

/// Moves a part by the exact sum of some offsets along X.
fn along_x(parts: &mut Parts, part: PartId, offsets: &[f32]) -> PartId {
    offsets.iter().fold(part, |part, &x| {
        parts.moved("moved", part, Vec3::X * x).unwrap()
    })
}

/// Points far along X, as sums of offsets. A ray from far away has one of the places where it is
/// looked at right there. This was so for the first one until the places got plain coordinates,
/// and is so for the others now.
fn contacts() -> [[f32; 4]; 4] {
    let gap = 1.0 / (1_u64 << 40) as f32;
    let tiny = 1.0 / (1_u64 << 59) as f32;
    let far = MAX_COORDINATE - 8.0;
    [
        [far, 3805.0 * gap, 3.473_926e-13, 3.445_046_8e-18],
        [far, 3805.0 * gap, 0.375 * gap, 0.0],
        [far, 3805.0 * gap, 0.375 * gap, tiny],
        [far, 3805.0 * gap, 0.375 * gap, -tiny],
    ]
}

/// A ball of radius 5/256 that a ray along X enters at the sum of the offsets, not head-on.
fn ball_from(parts: &mut Parts, offsets: &[f32]) -> PartId {
    let ball = parts.sphere("ball", 5.0 / 256.0).unwrap();
    let beside = Vec3::new(3.0, 4.0, 0.0) / 256.0;
    let ball = parts.moved("beside", ball, beside).unwrap();
    along_x(parts, ball, offsets)
}

/// A box with edges of 4 m that is before a place on X or behind it.
fn block_at(parts: &mut Parts, side: f32, offsets: &[f32]) -> PartId {
    let block = parts.cuboid("block", Vec3::splat(4.0)).unwrap();
    let block = along_x(parts, block, &[2.0 * side]);
    along_x(parts, block, offsets)
}

#[test]
fn a_contact_at_any_place_leaves_no_gap_in_a_thin_piece() {
    let ray = Ray::new(Vec3::X * -MAX_COORDINATE, Vec3::X);
    let gap = 1.0 / (1_u64 << 40) as f32;
    for contact in contacts() {
        let mut closer = contact;
        let last = closer.iter().rposition(|&x| x != 0.0).unwrap();
        // The next smaller number.
        let bits = closer[last].to_bits();
        let less = if closer[last] > 0.0 {
            bits - 1
        } else {
            bits + 1
        };
        closer[last] = f32::from_bits(less);
        // The ball touches the box, or overlaps it by the last digit of its offset.
        for start in [contact, closer] {
            let mut parts = Parts::new();
            let block = block_at(&mut parts, -1.0, &contact);
            let ball = ball_from(&mut parts, &start);
            let both = parts.union("both", block, ball).unwrap();
            // What is left is 3.18 pm long, around the contact.
            let before = block_at(&mut parts, -1.0, &[1.75 * gap]);
            let behind = block_at(&mut parts, 1.0, &[-1.75 * gap]);
            let window = parts.intersection("window", before, behind).unwrap();
            let window = along_x(&mut parts, window, &contact);
            let piece = parts.intersection("piece", both, window).unwrap();
            let hit = parts.solid(piece).unwrap().trace(&ray, 0.0, 4e6).unwrap();
            let hit = hit.expect("3.18 pm of solid");
            assert_eq!(
                (hit.t, hit.normal),
                (2.0 * MAX_COORDINATE - 8.0, Vec3::NEG_X)
            );
            assert_eq!(hit.surface_id, 4, "{contact:?}");
        }
    }
}

#[test]
fn a_ball_and_a_box_met_at_any_place_belong_to_the_left_part() {
    let ray = Ray::new(Vec3::X * -MAX_COORDINATE, Vec3::X);
    for contact in contacts() {
        let mut parts = Parts::new();
        let ball = ball_from(&mut parts, &contact);
        let block = block_at(&mut parts, 1.0, &contact);
        for (left, right, is_ball) in [(ball, block, true), (block, ball, false)] {
            let both = parts.union("both", left, right).unwrap();
            let hit = parts.solid(both).unwrap().trace(&ray, 0.0, 4e6).unwrap();
            let hit = hit.unwrap();
            assert_eq!(hit.surface_id, 1, "{contact:?}");
            assert_eq!(hit.normal.y < -0.79, is_ball, "{contact:?}, {hit:?}");
        }
    }
}

#[test]
fn the_distance_of_a_hit_is_rounded_once() {
    // The face is 58 pm behind the middle between two f32.
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    let block = along_x(&mut parts, block, &[1.0625, 1.0 / (1_u64 << 34) as f32]);
    let ray = Ray::new(Vec3::X * -MAX_COORDINATE, Vec3::X);
    let hit = parts.solid(block).unwrap().trace(&ray, 0.0, 4e6).unwrap();
    assert_eq!(hit.unwrap().t, MAX_COORDINATE + 0.125);
}

#[test]
fn the_normal_of_a_tiny_ball_far_away_is_against_the_ray() {
    let along = Vec3::new(0.6, 0.8, 0.0);
    let ray = Ray::new(along * -1_048_576.0, Vec3::new(3.0, 4.0, 0.0));
    let power = |n: u32| 1.0 / (1_u64 << n) as f32;
    let radius = power(19);
    // The ray is this far below the top of the ball, so that it meets the surface at a small
    // angle with this sine.
    let below_top = [
        (vec![-power(60)], power(20)),
        (vec![power(60), -(power(60) + power(63) / 2.0)], power(22)),
    ];
    for (offsets, sine) in below_top {
        let mut parts = Parts::new();
        let mut ball = parts.sphere("ball", radius).unwrap();
        for z in [radius].iter().chain(&offsets) {
            ball = parts.moved("below", ball, Vec3::Z * *z).unwrap();
        }
        let ball = parts.moved("ahead", ball, along * power(32)).unwrap();
        let hit = parts.solid(ball).unwrap().trace(&ray, 0.0, 2e6).unwrap();
        let normal = hit.expect("the top of the ball").normal.as_dvec3();
        let facing = normal.dot(ray.dir.as_dvec3());
        let error = (facing + f64::from(sine)).abs();
        assert!(error < 0.01 * f64::from(sine), "{offsets:?}: {facing:e}");
    }
}

#[test]
fn a_step_from_an_edge_leaves_all_of_its_faces() {
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    let solid = parts.solid(block).unwrap();
    let edge = Ray::new(Vec3::new(2.0, 2.0, 0.0), Vec3::new(-1.0, -1.0, 0.0));
    let hit = solid.trace(&edge, 0.0, 9.0).unwrap().unwrap();
    assert_eq!(
        (hit.position, hit.normal),
        (Vec3::new(1.0, 1.0, 0.0), Vec3::X)
    );
    let step = 2.0 * f32::EPSILON + DEPTH_TOLERANCE as f32;
    let target = Vec3::new(-1.0, -0.5, 0.0);
    let trace = |from: Vec3| solid.trace(&Ray::new(from, target - from), 0.0, 9.0);
    // Against one of the normals, the new origin is still on the other face. That is allowed.
    let on_face = trace(hit.position - step * Vec3::X).unwrap().unwrap();
    assert_eq!((on_face.t, on_face.normal), (0.0, Vec3::Y));
    // Against both of them, it is inside.
    let inside = trace(hit.position - step * (Vec3::X + Vec3::Y))
        .unwrap()
        .unwrap();
    assert_eq!(inside.normal, Vec3::NEG_X);
    assert!((inside.position - target).length() < 1e-6, "{inside:?}");
}

#[test]
fn a_ray_just_below_the_top_of_the_largest_ball_stops_at_it() {
    let (radius, depth) = (524_288.0_f32, 32_769.0 / (1_u64 << 35) as f32);
    let mut parts = Parts::new();
    let (ball, _) = ball(&mut parts, "ball", Vec3::Y * depth, radius);
    let place = Vec3::new(-1.500_008, radius, 0.0);
    let (block, _) = cuboid(&mut parts, "block", place, Vec3::ONE);
    let (r, d) = (f64::from(radius), f64::from(depth));
    let t = 2.0 - (d * (2.0 * r - d)).sqrt();
    assert!((t - 0.999_984_741_3).abs() < 1e-10);
    let from = Vec3::new(-2.0, radius, 0.0);
    let hit = Some((t, Vec3::Y, "ball"));
    expect(&parts.solid(ball).unwrap(), from, Vec3::X, hit);
    // The block ends 7 µm behind that place.
    for (a, b) in [(ball, block), (block, ball)] {
        let both = parts.intersection("both", a, b).unwrap();
        expect(&parts.solid(both).unwrap(), from, Vec3::X, hit);
    }
}

#[test]
fn a_start_right_next_to_a_surface_knows_its_side() {
    // The face that the ray goes through first, or has just left behind, is closer to its start
    // than any f32 or f64 coordinate tells at this distance from the origin.
    let far = Vec3::new(262_144.0, -4096.0, 1024.0);
    for bits in [30, 35, 39] {
        let step = 1.0 / (1_u64 << bits) as f32;
        for (size, name) in [
            (1.0, "ball"),
            (1.0, "block"),
            (100_000.0, "ball"),
            (100_000.0, "block"),
        ] {
            let mut parts = Parts::new();
            let shape = match name {
                "ball" => parts.sphere(name, size),
                _ => parts.cuboid(name, Vec3::splat(2.0 * size)),
            };
            let mut solid = |offset: f32, dir: Vec3| {
                let mut part = shape.unwrap();
                for offset in [dir * size, dir * offset, far] {
                    part = parts.moved("moved", part, offset).unwrap();
                }
                let hit = parts
                    .solid(part)
                    .unwrap()
                    .trace(&Ray { origin: far, dir }, 0.0, 1e7);
                hit.unwrap().map(|hit| (hit.t, hit.normal))
            };
            for dir in [Vec3::X, Vec3::NEG_X] {
                // In front of the surface, and behind it.
                assert_eq!(solid(step, dir), Some((step, -dir)), "{name} {size} {bits}");
                assert_eq!(
                    solid(-step, dir),
                    Some((2.0 * size, dir)),
                    "{name} {size} {bits}"
                );
            }
        }
        // The same at the other end of the shape.
        for name in ["ball", "block"] {
            let mut parts = Parts::new();
            let shape = match name {
                "ball" => parts.sphere(name, 100_000.0),
                _ => parts.cuboid(name, Vec3::splat(200_000.0)),
            };
            let mut hit = |offset: f32| {
                let mut part = shape.unwrap();
                for offset in [Vec3::X * -100_000.0, Vec3::X * offset, far] {
                    part = parts.moved("moved", part, offset).unwrap();
                }
                let ray = Ray::new(far, Vec3::X);
                let hit = parts.solid(part).unwrap().trace(&ray, 0.0, 1e7);
                hit.unwrap().map(|hit| (hit.t, hit.normal))
            };
            assert_eq!(hit(step), Some((step, Vec3::X)), "{name} {bits}");
            assert_eq!(hit(-step), None, "{name} {bits}");
        }
    }
}

#[test]
fn the_shallowest_chords_of_the_largest_ball_count() {
    // An offset below 2^-60 m counts as 0, and then the ray touches the ball.
    let radius = 524_288.0_f32;
    for from in [-2.0, -4096.0, -MAX_COORDINATE] {
        for bits in [30, 40, 50, 60, 61] {
            let depth = 1.0 / (1_u64 << bits) as f32;
            let mut parts = Parts::new();
            let (ball, _) = ball(&mut parts, "ball", Vec3::Y * depth, radius);
            let chord = 2.0 * (f64::from(depth) * 2.0 * f64::from(radius)).sqrt();
            let t = -f64::from(from) - 0.5 * chord;
            let hit = (bits <= 60).then_some((t, Vec3::Y, "ball"));
            let origin = Vec3::new(from, radius, 0.0);
            expect(&parts.solid(ball).unwrap(), origin, Vec3::X, hit);
        }
    }
}

#[test]
fn a_face_behind_the_start_is_not_met_again() {
    let mut parts = Parts::new();
    let far = Vec3::Z * 524_288.0;
    let (block, _) = cuboid(&mut parts, "block", far + Vec3::X, Vec3::splat(2.0));
    let solid = parts.solid(block).unwrap();
    let ray = Ray::new(far, Vec3::X);
    let hit = |from: f32| {
        let hit = solid.trace(&ray, from, 5.0).unwrap().unwrap();
        (hit.t, hit.normal)
    };
    assert_eq!(hit(0.0), (0.0, Vec3::NEG_X));
    // The smallest start is beyond the face, which has no error here.
    for from in [f32::from_bits(1), 1e-20, 3e-8, 1e-3, 1.0] {
        assert_eq!(hit(from), (2.0, Vec3::X), "{from}");
    }
    // A start on the second face is outside.
    assert_eq!(hit(f32::from_bits(2.0_f32.to_bits() - 1)), (2.0, Vec3::X));
    assert!(solid.trace(&ray, 2.0, 5.0).unwrap().is_none());
}

#[test]
fn faces_met_at_once_belong_to_the_left_part() {
    // The ball and the face of the block both go through (-4, 3, 0).
    let mut parts = Parts::new();
    let ball = parts.sphere("ball", 5.0).unwrap();
    let block = parts.cuboid("block", Vec3::new(8.0, 12.0, 12.0)).unwrap();
    let t = 2.0_f64.sqrt();
    let (round, flat) = (Vec3::new(-0.8, 0.6, 0.0), Vec3::NEG_X);
    for (a, b, normal, name) in [(ball, block, round, "ball"), (block, ball, flat, "block")] {
        let both = parts.intersection("both", a, b).unwrap();
        let solid = parts.solid(both).unwrap();
        let (from, way) = (Vec3::new(-5.0, 2.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
        expect(&solid, from, way, Some((t, normal, name)));
        let field = solid.field(Vec3::new(-4.0, 3.0, 0.0)).unwrap();
        assert_eq!((field.value, field.surface_id), (0.0, 1));
    }
}

#[test]
fn a_ball_and_a_face_met_at_once_are_a_tie_from_everywhere() {
    // Points of the ball with whole coordinates. Each lies in the plane of a face of a block.
    // The way there has so many digits that rounding gives the two shapes different places.
    let mut random = Random(13);
    let mut hits = 0;
    for _ in 0..4000 {
        let mut whole =
            |low: i32, high: i32| (low + (random.next() % (high - low + 1) as u64) as i32) as f32;
        let point = [
            Vec3::new(3.0, 4.0, 0.0),
            Vec3::new(4.0, 0.0, 3.0),
            Vec3::new(-3.0, 0.0, 4.0),
        ][whole(0, 2) as usize];
        let way = Vec3::new(whole(-3, 3), whole(-3, 3), whole(-3, 3));
        let (back, more) = (whole(1, 99_999), whole(1, 1 << 20) / (1 << 30) as f32);
        // The ray enters the ball and the block there, and not at an edge of the block.
        if point.dot(way) >= 0.0 || way.x * point.x >= 0.0 {
            continue;
        }
        let mut parts = Parts::new();
        let ball = parts.sphere("ball", 5.0).unwrap();
        let size = Vec3::new(2.0 * point.x.abs(), 40.0, 40.0);
        let block = parts.cuboid("block", size).unwrap();
        // The same numbers, scaled to a length of almost one.
        let steps = (1_u32 << 22) as f32;
        let scale = (steps / way.length()).floor() / steps;
        let ray = Ray {
            origin: Vec3::ZERO,
            dir: way * scale,
        };
        for (a, b) in [(ball, block), (block, ball)] {
            let mut both = parts.intersection("both", a, b).unwrap();
            for offset in [-point, way * more, way * back] {
                both = parts.moved("moved", both, offset).unwrap();
            }
            let hit = parts.solid(both).unwrap().trace(&ray, 0.0, 1e6).unwrap();
            let hit = hit.unwrap();
            assert_eq!(hit.surface_id, 1, "{point} {way} {back} {more}");
            let t = (f64::from(back) + f64::from(more)) / f64::from(scale);
            assert!((f64::from(hit.t) - t).abs() <= tolerance(t), "{hit:?}");
            hits += 1;
        }
    }
    assert!(hits > 1500, "{hits}");
}

#[test]
fn a_ray_range_is_kept() {
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    let solid = parts.solid(block).unwrap();
    let ray = Ray::new(Vec3::new(-4.0, 0.0, 0.0), Vec3::X);
    let t = |from, to| solid.trace(&ray, from, to).unwrap().map(|hit| hit.t);
    assert_eq!(t(0.0, 2.9), None);
    assert!((t(0.0, 3.1).unwrap() - 3.0).abs() < 1e-5);
    // It starts inside.
    assert!((t(4.0, 100.0).unwrap() - 5.0).abs() < 1e-5);
    assert_eq!(t(4.0, 4.5), None);
    assert_eq!(t(5.1, f32::INFINITY), None);
    assert_eq!(t(3.5, 3.5), None);
}

#[test]
fn surfaces_lead_back_to_their_names() {
    let mut parts = Parts::new();
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    let drill = parts.cuboid("drill", Vec3::new(0.5, 0.5, 4.0)).unwrap();
    let pin = parts.sphere("pin", 0.1).unwrap();
    let wide = parts.difference("wide", drill, pin).unwrap();
    let hole = parts.difference("hole", block, wide).unwrap();
    let near = parts
        .moved("near", hole, Vec3::new(-3.0, 0.0, 0.0))
        .unwrap();
    let pair = parts.union("pair", near, hole).unwrap();
    let solid = parts.solid(pair).unwrap();
    assert_eq!(solid.surface_count(), 6);
    let source = |id| {
        let source = solid.provenance(id).unwrap();
        (
            source.definition,
            source.part,
            source.kind,
            source.path.join("/"),
        )
    };
    let path = |path: &str| path.to_owned();
    assert_eq!(
        source(1),
        (
            "block",
            "block",
            FaceKind::Shape,
            path("pair/near/hole/block")
        )
    );
    assert_eq!(
        source(2),
        (
            "hole",
            "drill",
            FaceKind::Cut,
            path("pair/near/hole/wide/drill")
        )
    );
    assert_eq!(
        source(3),
        (
            "hole",
            "pin",
            FaceKind::Cut,
            path("pair/near/hole/wide/pin")
        )
    );
    assert_eq!(
        source(4),
        ("block", "block", FaceKind::Shape, path("pair/hole/block"))
    );
    assert_eq!(
        source(6),
        ("hole", "pin", FaceKind::Cut, path("pair/hole/wide/pin"))
    );
    assert_eq!(solid.provenance(0), None);
    assert_eq!(solid.provenance(7), None);
    // The wall of each hole, from its middle.
    for (x, id) in [(-3.0, 2), (0.0, 5)] {
        let ray = Ray::new(Vec3::new(x, 0.0, 0.5), Vec3::X);
        let hit = solid.trace(&ray, 0.0, 10.0).unwrap().unwrap();
        assert_eq!((hit.surface_id, hit.normal), (id, Vec3::NEG_X));
        assert_eq!(solid.field(hit.position).unwrap().surface_id, id);
    }
}

#[test]
fn invalid_parts_points_and_rays_are_refused() {
    let mut parts = Parts::new();
    for bad in [
        0.0,
        -1.0,
        MIN_SIZE * 0.5,
        MAX_COORDINATE * 2.1,
        f32::NAN,
        f32::INFINITY,
    ] {
        let size = Vec3::new(1.0, bad, 1.0);
        assert_eq!(parts.cuboid("bad", size), Err(SolidError::Size), "{bad}");
        assert_eq!(parts.sphere("bad", bad), Err(SolidError::Size), "{bad}");
    }
    let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
    for bad in [MAX_COORDINATE, f32::NAN, f32::NEG_INFINITY] {
        let moved = parts.moved("bad", block, Vec3::Y * bad);
        assert_eq!(moved, Err(SolidError::Offset), "{bad}");
    }
    let far = parts.moved("far", block, Vec3::X * 2.0).unwrap();
    assert_eq!(
        parts.difference("bad", block, block),
        Err(SolidError::Empty)
    );
    // They share a face but no volume.
    assert_eq!(
        parts.intersection("bad", block, far),
        Err(SolidError::Empty)
    );
    let solid = parts.solid(block).unwrap();
    for bad in [
        Vec3::X * f32::NAN,
        Vec3::Y * f32::INFINITY,
        Vec3::Z * MAX_COORDINATE * 1.5,
    ] {
        assert_eq!(solid.field(bad), Err(SolidError::Point));
        let ray = Ray {
            origin: bad,
            dir: Vec3::X,
        };
        assert!(matches!(solid.trace(&ray, 0.0, 1.0), Err(SolidError::Ray)));
    }
    for (dir, t_min, t_max) in [
        (Vec3::ZERO, 0.0, 1.0),
        (Vec3::X * 2.0, 0.0, 1.0),
        (Vec3::X * f32::NAN, 0.0, 1.0),
        (Vec3::X, 1.0, 0.0),
        (Vec3::X, -1.0, 1.0),
        (Vec3::X, 0.0, f32::NAN),
    ] {
        let ray = Ray {
            origin: Vec3::ZERO,
            dir,
        };
        assert!(matches!(
            solid.trace(&ray, t_min, t_max),
            Err(SolidError::Ray)
        ));
    }
    let mut other = Parts::new();
    assert_eq!(
        other.moved("bad", block, Vec3::X),
        Err(SolidError::UnknownPart)
    );
    assert_eq!(other.solid(block).err(), Some(SolidError::UnknownPart));

    let mut deep = block;
    let error = loop {
        match parts.moved("deep", deep, Vec3::X * 0.5) {
            Ok(id) => deep = id,
            Err(error) => break error,
        }
    };
    assert_eq!(error, SolidError::Depth);
    assert_eq!(parts.solid(deep).unwrap().bounds().max.x, 1.0 + 63.0 * 0.5);
    // Each union doubles the surfaces without a copy of the part: 2^15 is the last to fit.
    let mut many = block;
    let mut unions = 0;
    let error = loop {
        match parts.union("many", many, many) {
            Ok(id) => many = id,
            Err(error) => break error,
        }
        unions += 1;
    };
    assert_eq!((error, unions), (SolidError::Surfaces, 15));
}

#[test]
fn rays_at_a_small_angle_stop_at_the_crossing() {
    // Far from the origin, a width in space is a long way on a ray that hardly descends.
    let mut parts = Parts::new();
    let far = Vec3::Z * 524_288.0;
    let (plate, _) = cuboid(&mut parts, "plate", far, Vec3::new(8.0, 2.0, 2.0));
    let solid = parts.solid(plate).unwrap();
    let slope = 1.0 / 1024.0;
    let origin = far + Vec3::new(0.0, 1.0 + slope, 0.0);
    let ray = Ray::new(origin, Vec3::new(1.0, -slope, 0.0));
    let hit = solid.trace(&ray, 0.0, 10.0).unwrap().unwrap();
    assert!((f64::from(hit.t) - 1.000_000_477).abs() < 2e-7, "{hit:?}");

    let mut random = Random(6);
    let mut hits = [0; 3];
    for case in 0..3000 {
        let mut parts = Parts::new();
        let center = [
            Vec3::ZERO,
            far,
            Vec3::new(-524_288.0, 0.0, 4096.0),
            Vec3::splat(65_536.0),
        ][case % 4];
        let mut block = |name, size: Vec3| {
            let size = size + random.vector(0.5);
            cuboid(&mut parts, name, center + random.vector(1.0), size)
        };
        let (a, left) = block("a", Vec3::splat(4.0));
        let (b, right) = block("b", Vec3::new(1.0, 4.0, 1.0));
        let (left, right) = (Box::new(left), Box::new(right));
        let kind = case / 4 % 3;
        let (part, truth) = match kind {
            0 => (parts.union("all", a, b), Truth::Union(left, right)),
            1 => (
                parts.difference("rest", a, b),
                Truth::Difference(left, right),
            ),
            _ => (
                parts.intersection("both", a, b),
                Truth::Intersection(left, right),
            ),
        };
        let solid = parts.solid(part.unwrap()).unwrap();
        // Toward a place on the upper face, from either side of it.
        let slope = [1e-1, 1e-2, 1e-3, 1e-4, 1e-5][case % 5] * random.range(-1.0, 1.0);
        let top = solid.bounds().max.y;
        let place =
            Vec3::new(center.x, top, center.z) + random.vector(0.5) * Vec3::new(1.0, 0.0, 1.0);
        let way = Vec3::new(random.range(-1.0, 1.0), slope, 1.0);
        let ray = Ray::new(place - way * 3.0, way);
        let pieces = truth.inside(ray.origin.as_dvec3(), ray.dir.as_dvec3());
        let ends: Vec<f64> = pieces.iter().flat_map(|p| [p.0, p.1]).collect();
        if ends.iter().any(|t| t.abs() < 1e-5) || ends.windows(2).any(|e| e[1] - e[0] < 1e-5) {
            continue;
        }
        let first = ends.into_iter().find(|&t| t > 0.0);
        let hit = solid.trace(&ray, 0.0, 100.0).unwrap();
        match (first, hit) {
            (None, None) => {}
            (Some(t), Some(hit)) => {
                let error = (f64::from(hit.t) - t).abs();
                assert!(
                    error <= tolerance(t),
                    "case {case}, {ray:?}: {} for {t}",
                    hit.t
                );
                hits[kind] += 1;
            }
            other => panic!("case {case}, {ray:?}: {other:?}"),
        }
    }
    assert!(hits.iter().all(|&hits| hits > 300), "{hits:?}");
}

#[test]
fn a_shared_face_with_both_sides_filled_is_inside() {
    let mut parts = Parts::new();
    for center in [Vec3::ZERO, Vec3::new(0.0, -4096.0, 524_288.0)] {
        let mut block = |name, place: Vec3, size: f32| {
            cuboid(&mut parts, name, center + place, Vec3::splat(size)).0
        };
        let (a, b) = (block("a", Vec3::ZERO, 2.0), block("b", Vec3::Y * 2.0, 2.0));
        let (c, d) = (
            block("c", Vec3::Z * 2.0, 2.0),
            block("d", Vec3::new(0.0, 2.0, 2.0), 2.0),
        );
        let big = block("big", Vec3::ZERO, 8.0);
        let pair = parts.union("pair", a, b).unwrap();
        let three = parts.union("three", pair, c).unwrap();
        let four = parts.union("four", three, d).unwrap();
        let hole = parts.difference("hole", big, pair).unwrap();
        let wide = parts.difference("wide", big, four).unwrap();
        let both = parts.intersection("both", big, pair).unwrap();
        let half = parts.difference("half", pair, b).unwrap();

        // In the plane between a and b.
        let (from, slanted) = (center + Vec3::new(-2.0, 1.0, 0.0), Vec3::new(4.0, 0.0, 1.0));
        let long = f64::from(slanted.length()) / 4.0;
        let (enter, leave) = (Vec3::NEG_X, Vec3::X);
        for part in [pair, three, four, both] {
            let solid = parts.solid(part).unwrap();
            expect(&solid, from, Vec3::X, Some((1.0, enter, "a")));
            expect(&solid, from, slanted, Some((long, enter, "a")));
            expect(
                &solid,
                from + Vec3::X * 2.0,
                Vec3::X,
                Some((1.0, leave, "a")),
            );
            expect(
                &solid,
                from - Vec3::X,
                slanted,
                Some((2.0 * long, enter, "a")),
            );
        }
        for part in [hole, wide] {
            let solid = parts.solid(part).unwrap();
            expect(&solid, from, Vec3::X, Some((1.0, leave, "a")));
            expect(&solid, from, slanted, Some((long, leave, "a")));
            // From the hole to its far wall.
            expect(
                &solid,
                from + Vec3::X * 2.0,
                Vec3::X,
                Some((1.0, enter, "a")),
            );
        }
        // One side is empty: the ray runs along the surface.
        let solid = parts.solid(half).unwrap();
        expect(&solid, from, Vec3::X, None);
        expect(&solid, from, slanted, None);
        // Across the shared face, from it and along the edge that all four share.
        let solid = parts.solid(four).unwrap();
        expect(&solid, center + Vec3::Y, Vec3::Y, Some((2.0, Vec3::Y, "b")));
        let edge = center + Vec3::new(-2.0, 1.0, 1.0);
        expect(&solid, edge, Vec3::X, Some((1.0, enter, "a")));
        expect(&parts.solid(three).unwrap(), edge, Vec3::X, None);
    }

    // Two balls that touch fill both sides of one point only.
    let (left, _) = ball(&mut parts, "left", Vec3::NEG_X, 1.0);
    let (right, _) = ball(&mut parts, "right", Vec3::X, 1.0);
    let touching = parts.union("touching", left, right).unwrap();
    let solid = parts.solid(touching).unwrap();
    expect(&solid, Vec3::new(0.0, -3.0, 0.0), Vec3::Y, None);
    expect(&solid, Vec3::NEG_X, Vec3::X, Some((3.0, Vec3::X, "right")));
}

/// Unit cells of a cube that boxes with whole coordinates fill.
type Cells = Vec<bool>;
const CELLS: i32 = 6;

fn cell(cells: &Cells, place: [i32; 3]) -> bool {
    let inside = place.iter().all(|i| (0..CELLS).contains(i));
    inside && cells[(place[0] + CELLS * (place[1] + CELLS * place[2])) as usize]
}

/// A random solid of `count` boxes with whole coordinates, its cells and its boxes in order.
fn bricks(
    parts: &mut Parts,
    random: &mut Random,
    count: u32,
    boxes: &mut Vec<[[i32; 3]; 2]>,
) -> (PartId, Cells) {
    if count == 1 {
        let ends = [0; 3].map(|_| {
            let (a, b) = (random.next() % 6, random.next() % 6);
            (a.min(b) as i32, a.max(b) as i32 + 1)
        });
        let (low, high) = (ends.map(|e| e.0), ends.map(|e| e.1));
        boxes.push([low, high]);
        let corner = |place: [i32; 3]| Vec3::from_array(place.map(|i| i as f32));
        let (min, max) = (corner(low), corner(high));
        let (part, _) = cuboid(parts, "brick", (min + max) * 0.5, max - min);
        let filled = |i: i32| {
            let place = [i % CELLS, i / CELLS % CELLS, i / CELLS / CELLS];
            (0..3).all(|k| low[k] <= place[k] && place[k] < high[k])
        };
        return (part, (0..CELLS * CELLS * CELLS).map(filled).collect());
    }
    let (a, left) = bricks(parts, random, count - count / 2, boxes);
    let (b, right) = bricks(parts, random, count / 2, boxes);
    let join = |op: fn(bool, bool) -> bool| {
        let pairs = left.iter().zip(&right);
        pairs.map(|(&a, &b)| op(a, b)).collect()
    };
    match random.next() % 5 {
        0 => {
            if let Ok(both) = parts.intersection("both", a, b) {
                return (both, join(|a, b| a && b));
            }
        }
        1 | 2 => {
            return (
                parts.difference("rest", a, b).unwrap(),
                join(|a, b| a && !b),
            )
        }
        _ => {}
    }
    (parts.union("all", a, b).unwrap(), join(|a, b| a || b))
}

/// Where a ray first changes sides in the cells. On a plane between cells, both sides count.
/// Fails if the ray goes past an edge too closely to tell on which side.
fn first_change(cells: &Cells, origin: DVec3, dir: DVec3) -> Result<Option<f64>, ()> {
    let mut places = vec![-1.0, 0.0, 100.0];
    for i in (0..3).filter(|&i| dir[i] != 0.0) {
        places.extend((0..=CELLS).map(|plane| (f64::from(plane) - origin[i]) / dir[i]));
    }
    places.retain(|t| (-1.0..=100.0).contains(t));
    places.sort_by(f64::total_cmp);
    places.dedup_by(|b, a| *b - *a < 1e-13);
    if places.windows(2).any(|pair| pair[1] - pair[0] < 1e-5) {
        return Err(());
    }
    // All of the cells around the middle of a piece are filled.
    let filled = |from: f64, to: f64| {
        let p = origin + dir * (0.5 * (from + to));
        let low = [0, 1, 2].map(|i| (p[i].ceil() - 1.0) as i32);
        let high = [0, 1, 2].map(|i| p[i].floor() as i32);
        (0..8).all(|bits: usize| {
            let pick = |i: usize| {
                if (bits >> i) & 1 == 0 {
                    low[i]
                } else {
                    high[i]
                }
            };
            cell(cells, [pick(0), pick(1), pick(2)])
        })
    };
    let start = places.iter().position(|t| t.abs() < 1e-13).unwrap();
    let states: Vec<bool> = places.windows(2).map(|p| filled(p[0], p[1])).collect();
    let inside = states[start - 1] && states[start];
    let changed = (start..states.len()).find(|&i| states[i] != inside);
    let changed = changed.map(|i| &places[i..]);
    Ok(changed.map(|pair| pair[0]))
}

#[test]
fn rays_along_faces_and_edges_match_a_table_of_cells() {
    let totals = (0..240_u64).into_par_iter().map(|case| {
        let mut random = Random(1000 + case);
        let mut parts = Parts::new();
        let mut boxes = Vec::new();
        let count = 2 + case as u32 % 9;
        let (part, cells) = bricks(&mut parts, &mut random, count, &mut boxes);
        let shift = [
            Vec3::ZERO,
            Vec3::new(0.0, -4096.0, 524_288.0),
            Vec3::new(-65_536.0, 32_768.0, 1024.0),
        ][case as usize % 3];
        let part = parts.moved("shifted", part, shift).unwrap();
        let solid = parts.solid(part).unwrap();
        let (mut hits, mut along) = (0, 0);
        for _ in 0..200 {
            // Half of the coordinates lie on a plane between cells.
            let start = [0; 3].map(|_| (random.next() % 17) as f32 * 0.5 - 1.0);
            // Ratios of a power of two survive the scaling to a unit vector. So these rays go
            // exactly through edges and corners, where planes of two axes are met at once.
            let way = start.map(|from| {
                let step = [0.0, 1.0, 2.0, 4.0, 3.0][(random.next() % 5) as usize];
                // Mostly towards the cells.
                if from < (random.next() % 7) as f32 {
                    step
                } else {
                    -step
                }
            });
            if way == [0.0; 3] {
                continue;
            }
            let ray = Ray::new(shift + Vec3::from_array(start), Vec3::from_array(way));
            let (origin, dir) = (Vec3::from_array(start).as_dvec3(), ray.dir.as_dvec3());
            let Ok(expected) = first_change(&cells, origin, dir) else {
                continue;
            };
            let hit = solid.trace(&ray, 0.0, 50.0).unwrap();
            let (t, hit) = match (expected, hit) {
                (None, None) => continue,
                (Some(t), Some(hit)) => (t, hit),
                other => panic!("case {case}, {start:?} {way:?}: {other:?}"),
            };
            assert!(
                (f64::from(hit.t) - t).abs() <= tolerance(t),
                "{hit:?} for {t}"
            );
            // The named box has a face with this normal there.
            let [low, high] = boxes[usize::from(hit.surface_id) - 1];
            let axis = (0..3).find(|&i| hit.normal[i] != 0.0).unwrap();
            assert_eq!(hit.normal.abs().element_sum(), 1.0);
            let plane = origin[axis] + dir[axis] * t;
            let near = |face: i32| (plane - f64::from(face)).abs() < 1e-5;
            assert!(near(low[axis]) || near(high[axis]), "case {case}: {hit:?}");
            hits += 1;
            along += u32::from((0..3).any(|i| way[i] == 0.0 && start[i].fract() == 0.0));
        }
        (hits, along)
    });
    let (hits, along) = totals.reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    assert!(hits > 9_000 && along > 1_500, "{hits} {along}");
}

#[test]
fn nesting_does_not_choose_another_face() {
    // The faces are 52 nm apart. Far from the origin that is less than a point resolves.
    let far = Vec3::Z * 524_288.0;
    let half = |k: i32| 0.125 - k as f32 * 7.0 / (1_u32 << 27) as f32;
    let source = |parts: &Parts, part: PartId, x: f32| {
        let solid = parts.solid(part).unwrap();
        let ray = Ray::new(far + Vec3::X * x, Vec3::X);
        let hit = solid.trace(&ray, 0.0, 10.0).unwrap().unwrap();
        solid.provenance(hit.surface_id).unwrap().path.join("/")
    };
    let slab = |parts: &mut Parts, k: i32| {
        let size = Vec3::new(2.0 * half(k), 2.0, 2.0);
        parts.cuboid(&format!("k{k}"), size).unwrap()
    };
    for twice in [false, true] {
        let mut parts = Parts::new();
        let mut all = slab(&mut parts, 0);
        for k in 1..=4 {
            let mut part = slab(&mut parts, k);
            if twice && k == 4 {
                part = parts.union("same", part, part).unwrap();
            }
            all = parts.union("all", part, all).unwrap();
        }
        let all = parts.moved("far", all, far).unwrap();
        // The widest slab comes first, although it is the last of them.
        assert_eq!(source(&parts, all, -1.0), "far/all/all/all/all/k0");
    }

    // Random trees, where the order of the widths and the nesting have nothing in common.
    let mut random = Random(7);
    for case in 0..600 {
        let mut parts = Parts::new();
        let widths: Vec<i32> = (0..7).map(|_| (random.next() % 5) as i32).collect();
        let named = widths.iter().enumerate();
        let mut row: Vec<PartId> = named
            .map(|(i, &k)| {
                let size = Vec3::new(2.0 * half(k), 2.0, 2.0);
                parts.cuboid(&format!("{i}"), size).unwrap()
            })
            .collect();
        let narrow = case % 3 == 0;
        while row.len() > 1 {
            let i = (random.next() % (row.len() as u64 - 1)) as usize;
            let b = row.remove(i + 1);
            row[i] = if narrow {
                parts.intersection("row", row[i], b).unwrap()
            } else {
                parts.union("row", row[i], b).unwrap()
            };
        }
        let mut root = row[0];
        if case % 3 == 1 {
            let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
            root = parts.difference("cut", block, root).unwrap();
        }
        let root = parts.moved("far", root, far).unwrap();
        let best = if narrow {
            widths.iter().max()
        } else {
            widths.iter().min()
        };
        let first = widths.iter().position(|k| Some(k) == best).unwrap();
        let from = if case % 3 == 1 { -0.5 } else { -3.0 };
        let path = source(&parts, root, from);
        assert_eq!(path.rsplit('/').next(), Some(&*first.to_string()), "{path}");
    }
}

#[test]
fn the_same_place_through_other_parts_is_a_tie() {
    // The three numbers of each axis need more than the 53 bits of an f64. Rounding them in
    // another order moves the face, and then the later part could come first.
    let mut random = Random(11);
    for _ in 0..400 {
        let mut parts = Parts::new();
        let small = random.vector(1e-4);
        let far = random.vector(500_000.0);
        let block = parts.cuboid("block", Vec3::ONE).unwrap();
        let mut row = [[small, far], [far, small]].map(|[first, second]| {
            let part = parts.moved("once", block, first).unwrap();
            parts.moved("twice", part, second).unwrap()
        });
        if random.next() % 2 == 0 {
            row.reverse();
        }
        let both = parts.union("both", row[0], row[1]).unwrap();
        let rest = parts.difference("rest", row[0], row[1]).unwrap();
        let origin = far + random.direction() * 3.0;
        let ray = Ray::new(origin, far + random.vector(0.4) - origin);
        let hit = parts.solid(both).unwrap().trace(&ray, 0.0, 9.0).unwrap();
        assert_eq!(hit.unwrap().surface_id, 1, "{small} {far}");
        let hit = parts.solid(rest).unwrap().trace(&ray, 0.0, 9.0).unwrap();
        assert!(hit.is_none(), "{small} {far}");
    }
}

#[test]
fn rays_from_far_away_graze_balls_at_the_right_place() {
    // In a plane through the center, integers give the distance of the ray without rounding.
    let whole = |x: f32| (f64::from(x) * (1_u64 << 40) as f64) as i128;
    let mut random = Random(12);
    let (mut hits, mut misses) = (0, 0);
    while hits + misses < 4000 {
        let origin = random.direction() * 500_000.0;
        let origin = Vec3::new(origin.x, origin.y, 0.0);
        let aim = Vec3::new(random.range(-1.0, 1.0), random.range(-1.0, 1.0), 0.0);
        let ray = Ray::new(origin, aim - origin);
        let (o, d) = (ray.origin, ray.dir);
        // Smaller numbers have bits below 2^-40.
        if d.x.abs().min(d.y.abs()) < 0.01 {
            continue;
        }
        let cross = whole(o.x) * whole(d.y) - whole(o.y) * whole(d.x);
        let dot = whole(o.x) * whole(d.x) + whole(o.y) * whole(d.y);
        let unit = (1_u64 << 40) as f64;
        let length = d.as_dvec3().length();
        let nearest = cross.abs() as f64 / unit / unit / length;
        // The nearest f32 is up to 30 nm larger or smaller.
        let radius = nearest as f32;
        let depth = f64::from(radius) - nearest;
        if !(0.01..1.0).contains(&nearest) || depth.abs() < 1e-13 {
            continue;
        }
        let mut parts = Parts::new();
        let ball = parts.sphere("ball", radius).unwrap();
        let solid = parts.solid(ball).unwrap();
        let hit = solid.trace(&ray, 0.0, 1_000_000.0).unwrap();
        assert_eq!(hit.is_some(), depth > 0.0, "{depth}");
        let Some(hit) = hit else {
            misses += 1;
            continue;
        };
        let middle = -(dot as f64) / unit / unit / (length * length);
        let half = (depth * (f64::from(radius) + nearest)).sqrt() / length;
        let place = o.as_dvec3() + d.as_dvec3() * (middle - half);
        let error = (hit.position.as_dvec3() - place).length();
        let rounding = place.length() * f64::from(f32::EPSILON);
        assert!(error < DEPTH_TOLERANCE + rounding, "{error} at {depth}");
        hits += 1;
    }
    assert!(hits > 1000 && misses > 1000, "{hits} {misses}");
}

/// A start on the same ray from which it does not meet the last surface again, as documented.
fn behind(t: f32) -> f32 {
    t * (1.0 + 2.0 * f32::EPSILON) + DEPTH_TOLERANCE as f32
}

/// A new origin on one side of a surface, as documented.
fn beside(hit: &Hit, side: f32) -> Vec3 {
    let largest = hit.position.abs().max_element();
    let step = largest * 2.0 * f32::EPSILON + DEPTH_TOLERANCE as f32;
    hit.position + hit.normal * (side * step)
}

/// A random solid in one of several sizes and places.
fn placed(parts: &mut Parts, random: &mut Random, case: usize) -> (PartId, Vec3) {
    let center = random.vector([1.0, 2000.0, 60_000.0, 700_000.0][case % 4]);
    let (part, _) = tangle(parts, random, Vec3::ZERO, 1 + case as u32 % 8);
    (parts.moved("placed", part, center).unwrap(), center)
}

/// Whether two rays have met the same crossing. At an end of a range, its place is that end.
fn same(a: Option<&Hit>, b: Option<&Hit>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let apart = (f64::from(a.t) - f64::from(b.t)).abs();
            let limit = DEPTH_TOLERANCE + f64::from(b.t) * f64::from(f32::EPSILON);
            apart <= limit && (a.normal, a.surface_id) == (b.normal, b.surface_id)
        }
        _ => false,
    }
}

#[test]
fn ranges_side_by_side_lose_no_crossing() {
    let mut random = Random(21);
    let (mut splits, mut at_ends) = (0, 0);
    for case in 0..160 {
        let mut parts = Parts::new();
        let (part, center) = placed(&mut parts, &mut random, case);
        let solid = parts.solid(part).unwrap();
        for _ in 0..80 {
            let origin = center + random.vector(6.0);
            let ray = Ray::new(origin, center + random.vector(1.0) - origin);
            let trace = |a: f32, b: f32| solid.trace(&ray, a, b).unwrap();
            // Every crossing in order.
            let mut all: Vec<Hit> = Vec::new();
            let mut start = 0.0;
            while let Some(hit) = trace(start, 50.0) {
                // In turn into the solid and out of it.
                if let Some(last) = all.last() {
                    assert!(hit.t > last.t, "{hit:?} after {last:?}");
                    let ways = [last, &hit].map(|hit| hit.normal.dot(ray.dir) > 0.0);
                    assert!(ways[0] != ways[1], "{hit:?} after {last:?}");
                }
                start = behind(hit.t);
                all.push(hit);
            }
            let Some(first) = all.first() else {
                continue;
            };
            for hit in &all {
                for off in -3..=3 {
                    let end = f32::from_bits((hit.t.to_bits() as i32 + off).max(0) as u32);
                    splits += 1;
                    // The first crossing is before the end, behind it, or at it.
                    let found = trace(0.0, end).or_else(|| trace(end, 50.0));
                    assert!(same(found.as_ref(), Some(first)), "{ray:?} cut at {end}");
                    // The same from the last crossing on.
                    let from = all.iter().rev().find(|other| other.t < hit.t);
                    let from = from.map_or(0.0, |other| behind(other.t));
                    if from > end {
                        continue;
                    }
                    let found = trace(from, end).or_else(|| trace(end, 50.0));
                    assert!(
                        same(found.as_ref(), Some(hit)),
                        "{ray:?} from {from} cut at {end}"
                    );
                    // Farther from the end than the tolerance, there is no choice.
                    let limit = DEPTH_TOLERANCE + f64::from(hit.t) * f64::from(f32::EPSILON) * 0.5;
                    let gap = f64::from(end) - f64::from(hit.t);
                    if gap.abs() > limit {
                        let before = trace(from, end);
                        assert!(
                            same(before.as_ref(), (gap > 0.0).then_some(hit)),
                            "{ray:?} to {end}"
                        );
                    } else {
                        at_ends += 1;
                    }
                }
            }
        }
    }
    assert!(splits > 50_000 && at_ends > 8000, "{splits} {at_ends}");
}

#[test]
fn rays_from_beside_a_surface_do_not_meet_it_again() {
    let mut random = Random(22);
    let (mut shadows, mut blocked) = (0, 0);
    for case in 0..240 {
        // One convex shape: from its outside, no ray away from it meets it. From its inside,
        // every ray leaves it once.
        let mut parts = Parts::new();
        let center = random.vector([1.0, 2000.0, 60_000.0, 700_000.0][case % 4]);
        // Large enough for the steps of an f32 at this place.
        let size = [1.0, 1.0, 10.0, 100.0][case % 4];
        let (part, _) = if case % 8 < 4 {
            ball(&mut parts, "ball", center, size)
        } else {
            cuboid(&mut parts, "box", center, Vec3::new(1.0, 2.0, 1.5) * size)
        };
        let solid = parts.solid(part).unwrap();
        for _ in 0..40 {
            let origin = center + random.direction() * size * random.range(3.0, 9.0);
            let target = center + random.vector(0.5) * size;
            let hit = solid.trace(&Ray::new(origin, target - origin), 0.0, 1e5);
            let hit = hit.unwrap().unwrap();
            for _ in 0..10 {
                let mut dir = random.direction();
                if dir.dot(hit.normal) < 0.0 {
                    dir = -dir;
                }
                // Often along the surface.
                if random.next() % 2 == 0 {
                    let flat = dir - hit.normal * dir.dot(hit.normal);
                    dir = (flat + hit.normal * 1e-4).normalize();
                }
                let out = Ray::new(beside(&hit, 1.0), dir);
                let again = solid.trace(&out, 0.0, 1e5).unwrap();
                assert!(again.is_none(), "{hit:?}, {out:?}: {again:?}");
                shadows += 1;
                let back = Ray::new(beside(&hit, -1.0), -dir);
                if hit.normal.dot(dir) > 0.1 {
                    let far = solid.trace(&back, 0.0, 1e5).unwrap();
                    let far = far.unwrap_or_else(|| panic!("{hit:?}, {back:?}"));
                    assert!(far.normal.dot(back.dir) > 0.0, "{hit:?}, {back:?}: {far:?}");
                    let least = 0.05 * size;
                    let corner = far.normal.dot(hit.normal).abs() < 0.9 && case % 8 >= 4;
                    assert!(far.t > least || corner, "{hit:?}, {back:?}: {far:?}");
                    blocked += 1;
                }
            }
        }
    }
    assert!(shadows > 90_000 && blocked > 30_000, "{shadows} {blocked}");
}

#[test]
fn a_part_belongs_to_the_parts_that_made_it_and_to_their_clones() {
    let (mut parts, mut other) = (Parts::new(), Parts::new());
    let block = parts.cuboid("block", Vec3::ONE).unwrap();
    let sphere = other.sphere("sphere", 1.0).unwrap();
    let unknown = Err(SolidError::UnknownPart);
    assert_eq!(parts.solid(sphere).err(), Some(SolidError::UnknownPart));
    assert_eq!(parts.moved("bad", sphere, Vec3::X), unknown);
    for (a, b) in [(block, sphere), (sphere, block), (sphere, sphere)] {
        assert_eq!(parts.union("bad", a, b), unknown);
        assert_eq!(parts.difference("bad", a, b), unknown);
        assert_eq!(parts.intersection("bad", a, b), unknown);
    }
    assert_ne!(block, sphere);

    // A clone holds the same parts. What is added later belongs to one of them.
    let mut copy = parts.clone();
    assert!(copy.solid(block).is_ok());
    let mine = parts.cuboid("mine", Vec3::ONE).unwrap();
    let yours = copy.sphere("yours", 1.0).unwrap();
    assert_eq!(copy.solid(mine).err(), Some(SolidError::UnknownPart));
    assert_eq!(parts.solid(yours).err(), Some(SolidError::UnknownPart));
    assert!(parts.union("pair", block, mine).is_ok() && copy.union("pair", block, yours).is_ok());
}

#[test]
fn thread_count_does_not_change_a_bit() {
    let mut random = Random(4);
    let mut parts = Parts::new();
    let mut part = tangle(&mut parts, &mut random, Vec3::ZERO, 6).0;
    for _ in 0..3 {
        let other = tangle(&mut parts, &mut random, Vec3::ZERO, 6).0;
        part = parts.union("all", part, other).unwrap();
    }
    let solid = parts.solid(part).unwrap();
    let rays: Vec<Ray> = (0..4000)
        .map(|_| {
            let origin = random.vector(4.0);
            Ray::new(origin, random.vector(1.2) - origin)
        })
        .collect();
    let hits = rays
        .iter()
        .filter_map(|ray| solid.trace(ray, 0.0, 20.0).unwrap());
    let (hits, cuts) = hits.fold((0, 0), |(hits, cuts), hit| {
        let source = solid.provenance(hit.surface_id).unwrap();
        (hits + 1, cuts + u32::from(source.kind == FaceKind::Cut))
    });
    assert!(hits > 1000 && cuts > 50, "{hits} {cuts}");
    let hash = |threads| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let bits: Vec<u32> = pool.install(|| {
            rays.par_iter()
                .flat_map_iter(|ray| {
                    let field = solid.field(ray.origin).unwrap();
                    let hit = solid.trace(ray, 0.0, 20.0).unwrap();
                    let (t, position, normal, id) = hit
                        .map_or((-1.0, Vec3::ZERO, Vec3::ZERO, 0), |h| {
                            (h.t, h.position, h.normal, h.surface_id)
                        });
                    let vectors = [position.to_array(), normal.to_array()];
                    let numbers = [field.value, field.error, t].into_iter();
                    let bits = numbers
                        .chain(vectors.into_iter().flatten())
                        .map(f32::to_bits);
                    bits.chain([u32::from(field.surface_id), u32::from(id)])
                })
                .collect()
        });
        let bytes: Vec<u8> = bits.iter().flat_map(|bits| bits.to_le_bytes()).collect();
        crc32fast::hash(&bytes)
    };
    for threads in [1, 2, 4, 8] {
        assert_eq!(hash(threads), 1_691_840_252, "{threads} threads");
    }
}
