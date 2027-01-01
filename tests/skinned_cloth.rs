// SPDX-License-Identifier: MIT
//! Garments that follow a skeleton: skinned colliders, fixed, pulled and free vertices, and
//! steps that are divided when a pose changes too fast.

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering};

use symplect3d::backend::{BackendCapabilities, ComputeBackend, CpuRayonBackend};
use symplect3d::cloth::{
    BodyCollider, ClothLayer, Fabric, LayeredClothConfig, LayeredClothReport, SkinFollow,
    SkinnedClothError, SkinnedClothReport, SkinnedClothWorld, SkinnedLayer, DENIM,
};
use symplect3d::glam::{Vec2, Vec3};
use symplect3d::math::portable::{cos, sin};
use symplect3d::skinning::{BonePose, Skeleton, SkinSurface, SkinWeights};

const DT: f32 = 1.0 / 60.0;
const QUICK: LayeredClothConfig = LayeredClothConfig {
    substeps: 3,
    iterations: 8,
    max_iterations: 400,
    gravity: Vec3::new(0.0, -9.81, 0.0),
    air_density: 1.2,
    air_velocity: Vec3::ZERO,
    clearance: 0.2e-3,
};

/// Rings of vertices around an axis, one after another.
#[derive(Default)]
struct Surface {
    positions: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

impl Surface {
    /// An open tube around a line. `rings` holds the way along the axis and the radius.
    fn tube(from: Vec3, axis: Vec3, sectors: usize, rings: &[(f32, f32)]) -> Self {
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let mut surface = Self::default();
        for &(along, radius) in rings {
            surface.positions.extend((0..sectors).map(|i| {
                let angle = TAU * i as f32 / sectors as f32;
                from + axis * along + (u * cos(angle) + v * sin(angle)) * radius
            }));
        }
        for ring in 1..rings.len() {
            for i in 0..sectors {
                let at = |ring: usize, i: usize| (ring * sectors + i % sectors) as u32;
                let [a, b] = [i, i + 1].map(|i| at(ring - 1, i));
                let [c, d] = [i, i + 1].map(|i| at(ring, i));
                surface.triangles.extend([[a, b, c], [b, d, c]]);
            }
        }
        surface
    }

    /// A closed limb with round ends.
    fn limb(from: Vec3, axis: Vec3, length: f32, radius: f32, sectors: usize) -> Self {
        let caps = [30.0_f32, 60.0].map(|d| (d * PI / 180.0, d));
        let mut rings = vec![];
        for (angle, _) in caps {
            rings.push((-radius * cos(angle), radius * sin(angle)));
        }
        let count = (length / (0.6 * radius)).ceil() as usize;
        rings.extend((0..=count).map(|i| (length * i as f32 / count as f32, radius)));
        for (angle, _) in caps.into_iter().rev() {
            rings.push((length + radius * cos(angle), radius * sin(angle)));
        }
        let mut limb = Self::tube(from, axis, sectors, &rings);
        let last = (limb.positions.len() - sectors) as u32;
        let [start, end] = [0, 1].map(|i| limb.positions.len() as u32 + i);
        limb.positions.push(from - axis * radius);
        limb.positions.push(from + axis * (length + radius));
        for i in 0..sectors as u32 {
            let next = (i + 1) % sectors as u32;
            limb.triangles.push([start, next, i]);
            limb.triangles.push([end, last + i, last + next]);
        }
        limb
    }

    fn add(&mut self, other: Self) {
        let first = self.positions.len() as u32;
        self.positions.extend(other.positions);
        let moved = other.triangles.iter().map(|t| t.map(|i| i + first));
        self.triangles.extend(moved);
    }

    fn normals(&self) -> Vec<Vec3> {
        let mut normals = vec![Vec3::ZERO; self.positions.len()];
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| self.positions[i as usize]);
            let normal = (b - a).cross(c - a);
            t.iter().for_each(|&i| normals[i as usize] += normal);
        }
        normals
    }
}

