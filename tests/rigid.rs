// Expected values come from the C math library, independently of the solver.
#![allow(clippy::disallowed_methods)]

use symplect3d::audio::{ring, ImpactMaterial, Sfx, Sound};
use symplect3d::glam::{DVec3, Mat3, Quat, Vec2, Vec3};
use symplect3d::math::hash_u32;
use symplect3d::rigid::{
    impacts, ContactEvent, ContactMaterial, RigidBody, RigidShape, RigidWorld,
};

const G: f32 = 9.81;
const DT: f32 = 1.0 / 960.0;
const ROCK: f32 = 2600.0;

/// A closed, outward box with half extents `h` around `c`.
fn box_mesh(c: Vec3, h: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let p = (0..8)
        .map(|i| {
            let s = |bit: u32| if i & bit != 0 { 1.0 } else { -1.0 };
            c + h * Vec3::new(s(1), s(2), s(4))
        })
        .collect();
    let quads = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let t = quads
        .iter()
        .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    (p, t)
}

fn cuboid(h: Vec3) -> RigidShape {
    let (p, t) = box_mesh(Vec3::ZERO, h);
    RigidShape::from_mesh(&p, &t).unwrap()
}

/// An irregular convex rock: an icosahedron with uneven radii.
fn rock(size: f32, seed: u32) -> RigidShape {
    let g = 1.618_034;
    let p: Vec<Vec3> = [
        [-1.0, g, 0.0],
        [1.0, g, 0.0],
        [-1.0, -g, 0.0],
        [1.0, -g, 0.0],
        [0.0, -1.0, g],
        [0.0, 1.0, g],
        [0.0, -1.0, -g],
        [0.0, 1.0, -g],
        [g, 0.0, -1.0],
        [g, 0.0, 1.0],
        [-g, 0.0, -1.0],
        [-g, 0.0, 1.0],
    ]
    .iter()
    .enumerate()
    .map(|(i, &v)| {
        let u = symplect3d::math::hash2(seed as i32, i as i32);
        Vec3::from_array(v).normalize() * size * (0.75 + 0.35 * u)
    })
    .collect();
    let t = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    RigidShape::from_mesh(&p, &t).unwrap()
}

fn flat(_: Vec2) -> (f32, Vec3) {
    (0.0, Vec3::Y)
}

/// Ground far below, for bodies in free space.
fn void(_: Vec2) -> (f32, Vec3) {
    (-1e6, Vec3::Y)
}

fn world(gravity: f32, bodies: impl IntoIterator<Item = RigidBody>) -> RigidWorld {
    let mut w = RigidWorld::default();
    w.gravity = Vec3::new(0.0, -gravity, 0.0);
    for b in bodies {
        w.add(b).unwrap();
    }
    w
}

fn material(restitution: f32, friction: f32, rolling: f32) -> ContactMaterial {
    ContactMaterial {
        restitution,
        friction,
        rolling,
    }
}

fn run(
    w: &mut RigidWorld,
    ground: &(impl Fn(Vec2) -> (f32, Vec3) + Sync),
    steps: u32,
) -> Vec<ContactEvent> {
    let mut events = Vec::new();
    for _ in 0..steps {
        w.step(ground, DT, &mut events).unwrap();
    }
    events
}

fn energy(w: &RigidWorld) -> f64 {
    w.bodies().iter().map(RigidBody::kinetic_energy).sum()
}

fn momentum(w: &RigidWorld) -> DVec3 {
    w.bodies()
        .iter()
        .map(|b| b.velocity().as_dvec3() * f64::from(b.mass()))
        .sum()
}

/// Angular momentum about the origin.
fn turning(w: &RigidWorld) -> DVec3 {
    w.bodies()
        .iter()
        .map(|b| {
            let p = b.velocity().as_dvec3() * f64::from(b.mass());
            b.position().as_dvec3().cross(p) + b.angular_momentum().as_dvec3()
        })
        .sum()
}

#[test]
fn mass_properties_match_the_formulas_for_boxes() {
    let h = Vec3::new(0.3, 0.5, 0.7);
    let (p, t) = box_mesh(Vec3::new(2.0, -1.0, 0.5), h);
    let shape = RigidShape::from_mesh(&p, &t).unwrap();
    let volume = 8.0 * h.x * h.y * h.z;
    assert!((shape.volume() / volume - 1.0).abs() < 1e-5);
    assert!((shape.centre_of_mass() - Vec3::new(2.0, -1.0, 0.5)).length() < 1e-5);
    let s = h * h;
    let expected = Vec3::new(s.y + s.z, s.x + s.z, s.x + s.y) * (volume / 3.0);
    let i = shape.inertia();
    assert!((i - Mat3::from_diagonal(expected))
        .to_cols_array()
        .iter()
        .all(|e| e.abs() < 1e-5));
    assert_eq!(shape.vertices().len(), 8);
    assert_eq!(shape.planes().len(), 6, "coplanar triangles make one face");
    assert_eq!(shape.tolerance(), 0.0);
}

