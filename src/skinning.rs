//! Rigid bone hierarchies, linear blend skinning and weight transfer on the CPU.
//!
//! Bind and animated poses are complete parent-local transforms in the same
//! bone order. Always deform the original model-space positions and normals.
//! [SkinWeights::transfer] gives a garment the weights of the body beneath it.
//!
//! ```
//! use symplect3d::glam::Vec3;
//! use symplect3d::mesh::TriangleMesh;
//! use symplect3d::skinning::{BonePose, Skeleton, SkinWeights};
//!
//! let rig = Skeleton::new(vec![None], vec![BonePose::IDENTITY])?;
//! let weights = SkinWeights::normalize(&rig, vec![vec![(0, 1.0)]; 3], 1)?;
//! let pose = [BonePose { radians: 0.5, ..BonePose::IDENTITY }];
//! let frame = rig.deform(&pose, &weights, &[Vec3::ZERO, Vec3::X, Vec3::Y], &[Vec3::Z; 3])?;
//! let mesh = TriangleMesh::new(frame.positions, vec![[0, 1, 2]], 1)?
//!     .with_normals(frame.normals)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::math::portable;
use glam::{DAffine3, DMat3, DVec3, Vec3};
use rayon::prelude::*;
use std::fmt;

mod cholesky;
mod transfer;
pub use transfer::{SkinSurface, TransferError, TransferOptions, TransferSide, TransferredWeights};

/// Invalid input or an unrepresentable result. Indices are zero-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SkinningError {
    EmptySkeleton,
    ParentOutOfRange {
        bone: usize,
        parent: usize,
    },
    Cycle {
        bone: usize,
    },
    PoseCount {
        expected: usize,
        actual: usize,
    },
    InvalidTransform {
        bone: usize,
    },
    ZeroInfluenceLimit,
    BoneOutOfRange {
        vertex: usize,
        bone: usize,
    },
    DuplicateBone {
        vertex: usize,
        bone: usize,
    },
    InvalidWeight {
        vertex: usize,
        bone: usize,
    },
    ZeroWeightSum {
        vertex: usize,
    },
    SkeletonSizeMismatch,
    VertexCount {
        positions: usize,
        normals: usize,
        weights: usize,
    },
    InvalidVertex {
        vertex: usize,
    },
}

impl fmt::Display for SkinningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "skinning error: {self:?}")
    }
}

impl std::error::Error for SkinningError {}

/// Rotate about a nonzero axis, then translate into the parent's frame.
/// At a root the parent's frame is model space. Scale and shear are excluded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BonePose {
    pub axis: Vec3,
    pub radians: f32,
    pub translation: Vec3,
}

impl BonePose {
    /// No rotation or translation.
    pub const IDENTITY: Self = Self {
        axis: Vec3::Z,
        radians: 0.0,
        translation: Vec3::ZERO,
    };

    /// Half of the way to another pose. The vector `axis * radians` moves in a straight line,
    /// so a turn about one axis goes through all of its angles, however large.
    pub(crate) fn halfway(self, to: Self) -> Self {
        if self == to {
            return self;
        }
        let turn = |p: Self| p.axis.as_dvec3().normalize() * f64::from(p.radians);
        let sum = turn(self) + turn(to);
        let middle = 0.5 * (self.translation.as_dvec3() + to.translation.as_dvec3());
        Self {
            axis: sum.try_normalize().unwrap_or(DVec3::Z).as_vec3(),
            radians: (0.5 * sum.length()) as f32,
            translation: middle.as_vec3(),
        }
    }

