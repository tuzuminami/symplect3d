use std::f32::consts::{FRAC_PI_3, PI};

use rayon::ThreadPoolBuilder;
use symplect3d::glam::Vec3;
use symplect3d::math::portable::{cos, sin};
use symplect3d::skinning::{
    BonePose, Skeleton, SkinSurface, SkinWeights, TransferError as Error, TransferOptions,
    TransferSide, TransferredWeights,
};

/// A surface over a grid of points.
#[derive(Clone, Default)]
struct Sheet {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

impl Sheet {
    /// `place` maps the unit square to the surface. The diagonals of the cells alternate.
    fn new(columns: usize, rows: usize, place: impl Fn(f32, f32) -> Vec3) -> Self {
        let mut sheet = Sheet::default();
        for j in 0..=rows {
            for i in 0..=columns {
                let (x, y) = (i as f32 / columns as f32, j as f32 / rows as f32);
                sheet.positions.push(place(x, y));
                let e = 1.0 / 256.0;
                let along = place(x + e, y) - place(x - e, y);
                let across = place(x, y + e) - place(x, y - e);
                sheet.normals.push(along.cross(across).normalize());
            }
        }
        for j in 0..rows {
            for i in 0..columns {
                let a = (j * (columns + 1) + i) as u32;
                let (b, c) = (a + 1, a + columns as u32 + 1);
                let d = c + 1;
                sheet.triangles.extend(if (i + j) % 2 == 0 {
                    [[a, b, d], [a, d, c]]
                } else {
                    [[a, b, c], [b, d, c]]
                });
            }
        }
        sheet
    }

    fn flat(cells: usize, height: f32) -> Self {
        Sheet::new(cells, cells, |x, y| Vec3::new(x, y, height))
    }

    fn add(&mut self, other: &Sheet) {
        let first = self.positions.len() as u32;
        self.positions.extend(&other.positions);
        self.normals.extend(&other.normals);
        let moved = other.triangles.iter().map(|t| t.map(|i| i + first));
        self.triangles.extend(moved);
    }

    fn view(&self) -> SkinSurface<'_> {
        SkinSurface {
            positions: &self.positions,
            normals: &self.normals,
            triangles: &self.triangles,
        }
    }
}

fn weights(bones: usize, rows: Vec<Vec<(usize, f32)>>) -> SkinWeights {
    let rig = Skeleton::new(vec![None; bones], vec![BonePose::IDENTITY; bones]).unwrap();
    SkinWeights::normalize(&rig, rows, bones).unwrap()
}

/// One bone for each corner of the unit square, with bilinear weights.
fn four_corners(body: &Sheet) -> SkinWeights {
    let row = |p: &Vec3| {
        vec![
            (0, (1.0 - p.x) * (1.0 - p.y)),
            (1, p.x * (1.0 - p.y)),
            (2, (1.0 - p.x) * p.y),
            (3, p.x * p.y),
        ]
    };
    weights(4, body.positions.iter().map(row).collect())
}

fn weight(weights: &SkinWeights, vertex: usize, bone: usize) -> f64 {
    let row = &weights.influences()[vertex];
    row.iter().find(|e| e.0 == bone).map_or(0.0, |e| e.1)
}

const PLAIN: TransferOptions = TransferOptions {
    max_distance: None,
    max_angle: std::f32::consts::FRAC_PI_6,
    smoothing_passes: 0,
    smoothing_strength: 0.2,
    max_influences: None,
};

fn assert_valid(result: &TransferredWeights, most: usize) {
    for row in result.weights.influences() {
        assert!((1..=most).contains(&row.len()), "{row:?}");
        assert!(row.iter().all(|e| e.1.is_finite() && e.1 > 0.0), "{row:?}");
        assert_eq!(row.iter().map(|e| e.1).sum::<f64>(), 1.0, "{row:?}");
    }
}

