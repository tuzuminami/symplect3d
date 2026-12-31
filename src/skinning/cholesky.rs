//! Sparse Cholesky factorization of symmetric positive definite matrices in `f64`.
//!
//! The factorization runs on one thread in a fixed order, so its bits depend on the input
//! only. A factor solves any number of right-hand sides, on any thread.

use std::collections::BTreeMap;

use glam::DVec3;

/// The entries of a row by column. The order makes every sum over a row deterministic.
pub(super) type Row = BTreeMap<usize, f64>;

/// Parts with no more vertices than this are not divided further.
const PART: usize = 8;
/// A pivot this much smaller than its diagonal entry has lost 12 of the 16 digits of `f64`
/// in the elimination. Solutions would be mostly rounding.
const LOST: f64 = 1e-12;

/// `A = P L L^T P^T` with a permutation `P` and a lower triangular `L`.
pub(super) struct Cholesky {
    /// The caller's index of each eliminated unknown.
    order: Vec<usize>,
    diagonal: Vec<f64>,
    /// The entries of `L` below the diagonal by column, rows ascending.
    columns: Vec<Vec<(u32, f64)>>,
}

impl Cholesky {
    /// Factors the matrix with this lower triangle, diagonal included. `points` places each
    /// unknown in space, which serves only to find an order with few new entries.
    ///
    /// `None` unless the matrix is finite and safely positive definite, see [LOST].
    pub fn factor(lower: &[Row], points: &[DVec3]) -> Option<Self> {
        let n = lower.len();
        let order = dissection(lower, points);
        let mut place = vec![0; n];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new;
        }
        let mut matrix = vec![Vec::new(); n];
        for (row, entries) in lower.iter().enumerate() {
            for (&column, &value) in entries {
                let (a, b) = (place[row], place[column]);
                matrix[a.min(b)].push((a.max(b), value));
            }
        }

        // Eliminating a column joins the rows below it, first of all to the uppermost one.
        // So a column has the rows of the matrix and those of the columns that end up in it.
        let mut columns: Vec<Vec<(u32, f64)>> = Vec::with_capacity(n);
        let mut children = vec![Vec::new(); n];
        let mut seen = vec![usize::MAX; n];
        for j in 0..n {
            seen[j] = j;
            let mut rows = Vec::new();
            let below = matrix[j].iter().map(|e| e.0);
            let inherited = children[j].iter().flat_map(|&c: &usize| &columns[c]);
            for row in below.chain(inherited.map(|e| e.0 as usize)) {
                if seen[row] != j {
                    seen[row] = j;
                    rows.push((row as u32, 0.0));
                }
            }
            rows.sort_unstable_by_key(|e| e.0);
            if let Some(&(first, _)) = rows.first() {
                children[first as usize].push(j);
            }
            columns.push(rows);
        }

        let mut diagonal = vec![0.0; n];
        // The current column by row, zero elsewhere.
        let mut work = vec![0.0; n];
        // The finished columns whose next entry lies in a row, with the place of that entry.
        let mut waiting: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for j in 0..n {
            for &(row, value) in &matrix[j] {
                work[row] = value;
            }
            let entry = work[j];
            for (k, at) in std::mem::take(&mut waiting[j]) {
                let rest = &columns[k][at..];
                let factor = rest[0].1;
                for &(row, value) in rest {
                    work[row as usize] -= factor * value;
                }
                if let Some(next) = rest.get(1) {
                    waiting[next.0 as usize].push((k, at + 1));
                }
            }
            let pivot = std::mem::take(&mut work[j]);
            // Also false for NaN.
            if !(entry > 0.0 && pivot > LOST * entry && pivot.is_finite()) {
                return None;
            }
            diagonal[j] = pivot.sqrt();
            for (row, value) in &mut columns[j] {
                *value = std::mem::take(&mut work[*row as usize]) / diagonal[j];
            }
            if let Some(next) = columns[j].first() {
                waiting[next.0 as usize].push((j, 0));
            }
        }
        Some(Self {
            order,
            diagonal,
            columns,
        })
    }

    /// The solution of `A x = rhs`.
    pub fn solve(&self, rhs: &[f64]) -> Vec<f64> {
        let mut x: Vec<_> = self.order.iter().map(|&old| rhs[old]).collect();
        for (j, column) in self.columns.iter().enumerate() {
            x[j] /= self.diagonal[j];
            let value = x[j];
            for &(row, l) in column {
                x[row as usize] -= l * value;
            }
        }
        for (j, column) in self.columns.iter().enumerate().rev() {
            let mut value = x[j];
            for &(row, l) in column {
                value -= l * x[row as usize];
            }
            x[j] = value / self.diagonal[j];
        }
        let mut result = vec![0.0; x.len()];
        for (&old, value) in self.order.iter().zip(x) {
            result[old] = value;
        }
        result
    }
}