    fn matrix(self, bone: usize) -> Result<DAffine3, SkinningError> {
        let Self {
            axis,
            radians,
            translation,
        } = self;
        if !axis.is_finite()
            || axis == Vec3::ZERO
            || !radians.is_finite()
            || !translation.is_finite()
        {
            return Err(SkinningError::InvalidTransform { bone });
        }
        // Normalize in f64 so even the largest and smallest finite f32 axes work.
        // Restore unit length after rounding sine and cosine to f32.
        let axis = axis.as_dvec3().normalize();
        let s = f64::from(portable::sin(radians));
        let c = f64::from(portable::cos(radians));
        let length = (s * s + c * c).sqrt();
        let (s, c) = (s / length, c / length);
        let rotate = |v: DVec3| v * c + axis.cross(v) * s + axis * (axis.dot(v) * (1.0 - c));
        let rotation = DMat3::from_cols(rotate(DVec3::X), rotate(DVec3::Y), rotate(DVec3::Z));
        Ok(DAffine3::from_mat3_translation(
            rotation,
            translation.as_dvec3(),
        ))
    }
}

/// A forest with stable bone indices and cached model-to-bone bind matrices.
#[derive(Clone, Debug)]
pub struct Skeleton {
    parents: Vec<Option<usize>>,
    order: Vec<usize>,
    bind: Vec<BonePose>,
    inverse_bind: Vec<DAffine3>,
}

impl Skeleton {
    /// Each parent can occur before or after its children. Roots have no parent.
    pub fn new(parents: Vec<Option<usize>>, bind: Vec<BonePose>) -> Result<Self, SkinningError> {
        if parents.is_empty() {
            return Err(SkinningError::EmptySkeleton);
        }
        // Walk each chain iteratively, then emit it from the root down.
        // A node visited but not yet emitted lies on this very chain.
        let mut visited = vec![false; parents.len()];
        let mut emitted = vec![false; parents.len()];
        let mut order = Vec::with_capacity(parents.len());
        let mut chain = Vec::new();
        for start in 0..parents.len() {
            let mut next = Some(start);
            while let Some(bone) = next {
                if emitted[bone] {
                    break;
                }
                if visited[bone] {
                    return Err(SkinningError::Cycle { bone });
                }
                visited[bone] = true;
                chain.push(bone);
                next = parents[bone];
                if let Some(parent) = next {
                    if parent >= parents.len() {
                        return Err(SkinningError::ParentOutOfRange { bone, parent });
                    }
                }
            }
            while let Some(bone) = chain.pop() {
                emitted[bone] = true;
                order.push(bone);
            }
        }
        let mut rig = Self {
            parents,
            order,
            bind,
            inverse_bind: Vec::new(),
        };
        rig.inverse_bind = rig
            .forward_kinematics(&rig.bind)?
            .into_iter()
            .map(|m| m.inverse())
            .collect();
        Ok(rig)
    }

    /// Local bind transforms in bone order.
    pub fn bind_pose(&self) -> &[BonePose] {
        &self.bind
    }

    /// Model-to-bone transforms in bone order at bind time.
    pub fn inverse_bind(&self) -> &[DAffine3] {
        &self.inverse_bind
    }

    /// Return bone-to-model transforms in the original index order.
    pub fn forward_kinematics(&self, pose: &[BonePose]) -> Result<Vec<DAffine3>, SkinningError> {
        if pose.len() != self.parents.len() {
            return Err(SkinningError::PoseCount {
                expected: self.parents.len(),
                actual: pose.len(),
            });
        }
        let mut world = vec![DAffine3::IDENTITY; pose.len()];
        for &bone in &self.order {
            let local = pose[bone].matrix(bone)?;
            world[bone] = match self.parents[bone] {
                Some(parent) => world[parent] * local,
                None => local,
            };
        }
        Ok(world)
    }