/// A bent body and a garment over it whose middle is too far away to match.
fn raised(scale: usize) -> (Sheet, Sheet) {
    let body = Sheet::new(6 * scale, 5 * scale, |x, y| Vec3::new(x, y, 0.2 * x * x));
    let garment = Sheet::new(8 * scale, 7 * scale, |x, y| {
        let (a, b) = (4.0 * x * (1.0 - x), 4.0 * y * (1.0 - y));
        let at = 0.05 + 0.9 * x;
        let z = 0.2 * at * at + 0.01 + 0.3 * a * a * b * b;
        Vec3::new(at, 0.05 + 0.9 * y, z)
    });
    (body, garment)
}

#[test]
fn the_same_mesh_returns_the_same_weights() {
    let mut body = Sheet::new(12, 9, |x, y| Vec3::new(x, y, 0.3 * x * y));
    for (i, n) in body.normals.iter_mut().enumerate() {
        *n *= 0.5 + (i % 5) as f32;
    }
    // Among these are rows that change in the last bit if they are normalized again.
    let row = |i: usize| (0..1 + i % 8).map(move |b| (b, [1.0, 0.3, 2.0, 0.1][(i / 8 + b) % 4]));
    let mut rows: Vec<Vec<_>> = (0..body.positions.len())
        .map(|i| row(i).collect())
        .collect();
    rows[4] = (0..5).map(|b| (b, 1.0)).collect();
    let weights = weights(8, rows);
    for (max_distance, max_angle) in [(None, PLAIN.max_angle), (Some(0.0), 0.001)] {
        let options = TransferOptions {
            max_distance,
            max_angle,
            ..Default::default()
        };
        let result = weights
            .transfer(&body.view(), &body.view(), &options)
            .unwrap();
        assert!(result.matched.iter().all(|&m| m));
        assert_eq!(result.weights.influences(), weights.influences());
    }
}

#[test]
fn constant_weights_stay_constant() {
    let (body, garment) = raised(2);
    let count = body.positions.len();
    for row in [vec![(1, 1.0)], vec![(0, 0.2), (1, 0.3), (2, 0.5)]] {
        let weights = weights(3, vec![row; count]);
        let result = weights
            .transfer(&body.view(), &garment.view(), &Default::default())
            .unwrap();
        assert!(result.matched.contains(&false) && result.matched.contains(&true));
        assert_valid(&result, 3);
        for vertex in 0..garment.positions.len() {
            for bone in 0..3 {
                let (actual, expected) = (
                    weight(&result.weights, vertex, bone),
                    weight(&weights, 0, bone),
                );
                assert!((actual - expected).abs() < 1e-14, "{actual} at {vertex}");
            }
        }
    }
}

#[test]
fn matches_end_at_the_distance_and_at_the_angle() {
    let unmatched = |vertices| Error::UnmatchedComponent {
        vertex: 0,
        vertices,
    };
    let mut body = Sheet::flat(2, 0.0);
    let weights = four_corners(&body);
    let mut matched = |height: f32, tilt: f32, options: TransferOptions| {
        // A garment of 3 by 4 has a diagonal of 5, and 5% of it is 0.25.
        let mut garment = Sheet::new(3, 4, |x, y| Vec3::new(3.0 * x, 4.0 * y, 0.0));
        garment
            .normals
            .fill(Vec3::new(sin(tilt), 0.0, cos(tilt)) * 3.0);
        body.positions = Sheet::new(2, 2, |x, y| Vec3::new(4.0 * x, 4.0 * y, -height)).positions;
        match weights.transfer(&body.view(), &garment.view(), &options) {
            Ok(result) => {
                assert!(result.matched.iter().all(|&m| m));
                true
            }
            Err(error) => {
                assert_eq!(error, unmatched(20));
                false
            }
        }
    };
    assert!(matched(0.25, 0.0, PLAIN));
    assert!(!matched(0.250_001, 0.0, PLAIN));
    let near = TransferOptions {
        max_distance: Some(0.1),
        ..PLAIN
    };
    assert!(matched(0.1, 0.0, near));
    assert!(!matched(0.100_001, 0.0, near));
    let degree = PI / 180.0;
    assert!(matched(0.0, 29.99 * degree, PLAIN));
    assert!(!matched(0.0, 30.01 * degree, PLAIN));
    let wide = TransferOptions {
        max_angle: 2.0 * FRAC_PI_3,
        ..PLAIN
    };
    assert!(matched(0.0, 119.9 * degree, wide));
    assert!(!matched(0.0, 120.1 * degree, wide));
}

