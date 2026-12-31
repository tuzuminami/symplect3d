// SPDX-License-Identifier: MIT
//! Layers of cloth over a moving body: no surface may ever cross another, and the motion has
//! to follow the physics of the fabrics.

use symplect3d::backend::{BackendCapabilities, ComputeBackend, CpuRayonBackend};
use symplect3d::cloth::{
    BodyCollider, ClothLayer, Fabric, LayeredClothConfig, LayeredClothReport, LayeredClothStep,
    LayeredClothWorld, PinTarget, DENIM,
};
use symplect3d::glam::{DVec3, Vec2, Vec3};
use symplect3d::math::portable::cos;

/// Far softer than [DENIM], which is 22 to 35 times as stiff along its yarns.
const SOFT: Fabric = Fabric {
    weft_stiffness: 400.0,
    warp_stiffness: 400.0,
    shear_stiffness: 20.0,
    bending_rigidity: 2e-6,
    ..Fabric::COTTON
};
const DT: f32 = 1.0 / 60.0;
/// Few iterations keep the tests short. Nothing may cross however few there are.
const QUICK: LayeredClothConfig = LayeredClothConfig {
    substeps: 3,
    iterations: 8,
    max_iterations: 400,
    gravity: Vec3::new(0.0, -9.81, 0.0),
    air_density: 1.2,
    air_velocity: Vec3::ZERO,
    clearance: 0.2e-3,
};

/// Implements only the required methods and inherits the serial kernel dispatch.
struct Serial;

impl ComputeBackend for Serial {
    fn capabilities(&self) -> BackendCapabilities {
        CpuRayonBackend.capabilities()
    }
    fn par_rows<T: Send, F: Fn(u32) -> T + Sync + Send>(&self, height: u32, row: F) -> Vec<T> {
        (0..height).map(row).collect()
    }
}

/// A level square sheet with its middle over the origin.
fn sheet(count: usize, size: f32, height: f32, fabric: Fabric) -> ClothLayer {
    let place = |uv: Vec2| Vec3::new(uv.x - 0.5 * size, height, uv.y - 0.5 * size);
    ClothLayer::grid(count, count, Vec2::splat(size), fabric, place).unwrap()
}

/// A soft sheet and a stiff one over a body with the proportions of a chest.
fn dressed(config: LayeredClothConfig) -> LayeredClothWorld {
    let body = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::new(0.12, 0.15, 0.1), 6).unwrap();
    let layers = vec![sheet(11, 0.36, 0.153, SOFT), sheet(9, 0.32, 0.157, DENIM)];
    LayeredClothWorld::new(config, layers, Some(body)).unwrap()
}

/// Between 0 and 1, starting at rest at 0.
fn bounce(seconds: f32, frequency: f32) -> f32 {
    0.5 - 0.5 * cos(seconds * frequency * std::f32::consts::TAU)
}

fn step(world: &mut LayeredClothWorld, body: &[Vec3], pins: &[PinTarget]) -> LayeredClothReport {
    let body = Some(body);
    let input = LayeredClothStep { dt: DT, body, pins };
    world.step(&CpuRayonBackend, input).unwrap()
}

fn assert_nothing_crosses(world: &LayeredClothWorld, when: impl std::fmt::Debug) {
    assert_eq!(world.count_body_penetrations(), 0, "body, {when:?}");
    for a in 0..world.layers() {
        for b in a..world.layers() {
            let count = world.count_layer_intersections(a, b);
            assert_eq!(count, 0, "layers {a} and {b}, {when:?}");
        }
    }
}

/// Two whole sheets that changed places would not cross either. So the way from the middle of
/// the stiff sheet of [dressed] to the middle of the body also has to lead through the soft
/// one, from its outer side to its inner side.
fn assert_layers_keep_their_order(world: &LayeredClothWorld, when: impl std::fmt::Debug) {
    let body = world.body().unwrap().positions();
    let to = body.iter().map(|p| p.as_dvec3()).sum::<DVec3>() / body.len() as f64;
    let soft = world.positions(0);
    let volume = |a: DVec3, b: DVec3, c: DVec3, d: DVec3| (b - a).cross(c - a).dot(d - a);
    for i in (3..6).flat_map(|row| (3..6).map(move |column| row * 9 + column)) {
        let from = world.positions(1)[i];
        let through = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|v| soft[v as usize]);
            let side = volume(a, b, c, from) > 0.0;
            let sides = [(a, b), (b, c), (c, a)].map(|(p, q)| volume(from, to, p, q) > 0.0);
            let hit = side != (volume(a, b, c, to) > 0.0) && sides == [sides[0]; 3];
            i32::from(hit) * if side { 1 } else { -1 }
        };
        let count: i32 = world.layer(0).triangles().iter().map(through).sum();
        assert_eq!(count, 1, "vertex {i} changed sides, {when:?}");
    }
}

fn mean(world: &LayeredClothWorld, layer: usize) -> DVec3 {
    let positions = world.positions(layer);
    positions.iter().sum::<DVec3>() / positions.len() as f64
}

fn fastest(world: &LayeredClothWorld) -> f64 {
    (0..world.layers())
        .flat_map(|layer| world.velocities(layer))
        .fold(0.0, |most, v| most.max(v.length()))
}

/// Longest edge against its length in the flat sheet of `count * count` vertices.
fn longest(world: &LayeredClothWorld, layer: usize, columns: usize, cell: [f64; 2]) -> f64 {
    let positions = world.positions(layer);
    let across = (0..positions.len()).filter(|i| (i + 1) % columns > 0);
    let across = across.map(|i| positions[i].distance(positions[i + 1]) / cell[0]);
    let down = columns..positions.len();
    let down = down.map(|i| positions[i].distance(positions[i - columns]) / cell[1]);
    across.chain(down).fold(0.0, f64::max)
}