const SHOULDER: Vec3 = Vec3::new(0.12, 0.2, 0.0);

/// Torso, upper arm and forearm. The arm points along X.
fn skeleton() -> Skeleton {
    let at = |translation| BonePose {
        translation,
        ..BonePose::IDENTITY
    };
    let bind = vec![at(Vec3::ZERO), at(SHOULDER), at(Vec3::X * 0.18)];
    Skeleton::new(vec![None, Some(0), Some(1)], bind).unwrap()
}

/// Two closed surfaces that reach into each other.
fn body(rig: &Skeleton) -> (Surface, SkinWeights) {
    let mut body = Surface::limb(Vec3::ZERO, Vec3::Y, 0.24, 0.1, 10);
    let mut rows = vec![vec![(0, 1.0)]; body.positions.len()];
    let arm = Surface::limb(SHOULDER, Vec3::X, 0.36, 0.04, 10);
    rows.extend(arm.positions.iter().map(|p| {
        let forearm = ((p.x - 0.26) / 0.08).clamp(0.0, 1.0);
        vec![(1, 1.0 - forearm), (2, forearm)]
    }));
    body.add(arm);
    let weights = SkinWeights::normalize(rig, rows, 4).unwrap();
    (body, weights)
}

const SECTORS: usize = 12;

/// A sleeve around the arm and a wider one of a stiffer fabric over it, both with weights
/// from the body. `follow` gives the mode of a ring of vertices, from the shoulder on.
/// Also returns the sleeves as they were put on.
fn dressed(follow: impl Fn(usize) -> SkinFollow) -> (SkinnedClothWorld, Vec<SkinnedLayer>) {
    let rig = skeleton();
    let (body, weights) = body(&rig);
    let normals = body.normals();
    let skin = SkinSurface {
        positions: &body.positions,
        normals: &normals,
        triangles: &body.triangles,
    };
    let sleeve = |rings: usize, length: f32, radii: [f32; 2], fabric| {
        let ring = |i: usize| {
            let t = i as f32 / (rings - 1) as f32;
            (length * t, radii[0] + (radii[1] - radii[0]) * t)
        };
        let rings: Vec<_> = (0..rings).map(ring).collect();
        let sleeve = Surface::tube(SHOULDER + Vec3::X * 0.1, Vec3::X, SECTORS, &rings);
        let surface = SkinSurface {
            positions: &sleeve.positions,
            normals: &sleeve.normals(),
            triangles: &sleeve.triangles,
        };
        let options = Default::default();
        let result = weights.transfer(&skin, &surface, &options).unwrap();
        let count = sleeve.positions.len();
        let at = &sleeve.positions;
        SkinnedLayer {
            cloth: ClothLayer::from_mesh(at, at, sleeve.triangles, fabric).unwrap(),
            weights: result.weights,
            follow: (0..count).map(|i| follow(i / SECTORS)).collect(),
        }
    };
    let layers = vec![
        sleeve(9, 0.24, [0.044, 0.048], Fabric::COTTON),
        sleeve(8, 0.2, [0.05, 0.085], DENIM),
    ];
    let collider = BodyCollider::new(&body.positions, body.triangles).unwrap();
    let world = SkinnedClothWorld::new(QUICK, rig, collider, weights, layers.clone());
    (world.unwrap(), layers)
}

/// Two rows are fixed, and the pull fades over the next four.
fn fading(row: usize) -> SkinFollow {
    match row {
        0..=1 => SkinFollow::Fixed,
        2..=5 => SkinFollow::Pulled([150.0, 80.0, 40.0, 20.0][row - 2]),
        _ => SkinFollow::Free,
    }
}

/// Turns the body, lowers the arm and bends the elbow. 0 is the bind pose.
fn pose(amount: f32) -> Vec<BonePose> {
    let turns = [(Vec3::Y, 0.4), (Vec3::NEG_Z, 0.7), (Vec3::Y, -1.5)];
    let rig = skeleton();
    let bones = turns.iter().zip(rig.bind_pose());
    let mut pose: Vec<_> = bones
        .map(|(&(axis, radians), bind)| BonePose {
            axis,
            radians: radians * amount,
            ..*bind
        })
        .collect();
    pose[0].translation = Vec3::new(0.05, 0.03, 0.02) * amount;
    pose
}

