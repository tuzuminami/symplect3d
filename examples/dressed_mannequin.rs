//! Dresses a procedural mannequin in a jacket and a skirt, raises its arms and sets its legs
//! apart. Every picture shows three figures from left to right: weights copied from the
//! nearest point of the body, weights of [SkinWeights::transfer], and those same weights
//! leading the cloth of a [SkinnedClothWorld]. The first two only move with the bones, and
//! nothing would keep the body from showing through them.
//!
//! Each pose is drawn as Beauty and Clay, with the weights as colours (`weights`: orange for
//! the left limbs, blue for the right ones, grey for the trunk) and with the vertices that
//! took their weights from the body (`matched`: grey, all others orange). The numbers
//! are printed and written to `report.json`. They do not depend on RAYON_NUM_THREADS.
//!
//! ```bash
//! cargo run --release --example dressed_mannequin -- [WIDTH] [HEIGHT] [SAMPLES] [DIR]
//! ```
use std::collections::BTreeMap;
use std::error::Error;
use std::f32::consts::PI;
use std::path::PathBuf;
use std::time::Instant;

use symplect3d::backend::CpuRayonBackend;
use symplect3d::camera::Camera;
use symplect3d::cloth::{
    count_mesh_intersections, count_self_intersections, BodyCollider, ClothLayer, Fabric,
    LayeredClothConfig, SkinFollow, SkinnedClothWorld, SkinnedLayer, DENIM,
};
use symplect3d::glam::Vec3;
use symplect3d::material::{LightingRig, Material};
use symplect3d::math::portable::exp;
use symplect3d::math::{smoothstep, Ray};
use symplect3d::mesh::{MeshHit, TriangleMesh};
use symplect3d::qa::QaReport;
use symplect3d::render::{try_render_dual, RenderConfig, Scene};
use symplect3d::sdf::{op_smooth_union, Hit};
use symplect3d::skinning::{
    BonePose, Skeleton, SkinSurface, SkinWeights, TransferOptions, TransferredWeights,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// Joints of the left side in m. The figure looks along Z, so its left is at positive X.
const NAVEL: Vec3 = Vec3::new(0.0, 1.06, 0.0);
const SHOULDER: Vec3 = Vec3::new(0.165, 1.39, 0.0);
const ELBOW: Vec3 = Vec3::new(0.262, 1.13, 0.0);
const WRIST: Vec3 = Vec3::new(0.348, 0.89, 0.015);
const HIP: Vec3 = Vec3::new(0.085, 0.9, 0.0);
const KNEE: Vec3 = Vec3::new(0.095, 0.5, 0.0);
const ANKLE: Vec3 = Vec3::new(0.1, 0.1, -0.01);

// Bones. The limbs of the right side follow those of the left one.
const PELVIS: usize = 0;
const CHEST: usize = 1;
const LEFT: usize = 2;
const LIMBS: [(Vec3, usize); 4] = [
    (SHOULDER, CHEST),
    (ELBOW, LEFT),
    (HIP, PELVIS),
    (KNEE, LEFT + 2),
];

/// The skeleton without any turn in bind pose, so that bones turn about the axes of space.
fn skeleton() -> Result<Skeleton> {
    let mut joints = vec![(Vec3::Y * HIP.y, None), (NAVEL, Some(PELVIS))];
    for (side, first) in [(1.0, 0), (-1.0, LIMBS.len())] {
        joints.extend(LIMBS.map(|(joint, parent)| {
            let parent = if parent < LEFT {
                parent
            } else {
                parent + first
            };
            (mirrored(joint, side), Some(parent))
        }));
    }
    let bind = joints.iter().map(|&(joint, parent)| BonePose {
        translation: joint - parent.map_or(Vec3::ZERO, |p: usize| joints[p].0),
        ..BonePose::IDENTITY
    });
    let parents = joints.iter().map(|j| j.1).collect();
    Ok(Skeleton::new(parents, bind.collect())?)
}

fn mirrored(p: Vec3, side: f32) -> Vec3 {
    Vec3::new(p.x * side, p.y, p.z)
}

/// About the distance to an ellipsoid.
fn ellipsoid(p: Vec3, center: Vec3, radii: Vec3) -> f32 {
    let q = (p - center) / radii;
    let steep = (q / radii).length().max(1e-6);
    q.length() * (q.length() - 1.0) / steep
}

/// A limb whose radius changes evenly from one end to the other.
fn limb(p: Vec3, a: Vec3, b: Vec3, radii: [f32; 2]) -> f32 {
    let way = b - a;
    let along = ((p - a).dot(way) / way.length_squared()).clamp(0.0, 1.0);
    (p - a - way * along).length() - (radii[0] + (radii[1] - radii[0]) * along)
}

fn trunk(p: Vec3) -> f32 {
    let chest = ellipsoid(p, Vec3::new(0.0, 1.27, 0.0), Vec3::new(0.155, 0.19, 0.105));
    let waist = ellipsoid(p, Vec3::new(0.0, 1.08, 0.0), Vec3::new(0.118, 0.16, 0.088));
    let hips = ellipsoid(p, Vec3::new(0.0, 0.92, 0.0), Vec3::new(0.16, 0.125, 0.108));
    let bar = Vec3::new(0.115, 1.385, 0.0);
    let shoulders = limb(p, bar, mirrored(bar, -1.0), [0.05; 2]);
    let neck = limb(p, Vec3::Y * 1.38, Vec3::Y * 1.55, [0.055, 0.045]);
    let head = ellipsoid(
        p,
        Vec3::new(0.0, 1.64, 0.012),
        Vec3::new(0.076, 0.112, 0.092),
    );
    let lower = op_smooth_union(op_smooth_union(chest, waist, 0.09), hips, 0.09);
    let upper = op_smooth_union(shoulders, neck, 0.05);
    op_smooth_union(op_smooth_union(lower, upper, 0.07), head, 0.03)
}

/// Upper arm, forearm with hand, thigh, and shank with foot of the left side.
fn left_limbs(p: Vec3) -> [f32; 4] {
    let fingers = WRIST + (WRIST - ELBOW).normalize() * 0.13 + Vec3::Z * 0.01;
    let toes = Vec3::new(0.115, 0.045, 0.13);
    let forearm = limb(p, ELBOW, WRIST, [0.04, 0.028]);
    let hand = limb(p, WRIST, fingers, [0.03, 0.022]);
    let shank = limb(p, KNEE, ANKLE, [0.056, 0.038]);
    let foot = limb(p, ANKLE - Vec3::Y * 0.05, toes, [0.045, 0.032]);
    [
        limb(p, SHOULDER, ELBOW, [0.05, 0.041]),
        op_smooth_union(forearm, hand, 0.02),
        limb(p, HIP, KNEE, [0.083, 0.057]),
        op_smooth_union(shank, foot, 0.04),
    ]
}

/// The distance to the trunk and to the limbs of both sides, in the order of the bones.
fn parts(p: Vec3) -> (f32, [f32; 8]) {
    let [left, right] = [1.0, -1.0].map(|side| left_limbs(mirrored(p, side)));
    let limbs = std::array::from_fn(|i| if i < 4 { left[i] } else { right[i - 4] });
    (trunk(p), limbs)
}

fn body(p: Vec3) -> f32 {
    let (mut distance, limbs) = parts(p);
    for [upper, lower] in [[0, 1], [2, 3], [4, 5], [6, 7]] {
        let whole = op_smooth_union(limbs[upper], limbs[lower], 0.02);
        distance = op_smooth_union(distance, whole, 0.035);
    }
    distance
}

/// Weights of the body: the closer a part, the more its bone counts.
fn body_weights(rig: &Skeleton, points: &[Vec3]) -> Result<SkinWeights> {
    let rows = points.iter().map(|&p| {
        let (trunk, limbs) = parts(p);
        let nearest = limbs.iter().fold(trunk, |a, &b| a.min(b));
        let near = |distance: f32| (1.0 - (distance - nearest) / 0.04).max(0.0);
        let chest = smoothstep(1.0, 1.15, p.y);
        let mut row = vec![
            (PELVIS, near(trunk) * (1.0 - chest)),
            (CHEST, near(trunk) * chest),
        ];
        row.extend((0..8).map(|i| (LEFT + i, near(limbs[i]))));
        row
    });
    Ok(SkinWeights::normalize(rig, rows.collect(), 4)?)
}

/// The trunk and the sleeves of a short jacket. The trunk fits closely. The sleeves are wide and
/// hang a little towards the body from the arms in them.
fn jacket_parts(p: Vec3) -> [f32; 2] {
    let sleeve = |p: Vec3| {
        let elbow = ELBOW - Vec3::X * 0.012;
        let end = elbow + (WRIST - Vec3::X * 0.008 - elbow) * 1.4;
        let upper = limb(p, SHOULDER, elbow, [0.062, 0.066]);
        op_smooth_union(upper, limb(p, elbow, end, [0.066, 0.062]), 0.02)
    };
    let sleeves = sleeve(p).min(sleeve(mirrored(p, -1.0)));
    [trunk(p) - 0.014, sleeves]
}

fn jacket(p: Vec3) -> f32 {
    let [trunk, sleeves] = jacket_parts(p);
    op_smooth_union(trunk, sleeves, 0.03)
}

/// Positive where the jacket is open: below the hem, at the neck, beyond the cuffs and along
/// the front.
fn jacket_opening(p: Vec3) -> f32 {
    let [trunk, sleeves] = jacket_parts(p);
    let hem = (1.07 - p.y).min(sleeves - trunk);
    let neck = (0.085 - (p - Vec3::new(0.0, 1.475, 0.012)).length()).max(p.y - 1.45);
    let left = mirrored(p, p.x.signum());
    let cuff = (left - ELBOW).dot((WRIST - ELBOW).normalize()) - 0.17;
    let front = (0.007 - p.x.abs()).min(p.z);
    hem.max(neck).max(cuff).max(front)
}

/// A flared skirt.
fn skirt(p: Vec3) -> f32 {
    let hips = 0.183 - 0.05 * smoothstep(0.92, 1.05, p.y);
    let radius = hips + 0.24 * (0.92 - p.y).max(0.0);
    (p.x * p.x + 1.44 * p.z * p.z).sqrt() - radius
}

fn skirt_opening(p: Vec3) -> f32 {
    (p.y - 1.05).max(0.56 - p.y)
}

#[derive(Clone, Default)]
pub struct Shape {
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Shape {
    /// The surface where `distance` is zero, without the part where `opening` is positive.
    /// One vertex per cell of a grid that the surface crosses, joined across the crossed
    /// edges of the grid ("surface nets"), and then moved for even triangles.
    fn new(
        distance: impl Fn(Vec3) -> f32,
        opening: impl Fn(Vec3) -> f32,
        [low, high]: [Vec3; 2],
        cell: f32,
    ) -> Self {
        let counts = ((high - low) / cell)
            .to_array()
            .map(|n| n.ceil() as usize + 1);
        let at = |[x, y, z]: [usize; 3]| (z * counts[1] + y) * counts[0] + x;
        let place = |c: [usize; 3]| low + Vec3::from_array(c.map(|i| i as f32)) * cell;
        let mut grid = Vec::with_capacity(counts.iter().product());
        for z in 0..counts[2] {
            for y in 0..counts[1] {
                grid.extend((0..counts[0]).map(|x| distance(place([x, y, z]))));
            }
        }
        let mut shape = Self::default();
        let mut vertices = BTreeMap::new();
        let mut vertex = |shape: &mut Self, cell_at: [usize; 3]| {
            *vertices.entry(at(cell_at)).or_insert_with(|| {
                shape.positions.push(place(cell_at) + 0.5 * cell);
                shape.positions.len() as u32 - 1
            })
        };
        for z in 1..counts[2] - 1 {
            for y in 1..counts[1] - 1 {
                for x in 1..counts[0] - 1 {
                    let here = [x, y, z];
                    for axis in 0..3 {
                        let mut next = here;
                        next[axis] += 1;
                        let inside = grid[at(here)] < 0.0;
                        if inside == (grid[at(next)] < 0.0) {
                            continue;
                        }
                        // The four cells around this edge of the grid.
                        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                        let [a, b, c, d] = [[1, 1], [0, 1], [0, 0], [1, 0]].map(|[i, j]| {
                            let mut cell_at = here;
                            cell_at[u] -= i;
                            cell_at[v] -= j;
                            vertex(&mut shape, cell_at)
                        });
                        let [b, d] = if inside { [b, d] } else { [d, b] };
                        shape.triangles.extend([[a, b, c], [a, c, d]]);
                    }
                }
            }
        }
        for p in &mut shape.positions {
            *p = onto(*p, &distance);
        }
        shape.cut(&opening);
        shape.even_out(&distance, &opening);
        shape
    }

    /// Edges with their triangles.
    fn edges(&self) -> BTreeMap<[u32; 2], Vec<usize>> {
        let mut edges = BTreeMap::<_, Vec<_>>::new();
        for (t, &[a, b, c]) in self.triangles.iter().enumerate() {
            for [a, b] in [[a, b], [b, c], [c, a]] {
                edges.entry([a.min(b), a.max(b)]).or_default().push(t);
            }
        }
        edges
    }

    fn cut(&mut self, opening: impl Fn(Vec3) -> f32) {
        let positions = std::mem::take(&mut self.positions);
        self.triangles.retain(|t| {
            let sum: Vec3 = t.iter().map(|&i| positions[i as usize]).sum();
            opening(sum / 3.0) < 0.0
        });
        // A triangle with two free edges would be flat once its corners lie on the border.
        loop {
            let mut free = vec![0; self.triangles.len()];
            for around in self.edges().values().filter(|t| t.len() == 1) {
                free[around[0]] += 1;
            }
            let count = self.triangles.len();
            let mut free = free.iter();
            self.triangles
                .retain(|_| free.next().is_some_and(|&n| n < 2));
            if self.triangles.len() == count {
                break;
            }
        }
        let mut names = vec![None; positions.len()];
        for i in self.triangles.iter_mut().flatten() {
            let old = *i as usize;
            *i = *names[old].get_or_insert_with(|| {
                self.positions.push(positions[old]);
                self.positions.len() as u32 - 1
            });
        }
    }

    /// Moves each vertex towards the mean of its neighbours, on the surface and the border.
    fn even_out(&mut self, distance: impl Fn(Vec3) -> f32, opening: impl Fn(Vec3) -> f32) {
        let mut around = vec![Vec::new(); self.positions.len()];
        let mut border = vec![Vec::new(); self.positions.len()];
        for ([a, b], triangles) in self.edges() {
            for (from, to) in [(a, b), (b, a)] {
                around[from as usize].push(to);
                if triangles.len() == 1 {
                    border[from as usize].push(to);
                }
            }
        }
        for _ in 0..20 {
            let old = self.positions.clone();
            for (i, p) in self.positions.iter_mut().enumerate() {
                let on_border = !border[i].is_empty();
                let near = if on_border { &border[i] } else { &around[i] };
                let sum: Vec3 = near.iter().map(|&j| old[j as usize]).sum();
                *p = onto(p.lerp(sum / near.len() as f32, 0.5), &distance);
                for _ in 0..if on_border { 4 } else { 0 } {
                    *p = onto(onto(*p, &opening), &distance);
                }
            }
        }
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

    /// Largest length of an edge after a deformation, as a multiple of its first length.
    fn stretch(&self, moved: &[Vec3]) -> f32 {
        let edges = self.edges();
        let ratio = |&[a, b]: &[u32; 2]| {
            let length = |p: &[Vec3]| p[a as usize].distance(p[b as usize]);
            length(moved) / length(&self.positions)
        };
        edges.keys().map(ratio).fold(0.0, f32::max)
    }
}

/// A point near `p` where `distance` is zero.
fn onto(mut p: Vec3, distance: &impl Fn(Vec3) -> f32) -> Vec3 {
    const STEP: f32 = 1e-3;
    for _ in 0..4 {
        let slope =
            Vec3::from_array([Vec3::X, Vec3::Y, Vec3::Z].map(|axis| {
                (distance(p + axis * STEP) - distance(p - axis * STEP)) / (2.0 * STEP)
            }));
        p -= slope * (distance(p) / slope.length_squared().max(1e-6));
    }
    p
}

pub const STEPS: u32 = 50;
/// The pose is reached after this many steps, and then the cloth comes to rest.
const MOVING: u32 = 30;

pub struct Garment {
    pub name: &'static str,
    pub shape: Shape,
    fabric: Fabric,
    color: Vec3,
    /// How each vertex follows the bones in the cloth solver.
    follow: Vec<SkinFollow>,
    /// Weights of the nearest point of the body, whatever its distance and normal.
    pub copied: TransferredWeights,
    pub transferred: TransferredWeights,
}

/// Fixed up to the edge that holds the garment. The pull halves with every 2 cm from there.
fn follow(from_edge: f32) -> SkinFollow {
    let rate = 160.0 * exp(-34.0 * from_edge);
    if from_edge <= 0.0 {
        SkinFollow::Fixed
    } else if rate > 10.0 {
        SkinFollow::Pulled(rate)
    } else {
        SkinFollow::Free
    }
}

fn surface<'a>(shape: &'a Shape, normals: &'a [Vec3]) -> SkinSurface<'a> {
    SkinSurface {
        positions: &shape.positions,
        normals,
        triangles: &shape.triangles,
    }
}

pub struct Mannequin {
    rig: Skeleton,
    pub body: Shape,
    weights: SkinWeights,
    pub garments: [Garment; 2],
}

impl Mannequin {
    pub fn new() -> Result<Self> {
        let rig = skeleton()?;
        let bounds = [Vec3::new(-0.5, -0.05, -0.2), Vec3::new(0.5, 1.82, 0.24)];
        let body = Shape::new(body, |_| -1.0, bounds, 0.018);
        let weights = body_weights(&rig, &body.positions)?;
        let normals = body.normals();
        let skin = surface(&body, &normals);
        let transfer = |shape: &Shape| -> Result<_> {
            let normals = shape.normals();
            let cloth = surface(shape, &normals);
            let nearest = TransferOptions {
                max_distance: Some(f32::MAX),
                max_angle: PI,
                ..Default::default()
            };
            Ok([
                weights.transfer(&skin, &cloth, &nearest)?,
                weights.transfer(&skin, &cloth, &TransferOptions::default())?,
            ])
        };

        let bounds = [Vec3::new(-0.34, 0.5, -0.3), Vec3::new(0.34, 1.12, 0.3)];
        let shape = Shape::new(skirt, skirt_opening, bounds, 0.018);
        let [copied, transferred] = transfer(&shape)?;
        let from_waist = |p: &Vec3| follow(1.03 - p.y);
        let skirt = Garment {
            name: "skirt",
            follow: shape.positions.iter().map(from_waist).collect(),
            shape,
            fabric: Fabric::COTTON,
            color: Vec3::new(0.06, 0.11, 0.19),
            copied,
            transferred,
        };

        let bounds = [Vec3::new(-0.5, 0.8, -0.2), Vec3::new(0.5, 1.52, 0.2)];
        let shape = Shape::new(jacket, jacket_opening, bounds, 0.016);
        let [copied, transferred] = transfer(&shape)?;
        let from_neck = |p: &Vec3| follow(p.distance(Vec3::Y * 1.42) - 0.1);
        let jacket = Garment {
            name: "jacket",
            follow: shape.positions.iter().map(from_neck).collect(),
            shape,
            fabric: DENIM,
            color: Vec3::new(0.50, 0.27, 0.10),
            copied,
            transferred,
        };
        Ok(Self {
            rig,
            body,
            weights,
            garments: [skirt, jacket],
        })
    }

    fn deform(&self, shape: &Shape, weights: &SkinWeights, pose: &[BonePose]) -> Result<Vec<Vec3>> {
        let normals = shape.normals();
        let deformed = self.rig.deform(pose, weights, &shape.positions, &normals)?;
        Ok(deformed.positions)
    }

    /// The figure in the cloth solver after it has taken a pose, and the largest pin error.
    fn dressed(&self, pose: Pose, steps: u32) -> Result<(SkinnedClothWorld, f32)> {
        let layer = |g: &Garment| -> Result<SkinnedLayer> {
            let at = &g.shape.positions;
            Ok(SkinnedLayer {
                cloth: ClothLayer::from_mesh(at, at, g.shape.triangles.clone(), g.fabric)?,
                weights: g.transferred.weights.clone(),
                follow: g.follow.clone(),
            })
        };
        let layers = self.garments.iter().map(layer).collect::<Result<_>>()?;
        let body = BodyCollider::new(&self.body.positions, self.body.triangles.clone())?;
        let config = LayeredClothConfig {
            substeps: 4,
            iterations: 10,
            ..Default::default()
        };
        let (rig, weights) = (self.rig.clone(), self.weights.clone());
        let mut world = SkinnedClothWorld::new(config, rig, body, weights, layers)?;
        let mut pin_error = 0.0_f32;
        for step in 1..=steps {
            let amount = smoothstep(0.0, MOVING as f32, step as f32);
            let pose = pose.at(&self.rig, amount);
            let report = world.step(&CpuRayonBackend::new(), 1.0 / 60.0, &pose)?;
            pin_error = pin_error.max(report.cloth.pin_error);
        }
        Ok((world, pin_error))
    }
}

#[derive(Clone, Copy)]
pub enum Pose {
    ArmsRaised,
    LegsApart,
}

impl Pose {
    fn name(self) -> &'static str {
        match self {
            Self::ArmsRaised => "arms_raised",
            Self::LegsApart => "legs_apart",
        }
    }

    /// The way from the bind pose, 0, to the whole pose, 1. All limbs turn about one axis,
    /// so the angles of the bones change evenly.
    fn at(self, rig: &Skeleton, amount: f32) -> Vec<BonePose> {
        // Upper arm, forearm, thigh and shank.
        let turns = match self {
            Self::ArmsRaised => [1.5, 0.15, 0.0, 0.0],
            Self::LegsApart => [0.45, 0.0, 0.42, -0.06],
        };
        let mut pose = rig.bind_pose().to_vec();
        for (i, turn) in turns.into_iter().enumerate() {
            pose[LEFT + i].radians = turn * amount;
            pose[LEFT + LIMBS.len() + i].radians = -turn * amount;
        }
        pose
    }
}

/// What the colours of a picture mean.
#[derive(Clone, Copy)]
pub enum Paint {
    Fabric,
    Weights,
    Matched,
}

const GREY: Vec3 = Vec3::new(0.40, 0.38, 0.34);
const ORANGE: Vec3 = Vec3::new(0.54, 0.095, 0.014);
const BLUE: Vec3 = Vec3::new(0.025, 0.147, 0.381);

/// Orange for the left limbs, blue for the right ones and grey for the trunk.
fn weight_colors(weights: &SkinWeights) -> Vec<Vec3> {
    let color = |bone: usize| match bone {
        PELVIS | CHEST => GREY,
        _ if bone < LEFT + LIMBS.len() => ORANGE,
        _ => BLUE,
    };
    let rows = weights.influences().iter();
    rows.map(|row| row.iter().map(|&(bone, w)| color(bone) * w as f32).sum())
        .collect()
}

/// A mesh with one colour per vertex.
pub struct Part {
    mesh: TriangleMesh,
    colors: Vec<Vec3>,
}

const FLOOR: u16 = u16::MAX;
const SPACING: f32 = 1.7;

/// Figures on a floor. The surface number of a hit is the index of its part.
pub struct Stage {
    parts: Vec<Part>,
    aspect: f32,
    lighting: LightingRig,
}

impl Stage {
    /// The part of a hit and the place in its mesh.
    fn part(&self, ray: &Ray, hit: &Hit) -> Option<(&Part, MeshHit)> {
        const BACK: f32 = 1e-3;
        let part = self.parts.get(usize::from(hit.surface_id))?;
        let short = Ray::new(hit.position - ray.dir * BACK, ray.dir);
        Some((part, part.mesh.intersect(&short, 2.0 * BACK)?))
    }

    /// Pairs of triangles that cross in a figure as it is drawn: a garment with the body, with
    /// itself or with the other garment. Counts from the left, starting at 0.
    pub fn crossings(&self, figure: usize) -> Result<usize> {
        let mesh = |i: usize| {
            let mesh = &self.parts[3 * figure + i].mesh;
            (mesh.positions(), mesh.triangles())
        };
        let [body, skirt, jacket] = [mesh(0), mesh(1), mesh(2)];
        Ok(count_mesh_intersections(skirt, body)?
            + count_mesh_intersections(jacket, body)?
            + count_mesh_intersections(skirt, jacket)?
            + count_self_intersections(skirt.0, skirt.1)?
            + count_self_intersections(jacket.0, jacket.1)?)
    }
}

impl Scene for Stage {
    fn name(&self) -> &'static str {
        "dressed_mannequin"
    }

    fn description(&self) -> &'static str {
        "garments that follow the skeleton of a mannequin"
    }

    fn camera(&self, _: f32) -> Camera {
        let height = (3.1 * SPACING / self.aspect).max(1.95);
        let target = Vec3::Y * 0.9;
        // The tangent of half of 20 degrees.
        let away = 0.5 * height / 0.176_327;
        let position = target + Vec3::new(0.0, 0.14, 0.99) * away;
        Camera::look_at(position, target, Vec3::Y, 20.0)
    }

    fn trace_primary(&self, ray: &Ray, _: f32) -> Option<Hit> {
        let t = -ray.origin.y / ray.dir.y;
        let mut nearest = (ray.dir.y < 0.0).then(|| Hit {
            t,
            position: ray.at(t),
            normal: Vec3::Y,
            surface_id: FLOOR,
        });
        for part in &self.parts {
            let limit = nearest.map_or(f32::INFINITY, |hit| hit.t);
            if let Some(found) = part.mesh.intersect(ray, limit) {
                let mut hit = found.hit;
                // Both sides of a garment are seen.
                if found.geometric_normal.dot(ray.dir) > 0.0 {
                    hit.normal = -hit.normal;
                }
                nearest = Some(hit);
            }
        }
        nearest
    }

    fn shade_beauty(&self, ray: &Ray, hit: Option<&Hit>, time: f32) -> Vec3 {
        self.shade_pair(ray, hit, time).0
    }

    fn shade_clay(&self, ray: &Ray, hit: Option<&Hit>, time: f32) -> f32 {
        self.shade_pair(ray, hit, time).1
    }

    fn shade_pair(&self, ray: &Ray, hit: Option<&Hit>, _: f32) -> (Vec3, f32) {
        let light = &self.lighting;
        let Some(hit) = hit else {
            return (light.sample_sky(ray.dir), 0.55);
        };
        let mut albedo = Vec3::splat(0.42);
        let mut start = hit.position + hit.normal * 1e-3;
        if let Some((part, found)) = self.part(ray, hit) {
            let corners = part.mesh.triangles()[found.triangle_id as usize];
            let [a, b, c] = corners.map(|i| part.colors[i as usize]);
            let (u, v) = (found.bary.x, found.bary.y);
            albedo = a * (1.0 - u - v) + b * u + c * v;
            start = part.mesh.shadow_origin(&found, light.sun_dir);
        }
        let mut shadow = 0.0;
        if hit.normal.dot(light.sun_dir) > 0.0 {
            let to_sun = Ray::new(start, light.sun_dir);
            if !self.parts.iter().any(|p| p.mesh.occluded(&to_sun, 10.0)) {
                shadow = 1.0;
            }
        }
        let material = Material::matte(albedo, 0.8);
        (
            light.shade_beauty(&material, hit.normal, -ray.dir, shadow, 1.0),
            light.shade_clay(hit.normal, -ray.dir, shadow, 1.0),
        )
    }
}