#[test]
fn normals_that_cancel_out_do_not_match() {
    let mut body = Sheet::flat(1, 0.0);
    let weights = four_corners(&body);
    // The diagonal of the only cell runs from vertex 0 to vertex 3.
    body.normals[3] = -Vec3::Z;
    let garment = Sheet {
        positions: [(0.5, 0.5), (0.1, 0.1), (0.2, 0.1)]
            .map(|(x, y)| Vec3::new(x, y, 0.0))
            .to_vec(),
        normals: vec![Vec3::Z; 3],
        triangles: vec![[0, 1, 2]],
    };
    let any_angle = TransferOptions {
        max_angle: PI,
        ..PLAIN
    };
    let result = weights
        .transfer(&body.view(), &garment.view(), &any_angle)
        .unwrap();
    assert_eq!(result.matched, [false, true, true]);
}

#[test]
fn the_length_of_the_body_normals_does_not_matter() {
    // In the middle of the diagonal, normals of 0 and 50 degrees make 25. A longer second
    // one must not turn that towards 50, past the limit of 30 degrees.
    let mut body = Sheet::flat(1, 0.0);
    let weights = four_corners(&body);
    let tilt = 50.0 * PI / 180.0;
    let garment = Sheet {
        positions: [(0.5, 0.5), (0.1, 0.1), (0.2, 0.1)]
            .map(|(x, y)| Vec3::new(x, y, 0.0))
            .to_vec(),
        normals: vec![Vec3::Z; 3],
        triangles: vec![[0, 1, 2]],
    };
    for length in [1.0, 100.0] {
        body.normals[3] = Vec3::new(sin(tilt), 0.0, cos(tilt)) * length;
        let result = weights
            .transfer(&body.view(), &garment.view(), &PLAIN)
            .unwrap();
        assert_eq!(result.matched, [true; 3], "length {length}");
    }
}

#[test]
fn copies_of_body_vertices_obey_a_smaller_limit() {
    let body = Sheet::flat(3, 0.0);
    let weights = four_corners(&body);
    assert!(weights.influences().iter().any(|row| row.len() == 4));
    let options = TransferOptions {
        max_influences: Some(2),
        ..PLAIN
    };
    let result = weights
        .transfer(&body.view(), &body.view(), &options)
        .unwrap();
    assert_valid(&result, 2);
}

/// A chest and an arm that hangs beside it, joined by the armpit, and a loose sleeve that
/// hangs closer to the chest than to the arm.
fn armpit() -> (Sheet, SkinWeights, Sheet) {
    // Lengths along the curve go up the chest, around the armpit and down the arm.
    let curve = |t: f32, left: f32, right: f32, cuff: f32| {
        let radius = 0.5 * (right - left);
        if t < 0.4 {
            Vec3::new(left, t / 0.4, 0.0)
        } else if t <= 0.6 {
            let angle = PI * (0.6 - t) / 0.2;
            Vec3::new(
                left + radius + radius * cos(angle),
                1.0 + radius * sin(angle),
                0.0,
            )
        } else {
            let down = (t - 0.6) / 0.4;
            let flare = ((down - 0.5) / 0.3).clamp(0.0, 1.0);
            Vec3::new(right + (cuff - right) * flare, 1.0 - down, 0.0)
        }
    };
    let sheet = |left, right, cuff| {
        Sheet::new(6, 60, |z, t| {
            curve(t, left, right, cuff) + Vec3::Z * (0.3 * z)
        })
    };
    let body = sheet(0.0, 0.2, 0.2);
    let garment = sheet(0.02, 0.06, 0.18);
    let row = |i: usize| {
        let arm = (((i / 7) as f32 / 60.0 - 0.4) / 0.2).clamp(0.0, 1.0);
        vec![(0, 1.0 - arm), (1, arm)]
    };
    let rows = (0..body.positions.len()).map(row).collect();
    (body, weights(2, rows), garment)
}