/// From rest to rest.
fn eased(part: f32) -> f32 {
    0.5 - 0.5 * cos(part * PI)
}

fn step(world: &mut SkinnedClothWorld, dt: f32, pose: &[BonePose]) -> SkinnedClothReport {
    world.step(&CpuRayonBackend, dt, pose).unwrap()
}

fn assert_nothing_crosses(dressed: &SkinnedClothWorld, when: impl std::fmt::Debug) {
    let world = dressed.world();
    assert_eq!(world.count_body_penetrations(), 0, "body, {when:?}");
    for a in 0..world.layers() {
        for b in a..world.layers() {
            let count = world.count_layer_intersections(a, b);
            assert_eq!(count, 0, "layers {a} and {b}, {when:?}");
        }
    }
}

/// A limb across the X axis within a sleeve, both on one bone.
fn wheel(config: LayeredClothConfig, follow: impl Fn(usize) -> SkinFollow) -> SkinnedClothWorld {
    let rig = Skeleton::new(vec![None], vec![BonePose::IDENTITY]).unwrap();
    let limb = Surface::limb(Vec3::X * -0.1, Vec3::X, 0.2, 0.04, 8);
    let rings = [0.0, 0.03, 0.06, 0.09, 0.12].map(|x| (x, 0.045));
    let sleeve = Surface::tube(Vec3::X * -0.06, Vec3::X, 10, &rings);
    let one = |n: usize| SkinWeights::normalize(&rig, vec![vec![(0, 1.0)]; n], 1).unwrap();
    let at = &sleeve.positions;
    let layer = SkinnedLayer {
        weights: one(at.len()),
        follow: (0..at.len()).map(|i| follow(i / 10)).collect(),
        cloth: ClothLayer::from_mesh(at, at, sleeve.triangles, Fabric::COTTON).unwrap(),
    };
    let weights = one(limb.positions.len());
    let body = BodyCollider::new(&limb.positions, limb.triangles).unwrap();
    SkinnedClothWorld::new(config, rig, body, weights, vec![layer]).unwrap()
}

fn turned(radians: f32) -> [BonePose; 1] {
    [BonePose {
        radians,
        ..BonePose::IDENTITY
    }]
}

/// Runs out of iterations soon, so that turns of a moderate speed have to be divided.
const HASTY: LayeredClothConfig = LayeredClothConfig {
    substeps: 1,
    max_iterations: 10,
    ..QUICK
};

/// A ball on one bone and a square cloth in front of it on another.
fn ball_and_cloth(follow: impl Fn(usize) -> SkinFollow) -> SkinnedClothWorld {
    let (rig, ball, skin, layer) = parts(follow);
    SkinnedClothWorld::new(HASTY, rig, ball, skin, vec![layer]).unwrap()
}

const COLUMNS: usize = 5;

fn parts(
    follow: impl Fn(usize) -> SkinFollow,
) -> (Skeleton, BodyCollider, SkinWeights, SkinnedLayer) {
    let rig = Skeleton::new(vec![None; 2], vec![BonePose::IDENTITY; 2]).unwrap();
    let ball = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::splat(0.05), 6).unwrap();
    let place = |uv: Vec2| Vec3::new(uv.x - 0.05, 0.05 - uv.y, 0.06);
    let size = Vec2::splat(0.1);
    let cloth = ClothLayer::grid(COLUMNS, COLUMNS, size, Fabric::COTTON, place).unwrap();
    let count = cloth.vertices();
    let on = |bone, n| SkinWeights::normalize(&rig, vec![vec![(bone, 1.0)]; n], 1).unwrap();
    let (skin, weights) = (on(0, ball.positions().len()), on(1, count));
    let follow = (0..count).map(|i| follow(i / COLUMNS)).collect();
    let layer = SkinnedLayer {
        cloth,
        weights,
        follow,
    };
    (rig, ball, skin, layer)
}