#[test]
fn a_soft_and_a_stiff_layer_never_cross_on_a_bouncing_body() {
    let softest = SOFT.weft_stiffness.max(SOFT.warp_stiffness);
    assert!(DENIM.weft_stiffness.min(DENIM.warp_stiffness) >= 20.0 * softest);
    let mut world = dressed(QUICK);
    let start = world.body().unwrap().positions();
    let rest = [0, 1].map(|layer| mean(&world, layer).y);
    // Up and down by 10 cm three times per second. The peak acceleration is 1.8 g, so the
    // sheets also leave the body and land on it again.
    let mut truncated = 0;
    let mut heights = Vec::new();
    for frame in 1..=120 {
        let lift = Vec3::Y * 0.1 * bounce(frame as f32 * DT, 3.0);
        let body: Vec<Vec3> = start.iter().map(|&p| p + lift).collect();
        truncated += step(&mut world, &body, &[]).truncated_moves;
        assert_nothing_crosses(&world, frame);
        assert_layers_keep_their_order(&world, frame);
        assert!(fastest(&world) < 5.0, "frame {frame}: {}", fastest(&world));
        heights.push([0, 1].map(|layer| mean(&world, layer).y - rest[layer]));
    }
    // The sheets were in the way of each other and of the body all the time.
    assert!(truncated > 1000, "{truncated}");
    // One period is 20 frames. The body is highest in the middle of it. The sheets arrive
    // there later, rise and fall by a similar distance, and still lie on the body.
    for layer in 0..2 {
        for period in heights.chunks(20).skip(1) {
            let height = |i: &usize| period[*i][layer];
            let by_height = |a: &usize, b: &usize| height(a).total_cmp(&height(b));
            let top = (0..20).max_by(by_height).unwrap();
            let low = (0..20).min_by(by_height).unwrap();
            assert!((10..=17).contains(&top), "layer {layer}, top at {top}");
            let travel = height(&top) - height(&low);
            assert!((0.05..0.15).contains(&travel), "layer {layer}: {travel}");
        }
        assert!(mean(&world, layer).length() < 0.25);
    }
    for (layer, count, size) in [(0, 11, 0.36), (1, 9, 0.32)] {
        let longest = longest(&world, layer, count, [size / (count - 1) as f64; 2]);
        assert!(longest < 1.1, "layer {layer}: {longest}");
    }

    // Both sheets and the body can be drawn.
    let smooth = |layer| world.layer_mesh(layer, 3).unwrap();
    assert_eq!(smooth(0).triangles().len(), 2 * 10 * 10);
    assert_eq!(smooth(1).triangles().len(), 2 * 8 * 8);
    assert!(world.body_mesh(4).unwrap().is_ok());
}

#[test]
fn a_gathered_sheet_pinned_to_the_body_follows_it_and_folds() {
    let body = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::new(0.12, 0.15, 0.1), 8).unwrap();
    // The upper edge is as long as the sheet is wide, but laid in waves over 60% of it.
    let (columns, rows) = (15, 13);
    let size = Vec2::new(0.4, 0.3);
    let place = |uv: Vec2| {
        let wave = 0.02 * bounce(uv.x, 12.5);
        Vec3::new((uv.x - 0.2) * 0.6, 0.1 - uv.y, 0.103 + wave)
    };
    let layer = ClothLayer::grid(columns, rows, size, SOFT, place).unwrap();
    let mut world = LayeredClothWorld::new(QUICK, vec![layer], Some(body)).unwrap();
    for column in 0..columns {
        world.attach_to_body(0, column).unwrap();
    }
    let pins = world.positions(0)[..columns].to_vec();
    let start = world.body().unwrap().positions();
    let mut lag = 0.0_f64;
    for frame in 1..=90 {
        let phase = bounce(frame as f32 * DT, 2.5);
        let shift = Vec3::new(0.02 * phase, 0.08 * phase, 0.0);
        // In the end the body also changes its shape.
        let squash = if frame > 60 { 0.08 * phase } else { 0.0 };
        let grow = Vec3::new(1.0 + squash, 1.0 - squash, 1.0 + squash);
        let body: Vec<Vec3> = start.iter().map(|&p| p * grow + shift).collect();
        let report = step(&mut world, &body, &[]);
        assert_nothing_crosses(&world, frame);
        assert!(report.pin_error < 1e-6, "{report:?}");
        assert!(fastest(&world) < 3.0, "frame {frame}: {}", fastest(&world));
        if frame <= 60 {
            for (now, pin) in world.positions(0).iter().zip(&pins) {
                assert!(
                    now.distance(*pin + shift.as_dvec3()) < 1e-6,
                    "frame {frame}"
                );
            }
            let hem = &world.positions(0)[columns * (rows - 1)..];
            let hem = hem.iter().map(|p| p.y).sum::<f64>() / columns as f64;
            lag = lag.max((hem - f64::from(shift.y) + 0.2).abs());
        }
    }
    // The hem swings against the body, but the cloth is neither torn nor flat.
    assert!(lag > 0.005, "{lag}");
    let cell = [0.4 / 14.0, 0.3 / 12.0];
    let longest = longest(&world, 0, columns, cell);
    assert!(longest < 1.2, "{longest}");
    let middle = &world.positions(0)[columns * 6..columns * 7];
    let straight = middle[0].distance(middle[columns - 1]);
    let along: f64 = middle.windows(2).map(|p| p[0].distance(p[1])).sum();
    assert!(along > 1.1 * straight, "{along} {straight}");
}

#[test]
fn a_fast_sheet_arrives_where_its_velocity_takes_it() {
    let config = LayeredClothConfig {
        gravity: Vec3::ZERO,
        air_density: 0.0,
        ..QUICK
    };
    let layer = sheet(5, 0.1, 0.0, SOFT);
    let mut world = LayeredClothWorld::new(config, vec![layer], None).unwrap();
    for vertex in 0..25 {
        world.set_velocity(0, vertex, DVec3::X * 60.0).unwrap();
    }
    step(&mut world, &[], &[]);
    assert!((mean(&world, 0).x - 1.0).abs() < 1e-6);
    assert!((fastest(&world) - 60.0).abs() < 1e-6);
}

#[test]
fn nothing_tunnels_however_large_the_step() {
    let config = LayeredClothConfig {
        substeps: 2,
        max_iterations: 40,
        ..QUICK
    };
    // The sheets would pass the whole body within one substep.
    let mut world = dressed(config);
    for (layer, count) in [(0, 121), (1, 81)] {
        for vertex in 0..count {
            let fall = DVec3::NEG_Y * if layer == 0 { 100.0 } else { 200.0 };
            world.set_velocity(layer, vertex, fall).unwrap();
        }
    }
    let start = world.body().unwrap().positions();
    for frame in 0..3 {
        step(&mut world, &start, &[]);
        assert_nothing_crosses(&world, frame);
    }
    assert!(mean(&world, 0).y > -0.15);

    // A sheet that jumped over another one would not cross it afterwards either.
    let layers = vec![sheet(7, 0.12, 0.0, SOFT), sheet(7, 0.12, 0.01, DENIM)];
    let mut world = LayeredClothWorld::new(config, layers, None).unwrap();
    for vertex in 0..49 {
        world.set_velocity(1, vertex, DVec3::NEG_Y * 200.0).unwrap();
    }
    step(&mut world, &[], &[]);
    assert_nothing_crosses(&world, "two sheets");
    let [lower, upper] = [0, 1].map(|layer| mean(&world, layer).y);
    assert!(upper > lower, "{lower} {upper}");

    // The body grows to twice its size and shrinks again, and jumps by more than its height.
    let mut world = dressed(QUICK);
    for frame in 1..=6 {
        let (grow, up) = if frame % 2 == 1 {
            (2.0, 0.4)
        } else {
            (1.0, 0.0)
        };
        let body: Vec<Vec3> = start.iter().map(|&p| p * grow + Vec3::Y * up).collect();
        step(&mut world, &body, &[]);
        assert_nothing_crosses(&world, frame);
    }
}