/// An L of three unit cubes, extruded along z. The mass belongs to the mesh, the contacts to
/// its hull.
#[test]
fn a_concave_mesh_keeps_its_mass_and_collides_as_its_hull() {
    let outline = [
        [0.0, 0.0],
        [2.0, 0.0],
        [2.0, 1.0],
        [1.0, 1.0],
        [1.0, 2.0],
        [0.0, 2.0],
    ];
    let p: Vec<Vec3> = [0.0, 1.0]
        .iter()
        .flat_map(|&z| outline.map(|[x, y]| Vec3::new(x, y, z)))
        .collect();
    let caps = [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5]];
    let mut t: Vec<[u32; 3]> = caps
        .iter()
        .flat_map(|&[a, b, c]| [[a, c, b], [a + 6, b + 6, c + 6]])
        .collect();
    for i in 0..6 {
        let j = (i + 1) % 6;
        t.extend([[i, j, j + 6], [i, j + 6, i + 6]]);
    }
    let shape = RigidShape::from_mesh(&p, &t).unwrap();
    assert!((shape.volume() - 3.0).abs() < 1e-5);
    let centre = Vec3::new(5.0 / 6.0, 5.0 / 6.0, 0.5);
    assert!((shape.centre_of_mass() - centre).length() < 1e-5);
    // Three unit cubes, each with 1/6 about its own axes plus the parallel axis term.
    let cubes = [[0.5, 0.5], [1.5, 0.5], [0.5, 1.5]];
    let z: f32 = cubes
        .iter()
        .map(|&[x, y]| 1.0 / 6.0 + (x - centre.x).powi(2) + (y - centre.y).powi(2))
        .sum();
    assert!((shape.inertia().z_axis.z - z).abs() < 1e-5);
    // The hull cuts off the inner corner.
    assert_eq!(shape.vertices().len(), 10);
    assert_eq!(shape.tolerance(), 0.0);
}

#[test]
fn bad_meshes_are_refused() {
    let (p, t) = box_mesh(Vec3::ZERO, Vec3::ONE);
    let refused = |p: &[Vec3], t: &[[u32; 3]]| {
        RigidShape::from_mesh(p, t)
            .map(|_| ())
            .unwrap_err()
            .to_string()
    };
    assert!(refused(&p, &t[1..]).contains("closed"));
    let mut turned = t.clone();
    turned[3].swap(1, 2);
    assert!(refused(&p, &turned).contains("outside"));
    let inward: Vec<_> = t.iter().map(|&[a, b, c]| [a, c, b]).collect();
    assert!(refused(&p, &inward).contains("positive volume"));
    let squashed: Vec<_> = p.iter().map(|v| v.with_y(0.0)).collect();
    assert!(refused(&squashed, &t).contains("positive volume"));
    for bad in [f32::NAN, f32::INFINITY, 1e30] {
        let mut q = p.clone();
        q[0].x = bad;
        assert!(refused(&q, &t).contains("finite"));
    }
    assert!(refused(&p[..5], &t).contains("vertices"));
    assert!(refused(&[], &[]).contains("triangles"));
}

#[test]
fn a_fine_mesh_keeps_a_hull_of_64_vertices() {
    // A sphere of latitude rings and two poles.
    let (rings, around) = (15u32, 32u32);
    let mut p = vec![Vec3::Y, -Vec3::Y];
    for r in 1..=rings {
        let a = std::f32::consts::PI * r as f32 / (rings + 1) as f32;
        for k in 0..around {
            let b = std::f32::consts::TAU * k as f32 / around as f32;
            p.push(Vec3::new(a.sin() * b.cos(), a.cos(), -a.sin() * b.sin()));
        }
    }
    let at = |r: u32, k: u32| 2 + r * around + k % around;
    let mut t = Vec::new();
    for k in 0..around {
        t.push([0, at(0, k), at(0, k + 1)]);
        t.push([1, at(rings - 1, k + 1), at(rings - 1, k)]);
        for r in 0..rings - 1 {
            t.push([at(r, k), at(r + 1, k), at(r + 1, k + 1)]);
            t.push([at(r, k), at(r + 1, k + 1), at(r, k + 1)]);
        }
    }
    let shape = RigidShape::from_mesh(&p, &t).unwrap();
    assert!(shape.vertices().len() <= 64);
    let tolerance = shape.tolerance();
    assert!(tolerance > 0.0 && tolerance < 0.12, "{tolerance}");
    for v in &p {
        let out = shape
            .planes()
            .map(|(n, d)| n.dot(*v - shape.centre_of_mass()) - d)
            .fold(f32::MIN, f32::max);
        assert!(out <= tolerance + 1e-6);
    }
}