fn moved(ball: Vec3, cloth: Vec3) -> [BonePose; 2] {
    [ball, cloth].map(|translation| BonePose {
        translation,
        ..BonePose::IDENTITY
    })
}

/// CRC-32 of all positions and velocities.
fn crc(dressed: &SkinnedClothWorld) -> u32 {
    let world = dressed.world();
    let bytes: Vec<u8> = (0..world.layers())
        .flat_map(|layer| [world.positions(layer), world.velocities(layer)])
        .flatten()
        .flat_map(|v| v.to_array())
        .flat_map(f64::to_le_bytes)
        .collect();
    crc32fast::hash(&bytes)
}

#[test]
fn sleeves_follow_a_bending_arm_without_any_crossing() {
    let rig = skeleton();
    let (skin, weights) = body(&rig);
    let (mut world, sleeves) = dressed(fading);
    let start = [0, 1].map(|layer| world.world().positions(layer).to_vec());
    let start = start.map(|p| p.iter().map(|p| p.as_vec3()).collect::<Vec<_>>());
    let mut strayed = [0.0_f32; 3];
    for frame in 1..=10 {
        let pose = pose(eased(frame.min(8) as f32 / 8.0));
        let report = step(&mut world, DT, &pose);
        assert_nothing_crosses(&world, frame);
        assert_eq!(report.cloth.pin_error, 0.0, "frame {frame}");
        assert_eq!(world.pose(), pose);
        let deform = |bind: &[Vec3], weights: &SkinWeights| {
            let normals = vec![Vec3::Y; bind.len()];
            rig.deform(&pose, weights, bind, &normals)
                .unwrap()
                .positions
        };
        let collider = world.world().body().unwrap().positions();
        assert!(collider == deform(&skin.positions, &weights));
        for (layer, sleeve) in sleeves.iter().enumerate() {
            let goals = deform(&start[layer], &sleeve.weights);
            let positions = world.world().positions(layer);
            for (i, (p, goal)) in positions.iter().zip(goals).enumerate() {
                let kind = match sleeve.follow[i] {
                    SkinFollow::Fixed => {
                        assert_eq!(*p, goal.as_dvec3(), "vertex {i} of layer {layer}");
                        continue;
                    }
                    SkinFollow::Pulled(rate) => usize::from(rate < 100.0),
                    SkinFollow::Free => 2,
                };
                strayed[kind] = strayed[kind].max(p.as_vec3().distance(goal));
            }
        }
    }
    println!("farthest from the skinned place: {strayed:?} m");
    // The cloth lags behind and swings, the less the stronger it is pulled.
    assert!(strayed[0] < strayed[1] && strayed[1] < strayed[2]);
    assert!(strayed[2] > 0.02, "{strayed:?}");
}

#[test]
fn a_fast_turn_is_the_same_as_its_halves() {
    let mut whole = wheel(HASTY, fading);
    let mut halves = whole.clone();
    let report = step(&mut whole, DT, &turned(0.6));
    let first = step(&mut halves, 0.5 * DT, &turned(0.3));
    let second = step(&mut halves, 0.5 * DT, &turned(0.6));
    // Only one of the halves has to be divided again.
    assert_eq!((report.parts, first.parts + second.parts), (3, 3));
    assert_ne!(first.parts, second.parts);
    assert_eq!(whole.world().state_hash(), halves.world().state_hash());
    assert_eq!(whole.pose(), turned(0.6));
    let [a, b] = [first.cloth, second.cloth];
    let sum = LayeredClothReport {
        iterations: a.iterations + b.iterations,
        searches: a.searches + b.searches,
        pairs: a.pairs.max(b.pairs),
        truncated_moves: a.truncated_moves + b.truncated_moves,
        pin_error: 0.0,
    };
    assert_eq!(report.cloth, sum);
    assert_nothing_crosses(&whole, "after the turn");
}