#[test]
fn refused_steps_leave_every_bit_unchanged() {
    let mut world = dressed(QUICK);
    world.pin(1, 0).unwrap();
    let start = world.body().unwrap().positions();
    step(&mut world, &start, &[]);
    let before = (world.state_hash(), bits(&world));
    let mut broken = start.clone();
    broken[7].z = f32::NAN;
    let mut far = start.clone();
    far[7].z = 65.0;
    let target = |layer, vertex, position| PinTarget {
        layer,
        vertex,
        position,
    };
    let still = LayeredClothStep {
        dt: DT,
        ..LayeredClothStep::default()
    };
    let refused = [
        LayeredClothStep { dt: -DT, ..still },
        LayeredClothStep {
            dt: f32::NAN,
            ..still
        },
        LayeredClothStep {
            dt: f32::INFINITY,
            ..still
        },
        // So long that the cloth would fall out of the world.
        LayeredClothStep { dt: 1e30, ..still },
        LayeredClothStep {
            body: Some(&broken),
            ..still
        },
        LayeredClothStep {
            body: Some(&far),
            ..still
        },
        LayeredClothStep {
            body: Some(&start[1..]),
            ..still
        },
        LayeredClothStep {
            pins: &[target(1, 0, Vec3::NAN)],
            ..still
        },
        LayeredClothStep {
            pins: &[target(1, 0, Vec3::X * 65.0)],
            ..still
        },
        // Not pinned, no such vertex and no such layer.
        LayeredClothStep {
            pins: &[target(1, 1, Vec3::ZERO)],
            ..still
        },
        LayeredClothStep {
            pins: &[target(1, 81, Vec3::ZERO)],
            ..still
        },
        LayeredClothStep {
            pins: &[target(2, 0, Vec3::ZERO)],
            ..still
        },
    ];
    for (i, input) in refused.into_iter().enumerate() {
        assert!(world.step(&CpuRayonBackend, input).is_err(), "input {i}");
        assert_eq!((world.state_hash(), bits(&world)), before, "input {i}");
    }
    assert!(world.set_velocity(0, 0, DVec3::NAN).is_err());
    let pause = LayeredClothStep { dt: 0.0, ..still };
    assert!(world.step(&CpuRayonBackend, pause).is_ok());
    assert_eq!((world.state_hash(), bits(&world)), before);
    // The world still works.
    step(&mut world, &start, &[]);
    assert_ne!(world.state_hash(), before.0);
}

#[test]
fn a_body_without_room_is_refused_after_all_iterations() {
    // The sheet is held on all sides, and the body wants to go through it.
    let body = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::splat(0.05), 6).unwrap();
    let mut layer = sheet(5, 0.2, 0.06, SOFT);
    (0..25).for_each(|i| layer.pin(i));
    let config = LayeredClothConfig {
        max_iterations: 20,
        ..QUICK
    };
    let mut world = LayeredClothWorld::new(config, vec![layer], Some(body)).unwrap();
    let mut body = world.body().unwrap().positions();
    body[0].y = 0.1;
    let before = (world.state_hash(), bits(&world));
    let input = LayeredClothStep {
        dt: DT,
        body: Some(&body),
        pins: &[],
    };
    assert!(world.step(&CpuRayonBackend, input).is_err());
    assert_eq!((world.state_hash(), bits(&world)), before);
}

fn bits(world: &LayeredClothWorld) -> Vec<u64> {
    (0..world.layers())
        .flat_map(|layer| [world.positions(layer), world.velocities(layer)])
        .flatten()
        .flat_map(|v| v.to_array())
        .map(f64::to_bits)
        .collect()
}

#[test]
fn threads_and_backends_do_not_change_a_bit() {
    // Enough vertices and pairs for the workers.
    let config = LayeredClothConfig {
        substeps: 1,
        iterations: 6,
        ..QUICK
    };
    let run = |backend: &dyn Fn(&mut LayeredClothWorld, LayeredClothStep)| {
        let body = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::new(0.12, 0.15, 0.1), 8).unwrap();
        let layers = vec![sheet(24, 0.36, 0.153, SOFT), sheet(22, 0.32, 0.157, DENIM)];
        let mut world = LayeredClothWorld::new(config, layers, Some(body)).unwrap();
        let start = world.body().unwrap().positions();
        for frame in 1..=2 {
            let body: Vec<Vec3> = (start.iter())
                .map(|&p| p * (1.0 + 0.02 * frame as f32) + Vec3::Y * 0.01 * frame as f32)
                .collect();
            let body = Some(&body[..]);
            backend(
                &mut world,
                LayeredClothStep {
                    dt: DT,
                    body,
                    pins: &[],
                },
            );
        }
        bits(&world)
    };
    let serial = run(&|world, input| {
        let report = world.step(&Serial, input).unwrap();
        assert!(
            report.pairs > 4096 && report.truncated_moves > 0,
            "{report:?}"
        );
    });
    for threads in [1, 2, 4] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let pool = pool.build().unwrap();
        let pooled = run(&|world, input| {
            pool.install(|| world.step(&CpuRayonBackend, input))
                .unwrap();
        });
        assert!(pooled == serial, "{threads} threads");
    }
}

