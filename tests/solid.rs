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

#[test]
fn a_ray_that_runs_out_of_steps_is_not_a_miss() {
    // The ray touches the edge of every block. Each of them takes many small pieces.
    let trace = |count: usize| {
        let mut parts = Parts::new();
        let block = parts.cuboid("block", Vec3::splat(2.0)).unwrap();
        let mut row: Vec<PartId> = (0..count)
            .map(|i| {
                let place = Vec3::new(1.0, -1.0, 0.0) * (3 * i) as f32;
                parts.moved("place", block, place).unwrap()
            })
            .collect();
        while row.len() > 1 {
            let pairs = row.chunks(2);
            row = pairs
                .map(|pair| match *pair {
                    [a, b] => parts.union("row", a, b).unwrap(),
                    _ => pair[0],
                })
                .collect();
        }
        let ray = Ray::new(Vec3::new(-2.0, 4.0, 0.0), Vec3::new(1.0, -1.0, 0.0));
        parts.solid(row[0]).unwrap().trace(&ray, 0.0, 1e5)
    };
    assert!(matches!(trace(50), Ok(None)));
    match trace(2000) {
        Err(SolidError::Unresolved { t, surface_id }) => {
            assert!(t > 100.0 && (1..=2000).contains(&surface_id));
        }
        other => panic!("{other:?}"),
    }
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
fn thread_count_does_not_change_a_bit() {
    let mut random = Random(4);
    let mut parts = Parts::new();
    let (part, _) = tangle(&mut parts, &mut random, Vec3::ZERO, 24);
    let solid = parts.solid(part).unwrap();
    let rays: Vec<Ray> = (0..4000)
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
        let bits: Vec<u32> = pool.install(|| {
            rays.par_iter()
                .flat_map_iter(|ray| {
                    let field = solid.field(ray.origin).unwrap();
                    let hit = solid.trace(ray, 0.0, 20.0).unwrap();
                    let (t, normal, id) =
                        hit.map_or((-1.0, Vec3::ZERO, 0), |h| (h.t, h.normal, h.surface_id));
                    let numbers = [field.value, field.error, t, normal.x, normal.y, normal.z];
                    let ids = [u32::from(field.surface_id), u32::from(id)];
                    numbers.map(f32::to_bits).into_iter().chain(ids)
                })
                .collect()
        });
        let bytes: Vec<u8> = bits.iter().flat_map(|bits| bits.to_le_bytes()).collect();
        crc32fast::hash(&bytes)
    };
    for threads in [1, 2, 4, 8] {
        assert_eq!(hash(threads), 778_971_922, "{threads} threads");
    }
}
