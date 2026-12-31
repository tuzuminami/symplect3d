//! The inpainting energy of a triangle mesh, with some of its vertices held.

use glam::DVec3;

use super::{SkinSurface, TransferError};
use crate::skinning::cholesky::{Cholesky, Row};

/// Twice the cotangent Laplacian, with a negative diagonal, and the mixed Voronoi area of
/// each vertex. A triangle with a right or obtuse corner gives half of its area to that
/// corner and a quarter to each of the others.
fn operators(mesh: &SkinSurface<'_>) -> (Vec<Row>, Vec<f64>) {
    let mut laplacian = vec![Row::new(); mesh.positions.len()];
    let mut mass = vec![0.0; mesh.positions.len()];
    for face in mesh.triangles {
        let ids = face.map(|i| i as usize);
        let p = ids.map(|i| mesh.positions[i].as_dvec3());
        let double_area = (p[1] - p[0]).cross(p[2] - p[0]).length();
        let cotangent = [0, 1, 2].map(|i| {
            let (a, b) = (p[(i + 1) % 3] - p[i], p[(i + 2) % 3] - p[i]);
            a.dot(b) / double_area
        });
        let wide = cotangent.iter().position(|&c| c <= 0.0);
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            // The weight of an edge is the cotangent of the corner across from it.
            for (a, b) in [(ids[j], ids[k]), (ids[k], ids[j])] {
                *laplacian[a].entry(b).or_default() += cotangent[i];
                *laplacian[a].entry(a).or_default() -= cotangent[i];
            }
            mass[ids[i]] += match wide {
                Some(corner) if corner == i => double_area / 4.0,
                Some(_) => double_area / 8.0,
                None => {
                    let (to_j, to_k) = (p[j] - p[i], p[k] - p[i]);
                    (to_j.length_squared() * cotangent[k] + to_k.length_squared() * cotangent[j])
                        / 8.0
                }
            };
        }
    }
    (laplacian, mass)
}

/// `Q = -L + L M^-1 L` for the free vertices, factored once for all bones.
pub(super) struct Energy {
    free: Vec<usize>,
    /// For each free vertex the negated entries of `Q` in the columns of held vertices.
    held: Vec<Row>,
    factor: Cholesky,
}

impl Energy {
    /// Every connected component of the mesh needs a held vertex.
    pub fn new(mesh: &SkinSurface<'_>, is_held: &[bool]) -> Result<Self, TransferError> {
        let free: Vec<_> = (0..is_held.len()).filter(|&i| !is_held[i]).collect();
        let mut place = vec![0; is_held.len()];
        for (new, &old) in free.iter().enumerate() {
            place[old] = new;
        }
        let (laplacian, mass) = operators(mesh);
        let mut lower = vec![Row::new(); free.len()];
        let mut held = vec![Row::new(); free.len()];
        for (row, &i) in free.iter().enumerate() {
            let mut add = |j: usize, value: f64| {
                if is_held[j] {
                    *held[row].entry(j).or_default() -= value;
                } else if j <= i {
                    *lower[row].entry(place[j]).or_default() += value;
                }
            };
            for (&k, &to_k) in &laplacian[i] {
                add(k, -to_k);
                // The product runs over held vertices too.
                for (&j, &from_k) in &laplacian[k] {
                    add(j, to_k / mass[k] * from_k);
                }
            }
        }
        let points: Vec<DVec3> = free.iter().map(|&i| mesh.positions[i].as_dvec3()).collect();
        let factor = Cholesky::factor(&lower, &points).ok_or(TransferError::NumericalFailure)?;
        Ok(Self { free, held, factor })
    }

    /// Replaces the values of the free vertices by those of least energy. `anchors` gives a
    /// held vertex in the component of every vertex.
    pub fn fill(&self, values: &mut [f64], anchors: &[usize]) {
        // A constant has no energy. Solving for the differences from the anchor keeps
        // constants exact.
        let row_sum = |(&i, row): (&usize, &Row)| {
            let base = values[anchors[i]];
            row.iter().map(|(&j, &q)| q * (values[j] - base)).sum()
        };
        let rhs: Vec<f64> = self.free.iter().zip(&self.held).map(row_sum).collect();
        for (&i, x) in self.free.iter().zip(self.factor.solve(&rhs)) {
            values[i] = values[anchors[i]] + x;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn both(positions: &[Vec3], triangles: &[[u32; 3]]) -> (Vec<Row>, Vec<f64>) {
        operators(&SkinSurface {
            positions,
            normals: &[],
            triangles,
        })
    }

    #[test]
    fn operators_match_values_by_hand() {
        // A right isosceles triangle: cotangents 0, 1 and 1, area 1/2.
        let (l, m) = both(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[[0, 1, 2]]);
        assert_eq!(l[0], Row::from([(0, -2.0), (1, 1.0), (2, 1.0)]));
        assert_eq!(l[1], Row::from([(0, 1.0), (1, -1.0), (2, 0.0)]));
        assert_eq!(m, [0.25, 0.125, 0.125]);

        // Acute: sides 2, sqrt 5 and sqrt 5, cotangents 1/2, 1/2 and 3/4, area 2.
        let acute = [Vec3::ZERO, Vec3::X * 2.0, Vec3::new(1.0, 2.0, 0.0)];
        let (l, m) = both(&acute, &[[0, 1, 2]]);
        assert_eq!(l[0], Row::from([(0, -1.25), (1, 0.75), (2, 0.5)]));
        assert_eq!(l[2], Row::from([(0, 0.5), (1, 0.5), (2, -1.0)]));
        assert_eq!(m, [0.6875, 0.6875, 0.625]);

        // Obtuse at the last corner, area 1.
        let obtuse = [Vec3::ZERO, Vec3::X * 4.0, Vec3::new(2.0, 0.5, 0.0)];
        let (l, m) = both(&obtuse, &[[0, 1, 2]]);
        assert_eq!(l[0][&1], -1.875);
        assert_eq!(m, [0.25, 0.25, 0.5]);
    }
}