/// A figure in a pose: its body and then its garments.
pub struct Figure<'a> {
    weights: [&'a TransferredWeights; 2],
    positions: [Vec<Vec3>; 3],
}

/// The three figures of a pose, and what the cloth solver says about the last one.
pub struct Take<'a> {
    pose: Pose,
    figures: [Figure<'a>; 3],
    /// Largest stretch of the skirt and the jacket of each figure.
    pub stretch: [[f32; 2]; 3],
    /// Pairs of triangles that cross in each figure as it is drawn.
    pub crossings: [usize; 3],
    pub pin_error: f32,
    state_hash: u64,
}

impl<'a> Take<'a> {
    /// The cloth solver makes the first `steps` steps on the way into the pose.
    pub fn new(mannequin: &'a Mannequin, pose: Pose, steps: u32) -> Result<Self> {
        let end = pose.at(&mannequin.rig, 1.0);
        let body = mannequin.deform(&mannequin.body, &mannequin.weights, &end)?;
        let [skirt, jacket] = &mannequin.garments;
        let skinned = |weights: [&'a TransferredWeights; 2]| -> Result<_> {
            let [a, b] = weights.map(|w| &w.weights);
            Ok(Figure {
                weights,
                positions: [
                    body.clone(),
                    mannequin.deform(&skirt.shape, a, &end)?,
                    mannequin.deform(&jacket.shape, b, &end)?,
                ],
            })
        };
        let transferred = [&skirt.transferred, &jacket.transferred];
        let (dressed, pin_error) = mannequin.dressed(pose, steps)?;
        let world = dressed.world();
        // The body that the solver kept the cloth away from.
        let solved = world.body().ok_or("the cloth has no body")?.positions();
        let cloth = |layer| world.positions(layer).iter().map(|p| p.as_vec3()).collect();
        let figures = [
            skinned([&skirt.copied, &jacket.copied])?,
            skinned(transferred)?,
            Figure {
                weights: transferred,
                positions: [solved, cloth(0), cloth(1)],
            },
        ];
        let mut take = Self {
            pose,
            stretch: figures.each_ref().map(|f| {
                [
                    skirt.shape.stretch(&f.positions[1]),
                    jacket.shape.stretch(&f.positions[2]),
                ]
            }),
            figures,
            crossings: [0; 3],
            pin_error,
            state_hash: world.state_hash(),
        };
        let stage = take.stage(mannequin, Paint::Fabric, 1.0)?;
        for (figure, count) in take.crossings.iter_mut().enumerate() {
            *count = stage.crossings(figure)?;
        }
        Ok(take)
    }