#[test]
fn friction_holds_a_sheet_up_to_its_limit() {
    let floor = [[-1.0, -1.0], [-1.0, 1.0], [1.0, -1.0], [1.0, 1.0]];
    let floor = floor.map(|[x, z]| Vec3::new(x, 0.0, z));
    // Gravity leans instead of the floor. The body has no limit of its own at first.
    for (slope, of_body, friction) in [(0.3, 1.0, 0.5), (0.8, 1.0, 0.5), (0.8, 0.2, 0.2)] {
        let body = BodyCollider::new(&floor, vec![[0, 1, 2], [2, 1, 3]]).unwrap();
        let config = LayeredClothConfig {
            air_density: 0.0,
            gravity: Vec3::new(9.81 * slope, -9.81, 0.0),
            ..QUICK
        };
        let layer = sheet(5, 0.1, 0.7e-3, DENIM);
        let body = body.with_friction(of_body).unwrap();
        let mut world = LayeredClothWorld::new(config, vec![layer], Some(body)).unwrap();
        for _ in 0..30 {
            step(&mut world, &floor, &[]);
        }
        let expected = 9.81 * f64::from(slope - friction).max(0.0) * 0.5;
        let speed = world.velocities(0)[12].x;
        assert!((speed - expected).abs() < 0.01, "{speed} {expected}");
        // Half the thickness and the clearance.
        assert!((mean(&world, 0).y - 0.625e-3).abs() < 1e-5);
    }
}

#[test]
fn a_hanging_strip_stretches_like_a_rod() {
    let length = 0.5;
    let place = |uv: Vec2| Vec3::new(uv.x, -uv.y, 0.0);
    let mut layer = ClothLayer::grid(3, 11, Vec2::new(0.1, length), SOFT, place).unwrap();
    (0..3).for_each(|i| layer.pin(i));
    let config = LayeredClothConfig {
        iterations: 80,
        ..QUICK
    };
    let mut world = LayeredClothWorld::new(config, vec![layer], None).unwrap();
    for _ in 0..120 {
        step(&mut world, &[], &[]);
    }
    let hem = world.positions(0)[30..].iter().map(|p| p.y).sum::<f64>() / 3.0;
    let stretch = -hem - f64::from(length);
    let load = SOFT.area_density * 9.81 * length;
    let expected = f64::from(0.5 * load * length / SOFT.warp_stiffness);
    assert!(
        (stretch / expected - 1.0).abs() < 0.05,
        "{stretch} {expected}"
    );
}

#[test]
fn layers_push_each_other_and_keep_their_momentum() {
    let config = LayeredClothConfig {
        gravity: Vec3::ZERO,
        air_density: 0.0,
        ..QUICK
    };
    let layers = vec![sheet(7, 0.12, 0.0, SOFT), sheet(7, 0.12, 0.01, DENIM)];
    let mut world = LayeredClothWorld::new(config, layers, None).unwrap();
    for vertex in 0..49 {
        world.set_velocity(1, vertex, DVec3::NEG_Y).unwrap();
    }
    // Vertices at the border carry less. The corners differ a little from this.
    let share = |i: usize| if i % 6 == 0 { 0.5 } else { 1.0 };
    let velocity = |world: &LayeredClothWorld, layer: usize| {
        let velocities = world.velocities(layer).iter().enumerate();
        let sum = velocities.map(|(i, v)| *v * share(i % 7) * share(i / 7));
        sum.sum::<DVec3>() / 36.0
    };
    let masses = [SOFT, DENIM].map(|f| f64::from(f.area_density));
    for frame in 0..12 {
        step(&mut world, &[], &[]);
        assert_nothing_crosses(&world, frame);
        let momentum = velocity(&world, 0) * masses[0] + velocity(&world, 1) * masses[1];
        let error = (momentum + DVec3::Y * masses[1]).length();
        assert!(error < 0.03 * masses[1], "frame {frame}: {momentum}");
    }
    // Without a rebound both move on together.
    let common = -masses[1] / (masses[0] + masses[1]);
    for layer in 0..2 {
        let v = velocity(&world, layer).y;
        assert!(
            (v / common - 1.0).abs() < 0.15,
            "layer {layer}: {v} {common}"
        );
    }
}

#[test]
fn a_world_refuses_layers_that_start_in_contact() {
    let ball = || BodyCollider::ellipsoid(Vec3::ZERO, Vec3::splat(0.1), 8).unwrap();
    let world = |heights: &[f32], body| {
        let layers = heights.iter().map(|&y| sheet(5, 0.3, y, SOFT)).collect();
        LayeredClothWorld::new(QUICK, layers, body).err()
    };
    assert_eq!(world(&[0.11, 0.12], Some(ball())), None);
    // Through the ball, on its pole and in the same place as another sheet.
    assert!(world(&[0.05], Some(ball())).is_some());
    assert!(world(&[0.1], Some(ball())).is_some());
    assert!(world(&[0.11, 0.11], None).is_some());
    assert!(world(&[], None).is_some());
    // Inside the ball without crossing its surface.
    let inner = vec![sheet(5, 0.05, 0.0, SOFT)];
    assert!(LayeredClothWorld::new(QUICK, inner, Some(ball())).is_err());

    for config in [
        LayeredClothConfig {
            substeps: 0,
            ..QUICK
        },
        LayeredClothConfig {
            iterations: 0,
            ..QUICK
        },
        LayeredClothConfig {
            max_iterations: 7,
            ..QUICK
        },
        LayeredClothConfig {
            gravity: Vec3::NAN,
            ..QUICK
        },
        LayeredClothConfig {
            air_density: -1.0,
            ..QUICK
        },
        LayeredClothConfig {
            clearance: f32::NAN,
            ..QUICK
        },
    ] {
        let layers = vec![sheet(5, 0.3, 0.0, SOFT)];
        assert!(LayeredClothWorld::new(config, layers, None).is_err());
    }
    let place = |uv: Vec2| uv.extend(0.0);
    let limp = Fabric {
        thickness: -1.0,
        ..SOFT
    };
    assert!(ClothLayer::grid(3, 3, Vec2::ONE, limp, place).is_err());
    assert!(ClothLayer::grid(1, 3, Vec2::ONE, SOFT, place).is_err());
    assert!(ClothLayer::grid(3, 3, Vec2::ZERO, SOFT, place).is_err());
    assert!(ClothLayer::grid(3, 3, Vec2::ONE, SOFT, |_| Vec3::NAN).is_err());
    let corners = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let mesh = |triangles| ClothLayer::from_mesh(&corners, &corners, triangles, SOFT);
    assert!(mesh(vec![[0, 1, 2]]).is_ok());
    assert!(mesh(vec![[0, 1, 3]]).is_err());
    assert!(mesh(vec![[0, 1, 1]]).is_err());
    assert!(mesh(vec![]).is_err());
    assert!(BodyCollider::new(&corners, vec![[0, 1, 3]]).is_err());
    assert!(BodyCollider::new(&[Vec3::NAN; 3], vec![[0, 1, 2]]).is_err());
    assert!(ball().with_friction(-0.1).is_err());
}