#[test]
fn a_sleeve_beside_the_chest_takes_less_of_its_weight_than_a_nearest_copy() {
    let (body, weights, garment) = armpit();
    let nearest = TransferOptions {
        max_distance: Some(f32::MAX),
        max_angle: PI,
        ..PLAIN
    };
    // Rows 37 to 60 of the grid hang down from the armpit.
    let sleeve = 37 * 7..61 * 7;
    let chest = |options: &TransferOptions| {
        let result = weights
            .transfer(&body.view(), &garment.view(), options)
            .unwrap();
        assert_valid(&result, 2);
        let sum: f64 = sleeve.clone().map(|i| weight(&result.weights, i, 0)).sum();
        (sum / sleeve.len() as f64, result)
    };
    let (copied, all) = chest(&nearest);
    assert!(all.matched.iter().all(|&m| m));
    let (filled, result) = chest(&TransferOptions::default());
    println!("mean chest weight on the sleeve: nearest copy {copied:.4}, transfer {filled:.4}");
    assert!(copied > 0.5, "{copied}");
    assert!(filled < 0.7 * copied, "{filled} against {copied}");
    // The chest and the cuff match, the hanging part between them does not.
    let row = |j: usize| &result.matched[7 * j..7 * j + 7];
    assert!(row(10).iter().all(|&m| m) && row(60).iter().all(|&m| m));
    assert!(row(45).iter().all(|&m| !m));
    // From the armpit to the cuff the weight of the chest falls.
    let middle = |j: usize| weight(&result.weights, 7 * j + 3, 0);
    assert!((36..54).all(|j| middle(j + 1) < middle(j)));
}

#[test]
fn few_influences_leave_positive_weights_that_sum_to_one() {
    let (body, garment) = raised(3);
    let weights = four_corners(&body);
    for max_influences in [Some(1), Some(2), Some(3), None] {
        let options = TransferOptions {
            max_influences,
            ..Default::default()
        };
        let result = weights
            .transfer(&body.view(), &garment.view(), &options)
            .unwrap();
        let most = max_influences.unwrap_or(4);
        assert_valid(&result, most);
        let rows = result.weights.influences();
        assert!(rows.iter().any(|row| row.len() == most));
    }
    // Interpolation between vertices of one bone each needs three, and the body has one.
    let single = |i: usize| vec![(i % 4, 1.0)];
    let weights = self::weights(4, (0..body.positions.len()).map(single).collect());
    let result = weights
        .transfer(&body.view(), &garment.view(), &Default::default())
        .unwrap();
    assert_valid(&result, 1);
}

#[test]
fn weights_below_zero_are_removed() {
    // The weight falls to zero in front of a wide gap. A smooth curve goes on below zero.
    let ends = [0.0, 0.1, 0.2, 0.3, 0.7, 0.8, 0.9, 1.0];
    let mut body = Sheet::new(7, 1, |x, y| Vec3::new(x, y, 0.0));
    for (i, p) in body.positions.iter_mut().enumerate() {
        p.x = ends[i % 8];
    }
    body.triangles.retain(|t| {
        let gap = |i: u32| (i % 8) < 4;
        gap(t[0]) == gap(t[1]) && gap(t[1]) == gap(t[2])
    });
    let row = |i: usize| match i % 8 {
        column @ 0..=3 => vec![(0, 0.3 - ends[column]), (1, 0.7 + ends[column])],
        _ => vec![(1, 1.0)],
    };
    let weights = weights(2, (0..16).map(row).collect());
    let garment = Sheet::flat(20, 0.0);
    let options = TransferOptions {
        max_distance: Some(0.01),
        ..PLAIN
    };
    let result = weights
        .transfer(&body.view(), &garment.view(), &options)
        .unwrap();
    assert_valid(&result, 2);
    // Column 8 lies in the gap, behind the edge at 0.3.
    let beyond = 10 * 21 + 8;
    assert!(!result.matched[beyond]);
    assert_eq!(result.weights.influences()[beyond], [(1, 1.0)]);
}

