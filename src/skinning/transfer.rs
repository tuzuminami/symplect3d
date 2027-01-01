//! Skin weights for a garment from the body beneath it.
//!
//! The method is that of Abdrashitov, Raichstat, Monsen and Hill, "Robust Skin Weights
//! Transfer via Weight Inpainting", SIGGRAPH Asia 2023 Technical Communications. Weights
//! are copied only where the body is close and faces the same way. The rest of the garment
//! is filled in smoothly from there.

use std::fmt;

use glam::{DVec3, Vec3};
use rayon::prelude::*;

use super::{normalize_row, SkinWeights};
use crate::backend::CpuRayonBackend;
use crate::bvh::TriangleBvh;
use crate::math::portable;
use crate::mesh::{face_normal, usable};

mod energy;
use energy::Energy;

/// A mesh in the shared bind pose, in metres. Normals need not have unit length.
#[derive(Clone, Copy, Debug)]
pub struct SkinSurface<'a> {
    pub positions: &'a [Vec3],
    pub normals: &'a [Vec3],
    pub triangles: &'a [[u32; 3]],
}

/// The two inputs of a transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferSide {
    Body,
    Garment,
}

/// Settings of [SkinWeights::transfer].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransferOptions {
    /// Largest distance from a matched garment vertex to the body. `None` takes 5% of the
    /// diagonal of the box around the garment.
    pub max_distance: Option<f32>,
    /// Largest angle between the normals of a matched vertex and the body, in radians.
    pub max_angle: f32,
    /// Passes that smooth the filled-in weights and those of matched vertices linked to
    /// them within the largest distance. 0 leaves all matched weights as they are. The time
    /// grows in proportion to this number, which has no upper limit.
    ///
    /// Not every vertex within the distance is reached, and which ones are depends on the
    /// order of the vertices. See step 3 of [SkinWeights::transfer].
    pub smoothing_passes: u32,
    /// How far each pass moves a weight towards the mean of its neighbors, from 0 to 1.
    pub smoothing_strength: f64,
    /// Most bones per vertex. `None` takes the largest number at any vertex of the body.
    pub max_influences: Option<usize>,
}

impl Default for TransferOptions {
    /// 5% of the diagonal, 30 degrees, 10 passes of strength 0.2 and the bone limit of the
    /// body.
    fn default() -> Self {
        Self {
            max_distance: None,
            max_angle: std::f32::consts::FRAC_PI_6,
            smoothing_passes: 10,
            smoothing_strength: 0.2,
            max_influences: None,
        }
    }
}

/// Why a transfer has no result. Indices are zero-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TransferError {
    /// The named field of [TransferOptions] is out of range.
    InvalidOption {
        field: &'static str,
    },
    /// No vertices or no triangles.
    EmptySurface {
        side: TransferSide,
    },
    NormalCount {
        side: TransferSide,
        positions: usize,
        normals: usize,
    },
    /// The body has another number of vertices than the weights.
    WeightCount {
        positions: usize,
        weights: usize,
    },
    /// A position that is not finite or beyond ±1e18, or a normal that is not finite or zero.
    InvalidVertex {
        side: TransferSide,
        vertex: usize,
    },
    IndexOutOfRange {
        side: TransferSide,
        triangle: usize,
    },
    /// A triangle with corners on one line or in one place.
    DegenerateTriangle {
        side: TransferSide,
        triangle: usize,
    },
    /// More than two garment triangles share this edge.
    NonManifoldEdge {
        vertices: [u32; 2],
    },
    /// No vertex of a connected component of the garment matches the body, so nothing
    /// determines its weights. The component holds `vertices` vertices, `vertex` first.
    UnmatchedComponent {
        vertex: usize,
        vertices: usize,
    },
    /// The triangles are too thin or too uneven to fill in weights in `f64`.
    NumericalFailure,
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "skin weight transfer error: {self:?}")
    }
}

impl std::error::Error for TransferError {}

/// The result of [SkinWeights::transfer], in the order of the garment vertices.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct TransferredWeights {
    pub weights: SkinWeights,
    /// Whether the vertex took its weights from the body. All others were filled in.
    pub matched: Vec<bool>,
}