/// A box of n × n quads per side with shared vertices, turned, scaled and with every vertex
/// moved by up to `amount`.
fn rough_box(n: i32, seed: u32, amount: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut k = seed.wrapping_mul(7919);
    let mut rnd = || {
        k = k.wrapping_add(1);
        (hash_u32(k) >> 8) as f32 / (1 << 24) as f32
    };
    let q = Quat::from_xyzw(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5, rnd() + 0.1).normalize();
    let scale = Vec3::new(0.1 + rnd(), 0.1 + rnd(), 0.1 + rnd());
    let mut ids = std::collections::BTreeMap::new();
    let (mut p, mut t) = (Vec::new(), Vec::new());
    for axis in 0..3 {
        for side in [0, n] {
            for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
                let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(a, b)| {
                    let mut c = [0; 3];
                    c[axis] = side;
                    c[(axis + 1) % 3] = a;
                    c[(axis + 2) % 3] = b;
                    *ids.entry(c).or_insert_with(|| {
                        let x = Vec3::from_array(c.map(|c| c as f32)) / n as f32 * 2.0 - 1.0;
                        let shift = Vec3::new(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5) * amount;
                        p.push(q * ((x + shift) * scale));
                        p.len() as u32 - 1
                    })
                });
                let [a, b, c, d] = corners;
                if side == 0 {
                    t.extend([[a, c, b], [a, d, c]]);
                } else {
                    t.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
    }
    (p, t)
}

#[test]
fn nearly_flat_sides_give_a_closed_hull() {
    // Bumps of the order of the merging distance, 1e-6 of the size. These seeds used to
    // include (2, 42), (3, 7) and (3, 10), which never returned, and (2, 0), refused as flat.
    let cases = (0..60).map(|s| (2, s)).chain((0..12).map(|s| (3, s)));
    for (n, seed) in cases {
        let (p, t) = rough_box(n, seed * 31 + n as u32 + 2000, 1e-5);
        let shape = RigidShape::from_mesh(&p, &t).unwrap();
        let margin = 1e-4 * shape.radius();
        assert!(shape.tolerance() <= margin, "{n} {seed}");
        assert!(shape.vertices().len() < 64, "{n} {seed}");
        for v in shape.vertices() {
            let on = shape
                .planes()
                .filter(|(normal, d)| (normal.dot(v) - d).abs() <= margin)
                .count();
            assert!(shape
                .planes()
                .all(|(normal, d)| normal.dot(v) - d <= margin));
            assert!(on >= 3, "{n} {seed}: a corner of {on} faces");
        }
    }
}

#[test]
fn a_mesh_thinner_than_a_millionth_of_its_size_is_refused() {
    let (p, t) = box_mesh(Vec3::ZERO, Vec3::new(1.0, 1.0, 4e-7));
    assert!(RigidShape::from_mesh(&p, &t).is_err());
}

#[test]
fn free_fall_and_free_tumbling_follow_theory() {
    let shape = cuboid(Vec3::new(0.5, 0.1, 0.3));
    let spin = Vec3::new(3.0, 8.0, 2.0);
    let body = RigidBody::new(&shape, ROCK, Vec3::new(0.0, 10.0, 0.0))
        .unwrap()
        .with_velocity(Vec3::ZERO, spin)
        .unwrap();
    let mut w = world(G, [body]);
    let turn = |w: &RigidWorld| {
        let b = &w.bodies()[0];
        0.5 * f64::from(b.angular_velocity().dot(b.angular_momentum()))
    };
    let before = turn(&w);
    run(&mut w, &void, 480);
    let fallen = 10.0 - w.bodies()[0].position().y;
    let theory = 0.5 * G * 0.25;
    assert!((fallen / theory - 1.0).abs() < 0.005, "fell {fallen}");
    let ratio = turn(&w) / before;
    assert!((ratio - 1.0).abs() < 0.001, "spin energy ratio {ratio}");
    // It did turn about a changing axis.
    assert!(w.bodies()[0].angular_velocity().distance(spin) > 0.5);
}

#[test]
fn a_fast_spin_turns_by_its_whole_angle() {
    // 300 rad/s for 0.1 s is 30 rad, far beyond the angles that a series can take whole.
    for spin in [300.0_f32, -300.0] {
        let shape = cuboid(Vec3::new(0.5, 0.1, 0.3));
        let body = RigidBody::new(&shape, ROCK, Vec3::ZERO)
            .unwrap()
            .with_velocity(Vec3::ZERO, Vec3::Z * spin)
            .unwrap();
        let mut w = world(0.0, [body]);
        w.step(&void, 0.1, &mut Vec::new()).unwrap();
        let turned = w.bodies()[0].orientation() * Vec3::X;
        let (sin, cos) = (f64::from(spin) * f64::from(0.1_f32)).sin_cos();
        let expected = Vec3::new(cos as f32, sin as f32, 0.0);
        assert!(turned.distance(expected) < 1e-4, "{turned} not {expected}");
    }
}

/// Two rocks in free space, aimed past each other's centres and spinning.
fn pair(seed: u32, restitution: f32, friction: f32) -> RigidWorld {
    let u = |k: i32| symplect3d::math::hash2(seed as i32, 100 + k) - 0.5;
    let body = |i: i32, size: f32, x: f32, speed: f32| {
        let offset = Vec3::new(x, 0.5 * u(i), 0.5 * u(i + 1));
        let spin = Vec3::new(u(i + 2), u(i + 3), u(i + 4)) * 8.0;
        RigidBody::new(&rock(size, seed + i as u32), ROCK, offset)
            .unwrap()
            .with_velocity(Vec3::new(speed, u(i + 5), u(i + 6)), spin)
            .unwrap()
            .with_material(material(restitution, friction, 0.0))
            .unwrap()
    };
    world(
        0.0,
        [body(0, 0.5, -1.2, 4.0), body(10, 0.3, 0.2, -1.0 - u(20))],
    )
}

#[test]
fn an_oblique_collision_keeps_both_momenta() {
    let mut w = pair(3, 0.4, 0.5);
    let (p, l) = (momentum(&w), turning(&w));
    let spins: Vec<_> = w.bodies().iter().map(RigidBody::angular_momentum).collect();
    let events = run(&mut w, &void, 960);
    assert!(events.iter().any(|e| e.bodies == (0, Some(1))));
    assert!(events.iter().any(|e| e.friction_impulse.length() > 0.0));
    let linear = (momentum(&w) - p).length() / p.length();
    let angular = (turning(&w) - l).length() / l.length();
    // Single precision for the linear one. The shift that removes overlap moves bodies
    // without changing velocities, which the angular one feels.
    assert!(linear < 1e-6, "linear momentum changed by {linear:e}");
    assert!(angular < 2e-3, "angular momentum changed by {angular:e}");
    let after: Vec<_> = w.bodies().iter().map(RigidBody::angular_momentum).collect();
    assert!(
        (after[1] - spins[1]).length() > 1.0,
        "the hit was off centre"
    );
}

/// The bound that the module documents: one part in 10^5 per step without gravity.
#[test]
fn a_step_of_a_collision_raises_the_energy_by_less_than_the_bound() {
    let mut worst = 0.0_f64;
    let mut hits = 0;
    for seed in 0..40 {
        let e = [0.0, 0.5, 1.0][seed as usize % 3];
        let mut w = pair(seed, e, [0.0, 0.5, 2.0][seed as usize / 3 % 3]);
        let mut events = Vec::new();
        for _ in 0..600 {
            let before = energy(&w);
            w.step(&void, DT, &mut events).unwrap();
            worst = worst.max((energy(&w) - before) / before);
        }
        hits += u32::from(!events.is_empty());
    }
    assert!(hits > 25, "only {hits} pairs met");
    assert!(worst < 1e-5, "{worst:e}");
}

/// The same bound at the fastest turn it allows, for a thin plate, which drifts the most.
#[test]
fn a_fast_tumble_stays_within_the_energy_bound() {
    let shape = cuboid(Vec3::new(1.0, 0.02, 0.2));
    let mut worst = 0.0_f64;
    for seed in 0..100 {
        let u = |i| symplect3d::math::hash2(seed, i) - 0.5;
        let spin = Vec3::new(u(0), u(1), u(2)).normalize() * 0.05 / DT;
        let body = RigidBody::new(&shape, ROCK, Vec3::ZERO)
            .unwrap()
            .with_velocity(Vec3::ZERO, spin)
            .unwrap();
        let mut w = world(0.0, [body]);
        for _ in 0..50 {
            // The spin about the body axes changes, so the turn per step does too.
            let fast = w.bodies()[0].angular_velocity().length() * DT > 0.05;
            let before = energy(&w);
            run(&mut w, &void, 1);
            if !fast {
                worst = worst.max((energy(&w) - before) / before);
            }
        }
    }
    assert!(worst < 1e-5, "{worst:e}");
}

/// Kinetic and potential energy of a pile may grow only by the documented shift.
#[test]
fn rocks_on_the_ground_gain_no_more_energy_than_the_shift_allows() {
    let bodies = (0..5).map(|i| {
        let p = Vec3::new(0.1 * i as f32, 0.6 + 0.7 * i as f32, 0.05 * i as f32);
        RigidBody::new(&rock(0.3, i), ROCK, p)
            .unwrap()
            .with_velocity(Vec3::new(0.0, -3.0, 0.0), Vec3::new(2.0, 1.0, 3.0))
            .unwrap()
    });
    let mut w = world(G, bodies);
    let total = |w: &RigidWorld| {
        energy(w)
            + w.bodies()
                .iter()
                .map(|b| f64::from(b.mass() * G * b.position().y))
                .sum::<f64>()
    };
    let mass: f32 = w.bodies().iter().map(RigidBody::mass).sum();
    let bound = f64::from(mass * G * DT);
    for step in 0..1500 {
        let before = total(&w);
        run(&mut w, &flat, 1);
        let gain = total(&w) - before;
        assert!(
            gain <= bound + 1e-5 * energy(&w),
            "step {step}: {gain} of {bound}"
        );
    }
}

/// A box flat on a plane that falls toward +x by 20°.
fn on_slope(friction: f32) -> (RigidWorld, impl Fn(Vec2) -> (f32, Vec3) + Sync, Vec3) {
    let angle = 20f32.to_radians();
    let normal = Vec3::new(angle.sin(), angle.cos(), 0.0);
    let ground = move |p: Vec2| (-p.x * angle.tan(), normal);
    let h = Vec3::new(0.4, 0.2, 0.3);
    let surface = material(0.0, friction, 0.0);
    let body = RigidBody::new(&cuboid(h), ROCK, normal * h.y)
        .unwrap()
        .with_orientation(Quat::from_rotation_z(-angle))
        .unwrap()
        .with_material(surface)
        .unwrap();
    let mut w = world(G, [body]);
    w.ground = surface;
    (w, ground, Vec3::new(angle.cos(), -angle.sin(), 0.0))
}

#[test]
fn a_box_on_a_20_degree_slope_holds_with_friction_and_slides_without() {
    let (mut w, ground, down) = on_slope(0.5);
    let start = w.bodies()[0].position();
    run(&mut w, &ground, 960);
    let moved = (w.bodies()[0].position() - start).dot(down);
    assert!(moved.abs() < 1e-3, "crept {} mm in 1 s", moved * 1000.0);
    assert!(w.bodies()[0].velocity().length() < 1e-3);

    let (mut w, ground, down) = on_slope(0.2);
    run(&mut w, &ground, 96);
    let v = w.bodies()[0].velocity().dot(down);
    run(&mut w, &ground, 960);
    let a = w.bodies()[0].velocity().dot(down) - v;
    let angle = 20f32.to_radians();
    let theory = G * (angle.sin() - 0.2 * angle.cos());
    assert!((a / theory - 1.0).abs() < 0.01, "{a} against {theory}");
}

#[test]
fn impulses_of_a_resting_body_add_up_to_its_weight() {
    // Flat ground: the normal impulses alone.
    let body = RigidBody::new(&rock(0.4, 7), ROCK, Vec3::new(0.0, 0.6, 0.0)).unwrap();
    let mass = body.mass();
    let mut w = world(G, [body]);
    w.ground = material(0.0, 0.8, 0.02);
    run(&mut w, &flat, 4 * 960);
    let events = run(&mut w, &flat, 960);
    let sum: f64 = events.iter().map(|e| f64::from(e.impulse)).sum();
    let weight = f64::from(mass * G);
    assert!((sum / weight - 1.0).abs() < 0.01, "{sum} against {weight}");

    // On a slope normal and friction impulses together hold the weight.
    let (mut w, ground, _) = on_slope(0.5);
    run(&mut w, &ground, 960);
    let events = run(&mut w, &ground, 960);
    let sum: Vec3 = events
        .iter()
        .map(|e| e.normal * e.impulse + e.friction_impulse)
        .sum();
    let weight = Vec3::Y * w.bodies()[0].mass() * G;
    assert!((sum - weight).length() < 0.01 * weight.y, "{sum}");
}

/// Two bars with a ridge each, crossed. No vertex of one is ever inside the other.
#[test]
fn edges_that_cross_collide() {
    let bar = cuboid(Vec3::new(1.0, 0.1, 0.1));
    let ridge = Quat::from_rotation_x(std::f32::consts::FRAC_PI_4);
    let low = RigidBody::new(&bar, ROCK, Vec3::ZERO)
        .unwrap()
        .with_orientation(ridge)
        .unwrap();
    let across = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * ridge;
    let high = RigidBody::new(&bar, ROCK, Vec3::new(0.2, 0.5, 0.1))
        .unwrap()
        .with_orientation(across)
        .unwrap()
        .with_velocity(Vec3::new(0.0, -2.0, 0.0), Vec3::ZERO)
        .unwrap();
    let mut w = world(0.0, [low, high]);
    let events = run(&mut w, &void, 960);
    assert!(!events.is_empty(), "the bars passed through each other");
    let first = events[0];
    assert_eq!(first.bodies, (0, Some(1)));
    assert!(first.normal.y < -0.99, "{}", first.normal);
    // The ridges meet where the bars cross, half a diagonal from each axis.
    assert!(
        (first.position - Vec3::new(0.2, 0.1 * 2f32.sqrt(), 0.0)).length() < 0.01,
        "{}",
        first.position
    );
    let apart = w.bodies()[1].position().y - w.bodies()[0].position().y;
    assert!(apart > 0.28, "{apart}");
}

/// A box sunk 30 mm into the ground comes out to within the allowed 0.5 mm and stays still.
#[test]
fn overlap_is_removed_without_adding_velocity() {
    let body = RigidBody::new(&cuboid(Vec3::splat(0.2)), ROCK, Vec3::new(0.0, 0.17, 0.0)).unwrap();
    let mut w = world(0.0, [body]);
    run(&mut w, &flat, 1);
    // At most 1 m/s.
    let first = w.bodies()[0].position().y - 0.17;
    assert!(first > 0.0 && first <= DT * 1.0001, "{first}");
    run(&mut w, &flat, 959);
    let depth = 0.2 - w.bodies()[0].position().y;
    assert!(depth > 0.0 && depth < 0.000_51, "{depth}");
    assert_eq!(w.bodies()[0].velocity(), Vec3::ZERO);
    assert_eq!(energy(&w), 0.0);
}

#[test]
fn a_bounce_returns_the_share_of_the_speed() {
    for (restitution, share) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)] {
        let body = RigidBody::new(&cuboid(Vec3::splat(0.2)), ROCK, Vec3::new(0.0, 0.201, 0.0))
            .unwrap()
            .with_velocity(Vec3::new(0.0, -3.0, 0.0), Vec3::ZERO)
            .unwrap()
            .with_material(material(restitution, 0.0, 0.0))
            .unwrap();
        let mut w = world(0.0, [body]);
        w.ground = material(0.0, 0.0, 0.0);
        run(&mut w, &flat, 20);
        let up = w.bodies()[0].velocity().y;
        assert!((up - 3.0 * share).abs() < 0.03, "{restitution}: {up}");
    }
}