#[test]
fn smoothing_reaches_neighbors_within_the_distance_only() {
    // A strip of three rows whose middle columns have no body beneath them.
    let garment = Sheet::new(20, 2, |x, y| Vec3::new(2.0 * x, 0.2 * y, 0.0));
    let mut body = garment.clone();
    let x = |i: usize| garment.positions[i].x;
    let covered = |i: u32| !(0.85..1.15).contains(&x(i as usize));
    body.triangles.retain(|t| t.iter().all(|&i| covered(i)));
    let row = |i: usize| {
        let bone = usize::from(x(i) > 0.45) + usize::from(x(i) > 1.55);
        vec![(bone, 1.0)]
    };
    let weights = weights(3, (0..body.positions.len()).map(row).collect());
    let run = |passes, strength| {
        let options = TransferOptions {
            max_distance: Some(0.05),
            smoothing_passes: passes,
            smoothing_strength: strength,
            max_influences: Some(3),
            ..PLAIN
        };
        weights
            .transfer(&body.view(), &garment.view(), &options)
            .unwrap()
    };
    let plain = run(0, 0.2);
    for (i, &m) in plain.matched.iter().enumerate() {
        assert_eq!(m, covered(i as u32), "{i}");
    }
    let rows = |result: &TransferredWeights| result.weights.influences().to_vec();
    assert_eq!(rows(&run(10, 0.0)), rows(&plain));
    // No neighbor lies within 0.05, so matched vertices keep their weights.
    let smooth = run(10, 0.2);
    for i in (0..63).filter(|&i| plain.matched[i]) {
        assert_eq!(rows(&smooth)[i], rows(&plain)[i]);
    }

    // A body below the whole strip, except that one vertex faces the other way.
    let mut garment = garment.clone();
    garment.normals[31] = -Vec3::Z;
    let body = Sheet::new(20, 2, |x, y| Vec3::new(2.0 * x, 0.2 * y, 0.0));
    let weights = self::weights(
        2,
        (0..63)
            .map(|i| vec![(usize::from(i % 21 > 10), 1.0)])
            .collect(),
    );
    let run = |max_distance, passes| {
        let options = TransferOptions {
            max_distance: Some(max_distance),
            smoothing_passes: passes,
            smoothing_strength: 1.0,
            max_influences: Some(2),
            ..PLAIN
        };
        weights
            .transfer(&body.view(), &garment.view(), &options)
            .unwrap()
    };
    // Vertices 30, 32, 10 and 52 are 0.1 away and 9, 11, 51 and 53 are 0.1414 away. The
    // reach is a limit that does not itself count.
    let changed = |reach: f32| {
        let (before, after) = (run(reach, 0), run(reach, 1));
        assert!(before
            .matched
            .iter()
            .enumerate()
            .all(|(i, &m)| m != (i == 31)));
        let differs = |&i: &usize| rows(&before)[i] != rows(&after)[i];
        (0..63).filter(differs).collect::<Vec<_>>()
    };
    assert_eq!(changed(0.1), [31]);
    let near = changed(0.11);
    assert!(
        near.iter().all(|i| [10, 30, 31, 32, 52].contains(i)),
        "{near:?}"
    );
    assert!(near.contains(&10) && near.contains(&32));
    let far = changed(0.15);
    let within = [9, 10, 11, 30, 31, 32, 51, 52, 53];
    assert!(far.iter().all(|i| within.contains(i)), "{far:?}");
    assert!(far.contains(&11));

    // One full pass in the order of the vertices, by hand from the unsmoothed weights.
    let (before, after) = (run(0.11, 0), run(0.11, 1));
    let mut values: Vec<f64> = (0..63).map(|i| weight(&before.weights, i, 1)).collect();
    for i in [10, 30, 31, 32, 52] {
        let mut near: Vec<usize> = Vec::new();
        for t in &garment.triangles {
            let t = t.map(|v| v as usize);
            if t.contains(&i) {
                near.extend(t.iter().filter(|&&v| v != i));
            }
        }
        near.sort_unstable();
        near.dedup();
        values[i] = near.iter().map(|&j| values[j]).sum::<f64>() / near.len() as f64;
    }
    for (i, expected) in values.iter().enumerate() {
        let actual = weight(&after.weights, i, 1);
        assert!(
            (actual - expected).abs() < 1e-12,
            "{actual} != {expected} at {i}"
        );
    }
}