impl SkinSurface<'_> {
    fn check(&self, side: TransferSide) -> Result<(), TransferError> {
        if self.positions.is_empty() || self.triangles.is_empty() {
            return Err(TransferError::EmptySurface { side });
        }
        if self.positions.len() != self.normals.len() {
            return Err(TransferError::NormalCount {
                side,
                positions: self.positions.len(),
                normals: self.normals.len(),
            });
        }
        let bad = |(p, n): (&Vec3, &Vec3)| !usable(*p) || !n.is_finite() || *n == Vec3::ZERO;
        if let Some(vertex) = self.positions.iter().zip(self.normals).position(bad) {
            return Err(TransferError::InvalidVertex { side, vertex });
        }
        for (triangle, face) in self.triangles.iter().enumerate() {
            let [Some(&a), Some(&b), Some(&c)] = face.map(|i| self.positions.get(i as usize))
            else {
                return Err(TransferError::IndexOutOfRange { side, triangle });
            };
            if face_normal([a, b, c]).is_none() {
                return Err(TransferError::DegenerateTriangle { side, triangle });
            }
        }
        Ok(())
    }

    fn diagonal(&self) -> f64 {
        let positions = || self.positions.iter().map(|p| p.as_dvec3());
        let low = positions().fold(DVec3::INFINITY, DVec3::min);
        let high = positions().fold(DVec3::NEG_INFINITY, DVec3::max);
        (high - low).length()
    }

    /// The vertices that share an edge with each vertex, ascending.
    fn neighbors(&self) -> Result<Vec<Vec<usize>>, TransferError> {
        let mut edges: Vec<_> = self
            .triangles
            .iter()
            .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
            .map(|[a, b]| [a.min(b), a.max(b)])
            .collect();
        edges.sort_unstable();
        if let Some(run) = edges.windows(3).find(|run| run[0] == run[2]) {
            return Err(TransferError::NonManifoldEdge { vertices: run[0] });
        }
        edges.dedup();
        let mut neighbors = vec![Vec::new(); self.positions.len()];
        for [a, b] in edges {
            neighbors[a as usize].push(b as usize);
            neighbors[b as usize].push(a as usize);
        }
        // Sorted edges list the smaller neighbors of a vertex before the larger ones.
        Ok(neighbors)
    }
}

/// The lowest matched vertex in the connected component of every vertex.
fn anchors(neighbors: &[Vec<usize>], matched: &[bool]) -> Result<Vec<usize>, TransferError> {
    let mut anchors = vec![usize::MAX; neighbors.len()];
    for vertex in 0..neighbors.len() {
        if anchors[vertex] != usize::MAX {
            continue;
        }
        let mut component = vec![vertex];
        anchors[vertex] = vertex;
        let mut next = 0;
        while let Some(&at) = component.get(next) {
            next += 1;
            for &other in &neighbors[at] {
                if anchors[other] == usize::MAX {
                    anchors[other] = vertex;
                    component.push(other);
                }
            }
        }
        let held = component.iter().copied().filter(|&i| matched[i]).min();
        let held = held.ok_or(TransferError::UnmatchedComponent {
            vertex,
            vertices: component.len(),
        })?;
        for i in component {
            anchors[i] = held;
        }
    }
    Ok(anchors)
}

/// The vertices to smooth. Each unmatched vertex in turn spreads along edges to vertices
/// that are not marked yet and nearer to it than `reach`.
fn smoothed(
    positions: &[Vec3],
    neighbors: &[Vec<usize>],
    matched: &[bool],
    reach: f64,
) -> Vec<bool> {
    let mut marked: Vec<_> = matched.iter().map(|m| !m).collect();
    for seed in (0..matched.len()).filter(|&i| !matched[i]) {
        let centre = positions[seed].as_dvec3();
        let mut open = vec![seed];
        while let Some(at) = open.pop() {
            for &other in &neighbors[at] {
                let near = || centre.distance(positions[other].as_dvec3()) < reach;
                if !marked[other] && near() {
                    marked[other] = true;
                    open.push(other);
                }
            }
        }
    }
    marked
}

/// The weights of a garment vertex before the final normalization.
struct Row {
    entries: Vec<(usize, f64)>,
    /// The body vertex that the entries belong to, if the match lies exactly on it.
    source: Option<usize>,
}