#[test]
fn rolling_resistance_stops_a_rock() {
    let stopped = |rolling: f32| {
        let body = RigidBody::new(&rock(0.3, 2), ROCK, Vec3::new(0.0, 0.35, 0.0))
            .unwrap()
            .with_velocity(Vec3::new(3.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -10.0))
            .unwrap();
        let mut w = world(G, [body]);
        w.ground = material(0.1, 0.9, rolling);
        run(&mut w, &flat, 3 * 960);
        (
            w.bodies()[0].position().x,
            w.bodies()[0].velocity().length(),
        )
    };
    let (far, _) = stopped(0.0);
    let (near, speed) = stopped(0.05);
    assert!(speed < 0.01, "{speed}");
    assert!(near < 0.9 * far, "{near} against {far}");
}

#[test]
fn the_bits_do_not_depend_on_the_thread_count() {
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let bodies = (0..6).map(|i| {
                let p = Vec3::new(0.3 * i as f32, 1.0 + 0.5 * i as f32, 0.1 * i as f32);
                RigidBody::new(&rock(0.3, i), ROCK, p)
                    .unwrap()
                    .with_velocity(Vec3::X, Vec3::new(1.0, 2.0, 3.0))
                    .unwrap()
            });
            let mut w = world(G, bodies);
            let mut events = Vec::new();
            // 300 frames of 4 steps, coarse so that the test stays short.
            for _ in 0..1200 {
                w.step(&flat, 1.0 / 240.0, &mut events).unwrap();
            }
            (w.state_hash(), events)
        })
    };
    let (one, events) = run(1);
    assert!(events.iter().any(|e| e.bodies.1.is_some()));
    for threads in [3, 8] {
        assert_eq!(run(threads), (one, events.clone()), "{threads} threads");
    }
}