/// An elimination order that cuts the points in half along the longest side of their box,
/// takes the two halves one after the other and the unknowns that link them last. On a
/// surface this gives about `n log n` entries. Indices break ties.
fn dissection(lower: &[Row], points: &[DVec3]) -> Vec<usize> {
    let mut neighbours = vec![Vec::new(); lower.len()];
    for (row, entries) in lower.iter().enumerate() {
        for &column in entries.keys().filter(|&&column| column != row) {
            neighbours[row].push(column);
            neighbours[column].push(row);
        }
    }
    let mut order: Vec<_> = (0..lower.len()).collect();
    let mut right = vec![false; lower.len()];
    // Only `order` changes, and each part of it is a set that stays in its place.
    let mut parts = vec![(0, order.len())];
    while let Some((first, end)) = parts.pop() {
        let part = &mut order[first..end];
        if part.len() <= PART {
            part.sort_unstable();
            continue;
        }
        let mut low = DVec3::INFINITY;
        let mut high = DVec3::NEG_INFINITY;
        for &i in part.iter() {
            low = low.min(points[i]);
            high = high.max(points[i]);
        }
        let size = high - low;
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        let half = part.len() / 2;
        part.sort_unstable_by(|&a, &b| {
            let along = points[a][axis].total_cmp(&points[b][axis]);
            along.then(a.cmp(&b))
        });
        for &i in &part[half..] {
            right[i] = true;
        }
        let (links, left): (Vec<_>, Vec<_>) = part[..half]
            .iter()
            .partition(|&&i| neighbours[i].iter().any(|&j| right[j]));
        for &i in &part[half..] {
            right[i] = false;
        }
        let middle = left.len();
        let joint = end - links.len();
        part.copy_within(half.., middle);
        part[..middle].copy_from_slice(&left);
        part[joint - first..].copy_from_slice(&links);
        parts.push((first, first + middle));
        parts.push((first + middle, joint));
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid with a five-point stencil and uneven couplings.
    fn grid(side: usize, diagonal: f64) -> (Vec<Row>, Vec<DVec3>) {
        let mut lower = vec![Row::new(); side * side];
        let mut points = Vec::new();
        for (i, row) in lower.iter_mut().enumerate() {
            let (x, y) = (i % side, i / side);
            points.push(DVec3::new(x as f64, y as f64, 0.0));
            row.insert(i, diagonal);
            if x > 0 {
                row.insert(i - 1, -1.0 + 0.01 * (i % 7) as f64);
            }
            if y > 0 {
                row.insert(i - side, -1.0 + 0.01 * (i % 5) as f64);
            }
        }
        (lower, points)
    }

    fn product(lower: &[Row], x: &[f64]) -> Vec<f64> {
        let mut result = vec![0.0; x.len()];
        for (row, entries) in lower.iter().enumerate() {
            for (&column, &value) in entries {
                result[row] += value * x[column];
                if row != column {
                    result[column] += value * x[row];
                }
            }
        }
        result
    }

    #[test]
    fn one_factor_solves_many_right_hand_sides() {
        let (lower, points) = grid(24, 4.0);
        let factor = Cholesky::factor(&lower, &points).unwrap();
        for seed in 1..4 {
            let expected: Vec<_> = (0..points.len())
                .map(|i| ((i * seed * 37) % 101) as f64 - 50.0)
                .collect();
            let x = factor.solve(&product(&lower, &expected));
            for (a, e) in x.iter().zip(&expected) {
                assert!((a - e).abs() < 1e-10, "{a} instead of {e}");
            }
        }
    }

    #[test]
    fn dissection_is_a_permutation_with_few_new_entries() {
        let (lower, points) = grid(64, 4.0);
        let mut order = dissection(&lower, &points);
        assert_eq!(order, dissection(&lower, &points));
        let factor = Cholesky::factor(&lower, &points).unwrap();
        order.sort_unstable();
        assert!(order.into_iter().eq(0..points.len()));
        // The order of the rows would fill a band of 64 entries per column, 262144 in all.
        let entries: usize = factor.columns.iter().map(Vec::len).sum();
        assert!(entries < 100_000, "{entries} entries");
    }

    #[test]
    fn refuses_matrices_that_are_not_safely_positive_definite() {
        let pair = |a: f64, off: f64, b: f64| {
            let lower = [Row::from([(0, a)]), Row::from([(0, off), (1, b)])];
            Cholesky::factor(&lower, &[DVec3::ZERO, DVec3::X]).is_some()
        };
        assert!(pair(1.0, 0.5, 1.0));
        assert!(pair(1e-200, 0.5e-200, 1e-200));
        assert!(!pair(1.0, 2.0, 1.0));
        assert!(!pair(1.0, 1.0, 1.0));
        // Positive definite, but nothing accurate is left of the second pivot.
        assert!(!pair(1.0, 1.0, 1.0 + 1e-14));
        assert!(!pair(-1.0, 0.0, 1.0));
        assert!(!pair(1.0, f64::NAN, 1.0));
        assert!(!pair(1.0, 0.0, f64::INFINITY));
        let empty = Cholesky::factor(&[], &[]).unwrap();
        assert!(empty.solve(&[]).is_empty());
    }
}