    /// Blend posed bone transforms times inverse binds at each vertex.
    /// Normals receive the weighted rotations followed by normalization.
    /// Reject non-finite data, zero or cancelling normals and output coordinates
    /// outside the mesh range of ±1e18. Mesh construction still checks triangle area.
    /// On multiple vertex errors report the lowest index regardless of scheduling.
    pub fn deform(
        &self,
        pose: &[BonePose],
        weights: &SkinWeights,
        positions: &[Vec3],
        normals: &[Vec3],
    ) -> Result<DeformedVertices, SkinningError> {
        if self.parents.len() != weights.bones {
            return Err(SkinningError::SkeletonSizeMismatch);
        }
        if positions.len() != weights.rows.len() || positions.len() != normals.len() {
            return Err(SkinningError::VertexCount {
                positions: positions.len(),
                normals: normals.len(),
                weights: weights.rows.len(),
            });
        }
        let palette = self.palette(pose)?;
        let (positions, normals): (Vec<Vec3>, Vec<Vec3>) = weights
            .rows
            .par_iter()
            .enumerate()
            .map(|(i, row)| {
                let n = blend(row, |bone| {
                    palette[bone].transform_vector3(normals[i].as_dvec3())
                });
                let p = blend_point(&palette, row, positions[i]);
                (p, n.normalize_or_zero().as_vec3())
            })
            .unzip();
        if let Some(vertex) = positions
            .iter()
            .zip(&normals)
            .position(|(p, n)| !crate::mesh::usable(*p) || !n.is_finite() || *n == Vec3::ZERO)
        {
            return Err(SkinningError::InvalidVertex { vertex });
        }
        Ok(DeformedVertices { positions, normals })
    }

    /// The same positions as from [Self::deform], without normals. One row of weights
    /// belongs to every point.
    pub(crate) fn deform_points(
        &self,
        palette: &[DAffine3],
        weights: &SkinWeights,
        points: &[Vec3],
    ) -> Result<Vec<Vec3>, SkinningError> {
        let rows = weights.rows.par_iter().zip(points);
        let points: Vec<Vec3> = rows.map(|(row, &p)| blend_point(palette, row, p)).collect();
        match points.iter().position(|&p| !crate::mesh::usable(p)) {
            Some(vertex) => Err(SkinningError::InvalidVertex { vertex }),
            None => Ok(points),
        }
    }

    /// Whether these weights belong to a skeleton of this size and to this many vertices.
    pub(crate) fn fits(&self, weights: &SkinWeights, vertices: usize) -> bool {
        self.parents.len() == weights.bones && weights.rows.len() == vertices
    }

    /// The transform from bind to posed space of every bone.
    pub(crate) fn palette(&self, pose: &[BonePose]) -> Result<Vec<DAffine3>, SkinningError> {
        let mut palette = self.forward_kinematics(pose)?;
        for &bone in &self.order {
            // An unchanged local transform cancels its own inverse exactly.
            // Reuse the parent's deformation to avoid subtracting large pivots.
            palette[bone] = if pose[bone] == self.bind[bone] {
                self.parents[bone].map_or(DAffine3::IDENTITY, |parent| palette[parent])
            } else {
                palette[bone] * self.inverse_bind[bone]
            };
        }
        Ok(palette)
    }
}

/// The weighted sum over the bones of a vertex.
fn blend(row: &[(usize, f64)], of_bone: impl Fn(usize) -> DVec3) -> DVec3 {
    row.iter()
        .fold(DVec3::ZERO, |sum, &(bone, w)| sum + of_bone(bone) * w)
}

fn blend_point(palette: &[DAffine3], row: &[(usize, f64)], p: Vec3) -> Vec3 {
    blend(row, |bone| palette[bone].transform_point3(p.as_dvec3())).as_vec3()
}

/// Keep the largest `max_influences` of some positive weights and divide by their sum.
fn normalize_row(mut row: Vec<(usize, f64)>, max_influences: usize) -> Vec<(usize, f64)> {
    row.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    row.truncate(max_influences);
    // Accumulate small contributions first. Put the rounding residual
    // on the largest weight so tiny positive influences are preserved.
    row.reverse();
    let sum: f64 = row.iter().map(|&(_, w)| w).sum();
    let mut result = Vec::with_capacity(row.len());
    let mut partial = 0.0;
    for &(bone, w) in &row[..row.len() - 1] {
        let weight = w / sum;
        partial += weight;
        result.push((bone, weight));
    }
    result.push((row[row.len() - 1].0, 1.0 - partial));
    result
}