/// Steps and compares the state after a failure with the one before.
fn step_or_stay(
    world: &mut LayeredClothWorld,
    body: &[Vec3],
    pins: &[PinTarget],
) -> Result<LayeredClothReport, &'static str> {
    let before = (world.state_hash(), world.body().unwrap().positions());
    let body = Some(body);
    let result = world.step(&CpuRayonBackend, LayeredClothStep { dt: DT, body, pins });
    if result.is_err() {
        let after = (world.state_hash(), world.body().unwrap().positions());
        assert_eq!(before, after, "a failed step changed the state");
    }
    result
}

/// A sheet of one triangle with all corners pinned.
fn pinned_triangle(corners: [Vec3; 3], fabric: Fabric) -> ClothLayer {
    let mut layer = ClothLayer::from_mesh(&corners, &corners, vec![[0, 1, 2]], fabric).unwrap();
    (0..3).for_each(|vertex| layer.pin(vertex));
    layer
}

#[test]
fn long_edges_that_are_almost_parallel_do_not_cross() {
    // The edges along X pass each other over the origin, 11 µm apart, at an angle of 1e-6.
    // All four ends are 47 µm or more from the other edge.
    let across = 1.0 / 16384.0;
    let apart = 3.0 / 262_144.0;
    let shift = Vec3::NEG_Z / 65536.0;
    let cloth = [
        Vec3::new(-64.0, 0.0, -apart),
        Vec3::new(64.0, 0.0, -apart),
        Vec3::NEG_Z,
    ];
    let body = [
        Vec3::new(-64.0, -across, 0.0),
        Vec3::new(64.0, across, 0.0),
        Vec3::Z,
    ];
    let config = LayeredClothConfig {
        substeps: 1,
        iterations: 1,
        max_iterations: 1,
        clearance: 0.00013,
        ..LayeredClothConfig::default()
    };
    let layer = pinned_triangle(cloth, Fabric::SILK);
    let collider = BodyCollider::new(&body, vec![[0, 1, 2]]).unwrap();
    let mut world = LayeredClothWorld::new(config, vec![layer], Some(collider)).unwrap();
    assert_nothing_crosses(&world, "at the start");

    // The place that the body asks for crosses the sheet, which is pinned.
    let moved = body.map(|p| p + shift);
    let result = step_or_stay(&mut world, &moved, &[]);
    assert_nothing_crosses(&world, result);
    assert!(result.is_err(), "{result:?}");
    // Away from the sheet there is room.
    let moved = body.map(|p| p - shift);
    step_or_stay(&mut world, &moved, &[]).unwrap();
    assert_nothing_crosses(&world, "after moving away");
}

#[test]
fn a_body_far_away_does_not_drag_sheets_along() {
    let corners = [Vec3::ZERO, Vec3::X * 0.002, Vec3::Y * 0.002];
    let far = [
        Vec3::new(10.0, 0.0, 0.0),
        Vec3::new(10.0, 1.0, 0.0),
        Vec3::new(10.0, 0.0, 1.0),
    ];
    let config = LayeredClothConfig {
        substeps: 1,
        ..LayeredClothConfig::default()
    };
    let pinned = pinned_triangle(corners, Fabric::COTTON);
    // One more that falls freely, 1 m to the side.
    let aside = corners.map(|p| p + Vec3::Z);
    let free = ClothLayer::from_mesh(&aside, &aside, vec![[0, 1, 2]], Fabric::COTTON).unwrap();
    let run = |layers: Vec<ClothLayer>, shift: f32| {
        let body = BodyCollider::new(&far, vec![[0, 1, 2]]).unwrap();
        let mut world = LayeredClothWorld::new(config, layers, Some(body)).unwrap();
        let moved = far.map(|p| p + Vec3::X * shift);
        let report = step_or_stay(&mut world, &moved, &[]).unwrap();
        assert_eq!(world.body().unwrap().positions(), moved);
        assert_eq!(report.pin_error, 0.0);
        world
    };
    let world = run(vec![pinned.clone()], 1.0);
    assert_eq!(world.positions(0), corners.map(|p| p.as_dvec3()));
    assert_eq!(world.velocities(0), [DVec3::ZERO; 3]);

    let both = vec![pinned, free];
    let (still, moved) = (run(both.clone(), 0.0), run(both, 1.0));
    assert_eq!(bits(&still), bits(&moved));
}

#[test]
fn pins_that_do_not_arrive_make_the_step_fail() {
    let corners = [Vec3::ZERO, Vec3::X * 0.002, Vec3::Y * 0.002];
    let far = [Vec3::X * 10.0, Vec3::X * 11.0, Vec3::new(10.0, 1.0, 0.0)];
    let config = LayeredClothConfig {
        substeps: 1,
        ..LayeredClothConfig::default()
    };
    let body = BodyCollider::new(&far, vec![[0, 1, 2]]).unwrap();
    let layer = pinned_triangle(corners, Fabric::COTTON);
    let mut world = LayeredClothWorld::new(config, vec![layer], Some(body)).unwrap();
    let pins = |shift: Vec3| {
        [0, 1, 2].map(|vertex| PinTarget {
            layer: 0,
            vertex,
            position: corners[vertex] + shift,
        })
    };
    let result = step_or_stay(&mut world, &far, &pins(Vec3::Z * 2.0));
    assert!(result.is_err(), "{result:?}");
    // Otherwise they arrive to the last bit, even where adding the way to the start rounds.
    for height in [0.1, 1e-15] {
        let report = step_or_stay(&mut world, &far, &pins(Vec3::Z * height)).unwrap();
        assert_eq!(report.pin_error, 0.0);
        let there = corners.map(|p| (p + Vec3::Z * height).as_dvec3());
        assert_eq!(world.positions(0), there);
    }
}

#[test]
fn a_pinned_sheet_is_not_pushed_away_by_the_body() {
    // A ball rises by 2 mm per frame towards a sheet 1 cm above it that is held everywhere.
    let mut layer = sheet(5, 0.2, 0.06, SOFT);
    (0..25).for_each(|vertex| layer.pin(vertex));
    let body = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::splat(0.05), 6).unwrap();
    let start = body.positions();
    let config = LayeredClothConfig {
        max_iterations: 40,
        ..QUICK
    };
    let mut world = LayeredClothWorld::new(config, vec![layer], Some(body)).unwrap();
    let home = world.positions(0).to_vec();
    for frame in 1..=8 {
        let lift = Vec3::Y * 0.002 * frame as f32;
        let moved: Vec<Vec3> = start.iter().map(|&p| p + lift).collect();
        let result = step_or_stay(&mut world, &moved, &[]);
        assert_eq!(result.is_ok(), frame < 5, "frame {frame}: {result:?}");
        assert_nothing_crosses(&world, frame);
        assert_eq!(world.positions(0), home, "frame {frame}");
    }
}

