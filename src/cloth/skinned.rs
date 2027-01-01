// SPDX-License-Identifier: MIT
//! Garments that follow the skeleton of the body beneath them.

use std::fmt;

use glam::Vec3;

use super::layered::Refusal;
use super::{
    BodyCollider, ClothLayer, LayeredClothConfig, LayeredClothReport, LayeredClothStep,
    LayeredClothWorld, PinTarget,
};
use crate::backend::ComputeBackend;
use crate::skinning::{BonePose, Skeleton, SkinWeights, SkinningError};

/// How often a step may be halved, which gives at most 64 parts.
const HALVINGS: u32 = 6;

/// How a vertex of a garment follows its skin weights.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkinFollow {
    /// It is pinned to the place that the bones give it. That place has to be outside the
    /// body. Otherwise the step fails, or the vertex stops before it, at a distance of
    /// [LayeredClothReport::pin_error].
    Fixed,
    /// It is cloth that is drawn to that place at this rate in 1/s, as by
    /// [LayeredClothWorld::pull]. Rates that fall off away from the fixed vertices keep the
    /// cloth from folding sharply along the border.
    Pulled(f32),
    /// It is cloth and does not use its weights. A pin of the [ClothLayer] stays where it is.
    Free,
}

/// A garment for a [SkinnedClothWorld].
#[derive(Debug, Clone)]
pub struct SkinnedLayer {
    /// The sheet. The place where it starts is its bind pose.
    pub cloth: ClothLayer,
    /// One row per vertex, for example from [SkinWeights::transfer].
    pub weights: SkinWeights,
    /// One entry per vertex.
    pub follow: Vec<SkinFollow>,
}

/// Why a [SkinnedClothWorld] was not made or did not move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SkinnedClothError {
    /// The pose does not fit the skeleton, or it moves a vertex too far away.
    Skinning(SkinningError),
    /// The reason given by the [LayeredClothWorld], or input that does not belong together.
    Cloth(&'static str),
}

impl fmt::Display for SkinnedClothError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Skinning(error) => error.fmt(f),
            Self::Cloth(reason) => write!(f, "skinned cloth error: {reason}"),
        }
    }
}

impl std::error::Error for SkinnedClothError {}

impl From<SkinningError> for SkinnedClothError {
    fn from(error: SkinningError) -> Self {
        Self::Skinning(error)
    }
}

impl From<&'static str> for SkinnedClothError {
    fn from(reason: &'static str) -> Self {
        Self::Cloth(reason)
    }
}

/// What a step of a [SkinnedClothWorld] did.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[non_exhaustive]
pub struct SkinnedClothReport {
    /// The number of shorter steps that made up this one. 1 if it was not divided.
    pub parts: u32,
    /// The sum over all parts, but the longest list of pairs and the last pin error.
    /// Attempts that failed do not count.
    pub cloth: LayeredClothReport,
}

/// Vertices in bind pose and their weights.
#[derive(Debug, Clone)]
struct Skin {
    bind: Vec<Vec3>,
    weights: SkinWeights,
}

/// A [LayeredClothWorld] whose body and garments move with a [Skeleton].
///
/// The body is the collider and takes the positions of [Skeleton::deform]. Every garment
/// vertex is fixed to its own skinned position, drawn to it or left to the cloth solver, as
/// its [SkinFollow] says. The guarantees of [LayeredClothWorld] hold: nothing crosses at any
/// time, and the bits of the result depend neither on the threads nor on the platform.
///
/// ```
/// use symplect3d::backend::CpuRayonBackend;
/// use symplect3d::cloth::{
///     BodyCollider, ClothLayer, Fabric, LayeredClothConfig, SkinFollow, SkinnedClothWorld,
///     SkinnedLayer,
/// };
/// use symplect3d::glam::{Vec2, Vec3};
/// use symplect3d::skinning::{BonePose, Skeleton, SkinWeights};
///
/// // A cloth hangs in front of a ball. Its upper edge belongs to the same bone.
/// let rig = Skeleton::new(vec![None], vec![BonePose::IDENTITY])?;
/// let ball = BodyCollider::ellipsoid(Vec3::ZERO, Vec3::splat(0.1), 8)?;
/// let place = |uv: Vec2| Vec3::new(uv.x - 0.1, 0.1 - uv.y, 0.102);
/// let cloth = ClothLayer::grid(9, 9, Vec2::splat(0.2), Fabric::COTTON, place)?;
/// let one_bone = |n| SkinWeights::normalize(&rig, vec![vec![(0, 1.0)]; n], 1);
/// let layer = SkinnedLayer {
///     weights: one_bone(81)?,
///     follow: (0..81)
///         .map(|i| match i / 9 {
///             0 => SkinFollow::Fixed,
///             row @ 1..=3 => SkinFollow::Pulled(100.0 / row as f32),
///             _ => SkinFollow::Free,
///         })
///         .collect(),
///     cloth,
/// };
/// let skin = one_bone(ball.positions().len())?;
/// let config = LayeredClothConfig::default();
/// let mut dressed = SkinnedClothWorld::new(config, rig, ball, skin, vec![layer])?;
///
/// for frame in 1..=3 {
///     let turn = BonePose { axis: Vec3::Y, radians: 0.1 * frame as f32, ..BonePose::IDENTITY };
///     dressed.step(&CpuRayonBackend::new(), 1.0 / 30.0, &[turn])?;
/// }
/// assert_eq!(dressed.world().count_body_penetrations(), 0);
/// assert!(dressed.world().layer_mesh(0, 2).is_ok());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct SkinnedClothWorld {
    world: LayeredClothWorld,
    rig: Skeleton,
    pose: Vec<BonePose>,
    body: Skin,
    layers: Vec<(Skin, Vec<SkinFollow>)>,
}