#[test]
fn threads_do_not_change_a_bit() {
    // A divided step and one with two sheets that touch.
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        pool.build().unwrap().install(|| {
            let mut turning = wheel(HASTY, fading);
            assert!(step(&mut turning, DT, &turned(0.6)).parts > 1);
            let mut arm = dressed(fading).0;
            let reports = [1, 2].map(|frame| step(&mut arm, DT, &pose(0.2 * frame as f32)));
            let last = reports[1].cloth;
            assert!(last.pairs > 4096 && last.truncated_moves > 0, "{last:?}");
            [crc(&turning), crc(&arm)]
        })
    };
    // On macOS arm64. Any platform has to give the same.
    let expected = [0x508d_d5e2, 0x1c97_44aa];
    std::thread::scope(|scope| {
        let runs = [1, 2, 4, 8].map(|threads| (threads, scope.spawn(move || run(threads))));
        for (threads, hashes) in runs {
            let hashes = hashes.join().unwrap();
            assert_eq!(hashes, expected, "{threads} threads: {hashes:#010x?}");
        }
    });
}

#[test]
fn a_refused_pose_changes_nothing() {
    let edge = |row| match row {
        0 => SkinFollow::Fixed,
        1 => SkinFollow::Pulled(60.0),
        _ => SkinFollow::Free,
    };
    let mut world = ball_and_cloth(edge);
    step(&mut world, DT, &moved(Vec3::ZERO, Vec3::Y * -0.01));
    let mut untouched = world.clone();
    let mut refused = |dt: f32, pose: &[BonePose]| {
        let before = (world.world().state_hash(), world.pose().to_vec());
        let error = world.step(&CpuRayonBackend, dt, pose).unwrap_err();
        assert_eq!((world.world().state_hash(), world.pose().to_vec()), before);
        error
    };
    // The upper edge of the cloth ends in the ball, however short the parts are.
    // Nor does it get there when half of the time rounds to 0, which would move nothing.
    for dt in [DT, f32::MIN_POSITIVE, f32::from_bits(2), f32::from_bits(1)] {
        let error = refused(dt, &moved(Vec3::ZERO, Vec3::new(0.0, -0.05, -0.06)));
        assert!(
            matches!(error, SkinnedClothError::Cloth(_)),
            "{dt:e}: {error}"
        );
    }
    let there = moved(Vec3::ZERO, Vec3::Y * 0.01);
    for dt in [-DT, f32::NAN, f32::INFINITY] {
        let error = refused(dt, &there);
        assert!(matches!(error, SkinnedClothError::Cloth(_)), "{error}");
    }
    let nan = moved(Vec3::ZERO, Vec3::X * f32::NAN);
    for pose in [&there[..1], &nan] {
        let error = refused(DT, pose);
        assert!(matches!(error, SkinnedClothError::Skinning(_)), "{error}");
    }
    // Nothing of the failed steps is left, not even in the targets of the pulls.
    let reports = [&mut world, &mut untouched].map(|world| step(world, DT, &there));
    assert_eq!(reports[0], reports[1]);
    assert_eq!(world.world().state_hash(), untouched.world().state_hash());
    assert_eq!(world.pose(), there);
}

/// Counts the calls of the kernels, or fails at the first one if it is not open.
struct Watched {
    open: bool,
    calls: AtomicUsize,
}

impl Watched {
    fn new(open: bool) -> Self {
        let calls = AtomicUsize::new(0);
        Self { open, calls }
    }
}

impl ComputeBackend for Watched {
    fn capabilities(&self) -> BackendCapabilities {
        CpuRayonBackend.capabilities()
    }
    fn par_rows<T: Send, F: Fn(u32) -> T + Sync + Send>(&self, height: u32, row: F) -> Vec<T> {
        assert!(self.open, "the solver has started");
        self.calls.fetch_add(1, Ordering::Relaxed);
        (0..height).map(row).collect()
    }
}