#[test]
fn a_start_below_half_of_the_least_gap_is_refused() {
    // The least gap is a tenth of the contact distance, here 5 mm.
    let config = LayeredClothConfig {
        clearance: 0.05,
        ..QUICK
    };
    let start = |gap: f32| {
        let layers = [0.0, gap].map(|height| sheet(3, 0.4, height, SOFT).with_self_contact(false));
        LayeredClothWorld::new(config, layers.to_vec(), None)
    };
    assert!(start(0.002).is_err());
    assert!(start(0.003).is_ok());
}

#[test]
fn triangles_without_an_area_are_refused() {
    let flat = [Vec3::ZERO, Vec3::X, Vec3::Y];
    let line = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
    let point = [Vec3::ONE; 3];
    let triangles = || vec![[0, 1, 2]];
    for bad in [line, point] {
        assert!(ClothLayer::from_mesh(&flat, &bad, triangles(), SOFT).is_err());
        assert!(ClothLayer::from_mesh(&bad, &flat, triangles(), SOFT).is_err());
        assert!(BodyCollider::new(&bad, triangles()).is_err());
        let layer = ClothLayer::from_mesh(&flat, &flat, triangles(), SOFT).unwrap();
        let below = flat.map(|p| p - Vec3::Z);
        let body = BodyCollider::new(&below, triangles()).unwrap();
        let mut world = LayeredClothWorld::new(QUICK, vec![layer], Some(body)).unwrap();
        assert!(step_or_stay(&mut world, &bad.map(|p| p - Vec3::Z * 2.0), &[]).is_err());
    }
}

#[test]
fn a_sheet_carried_by_the_body_takes_the_next_one_along() {
    // Two upright sheets, 0.3 m apart. The first almost touches the body, which moves by
    // 0.6 m in each of the three substeps. The second hangs above its path but in the way of the first.
    let upright = |x: f32, bottom: f32| {
        let place = |uv: Vec2| Vec3::new(x, bottom + uv.y, uv.x - 0.1);
        ClothLayer::grid(5, 5, Vec2::splat(0.2), Fabric::COTTON, place).unwrap()
    };
    let body = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::splat(0.05), 6).unwrap();
    let start = body.positions();
    let layers = vec![upright(0.0, 0.051), upright(0.3, 0.1)];
    let mut world = LayeredClothWorld::new(QUICK, layers, Some(body)).unwrap();
    let moved: Vec<Vec3> = start.iter().map(|&p| p + Vec3::X * 1.8).collect();
    step_or_stay(&mut world, &moved, &[]).unwrap();
    assert_nothing_crosses(&world, "after the step");
    let ends = |layer: usize| {
        let along = world.positions(layer).iter().map(|p| p.x);
        along.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))
    };
    assert!(ends(0).1 < ends(1).0, "{:?} {:?}", ends(0), ends(1));
}

/// The body slides along X through the middle of a pinned sheet that rises along Y. Halfway
/// through the step all pins are in the interior of the body triangle.
fn crossing_paths() -> ([Vec3; 3], [Vec3; 3]) {
    let body = [Vec3::ZERO, Vec3::X, Vec3::Z];
    let sheet = [
        Vec3::new(1.0, 0.0, 1.0),
        Vec3::new(2.0, 0.0, 1.0),
        Vec3::new(1.0, 0.0, 2.0),
    ];
    (body, sheet.map(|p| p / 8.0))
}

fn targets(layer: usize, corners: [Vec3; 3]) -> [PinTarget; 3] {
    [0, 1, 2].map(|vertex| PinTarget {
        layer,
        vertex,
        position: corners[vertex],
    })
}

#[test]
fn pins_and_a_body_that_meet_on_their_ways_make_the_step_fail() {
    let (body, sheet) = crossing_paths();
    for substeps in [1, 2, 3, 4, 8] {
        let config = LayeredClothConfig {
            substeps,
            ..LayeredClothConfig::default()
        };
        let layer = pinned_triangle(sheet.map(|p| p - Vec3::Y), Fabric::COTTON);
        let collider = BodyCollider::new(&body.map(|p| p - Vec3::X), vec![[0, 1, 2]]).unwrap();
        let mut world = LayeredClothWorld::new(config, vec![layer], Some(collider)).unwrap();
        let pins = targets(0, sheet.map(|p| p + Vec3::Y));
        let result = step_or_stay(&mut world, &body.map(|p| p + Vec3::X), &pins);
        assert!(result.is_err(), "{substeps} substeps: {result:?}");
    }
}

#[test]
fn pins_of_two_sheets_that_meet_on_their_ways_make_the_step_fail() {
    let (other, sheet) = crossing_paths();
    let layers = vec![
        pinned_triangle(sheet.map(|p| p - Vec3::Y), Fabric::COTTON),
        pinned_triangle(other.map(|p| p - Vec3::X), Fabric::COTTON),
    ];
    let far = [Vec3::X, Vec3::Y, Vec3::Z].map(|p| p + Vec3::ONE * 9.0);
    let body = BodyCollider::new(&far, vec![[0, 1, 2]]).unwrap();
    let config = LayeredClothConfig {
        substeps: 1,
        ..LayeredClothConfig::default()
    };
    let mut world = LayeredClothWorld::new(config, layers, Some(body)).unwrap();
    let up = targets(0, sheet.map(|p| p + Vec3::Y));
    let along = targets(1, other.map(|p| p + Vec3::X));
    let result = step_or_stay(&mut world, &far, &[up, along].concat());
    assert!(result.is_err(), "{result:?}");
}