#[test]
fn a_failed_step_changes_nothing() {
    let body = RigidBody::new(&cuboid(Vec3::splat(0.2)), ROCK, Vec3::new(0.0, 0.19, 0.0)).unwrap();
    let mut w = world(G, [body]);
    let mut events = run(&mut w, &flat, 10);
    let (hash, count) = (w.state_hash(), events.len());
    let mut fails = |w: &mut RigidWorld, ground: fn(Vec2) -> (f32, Vec3), dt: f32| {
        assert!(
            w.step(&ground, dt, &mut events).is_err(),
            "dt {dt}, gravity {}",
            w.gravity
        );
        assert_eq!((w.state_hash(), events.len()), (hash, count));
    };
    for dt in [-DT, f32::NAN, f32::INFINITY, 1.0] {
        fails(&mut w, flat, dt);
    }
    fails(&mut w, |_| (f32::NAN, Vec3::Y), DT);
    fails(&mut w, |_| (0.0, Vec3::ZERO), DT);
    fails(&mut w, |_| (0.0, -Vec3::Y), DT);
    fails(&mut w, |_| (0.0, Vec3::splat(f32::INFINITY)), DT);
    w.gravity = Vec3::splat(f32::NAN);
    fails(&mut w, flat, DT);
    w.gravity = Vec3::ZERO;
    w.ground.restitution = 2.0;
    fails(&mut w, flat, DT);

    // Finite inputs whose step leaves the range of f32.
    let fast = RigidBody::new(&cuboid(Vec3::ONE), ROCK, Vec3::ZERO)
        .unwrap()
        .with_velocity(Vec3::splat(f32::MAX), Vec3::ZERO)
        .unwrap();
    let mut w = world(0.0, [fast]);
    w.gravity = Vec3::splat(f32::MAX);
    let hash = w.state_hash();
    assert!(w.step(&void, 0.1, &mut Vec::new()).is_err());
    assert_eq!(w.state_hash(), hash);
}