/// One normalized, sparse influence list per vertex.
#[derive(Clone, Debug)]
pub struct SkinWeights {
    bones: usize,
    rows: Vec<Vec<(usize, f64)>>,
}

impl SkinWeights {
    /// Validate every (bone, weight) before pruning. Each bone may appear once
    /// per vertex. Drop zeros and keep the largest `max_influences` positive
    /// weights, preferring smaller bone indices at ties. Normalize after pruning.
    pub fn normalize(
        rig: &Skeleton,
        rows: Vec<Vec<(usize, f32)>>,
        max_influences: usize,
    ) -> Result<Self, SkinningError> {
        if max_influences == 0 {
            return Err(SkinningError::ZeroInfluenceLimit);
        }
        let bones = rig.parents.len();
        let mut seen = vec![None; bones];
        let mut normalized = Vec::with_capacity(rows.len());
        for (vertex, mut row) in rows.into_iter().enumerate() {
            for &(bone, weight) in &row {
                if bone >= bones {
                    return Err(SkinningError::BoneOutOfRange { vertex, bone });
                }
                if seen[bone] == Some(vertex) {
                    return Err(SkinningError::DuplicateBone { vertex, bone });
                }
                seen[bone] = Some(vertex);
                if !weight.is_finite() || weight < 0.0 {
                    return Err(SkinningError::InvalidWeight { vertex, bone });
                }
            }
            row.retain(|&(_, weight)| weight > 0.0);
            if row.is_empty() {
                return Err(SkinningError::ZeroWeightSum { vertex });
            }
            let row = row.into_iter().map(|(b, w)| (b, f64::from(w))).collect();
            normalized.push(normalize_row(row, max_influences));
        }
        Ok(Self {
            bones,
            rows: normalized,
        })
    }

    /// Retained (bone, weight) pairs in the order used for blending, smallest
    /// first. Summing each row in that order gives 1.0.
    pub fn influences(&self) -> &[Vec<(usize, f64)>] {
        &self.rows
    }
}

/// Model-space buffers for [crate::mesh::TriangleMesh::new] and
/// [crate::mesh::TriangleMesh::with_normals]. Reuse the original indices.
#[derive(Clone, Debug)]
pub struct DeformedVertices {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halfway_divides_the_turn_and_the_way() {
        let pose = |axis, radians, x: f32| BonePose {
            axis,
            radians,
            translation: Vec3::X * x,
        };
        let close = |a: BonePose, b: BonePose| {
            assert!(a.axis.distance(b.axis) < 1e-6, "{a:?}");
            assert!((a.radians - b.radians).abs() < 1e-6, "{a:?}");
            assert_eq!(a.translation, b.translation);
        };
        let y = Vec3::Y;
        // More than half a turn does not take the short way round.
        close(
            pose(y, 0.0, 1.0).halfway(pose(y, 5.0, 3.0)),
            pose(y, 2.5, 2.0),
        );
        // The length of an axis does not matter, and neither does its sign.
        close(
            pose(y * 9.0, 1.0, 0.0).halfway(pose(-y, -2.0, 0.0)),
            pose(y, 1.5, 0.0),
        );
        let diagonal = Vec3::new(1.0, 1.0, 0.0).normalize();
        let half = 0.5 * 2.0_f32.sqrt();
        close(
            pose(Vec3::X, 1.0, 0.0).halfway(pose(y, 1.0, 0.0)),
            pose(diagonal, half, 0.0),
        );
        // Turns that cancel out leave a valid pose without a turn.
        let still = pose(y, 1.0, 0.0).halfway(pose(y, -1.0, 0.0));
        assert_eq!((still.axis, still.radians), (Vec3::Z, 0.0));
        // A bone that does not move keeps its bits.
        let odd = pose(Vec3::new(0.3, -0.7, 0.1), 0.123, 0.1);
        assert_eq!(odd.halfway(odd), odd);
    }
}