/// Whether two triangles pass through each other while their corners move straight, from the
/// changes of side between many moments. Does not see a contact of a few moments.
fn triangles_meet(from: [[DVec3; 3]; 2], to: [[DVec3; 3]; 2]) -> bool {
    const MOMENTS: usize = 150;
    // The volume between two features, and whether they face each other.
    let vertex = |p: DVec3, [a, b, c]: [DVec3; 3]| {
        let normal = (b - a).cross(c - a);
        let v = normal.dot((p - a).cross(c - a)) / normal.length_squared();
        let w = normal.dot((b - a).cross(p - a)) / normal.length_squared();
        (normal.dot(p - a), v > 0.0 && w > 0.0 && v + w < 1.0)
    };
    let edges = |[a, b]: [DVec3; 2], [c, d]: [DVec3; 2]| {
        let (u, v, w) = (b - a, d - c, c - a);
        let normal = u.cross(v);
        let s = w.cross(v).dot(normal) / normal.length_squared();
        let t = w.cross(u).dot(normal) / normal.length_squared();
        let inside = |x: f64| x > 0.0 && x < 1.0;
        (normal.dot(w), inside(s) && inside(t))
    };
    let moments = (0..=MOMENTS).map(|k| {
        let part = k as f64 / MOMENTS as f64;
        let [a, b] = [0, 1].map(|s| [0, 1, 2].map(|i| from[s][i].lerp(to[s][i], part)));
        let side = |t: [DVec3; 3], i: usize| [t[i], t[(i + 1) % 3]];
        let mut found = [(0.0, false); 15];
        for i in 0..3 {
            found[i] = vertex(a[i], b);
            found[3 + i] = vertex(b[i], a);
            for j in 0..3 {
                found[6 + 3 * i + j] = edges(side(a, i), side(b, j));
            }
        }
        found
    });
    let moments: Vec<_> = moments.collect();
    moments.windows(2).any(|pair| {
        let mut both = pair[0].iter().zip(&pair[1]);
        both.any(|(a, b)| a.1 && b.1 && a.0 * b.0 < 0.0)
    })
}

#[test]
fn pins_only_arrive_on_ways_that_do_not_meet_the_body() {
    let mut state = 0x1234_5678_9abc_def1_u64;
    let mut place = |size: f32| {
        Vec3::ZERO.to_array().map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 40) as f32 / (1 << 23) as f32 - 1.0) * size
        })
    };
    let (mut arrived, mut held, mut refused, mut spurious) = (0, 0, 0, 0);
    for round in 0..1700 {
        // The sheet and the body take over each other's region, turn and change their shape.
        let regions = [place(1.0), place(1.0)].map(Vec3::from);
        let [from, body, to, body_to] = [0, 1, 1, 0].map(|region| {
            [place(0.6), place(0.6), place(0.6)].map(|p| regions[region] + Vec3::from(p))
        });
        let config = LayeredClothConfig {
            substeps: 1 + round % 4,
            ..LayeredClothConfig::default()
        };
        let layer = pinned_triangle(from, Fabric::COTTON);
        let Ok(collider) = BodyCollider::new(&body, vec![[0, 1, 2]]) else {
            continue;
        };
        // Some of them cross at the start.
        let Ok(mut world) = LayeredClothWorld::new(config, vec![layer], Some(collider)) else {
            continue;
        };
        let result = step_or_stay(&mut world, &body_to, &targets(0, to));
        let exact = |t: [Vec3; 3]| t.map(|p| p.as_dvec3());
        let ways = ([from, body].map(exact), [to, body_to].map(exact));
        match (triangles_meet(ways.0, ways.1), result) {
            (true, Ok(report)) => {
                // Held off, and on the side from which the pins came.
                assert!(report.pin_error > 0.0, "round {round}: {report:?}");
                let &[a, b, c] = world.positions(0) else {
                    unreachable!()
                };
                let ends = [[a, b, c], exact(body_to)];
                assert!(!triangles_meet(ways.0, ends), "round {round}: {report:?}");
                held += 1;
            }
            (true, Err(_)) => refused += 1,
            (false, Ok(report)) if report.pin_error == 0.0 => arrived += 1,
            (false, _) => spurious += 1,
        }
    }
    // The body may run out of iterations on a free way, but rarely.
    assert!(
        arrived > 100 && refused > 100 && held > 0,
        "{arrived} {refused} {held}"
    );
    assert!(20 * spurious < arrived, "{arrived} {spurious}");
}

#[test]
fn a_pin_that_the_moving_body_holds_off_reports_its_distance() {
    // The targets stay 1 cm below the first place of a surface that sinks by 3 mm.
    let (_, sheet) = crossing_paths();
    let body = [
        Vec3::new(-2.0, 0.0, -2.0),
        Vec3::new(0.0, 0.0, 3.0),
        Vec3::new(3.0, 0.0, -2.0),
    ];
    let layer = pinned_triangle(sheet.map(|p| p + Vec3::Y * 0.002), Fabric::COTTON);
    let collider = BodyCollider::new(&body, vec![[0, 1, 2]]).unwrap();
    let mut world = LayeredClothWorld::new(QUICK, vec![layer], Some(collider)).unwrap();
    let pins = targets(0, sheet.map(|p| p - Vec3::Y * 0.01));
    for frame in 1..=3 {
        let sunk = 0.001 * frame as f32;
        let report = step_or_stay(&mut world, &body.map(|p| p - Vec3::Y * sunk), &pins).unwrap();
        let left = 0.01 - sunk;
        assert!(
            (left..left + 5e-4).contains(&report.pin_error),
            "{report:?}"
        );
        assert_nothing_crosses(&world, frame);
    }
}

#[test]
fn a_body_triangle_that_is_flat_on_its_way_is_refused() {
    let far = |y: f32| [Vec3::X * 10.0, Vec3::X * 11.0, Vec3::new(10.0, y, 0.0)];
    let config = LayeredClothConfig {
        substeps: 2,
        ..LayeredClothConfig::default()
    };
    let (_, sheet) = crossing_paths();
    let layer = pinned_triangle(sheet, Fabric::COTTON);
    let body = BodyCollider::new(&far(1.0), vec![[0, 1, 2]]).unwrap();
    let mut world = LayeredClothWorld::new(config, vec![layer], Some(body)).unwrap();
    // The first of the two substeps ends with all corners on one line.
    let result = step_or_stay(&mut world, &far(-1.0), &[]);
    assert!(result.is_err(), "{result:?}");
    step_or_stay(&mut world, &far(0.5), &[]).unwrap();
}

/// A free cloth without gravity or air. Every vertex is pulled at the same rate.
fn pulled(rate: f32, gravity: f32) -> LayeredClothWorld {
    let config = LayeredClothConfig {
        gravity: Vec3::Y * -gravity,
        air_density: 0.0,
        ..QUICK
    };
    let layers = vec![sheet(3, 0.1, 0.0, SOFT)];
    let mut world = LayeredClothWorld::new(config, layers, None).unwrap();
    for vertex in 0..9 {
        world.pull(0, vertex, rate).unwrap();
    }
    world
}