    pub fn stage(&self, mannequin: &Mannequin, paint: Paint, aspect: f32) -> Result<Stage> {
        let mut parts = Vec::new();
        for (i, figure) in self.figures.iter().enumerate() {
            let sole = figure.positions[0].iter().fold(f32::MAX, |y, p| y.min(p.y));
            let place = Vec3::new((i as f32 - 1.0) * SPACING, -sole, 0.0);
            let mut add = |shape: &Shape, moved: &[Vec3], colors| -> Result<()> {
                let positions = moved.iter().map(|&p| p + place).collect();
                let id = parts.len() as u16;
                let mesh = TriangleMesh::new(positions, shape.triangles.clone(), id)?;
                parts.push(Part {
                    mesh: mesh.with_smooth_normals(),
                    colors,
                });
                Ok(())
            };
            let [body, garments @ ..] = &figure.positions;
            let colors = match paint {
                Paint::Weights => weight_colors(&mannequin.weights),
                Paint::Fabric | Paint::Matched => vec![Vec3::splat(0.5); body.len()],
            };
            add(&mannequin.body, body, colors)?;
            for ((garment, moved), result) in
                mannequin.garments.iter().zip(garments).zip(figure.weights)
            {
                let mask = |&matched| if matched { GREY } else { ORANGE };
                let colors = match paint {
                    Paint::Fabric => vec![garment.color; moved.len()],
                    Paint::Weights => weight_colors(&result.weights),
                    Paint::Matched => result.matched.iter().map(mask).collect(),
                };
                add(&garment.shape, moved, colors)?;
            }
        }
        Ok(Stage {
            parts,
            aspect,
            lighting: LightingRig {
                sun_dir: Vec3::new(-0.42, 0.75, 0.52).normalize(),
                sun_color: Vec3::new(2.7, 2.5, 2.2),
                sky_zenith: Vec3::new(0.35, 0.42, 0.55),
                sky_horizon: Vec3::new(0.62, 0.66, 0.72),
                ground_bounce: Vec3::new(0.30, 0.27, 0.24),
                fog_density: 0.0,
            },
        })
    }