impl SkinnedClothWorld {
    /// Puts the garments on the body, at rest. The body and all layers are given in the bind
    /// pose of the skeleton, where they have to be apart like in [LayeredClothWorld::new].
    pub fn new(
        config: LayeredClothConfig,
        rig: Skeleton,
        body: BodyCollider,
        body_weights: SkinWeights,
        layers: Vec<SkinnedLayer>,
    ) -> Result<Self, SkinnedClothError> {
        let body_skin = Skin {
            bind: body.positions(),
            weights: body_weights,
        };
        let mut sheets = Vec::with_capacity(layers.len());
        let mut skins = Vec::with_capacity(layers.len());
        for SkinnedLayer {
            cloth,
            weights,
            follow,
        } in layers
        {
            if follow.len() != cloth.vertices() {
                return Err("a skinned layer needs one follow mode per vertex".into());
            }
            let bind = cloth.start();
            skins.push((Skin { bind, weights }, follow));
            sheets.push(cloth);
        }
        let fits = |s: &Skin| rig.fits(&s.weights, s.bind.len());
        if !fits(&body_skin) || !skins.iter().all(|s| fits(&s.0)) {
            return Err(
                "skin weights need one row per vertex and the bones of the skeleton".into(),
            );
        }
        let mut world = LayeredClothWorld::new(config, sheets, Some(body))?;
        for (layer, (_, follow)) in skins.iter().enumerate() {
            for (vertex, follow) in follow.iter().enumerate() {
                match *follow {
                    SkinFollow::Fixed => world.pin(layer, vertex)?,
                    SkinFollow::Pulled(rate) => world.pull(layer, vertex, rate)?,
                    SkinFollow::Free => {}
                }
            }
        }
        Ok(Self {
            pose: rig.bind_pose().to_vec(),
            world,
            rig,
            body: body_skin,
            layers: skins,
        })
    }

    /// The sheets and the body where the last step has left them.
    pub fn world(&self) -> &LayeredClothWorld {
        &self.world
    }

    /// The pose at the end of the last step. It starts as the bind pose.
    pub fn pose(&self) -> &[BonePose] {
        &self.pose
    }

    /// Moves the skeleton to `pose` within `dt` seconds, and the body and the garments with
    /// it.
    ///
    /// Vertices move in straight lines within a step, so a limb gets shorter in the middle of
    /// a wide turn. Give poses at the rate of the frames or more often.
    ///
    /// If something does not arrive, the step is made in two halves with a pose in between,
    /// each of which may be halved again, down to 1/64 or until half of it would round to 0
    /// seconds. In between, translations and the vectors `axis * radians` of the bones change
    /// evenly, so keep axis and angle continuous between frames if they come from
    /// quaternions, or a bone goes the long way round. Where the halves are depends only on
    /// the state and the input. If the shortest step fails as well, the first reason for that
    /// is returned and nothing has changed, to the last bit. Invalid input is refused at once.
    ///
    /// If `dt` is 0, the input is checked, but nothing moves and [Self::pose] stays as it is,
    /// whatever `pose` is. The report then has one part.
    pub fn step<B: ComputeBackend + ?Sized>(
        &mut self,
        backend: &B,
        dt: f32,
        pose: &[BonePose],
    ) -> Result<SkinnedClothReport, SkinnedClothError> {
        let mut world = self.world.clone();
        let mut report = SkinnedClothReport::default();
        self.advance(
            &mut world,
            backend,
            dt,
            [&self.pose, pose],
            HALVINGS,
            &mut report,
        )?;
        self.world = world;
        if dt > 0.0 {
            self.pose = pose.to_vec();
        }
        Ok(report)
    }

    /// Moves `world` from one pose to another, in halves if it has to.
    fn advance<B: ComputeBackend + ?Sized>(
        &self,
        world: &mut LayeredClothWorld,
        backend: &B,
        dt: f32,
        [from, to]: [&[BonePose]; 2],
        halvings: u32,
        report: &mut SkinnedClothReport,
    ) -> Result<(), SkinnedClothError> {
        let palette = self.rig.palette(to)?;
        let place = |s: &Skin| self.rig.deform_points(&palette, &s.weights, &s.bind);
        let body = place(&self.body)?;
        let mut pins = Vec::new();
        for (layer, (skin, follow)) in self.layers.iter().enumerate() {
            for (vertex, position) in place(skin)?.into_iter().enumerate() {
                if follow[vertex] != SkinFollow::Free {
                    pins.push(PinTarget {
                        layer,
                        vertex,
                        position,
                    });
                }
            }
        }
        let input = LayeredClothStep {
            dt,
            body: Some(&body),
            pins: &pins,
        };
        match world.attempt(backend, input) {
            Ok(part) => {
                let sum = &mut report.cloth;
                sum.iterations += part.iterations;
                sum.searches += part.searches;
                sum.pairs = sum.pairs.max(part.pairs);
                sum.truncated_moves += part.truncated_moves;
                sum.pin_error = part.pin_error;
                report.parts += 1;
                Ok(())
            }
            // A part without time would succeed without moving anything.
            Err(Refusal::Motion(_)) if halvings > 0 && 0.5 * dt > 0.0 => {
                let ends = from.iter().zip(to);
                let middle: Vec<_> = ends.map(|(a, &b)| a.halfway(b)).collect();
                for ends in [[from, &middle], [&middle, to]] {
                    self.advance(world, backend, 0.5 * dt, ends, halvings - 1, report)?;
                }
                Ok(())
            }
            Err(refusal) => Err(refusal.reason().into()),
        }
    }
}