fn shifted(positions: &[DVec3], shift: Vec3) -> Vec<PinTarget> {
    let target = |(vertex, p): (usize, &DVec3)| PinTarget {
        layer: 0,
        vertex,
        position: p.as_vec3() + shift,
    };
    positions.iter().enumerate().map(target).collect()
}

fn free_step(world: &mut LayeredClothWorld, pins: &[PinTarget]) {
    let input = LayeredClothStep {
        dt: DT,
        body: None,
        pins,
    };
    world.step(&CpuRayonBackend, input).unwrap();
}

#[test]
fn a_pulled_sheet_hangs_at_the_depth_of_its_spring() {
    for rate in [20.0, 40.0] {
        let mut world = pulled(rate, 9.81);
        for _ in 0..60 {
            free_step(&mut world, &[]);
        }
        let expected = -9.81 / f64::from(rate * rate);
        for p in world.positions(0) {
            assert!((p.y / expected - 1.0).abs() < 1e-3, "{} {expected}", p.y);
        }
    }
}

#[test]
fn a_pull_brings_a_vertex_back_without_swinging() {
    let rate = 20.0;
    let mut world = pulled(rate, 0.0);
    for vertex in 0..9 {
        world.set_velocity(0, vertex, DVec3::Y).unwrap();
    }
    let mut heights = vec![];
    for _ in 0..45 {
        free_step(&mut world, &[]);
        heights.push(mean(&world, 0).y);
    }
    // Critical damping: v t exp(-rate t), which is highest at 1 / rate, after three steps.
    let highest = 1.0 / (f64::from(rate) * std::f64::consts::E);
    println!("{} of {highest}", heights[2]);
    assert!((heights[2] / highest - 1.0).abs() < 0.1, "{heights:?}");
    assert!(
        heights[3..].windows(2).all(|w| 0.0 < w[1] && w[1] < w[0]),
        "{heights:?}"
    );
    assert!(heights[44] < 1e-4, "{heights:?}");
}

#[test]
fn a_target_that_stops_at_once_is_passed_by_a_little_and_once() {
    let mut world = pulled(20.0, 0.0);
    let start = world.positions(0).to_vec();
    // It jumps within a step and then stays, without being named again.
    free_step(&mut world, &shifted(&start, Vec3::Y * 0.1));
    let mut left = vec![];
    for _ in 0..60 {
        free_step(&mut world, &[]);
        left.push(0.1 - mean(&world, 0).y);
    }
    let crossings = left.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
    assert_eq!(crossings, 1, "{left:?}");
    let passed = left.iter().fold(0.0_f64, |most, &d| most.max(-d));
    assert!((0.005..0.015).contains(&passed), "{passed}");
    assert!(left[59].abs() < 1e-6, "{left:?}");
}

#[test]
fn a_pull_moves_its_target_evenly_within_a_step() {
    // A strong pull stays right behind a target that moves at an even speed. The lag of a
    // critically damped spring with this damping towards the moving target is zero.
    let mut world = pulled(2000.0, 0.0);
    let start = world.positions(0).to_vec();
    for frame in 1..=20 {
        let way = Vec3::X * (0.02 * frame as f32);
        free_step(&mut world, &shifted(&start, way));
    }
    for (p, from) in world.positions(0).iter().zip(&start) {
        assert!((p.x - from.x - 0.4).abs() < 1e-5, "{p}");
    }
    let speed = 0.02 / f64::from(DT);
    let velocities = world.velocities(0);
    assert!(velocities.iter().all(|v| (v.x / speed - 1.0).abs() < 1e-3));
}

#[test]
fn pins_and_pulls_replace_each_other() {
    let mut world = pulled(30.0, 9.81);
    let start = world.positions(0).to_vec();
    for rate in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(world.pull(0, 0, rate).is_err());
    }
    assert!(world.pull(0, 9, 1.0).is_err() && world.pull(1, 0, 1.0).is_err());
    // A pin holds still, and the pull is gone after it.
    world.pin(0, 4).unwrap();
    free_step(&mut world, &[]);
    assert_eq!(world.positions(0)[4], start[4]);
    world.unpin(0, 4).unwrap();
    let target = shifted(&start, Vec3::ZERO)[4];
    let input = LayeredClothStep {
        dt: DT,
        body: None,
        pins: &[target],
    };
    let before = world.state_hash();
    assert!(world.step(&CpuRayonBackend, input).is_err());
    assert_eq!(world.state_hash(), before);
    // Without its pulls, the sheet falls like one that never had any.
    let mut falling = pulled(30.0, 9.81);
    let mut free = falling.clone();
    for vertex in 0..9 {
        falling.unpin(0, vertex).unwrap();
        free.pin(0, vertex).unwrap();
        free.unpin(0, vertex).unwrap();
    }
    for _ in 0..3 {
        free_step(&mut falling, &[]);
        free_step(&mut free, &[]);
    }
    assert_eq!(bits(&falling), bits(&free));
    let fallen = -mean(&falling, 0).y;
    assert!(
        (fallen / (0.5 * 9.81 * 0.05 * 0.05) - 1.0).abs() < 0.2,
        "{fallen}"
    );
    // A pull lets a pinned vertex go. A second one replaces the first.
    let mut world = pulled(30.0, 9.81);
    for vertex in 0..9 {
        world.pin(0, vertex).unwrap();
        world.pull(0, vertex, 5.0).unwrap();
        world.pull(0, vertex, 40.0).unwrap();
    }
    for _ in 0..40 {
        free_step(&mut world, &[]);
    }
    let depth = -mean(&world, 0).y;
    assert!((depth / (9.81 / 1600.0) - 1.0).abs() < 1e-3, "{depth}");
}

#[test]
fn worlds_without_pulls_keep_their_bits() {
    let mut world = dressed(QUICK);
    for column in 0..11 {
        world.pin(0, column).unwrap();
    }
    world.attach_to_body(1, 40).unwrap();
    let start = world.body().unwrap().positions();
    let edge = world.positions(0)[..11].to_vec();
    for frame in 1..=3 {
        let shift = Vec3::new(0.004, 0.006, 0.0) * frame as f32;
        let body: Vec<_> = start.iter().map(|&p| p + shift).collect();
        step(&mut world, &body, &shifted(&edge, shift));
    }
    // From version 0.5.0, before there were pulls.
    let hash = world.state_hash();
    assert_eq!(hash, 0x366b_112a_5606_2ddd, "{hash:#018x}");
}