/// The weights at the nearest point of the body if the vertex matches.
fn copy_weights(
    tree: &TriangleBvh,
    body: &SkinSurface<'_>,
    weights: &SkinWeights,
    (position, normal): (Vec3, Vec3),
    max_distance: f64,
    min_cosine: f32,
) -> Option<Row> {
    let near = tree.closest_point(position)?;
    if near.distance_squared > max_distance * max_distance {
        return None;
    }
    let corners = body.triangles[near.triangle as usize].map(|i| i as usize);
    let mut facing = DVec3::ZERO;
    for (&i, w) in corners.iter().zip(near.weights) {
        facing += body.normals[i].as_dvec3().normalize() * w;
    }
    // Rounding to f32 keeps parallel normals at a cosine of 1. Normals that cancel out give
    // a cosine of 0, which says nothing about the angle.
    let facing = facing.normalize_or_zero();
    let cosine = facing.dot(normal.as_dvec3().normalize()) as f32;
    if facing == DVec3::ZERO || cosine < min_cosine {
        return None;
    }
    let mut entries: Vec<(usize, f64)> = Vec::new();
    for (&i, w) in corners.iter().zip(near.weights).filter(|(_, w)| *w > 0.0) {
        for &(bone, weight) in &weights.rows[i] {
            match entries.iter_mut().find(|(b, _)| *b == bone) {
                Some((_, sum)) => *sum += w * weight,
                None => entries.push((bone, w * weight)),
            }
        }
    }
    let corner = near.weights.iter().position(|&w| w == 1.0);
    Some(Row {
        entries,
        source: corner.map(|corner| corners[corner]),
    })
}