#[test]
fn bad_bodies_are_refused() {
    let shape = cuboid(Vec3::ONE);
    for density in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(RigidBody::new(&shape, density, Vec3::ZERO).is_err());
    }
    assert!(RigidBody::new(&shape, ROCK, Vec3::splat(f32::NAN)).is_err());
    let body = || RigidBody::new(&shape, ROCK, Vec3::ZERO).unwrap();
    assert!(body()
        .with_velocity(Vec3::splat(f32::INFINITY), Vec3::ZERO)
        .is_err());
    assert!(body()
        .with_orientation(Quat::from_xyzw(0.0, 0.0, 0.0, 0.0))
        .is_err());
    assert!(body().with_material(material(0.5, -1.0, 0.0)).is_err());
    assert!(body().with_material(material(0.5, 0.5, f32::NAN)).is_err());
}

#[test]
fn impacts_become_blows_and_resting_contacts_do_not() {
    let body = RigidBody::new(&rock(0.3, 4), ROCK, Vec3::new(0.0, 1.5, 0.0)).unwrap();
    let mut w = world(G, [body]);
    let events = run(&mut w, &flat, 3 * 960);
    let hard = events[0].blow(0.0, 1e9).unwrap();
    assert!(hard.impulse > 0.0 && hard.duration > 0.0 && hard.duration < 0.01);
    let soft = events[0].blow(0.0, 1e7).unwrap();
    assert!(soft.duration > hard.duration);
    assert!(events.last().unwrap().blow(3.0, 1e9).is_none());
    assert!(events[0].blow(0.0, 0.0).is_none());
    let blows: Vec<_> = events.iter().filter_map(|e| e.blow(0.0, 1e9)).collect();
    assert!(ring(&[], &blows, 480).is_ok());
}