#[test]
fn small_case_matches_the_reference_implementation() {
    // Computed with src/utils.py of the reference at the commit in THIRD_PARTY_NOTICES.md.
    const EXPECTED: [(usize, [f64; 4], [f64; 4]); 5] = [
        (
            12,
            [
                0.5080990557007101,
                0.33983482238600055,
                0.09378298246261953,
                0.05828313945067083,
            ],
            [
                0.4967220065918683,
                0.33057497351590837,
                0.10361458571447577,
                0.06908843417774828,
            ],
        ),
        (
            24,
            [
                0.16291107619674364,
                0.5405107559706871,
                0.05799928610323495,
                0.23857888172933528,
            ],
            [
                0.17073924442958133,
                0.5276079158785449,
                0.06742579550706827,
                0.23422704418480667,
            ],
        ),
        (
            34,
            [
                0.05359484021565826,
                0.5119693846914098,
                0.042165737790272426,
                0.39227003730265986,
            ],
            [
                0.07374919776653745,
                0.49127162271144553,
                0.05537935669148025,
                0.3795998228305371,
            ],
        ),
        (
            47,
            [
                0.2236360159647512,
                0.08425345481464762,
                0.5007596552294918,
                0.1913508739911085,
            ],
            [
                0.21914003978020336,
                0.08619010039591961,
                0.49892697930805546,
                0.1957428805158215,
            ],
        ),
        (
            60,
            [
                0.0347525038878981,
                0.11391959812501179,
                0.22187118528150404,
                0.6294567127055859,
            ],
            [
                0.039298896099594284,
                0.1310546346898985,
                0.2170958349262335,
                0.6125506342842731,
            ],
        ),
    ];
    let (body, garment) = raised(1);
    let weights = four_corners(&body);
    let run = |options| {
        weights
            .transfer(&body.view(), &garment.view(), &options)
            .unwrap()
    };
    let (plain, smooth) = (run(PLAIN), run(TransferOptions::default()));
    let map: String = plain
        .matched
        .iter()
        .map(|&m| if m { '#' } else { '.' })
        .collect();
    assert_eq!(
        map,
        "############....###.......##.......##.......##.......####....###########"
    );
    for (vertex, filled, smoothed) in EXPECTED {
        for bone in 0..4 {
            for (result, expected) in [(&plain, filled[bone]), (&smooth, smoothed[bone])] {
                let actual = weight(&result.weights, vertex, bone);
                assert!(
                    (actual - expected).abs() < 1e-12,
                    "{actual} != {expected} at vertex {vertex}, bone {bone}"
                );
            }
        }
    }
}

#[test]
fn every_component_is_filled_in_from_its_own_matches() {
    let body = {
        let mut body = Sheet::flat(4, 0.0);
        body.add(&Sheet::new(4, 4, |x, y| Vec3::new(3.0 + x, y, 0.0)));
        body
    };
    let bone = |p: &Vec3| vec![(usize::from(p.x > 2.0), 1.0)];
    let weights = weights(2, body.positions.iter().map(bone).collect());
    // Two patches that rise away from the body. The far ends lie next to each other.
    let slope = |from: f32, to: f32| {
        move |x: f32, y: f32| Vec3::new(from + (to - from) * x, y, 0.8 * x * x)
    };
    let mut garment = Sheet::new(8, 4, slope(0.5, 1.95));
    garment.add(&Sheet::new(8, 4, slope(3.5, 2.05)));
    garment.normals.fill(Vec3::Z);
    let options = TransferOptions {
        max_distance: Some(0.1),
        ..Default::default()
    };
    let run = |garment: &Sheet| weights.transfer(&body.view(), &garment.view(), &options);
    let result = run(&garment).unwrap();
    for i in 0..90 {
        assert_eq!(result.weights.influences()[i], [(i / 45, 1.0)], "{i}");
    }
    assert!(!result.matched[44] && !result.matched[89]);

    // A third patch is out of reach, and one of its vertices comes after another patch.
    let mut far = garment.clone();
    far.add(&Sheet::flat(1, 9.0));
    let error = Error::UnmatchedComponent {
        vertex: 90,
        vertices: 4,
    };
    assert_eq!(run(&far).unwrap_err(), error);
    // A vertex without triangles is a component of its own.
    let mut loose = garment.clone();
    loose.positions.extend([Vec3::ZERO, Vec3::Z]);
    loose.normals.extend([Vec3::Z; 2]);
    let error = Error::UnmatchedComponent {
        vertex: 91,
        vertices: 1,
    };
    assert_eq!(run(&loose).unwrap_err(), error);
    loose.positions.pop();
    loose.normals.pop();
    assert_eq!(run(&loose).unwrap().weights.influences()[90], [(0, 1.0)]);
}