    fn json(&self) -> String {
        let [copied, transferred, cloth] = self.stretch.map(|s| format!("{s:?}"));
        format!(
            "\"{}\": {{\n    \"largest_stretch_skirt_jacket\": {{\"copied\": {copied}, \
             \"transferred\": {transferred}, \"cloth\": {cloth}}},\n    \
             \"crossings\": {{\"copied\": {}, \"transferred\": {}, \"cloth\": {}}},\n    \
             \"pin_error\": {:?}, \"state_hash\": \"{:016x}\"\n  }}",
            self.pose.name(),
            self.crossings[0],
            self.crossings[1],
            self.crossings[2],
            self.pin_error,
            self.state_hash
        )
    }
}

/// Over the vertices of the sleeves: the mean weight of the trunk, and the number of vertices
/// that follow the trunk more than the arm.
pub fn trunk_on_sleeves(jacket: &Garment, weights: &SkinWeights) -> (f64, usize) {
    let rows = jacket.shape.positions.iter().zip(weights.influences());
    let of_trunk: Vec<f64> = rows
        .filter(|(&p, _)| {
            let [trunk, sleeves] = jacket_parts(p);
            sleeves < trunk
        })
        .map(|(_, row)| row.iter().filter(|e| e.0 < LEFT).map(|e| e.1).sum())
        .collect();
    let mean = of_trunk.iter().sum::<f64>() / of_trunk.len() as f64;
    (mean, of_trunk.iter().filter(|&&w| w > 0.5).count())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() > 4 {
        return Err("usage: dressed_mannequin [WIDTH] [HEIGHT] [SAMPLES] [DIR]".into());
    }
    let number = |i: usize, default: u32| args.get(i).map_or(Ok(default), |v| v.parse());
    let (width, height, samples) = (number(0, 1280)?, number(1, 480)?, number(2, 4)?);
    let dir = PathBuf::from(args.get(3).map_or("out/dressed_mannequin", String::as_str));
    let cfg = RenderConfig {
        width,
        height,
        frame: 0,
        fps: 30,
        samples,
    };

    let start = Instant::now();
    let mannequin = Mannequin::new()?;
    for garment in &mannequin.garments {
        println!(
            "{}: {} vertices, {} of them take their weights from the body",
            garment.name,
            garment.shape.positions.len(),
            garment.transferred.matched.iter().filter(|&&m| m).count()
        );
    }
    let jacket = &mannequin.garments[1];
    let on_sleeves = [&jacket.copied, &jacket.transferred]
        .map(|result| trunk_on_sleeves(jacket, &result.weights));
    // The poses do not depend on each other.
    let takes = std::thread::scope(|scope| {
        [Pose::ArmsRaised, Pose::LegsApart]
            .map(|pose| {
                let mannequin = &mannequin;
                let take = move || Take::new(mannequin, pose, STEPS).map_err(|e| e.to_string());
                scope.spawn(take)
            })
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|_| Err("a pose failed".into()))
            })
    });
    let takes = takes
        .into_iter()
        .collect::<std::result::Result<Vec<_>, _>>()?;
    println!("dressed in {:.1} s", start.elapsed().as_secs_f64());

    let report = format!(
        "{{\n  \"mean_trunk_weight_on_sleeves\": {{\"copied\": {:.4}, \"transferred\": {:.4}}},\n  \
         \"sleeve_vertices_led_by_trunk\": {{\"copied\": {}, \"transferred\": {}}},\n  {}\n}}\n",
        on_sleeves[0].0,
        on_sleeves[1].0,
        on_sleeves[0].1,
        on_sleeves[1].1,
        takes
            .iter()
            .map(Take::json)
            .collect::<Vec<_>>()
            .join(",\n  ")
    );
    print!("{report}");
    let mut passed = takes.iter().all(|take| take.crossings[2] == 0);
    for take in &takes {
        for (paint, name) in [
            (Paint::Fabric, ""),
            (Paint::Weights, "_weights"),
            (Paint::Matched, "_matched"),
        ] {
            let stage = take.stage(&mannequin, paint, width as f32 / height as f32)?;
            let pair = try_render_dual(&stage, &CpuRayonBackend::new(), cfg)?;
            let qa = QaReport::evaluate(stage.name(), cfg.frame, &pair);
            println!("{}{name}: {}", take.pose.name(), qa.to_json());
            passed &= qa.pass;
            std::fs::create_dir_all(&dir)?;
            let file = |kind: &str| dir.join(format!("{}{name}{kind}", take.pose.name()));
            pair.beauty.save_png(file("_beauty.png"))?;
            pair.clay.save_png(file("_clay.png"))?;
            qa.save_json(file("_qa.json"))?;
        }
    }
    std::fs::write(dir.join("report.json"), report)?;
    if passed {
        Ok(())
    } else {
        Err("QA failed, or the cloth crosses something".into())
    }
}