/// Steps a world and keeps the times of its contacts.
fn timed(w: &mut RigidWorld, steps: u32) -> Vec<(f64, ContactEvent)> {
    let mut contacts = Vec::new();
    for step in 0..steps {
        let time = f64::from(step) * f64::from(DT);
        contacts.extend(run(w, &flat, 1).into_iter().map(|event| (time, event)));
    }
    contacts
}

#[test]
fn a_collision_with_many_contacts_is_one_impact() {
    let shape = cuboid(Vec3::new(0.1, 0.05, 0.1));
    let drop = |height: f32| {
        let dead = material(0.0, 0.5, 0.0);
        let bodies = [-1.0, 1.0].map(|x| {
            let height = if x > 0.0 { 2.0 * height } else { height };
            let body = RigidBody::new(&shape, ROCK, Vec3::new(x, height + 0.05, 0.0));
            body.unwrap().with_material(dead).unwrap()
        });
        let mut w = world(G, bodies);
        w.ground = dead;
        timed(&mut w, 1_200)
    };
    let contacts = drop(0.5);
    // Two boxes fall flat on four corners each and then rest, which makes no sound.
    assert!(contacts.len() > 1_000);
    let hits = impacts(&contacts, 1e9, 0.02).unwrap();
    assert_eq!(hits.len(), 2, "{hits:#?}");
    for (i, hit) in hits.iter().enumerate() {
        assert_eq!(hit.bodies, (i as u32, None));
        let fallen = 0.5 * (i + 1) as f32;
        let speed = (2.0 * G * fallen).sqrt();
        assert!((hit.speed / speed - 1.0).abs() < 0.02, "{}", hit.speed);
        let time = f64::from(speed / G);
        assert!((hit.blow.time - time).abs() < 3.0 / 960.0, "{:?}", hit.blow);
        // All of the momentum in the middle of the box.
        let momentum = 0.004 * ROCK * speed;
        assert!(
            (hit.blow.impulse / momentum - 1.0).abs() < 0.05,
            "{:?}",
            hit.blow
        );
        let middle = Vec3::new(i as f32 * 2.0 - 1.0, 0.0, 0.0);
        assert!((hit.position - middle).length() < 0.01, "{}", hit.position);
        let own: Vec<_> = contacts
            .iter()
            .filter(|(_, c)| c.bodies == hit.bodies)
            .filter_map(|(t, c)| c.blow(*t, 1e9))
            .collect();
        assert!(own.len() >= 4, "{}", own.len());
        let longest = own.iter().fold(0.0_f32, |max, b| max.max(b.duration));
        assert_eq!(hit.blow.duration, longest);
    }
    // The order of the contacts of different steps does not matter.
    let mut backwards = contacts.clone();
    backwards.sort_by(|a, b| b.0.total_cmp(&a.0));
    assert_eq!(impacts(&backwards, 1e9, 0.02).unwrap(), hits);

    // Faster is stronger, up to full strength, at the time and the place of the contact.
    let sounds = [0, 1].map(|i| hits[i].sound(ImpactMaterial::Glass, 2.0, 4.0));
    let params = sounds.map(|event| match event.sound {
        Sound::Effect(Sfx::Impact(ImpactMaterial::Glass), params) => params,
        other => panic!("{other:?}"),
    });
    assert_eq!(params[0].strength, hits[0].speed / 4.0);
    assert_eq!((params[1].strength, params[1].size), (1.0, 2.0));
    assert_ne!(params[0].seed, params[1].seed);
    // Without a usable speed to compare with, the strength is one that a timeline refuses.
    for wrong in [0.0, -1.0, f32::NAN] {
        match hits[0].sound(ImpactMaterial::Glass, 1.0, wrong).sound {
            Sound::Effect(_, params) => assert_eq!(params.strength, 0.0),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(sounds[0].time, hits[0].blow.time);
    assert_eq!(sounds[0].position, Some(hits[0].position));
}

#[test]
fn the_window_and_the_bodies_separate_impacts() {
    let contact = |bodies, x: f32, speed: f32, impulse| ContactEvent {
        bodies,
        position: Vec3::X * x,
        normal: Vec3::Y,
        slip: Vec3::new(3.0, -speed, 0.0),
        impulse,
        friction_impulse: Vec3::ZERO,
    };
    let (ground, pair) = ((0, None), (0, Some(1)));
    let contacts = [
        (0.500, contact(ground, 0.0, 2.0, 1.0)),
        (0.510, contact(pair, 7.0, 1.0, 5.0)),
        (0.510, contact(ground, 4.0, 5.0, 3.0)),
        (0.519, contact(ground, 9.0, 0.4, 9.0)),
        // Measured from the first contact and not from the latest.
        (0.525, contact(ground, 2.0, 1.0, 1.0)),
        (0.540, contact(ground, 2.0, 0.6, 1.0)),
    ];
    let found: Vec<_> = impacts(&contacts, 1e9, 0.02)
        .unwrap()
        .iter()
        .map(|i| (i.bodies, i.blow.time, i.speed, i.blow.impulse, i.position.x))
        .collect();
    let wanted = [
        (ground, 0.500, 5.0, 4.0, 3.0),
        (pair, 0.510, 1.0, 5.0, 7.0),
        (ground, 0.525, 1.0, 2.0, 2.0),
    ];
    assert_eq!(found, wanted);
    assert_eq!(impacts(&contacts, 1e9, 0.0).unwrap().len(), 5);
    assert_eq!(impacts(&[], 1e9, 0.02), Ok(vec![]));
    // The longest contact sets the length, whether it comes first or later.
    let [short, long] = [1.0, 8.0].map(|impulse| contact(ground, 0.0, 2.0, impulse));
    let length = long.blow(0.0, 1e9).unwrap().duration;
    assert!(length > short.blow(0.0, 1e9).unwrap().duration);
    for [first, second] in [[short, long], [long, short]] {
        let hits = impacts(&[(0.1, first), (0.11, second)], 1e9, 0.02).unwrap();
        assert_eq!((hits.len(), hits[0].blow.duration), (1, length));
    }

    let good = contacts[0];
    for (stiffness, window) in [
        (0.0, 0.1),
        (f32::NAN, 0.1),
        (f32::INFINITY, 0.1),
        (1e9, -0.1),
    ] {
        impacts(&[good], stiffness, window).unwrap_err();
    }
    impacts(&[good], 1e9, f64::NAN).unwrap_err();
    impacts(&[good], 1e9, f64::INFINITY).unwrap_err();
    let nan = f32::NAN;
    let mut bad = [good; 9];
    bad[0].0 = f64::NAN;
    bad[1].1.position.y = nan;
    bad[2].1.normal.y = nan;
    bad[3].1.slip.y = nan;
    bad[4].1.impulse = nan;
    bad[5].1.impulse = 0.0;
    bad[6].1.friction_impulse.z = nan;
    bad[7].1.friction_impulse.x = f32::INFINITY;
    // Finite, but the speed is not.
    bad[8].1.slip = Vec3::splat(f32::MIN);
    bad[8].1.normal = Vec3::ONE;
    for (i, contact) in bad.into_iter().enumerate() {
        assert!(impacts(&[good, contact], 1e9, 0.1).is_err(), "{i}");
    }
}

#[test]
fn merged_impulses_are_finite_or_refused() {
    let contact = |impulse| ContactEvent {
        bodies: (0, None),
        position: Vec3::X,
        normal: Vec3::Y,
        slip: Vec3::NEG_Y,
        impulse,
        friction_impulse: Vec3::ZERO,
    };
    let twice = |impulse| [0.1, 0.11].map(|time| (time, contact(impulse)));
    // The sum of two is beyond an f32. Apart, or half as large, they are fine.
    impacts(&twice(f32::MAX), 1e9, 0.02).unwrap_err();
    assert_eq!(impacts(&twice(f32::MAX), 1e9, 0.0).unwrap().len(), 2);
    let hits = impacts(&twice(f32::MAX / 2.0), 1e9, 0.02).unwrap();
    assert_eq!((hits.len(), hits[0].blow.impulse), (1, f32::MAX));
    assert_eq!(hits[0].position, Vec3::X);
    assert!(ring(&[], &[hits[0].blow], 480).is_ok());
    // A sum beyond f32::MAX that a cast to f32 would round down to it.
    let (large, small) = (f32::MAX, 2.0_f32.powi(102));
    assert_eq!((f64::from(large) + f64::from(small)) as f32, f32::MAX);
    let both = [large, small].map(|impulse| (0.1, contact(impulse)));
    impacts(&both, 1e9, 0.02).unwrap_err();
}

#[test]
fn contacts_of_one_step_may_come_in_any_order() {
    let contact = |body, x: f32, impulse| {
        let event = ContactEvent {
            bodies: (body, None),
            position: Vec3::X * x,
            normal: Vec3::Y,
            slip: Vec3::NEG_Y,
            impulse,
            friction_impulse: Vec3::ZERO,
        };
        (0.5, event)
    };
    // Rounding makes the mean place of the first three depend on the order of the sum.
    let contacts = [
        contact(1, 1e9, 1e9),
        contact(1, 1.0, 1.0),
        contact(1, -1e9, 1e9),
        contact(0, 2.0, 1.0),
    ];
    for window in [0.0, 0.02] {
        let hits = impacts(&contacts, 1e9, window).unwrap();
        assert!(hits.is_sorted_by_key(|hit| hit.bodies), "{hits:?}");
        for order in [[3, 2, 1, 0], [1, 0, 2, 3], [0, 2, 3, 1]] {
            let other = order.map(|i| contacts[i]);
            assert_eq!(impacts(&other, 1e9, window).unwrap(), hits, "{order:?}");
        }
    }
}