#[test]
fn invalid_inputs_are_errors_with_a_place() {
    let sheet = Sheet::flat(3, 0.0);
    let weights = four_corners(&sheet);
    let run = |body: &Sheet, garment: &Sheet, options: &TransferOptions| {
        weights
            .transfer(&body.view(), &garment.view(), options)
            .map(|_| ())
    };
    assert_eq!(run(&sheet, &sheet, &PLAIN), Ok(()));

    for side in [TransferSide::Body, TransferSide::Garment] {
        let with = |change: &dyn Fn(&mut Sheet)| {
            let mut changed = sheet.clone();
            change(&mut changed);
            let error = match side {
                TransferSide::Body => run(&changed, &sheet, &PLAIN),
                TransferSide::Garment => run(&sheet, &changed, &PLAIN),
            };
            error.unwrap_err()
        };
        assert_eq!(with(&|s| s.triangles.clear()), Error::EmptySurface { side });
        assert_eq!(
            with(&|s| *s = Sheet::default()),
            Error::EmptySurface { side }
        );
        let count = Error::NormalCount {
            side,
            positions: 16,
            normals: 15,
        };
        assert_eq!(with(&|s| s.normals.truncate(15)), count);
        let vertex = Error::InvalidVertex { side, vertex: 5 };
        for bad in [f32::NAN, f32::INFINITY, 2e18] {
            assert_eq!(with(&|s| s.positions[5].y = bad), vertex);
        }
        assert_eq!(with(&|s| s.normals[5].x = f32::NAN), vertex);
        assert_eq!(with(&|s| s.normals[5] = Vec3::ZERO), vertex);
        let index = Error::IndexOutOfRange { side, triangle: 7 };
        assert_eq!(with(&|s| s.triangles[7][1] = 16), index);
        let flat = Error::DegenerateTriangle { side, triangle: 7 };
        assert_eq!(with(&|s| s.triangles[7][1] = s.triangles[7][0]), flat);
        assert_eq!(with(&|s| s.triangles[7] = [0, 1, 2]), flat);
    }

    let mut fin = sheet.clone();
    fin.positions.push(Vec3::new(0.5, 0.5, 0.5));
    fin.normals.push(Vec3::Z);
    // Vertices 5 and 6 share an edge of two triangles.
    fin.triangles.push([6, 5, 16]);
    let edge = Error::NonManifoldEdge { vertices: [5, 6] };
    assert_eq!(run(&sheet, &fin, &PLAIN).unwrap_err(), edge);
    let count = Error::WeightCount {
        positions: 17,
        weights: 16,
    };
    assert_eq!(run(&fin, &sheet, &PLAIN).unwrap_err(), count);
    // The body may have such edges.
    let mut rows = vec![vec![(0, 1.0)]; 17];
    rows[16] = vec![(1, 1.0)];
    let result = self::weights(4, rows).transfer(&fin.view(), &sheet.view(), &PLAIN);
    assert!(result.unwrap().matched.iter().all(|&m| m));

    let invalid = |field, change: &dyn Fn(&mut TransferOptions)| {
        let mut options = TransferOptions::default();
        change(&mut options);
        let error = Error::InvalidOption { field };
        assert_eq!(run(&sheet, &sheet, &options).unwrap_err(), error);
    };
    for bad in [-0.1, f32::NAN, f32::INFINITY] {
        invalid("max_distance", &|o| o.max_distance = Some(bad));
        invalid("max_angle", &|o| o.max_angle = bad);
        invalid("smoothing_strength", &|o| o.smoothing_strength = bad.into());
    }
    invalid("max_angle", &|o| o.max_angle = 3.2);
    invalid("smoothing_strength", &|o| o.smoothing_strength = 1.1);
    invalid("max_influences", &|o| o.max_influences = Some(0));
    assert_eq!(
        edge.to_string(),
        "skin weight transfer error: NonManifoldEdge { vertices: [5, 6] }"
    );
}