impl SkinWeights {
    /// Weights for a garment that lies over the body of these weights, both in bind pose.
    ///
    /// 1. A garment vertex matches if the nearest point of the body is within
    ///    `max_distance` and its interpolated normal within `max_angle`. It takes the
    ///    interpolated weights. This keeps a sleeve from taking the weights of the chest
    ///    next to it.
    /// 2. Each bone's weights at all other vertices minimize `-L + L M^-1 L`, with `L` twice
    ///    the cotangent Laplacian and `M` the Voronoi areas of the garment. The first term
    ///    does not depend on the unit of length and the second does, so use metres.
    /// 3. Smoothing covers those vertices and their surroundings. Each of them in turn
    ///    spreads along edges to vertices nearer to it than `max_distance`, but not through
    ///    vertices that an earlier one has reached. So some vertices within the distance
    ///    can be left out. Another order of the vertices can change which ones, and with
    ///    them the weights. The authors' code does the same.
    /// 4. Negative weights become zero. The largest `max_influences` remain and are
    ///    normalized, with ties as in [SkinWeights::normalize].
    ///
    /// Every connected component of the garment, linked by shared vertices, is filled in
    /// from its own matches. A component without any is an error, and so is a vertex without
    /// triangles that does not match. Merge vertices along seams, because separate copies
    /// belong to separate components or borders. The body may be open or have edges with
    /// more than two triangles. Neither mesh may have triangles without area. At equal
    /// distances the lowest triangle of the body counts, so hard edges need merged vertices
    /// with a mean normal as well.
    ///
    /// Step 2 links all unmatched neighbors of a vertex with each other. For a vertex with
    /// `n` of them, such as the centre of a large fan, that takes memory for about `n² / 2`
    /// values and time that grows with about `n³`. There is no limit, so split fans with
    /// thousands of triangles first.
    ///
    /// The result has the same bits at any thread count. An error does too.
    ///
    /// ```
    /// use symplect3d::glam::Vec3;
    /// use symplect3d::skinning::{BonePose, Skeleton, SkinSurface, SkinWeights, TransferOptions};
    ///
    /// let rig = Skeleton::new(vec![None, Some(0)], vec![BonePose::IDENTITY; 2])?;
    /// let body = [Vec3::ZERO, Vec3::X, Vec3::Y];
    /// let garment = body.map(|p| p * 0.5 + Vec3::Z * 0.01);
    /// let surface = |positions| SkinSurface {
    ///     positions,
    ///     normals: &[Vec3::Z; 3],
    ///     triangles: &[[0, 1, 2]],
    /// };
    /// let rows = vec![vec![(0, 1.0)], vec![(1, 1.0)], vec![(0, 1.0)]];
    /// let weights = SkinWeights::normalize(&rig, rows, 4)?;
    /// // Every vertex of this body has one bone, and by default the garment gets no more.
    /// let options = TransferOptions { max_influences: Some(4), ..Default::default() };
    /// let result = weights.transfer(&surface(&body), &surface(&garment), &options)?;
    /// assert_eq!(result.matched, [true; 3]);
    /// assert_eq!(result.weights.influences()[1], [(1, 0.5), (0, 0.5)]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn transfer(
        &self,
        body: &SkinSurface<'_>,
        garment: &SkinSurface<'_>,
        options: &TransferOptions,
    ) -> Result<TransferredWeights, TransferError> {
        let valid = |ok: bool, field| {
            let error = TransferError::InvalidOption { field };
            ok.then_some(()).ok_or(error)
        };
        let within = |v: f32, most: f32| (0.0..=most).contains(&v);
        valid(
            options.max_distance.is_none_or(|d| within(d, f32::MAX)),
            "max_distance",
        )?;
        valid(within(options.max_angle, std::f32::consts::PI), "max_angle")?;
        valid(
            (0.0..=1.0).contains(&options.smoothing_strength),
            "smoothing_strength",
        )?;
        valid(options.max_influences != Some(0), "max_influences")?;
        body.check(TransferSide::Body)?;
        garment.check(TransferSide::Garment)?;
        if body.positions.len() != self.rows.len() {
            return Err(TransferError::WeightCount {
                positions: body.positions.len(),
                weights: self.rows.len(),
            });
        }
        let neighbors = garment.neighbors()?;

        let most = self.rows.iter().map(Vec::len).max().unwrap_or(1);
        let most = options.max_influences.unwrap_or(most);
        let max_distance = options
            .max_distance
            .map_or_else(|| 0.05 * garment.diagonal(), f64::from);
        let min_cosine = portable::cos(options.max_angle);
        // The checks above cover everything that the tree refuses.
        let tree = TriangleBvh::new_with(&CpuRayonBackend, body.positions, body.triangles)
            .map_err(|_| TransferError::NumericalFailure)?;
        let mut rows: Vec<Option<Row>> = garment
            .positions
            .par_iter()
            .zip(garment.normals)
            .map(|(&p, &n)| copy_weights(&tree, body, self, (p, n), max_distance, min_cosine))
            .collect();
        let matched: Vec<_> = rows.iter().map(Option::is_some).collect();
        let anchors = anchors(&neighbors, &matched)?;

        if matched.contains(&false) {
            let energy = Energy::new(garment, &matched)?;
            let mut changed: Vec<_> = matched.iter().map(|m| !m).collect();
            if options.smoothing_passes > 0 && options.smoothing_strength > 0.0 {
                changed = smoothed(garment.positions, &neighbors, &matched, max_distance);
            }
            let changed: Vec<_> = (0..changed.len()).filter(|&i| changed[i]).collect();
            let entries = rows.iter().flatten().flat_map(|row| &row.entries);
            let mut bones: Vec<_> = entries.map(|e| e.0).collect();
            bones.sort_unstable();
            bones.dedup();
            // One bone per task. Within a bone the order is fixed.
            let fields: Vec<Vec<f64>> = bones
                .par_iter()
                .map(|&bone| {
                    let of_bone = |row: &Option<Row>| {
                        let mut entries = row.iter().flat_map(|row| &row.entries);
                        let entry = entries.find(|e| e.0 == bone);
                        entry.map_or(0.0, |e| e.1)
                    };
                    let mut values: Vec<f64> = rows.iter().map(of_bone).collect();
                    energy.fill(&mut values, &anchors);
                    for _ in 0..options.smoothing_passes {
                        for &i in &changed {
                            let near = &neighbors[i];
                            let sum: f64 = near.iter().map(|&j| values[j]).sum();
                            // The difference from the mean keeps constants exact.
                            let mean = sum / near.len() as f64;
                            values[i] += (mean - values[i]) * options.smoothing_strength;
                        }
                    }
                    changed.iter().map(|&i| values[i]).collect()
                })
                .collect();
            for (at, &i) in changed.iter().enumerate() {
                let entries = bones
                    .iter()
                    .zip(&fields)
                    .map(|(&bone, field)| (bone, field[at]));
                rows[i] = Some(Row {
                    entries: entries.collect(),
                    source: None,
                });
            }
        }

        let rows = rows
            .into_par_iter()
            .map(|row| {
                let row = row.ok_or(TransferError::NumericalFailure)?;
                // Normalizing twice can change the last bit. An exact copy stays exact.
                let source = row.source.map(|i| &self.rows[i]);
                if let Some(source) = source.filter(|source| source.len() <= most) {
                    return Ok(source.clone());
                }
                // The weights sum to 1 before this, so some are positive.
                let mut row = row.entries;
                if !row.iter().all(|e| e.1.is_finite()) {
                    return Err(TransferError::NumericalFailure);
                }
                row.retain(|e| e.1 > 0.0);
                if row.is_empty() {
                    return Err(TransferError::NumericalFailure);
                }
                Ok(normalize_row(row, most))
            })
            .collect::<Result<_, _>>()?;
        Ok(TransferredWeights {
            weights: SkinWeights {
                bones: self.bones,
                rows,
            },
            matched,
        })
    }
}
