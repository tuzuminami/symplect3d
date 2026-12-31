//! The point of a triangle mesh nearest to a given point.

use glam::{DVec3, Vec3};

use super::{TriangleBvh, LEAF, STACK, UNUSED};
use crate::cloth::point_triangle;

/// Where a mesh is nearest to a point, from [TriangleBvh::closest_point].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosestPoint {
    pub triangle: u32,
    /// Weights of the three corners, from 0 to 1 with a sum of 1 up to rounding.
    pub weights: [f64; 3],
    pub distance_squared: f64,
}

/// The squared distance from `p` to a box. Every operation is monotonic even after rounding,
/// so a box inside another one never gets a smaller result.
#[inline]
fn box_distance(p: DVec3, min: [f32; 3], max: [f32; 3]) -> f64 {
    let along = |axis: usize| {
        let below = f64::from(min[axis]) - p[axis];
        let above = p[axis] - f64::from(max[axis]);
        let outside = if below > above { below } else { above };
        if outside > 0.0 {
            outside * outside
        } else {
            0.0
        }
    };
    along(0) + along(1) + along(2)
}

impl TriangleBvh {
    /// The point of the mesh nearest to `p`, computed in `f64`. Equal distances resolve to
    /// the lower triangle index. The result has the same bits as a loop over all triangles.
    /// `None` without triangles or if `p` is not finite.
    ///
    /// Triangles without area count as their edges.
    ///
    /// ```
    /// use symplect3d::bvh::TriangleBvh;
    /// use symplect3d::glam::Vec3;
    ///
    /// let tree = TriangleBvh::new(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[[0, 1, 2]])?;
    /// let near = tree.closest_point(Vec3::new(0.25, 0.5, -2.0)).unwrap();
    /// assert_eq!((near.triangle, near.distance_squared), (0, 4.0));
    /// assert_eq!(near.weights, [0.25, 0.25, 0.5]);
    /// # Ok::<(), std::io::Error>(())
    /// ```
    pub fn closest_point(&self, p: Vec3) -> Option<ClosestPoint> {
        if self.nodes.is_empty() || !p.is_finite() {
            return None;
        }
        let p = p.as_dvec3();
        let mut best: Option<ClosestPoint> = None;
        let mut limit = f64::INFINITY;
        let mut stack = [(0_u32, 0.0_f64); STACK];
        let mut depth = 1;
        while depth > 0 {
            depth -= 1;
            let (link, near) = stack[depth];
            // At the same distance there may still be a lower index.
            if near > limit {
                continue;
            }
            if link & LEAF == 0 {
                let node = &self.nodes[link as usize];
                let bottom = depth;
                for lane in 0..4 {
                    if node.links[lane] == UNUSED {
                        continue;
                    }
                    let side = |planes: &[glam::Vec4; 3]| planes.map(|v| v[lane]);
                    let near = box_distance(p, side(&node.min), side(&node.max));
                    if near > limit {
                        continue;
                    }
                    // Keep the nearest on top.
                    let mut at = depth;
                    while at > bottom && stack[at - 1].1 < near {
                        stack[at] = stack[at - 1];
                        at -= 1;
                    }
                    stack[at] = (node.links[lane], near);
                    depth += 1;
                }
                continue;
            }
            let block = &self.blocks[(link & !LEAF) as usize];
            for (lane, &triangle) in block.indices.iter().enumerate() {
                let corners = block.corners.map(|c| c.map(|v| v[lane]));
                let low = |axis: usize| corners.iter().fold(f32::INFINITY, |m, c| m.min(c[axis]));
                let high = |axis: usize| {
                    corners
                        .iter()
                        .fold(f32::NEG_INFINITY, |m, c| m.max(c[axis]))
                };
                let [a, b, c] = corners.map(|c| Vec3::from_array(c).as_dvec3() - p);
                let [_, u, v, w] = point_triangle([DVec3::ZERO, a, b, c]);
                // Adding zero turns -0.0 into 0.0.
                let weights = [u, v, w].map(|weight| 0.0 - weight);
                let [u, v, w] = weights;
                // Rounding could put the point nearer than the box of its triangle. Then the
                // result would depend on the boxes that the walk skips.
                let bound = box_distance(p, [0, 1, 2].map(low), [0, 1, 2].map(high));
                let distance_squared = (a * u + b * v + c * w).length_squared().max(bound);
                let better = best.is_none_or(|best| {
                    distance_squared < best.distance_squared
                        || (distance_squared == best.distance_squared && triangle < best.triangle)
                });
                if better {
                    limit = distance_squared;
                    best = Some(ClosestPoint {
                        triangle,
                        weights,
                        distance_squared,
                    });
                }
            }
        }
        best
    }
}