#[test]
fn a_place_out_of_range_is_refused_at_once() {
    // Halfway there everything is still in range, so a divided step would start to move.
    let mut world = dressed(fading).0;
    let mut far = pose(0.0);
    far[0].translation = Vec3::X * 100.0;
    let error = world.step(&Watched::new(false), DT, &far).unwrap_err();
    assert!(matches!(error, SkinnedClothError::Cloth(_)), "{error}");
    let backend = Watched::new(true);
    for amount in [0.2, 0.4] {
        world.step(&backend, DT, &pose(amount)).unwrap();
    }
    assert!(backend.calls.into_inner() > 0);
}

#[test]
fn a_step_without_time_moves_nothing() {
    let mut world = ball_and_cloth(fading);
    let before = (world.world().state_hash(), world.pose().to_vec());
    let report = step(&mut world, 0.0, &moved(Vec3::X, Vec3::X));
    assert_eq!((report.parts, report.cloth), (1, Default::default()));
    assert_eq!((world.world().state_hash(), world.pose().to_vec()), before);
}

#[test]
fn parts_that_do_not_belong_together_are_refused() {
    let refused = |change: &dyn Fn(&Skeleton, &mut SkinWeights, &mut SkinnedLayer)| {
        let (rig, ball, mut skin, mut layer) = parts(fading);
        change(&rig, &mut skin, &mut layer);
        let world = SkinnedClothWorld::new(HASTY, rig, ball, skin, vec![layer]);
        matches!(world, Err(SkinnedClothError::Cloth(_)))
    };
    let rows = |bones: usize, count| {
        let rig = Skeleton::new(vec![None; bones], vec![BonePose::IDENTITY; bones]).unwrap();
        SkinWeights::normalize(&rig, vec![vec![(bones - 1, 1.0)]; count], 1).unwrap()
    };
    let count = COLUMNS * COLUMNS;
    assert!(!refused(&|_, _, _| {}));
    assert!(refused(&|_, _, layer| layer.follow.truncate(count - 1)));
    assert!(refused(&|_, _, layer| layer.weights = rows(2, count - 1)));
    assert!(refused(&|_, _, layer| layer.weights = rows(3, count)));
    assert!(refused(&|_, skin, _| *skin = rows(2, 3)));
    for rate in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(refused(
            &|_, _, layer| layer.follow[7] = SkinFollow::Pulled(rate)
        ));
    }
}

#[test]
fn a_fading_pull_spreads_the_fold_along_the_border() {
    // A level sheet that is held at one end, far above the ball.
    let rows = 11;
    let sharpest = |follow: fn(usize) -> SkinFollow| {
        let (rig, ball, skin, _) = parts(follow);
        let place = |uv: Vec2| Vec3::new(uv.x, 1.0, uv.y);
        let size = Vec2::new(0.04, 0.2);
        let cloth = ClothLayer::grid(3, rows, size, Fabric::COTTON, place).unwrap();
        let count = cloth.vertices();
        let weights = SkinWeights::normalize(&rig, vec![vec![(1, 1.0)]; count], 1).unwrap();
        let layer = SkinnedLayer {
            cloth,
            weights,
            follow: (0..count).map(|i| follow(i / 3)).collect(),
        };
        let mut world = SkinnedClothWorld::new(QUICK, rig, ball, skin, vec![layer]).unwrap();
        for _ in 0..12 {
            step(&mut world, DT, &moved(Vec3::ZERO, Vec3::ZERO));
        }
        let along = |row: usize| world.world().positions(0)[3 * row + 1];
        let way = |row: usize| (along(row + 1) - along(row)).normalize();
        let folds = (0..rows - 2).map(|row| way(row).dot(way(row + 1)));
        folds.fold(1.0, f64::min)
    };
    let [with, without] = [fading, |row| match row {
        0..=1 => SkinFollow::Fixed,
        _ => SkinFollow::Free,
    }]
    .map(sharpest);
    println!("cosine of the sharpest fold: {with} with pulls, {without} without");
    assert!(with > without + 0.2);
}