#[test]
fn triangles_too_uneven_for_f64_are_an_error() {
    let body = Sheet::flat(1, 0.0);
    let weights = four_corners(&body);
    // Cells a billionth as wide as high lift off the body.
    let mut garment = Sheet::new(8, 8, |x, y| Vec3::new(1e-9 * x, y, 0.0));
    for (i, n) in garment.normals.iter_mut().enumerate() {
        *n = if i < 9 { Vec3::Z } else { -Vec3::Z };
    }
    let result = weights.transfer(&body.view(), &garment.view(), &PLAIN);
    assert_eq!(result.unwrap_err(), Error::NumericalFailure);
}

#[test]
fn weights_and_deformed_vertices_have_the_same_bits_at_any_thread_count() {
    let (mut body, mut garment) = raised(5);
    let corners = four_corners(&body);
    let mut rows: Vec<Vec<(usize, f32)>> = Vec::new();
    for row in corners.influences() {
        rows.push(row.iter().map(|&(b, w)| (b, w as f32)).collect());
    }
    // The armpit adds a second component with two more bones.
    let (chest, chest_weights, sleeve) = armpit();
    for row in chest_weights.influences() {
        rows.push(row.iter().map(|&(b, w)| (4 + b, w as f32)).collect());
    }
    let away = |sheet: &Sheet| {
        let mut sheet = sheet.clone();
        sheet.positions.iter_mut().for_each(|p| p.x += 2.0);
        sheet
    };
    body.add(&away(&chest));
    garment.add(&away(&sleeve));

    let rest = BonePose::IDENTITY;
    let parents = vec![None, Some(0), Some(0), Some(1), None, Some(4)];
    let rig = Skeleton::new(parents, vec![rest; 6]).unwrap();
    let weights = SkinWeights::normalize(&rig, rows, 4).unwrap();
    let pose: Vec<_> = (0..6)
        .map(|i| BonePose {
            axis: Vec3::new(1.0, i as f32, -0.5),
            radians: 0.2 + 0.1 * i as f32,
            translation: Vec3::new(0.0, 0.05 * i as f32, 0.0),
        })
        .collect();
    let hashes = [1, 2, 4, 8].map(|threads| {
        let pool = ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let result = weights
                .transfer(&body.view(), &garment.view(), &Default::default())
                .unwrap();
            assert!(result.matched.contains(&false));
            let mut bytes: Vec<u8> = result.matched.iter().map(|&m| m.into()).collect();
            for row in result.weights.influences() {
                for &(bone, weight) in row {
                    bytes.push(bone as u8);
                    bytes.extend(weight.to_le_bytes());
                }
            }
            let frame = rig
                .deform(&pose, &result.weights, &garment.positions, &garment.normals)
                .unwrap();
            let vectors = frame.positions.iter().chain(&frame.normals);
            let vectors: Vec<u8> = vectors
                .flat_map(|v| v.to_array())
                .flat_map(f32::to_le_bytes)
                .collect();
            let hashes = [crc32fast::hash(&bytes), crc32fast::hash(&vectors)];
            println!(
                "{threads} threads: weights {:08x}, vertices {:08x}",
                hashes[0], hashes[1]
            );
            hashes
        })
    });
    // The same on every platform.
    assert_eq!(hashes, [[0x5510_6496, 0xd1e2_0641]; 4]);
}
