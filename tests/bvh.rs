use std::time::Instant;

use symplect3d::backend::CpuRayonBackend;
use symplect3d::bvh::{capsule_box, ray_capsule, ray_triangle, Aabb, Bvh, TriangleBvh};
use symplect3d::glam::{DVec3, Vec3, Vec3Swizzles};
use symplect3d::math::portable::{cos, sin};
use symplect3d::math::Ray;

struct Random(u64);

impl Random {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32
    }

    fn point(&mut self, half: f32) -> Vec3 {
        Vec3::new(self.unit(), self.unit(), self.unit()) * (2.0 * half) - half
    }
}

/// Distance at which the ray enters a box, 0 from inside.
fn entry(ray: &Ray, b: &Aabb, t_max: f32) -> Option<f32> {
    b.intersect(ray, 0.0, t_max)
        .map(|hit| hit.0)
        .filter(|&t| t < t_max)
}

/// The nearest hit by testing everything, ties to the lower index.
fn brute(count: usize, t_max: f32, test: impl Fn(u32) -> Option<f32>) -> Option<(f32, u32)> {
    let mut best: Option<(f32, u32)> = None;
    for i in 0..count as u32 {
        if let Some(t) = test(i) {
            if t >= 0.0 && t < t_max && best.is_none_or(|b| t < b.0) {
                best = Some((t, i));
            }
        }
    }
    best
}

fn bits(hit: Option<(f32, u32)>) -> Option<(u32, u32)> {
    hit.map(|(t, i)| (t.to_bits(), i))
}

/// Boxes on a lattice of quarter units, so that faces, edges and distances coincide often.
/// Every fifth box is flat in one direction.
fn lattice_boxes(random: &mut Random, count: usize) -> Vec<Aabb> {
    let mut boxes: Vec<_> = (0..count)
        .map(|i| {
            let snap = |v: Vec3| (v * 4.0).round() * 0.25;
            let min = snap(random.point(8.0));
            let mut size = snap(random.point(0.5).abs());
            if i % 5 == 0 {
                size[i % 3] = 0.0;
            }
            Aabb::new(min, min + size)
        })
        .collect();
    // Copies of earlier boxes tie at every distance.
    for i in (3..count).step_by(3) {
        boxes[i] = boxes[(random.unit() * i as f32) as usize];
    }
    boxes
}

/// Random rays, plus rays along the axes and origins on faces and inside boxes.
fn rays(random: &mut Random, boxes: &[Aabb], count: usize) -> Vec<Ray> {
    (0..count)
        .map(|i| {
            let b = boxes[(random.unit() * boxes.len() as f32) as usize];
            let inside = b.min.lerp(b.max, random.unit());
            let origin = match i % 4 {
                0 => random.point(12.0),
                1 => inside,
                2 => Vec3::new(b.min.x, inside.y, inside.z),
                _ => (random.point(12.0) * 4.0).round() * 0.25,
            };
            let mut dir = random.point(1.0);
            if i % 3 == 0 {
                dir = Vec3::ZERO;
                dir[i % 9 / 3] = if i % 2 == 0 { 1.0 } else { -1.0 };
            } else if i % 7 == 0 {
                dir[i % 3] = if i % 2 == 0 { 0.0 } else { -0.0 };
            }
            Ray::new(origin, dir)
        })
        .collect()
}

#[test]
fn closest_and_any_match_a_loop_over_random_boxes() {
    let mut random = Random(1);
    for count in [1, 4, 5, 37, 600] {
        let boxes = lattice_boxes(&mut random, count);
        let tree = Bvh::new(&boxes).unwrap();
        let (mut hits, mut ties) = (0, 0);
        for (i, ray) in rays(&mut random, &boxes, 1500).iter().enumerate() {
            let t_max = if i % 2 == 0 { 100.0 } else { 3.0 };
            let test = |p: u32, _| entry(ray, &boxes[p as usize], t_max);
            let expected = brute(count, t_max, |p| entry(ray, &boxes[p as usize], t_max));
            let found = tree.closest(ray, t_max, test);
            assert_eq!(
                bits(found),
                bits(expected),
                "{count} boxes, ray {i} {ray:?}"
            );
            let shadow = tree.any(ray, t_max, |p, limit| {
                entry(ray, &boxes[p as usize], limit).is_some()
            });
            assert_eq!(shadow, expected.is_some());
            hits += u32::from(expected.is_some());
            if let Some((t, first)) = expected {
                ties += u32::from((first + 1..count as u32).any(|p| test(p, t_max) == Some(t)));
            }
        }
        if count == 600 {
            assert!(hits > 500 && ties > 100, "{hits} hits, {ties} ties");
        }
    }
}

fn triangle_soup(random: &mut Random, count: usize) -> Vec<[Vec3; 3]> {
    (0..count)
        .map(|_| {
            let a = random.point(5.0);
            [a, a + random.point(0.6), a + random.point(0.6)]
        })
        .collect()
}

fn boxes_of(triangles: &[[Vec3; 3]]) -> Vec<Aabb> {
    triangles
        .iter()
        .map(|[a, b, c]| Aabb::new(a.min(*b).min(*c), a.max(*b).max(*c)))
        .collect()
}

#[test]
fn closest_matches_a_loop_over_random_and_axis_aligned_triangles() {
    let mut random = Random(2);
    let mut triangles = triangle_soup(&mut random, 500);
    // Flat boxes: triangles in planes of the axes, far from the origin of the rays.
    for i in 0..300 {
        let a = (random.point(5.0) * 4.0).round() * 0.25;
        let (mut e, mut f) = (Vec3::ZERO, Vec3::ZERO);
        e[i % 3] = 0.5;
        f[(i + 1) % 3] = 0.5;
        triangles.push([a, a + e, a + f]);
    }
    let boxes = boxes_of(&triangles);
    let tree = Bvh::new(&boxes).unwrap();
    let mut hits = 0;
    for (i, ray) in rays(&mut random, &boxes, 4000).iter().enumerate() {
        let test = |p: u32, limit| {
            let [a, b, c] = triangles[p as usize];
            ray_triangle(ray, limit, a, b, c).map(|hit| hit.0)
        };
        let expected = brute(triangles.len(), 50.0, |p| test(p, 50.0));
        assert_eq!(
            bits(tree.closest(ray, 50.0, test)),
            bits(expected),
            "ray {i} {ray:?}"
        );
        assert_eq!(
            tree.any(ray, 50.0, |p, t| test(p, t).is_some()),
            expected.is_some()
        );
        hits += u32::from(expected.is_some());
    }
    assert!(hits > 500, "{hits}");
}

#[test]
fn equal_distances_go_to_the_lower_index_in_any_input_order() {
    // Twelve copies of each of nine squares, in three planes of equal distance.
    let boxes: Vec<_> = (0..108)
        .map(|i| {
            let k = i * 41 % 108;
            let min = Vec3::new((k % 3) as f32, (k / 3 % 3) as f32, 0.0);
            Aabb::new(min, min + Vec3::new(1.0, 1.0, 0.0))
        })
        .collect();
    let reversed: Vec<_> = boxes.iter().rev().copied().collect();
    for boxes in [boxes, reversed] {
        let tree = Bvh::new(&boxes).unwrap();
        // Through the middle of a square, a shared edge and a corner shared by four.
        for target in [
            Vec3::new(0.5, 1.5, 0.0),
            Vec3::new(1.0, 0.5, 0.0),
            Vec3::new(2.0, 2.0, 0.0),
        ] {
            let ray = Ray::new(target + Vec3::Z * 3.0, Vec3::NEG_Z);
            let covers = |b: &Aabb| b.min.cmple(target).all() && b.max.cmpge(target).all();
            let lowest = boxes.iter().position(covers).unwrap() as u32;
            let hit = tree.closest(&ray, 10.0, |p, limit| {
                entry(&ray, &boxes[p as usize], limit)
            });
            assert_eq!(hit, Some((3.0, lowest)), "{target}");
        }
    }
}

#[test]
fn closest_ignores_values_outside_the_range_and_accepts_distance_zero() {
    let boxes = vec![Aabb::new(Vec3::splat(-1.0), Vec3::ONE); 40];
    let tree = Bvh::new(&boxes).unwrap();
    let ray = Ray::new(Vec3::ZERO, Vec3::X);
    for bad in [-1.0, f32::NAN, 5.0, f32::INFINITY] {
        assert_eq!(tree.closest(&ray, 5.0, |_, _| Some(bad)), None, "{bad}");
    }
    assert_eq!(tree.closest(&ray, 5.0, |_, _| Some(0.0)), Some((0.0, 0)));
    assert_eq!(
        tree.closest(&ray, 5.0, |i, _| Some(if i == 7 { -0.0 } else { 1.0 })),
        Some((-0.0, 7))
    );
}

#[test]
fn invalid_boxes_rays_and_empty_trees() {
    let good = Aabb::new(Vec3::ZERO, Vec3::ONE);
    for bad in [
        Aabb::new(Vec3::ONE, Vec3::ZERO),
        Aabb::new(Vec3::NAN, Vec3::ONE),
        Aabb::new(Vec3::ZERO, Vec3::splat(f32::INFINITY)),
        Aabb::new(Vec3::new(0.0, 2.0, 0.0), Vec3::ONE),
    ] {
        let error = Bvh::new(&[good, bad]).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput, "{bad:?}");
    }
    let ray = Ray::new(Vec3::new(0.5, 0.5, 3.0), Vec3::NEG_Z);
    let empty = Bvh::new(&[]).unwrap();
    assert_eq!(empty.closest(&ray, 10.0, |_, _| Some(1.0)), None);
    assert!(!empty.any(&ray, 10.0, |_, _| true));
    let tree = Bvh::new(&[good]).unwrap();
    assert!(tree.any(&ray, 10.0, |_, _| true));
    for (ray, t_max) in [
        (
            Ray {
                origin: Vec3::NAN,
                dir: Vec3::X,
            },
            10.0,
        ),
        (
            Ray {
                origin: Vec3::ZERO,
                dir: Vec3::ZERO,
            },
            10.0,
        ),
        (
            Ray {
                origin: Vec3::ZERO,
                dir: Vec3::splat(f32::INFINITY),
            },
            10.0,
        ),
        (ray, f32::NAN),
        (ray, -1.0),
    ] {
        assert!(!tree.any(&ray, t_max, |_, _| true), "{ray:?} {t_max}");
    }
}

/// Far origins, huge and tiny boxes and boxes without thickness. A test that accepts every
/// box the exact ray crosses must see it.
#[test]
fn boxes_are_not_lost_to_rounding() {
    let mut random = Random(3);
    for scale in [1e-3_f32, 1.0, 1e3, 1e20, 1e37] {
        for i in 0..3000 {
            let target = random.point(scale);
            let mut size = random.point(scale * 1e-3).abs();
            size[i % 3] = 0.0;
            let flat = Aabb::new(target - size, target + size);
            let origin = if i % 2 == 0 {
                random.point(scale)
            } else {
                // In the plane of the flat box.
                let mut o = random.point(scale);
                o[i % 3] = target[i % 3];
                o
            };
            let dir = (target - origin).normalize_or(Vec3::X);
            if !dir.is_finite() || dir == Vec3::ZERO {
                continue;
            }
            // Aimed at the middle of the box, so only rounding can lose it.
            let ray = Ray {
                origin,
                dir: target - origin,
            };
            let tree = Bvh::new(&[flat]).unwrap();
            assert!(
                tree.any(&ray, 2.0, |_, _| true),
                "scale {scale}: {origin} to {target}"
            );
        }
    }
}

/// A sphere of `20 * 4^levels` triangles with shared vertices, bumped into a rock if `rough`.
fn ball(levels: u32, centre: Vec3, radius: f32, rough: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let g = (1.0 + 5.0_f32.sqrt()) / 2.0;
    let mut points: Vec<Vec3> = [
        (-1.0, g, 0.0),
        (1.0, g, 0.0),
        (-1.0, -g, 0.0),
        (1.0, -g, 0.0),
        (0.0, -1.0, g),
        (0.0, 1.0, g),
        (0.0, -1.0, -g),
        (0.0, 1.0, -g),
        (g, 0.0, -1.0),
        (g, 0.0, 1.0),
        (-g, 0.0, -1.0),
        (-g, 0.0, 1.0),
    ]
    .map(|(x, y, z)| Vec3::new(x, y, z).normalize())
    .to_vec();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..levels {
        let mut middles = std::collections::HashMap::new();
        let mut middle = |a: u32, b: u32, points: &mut Vec<Vec3>| {
            *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                points.push((points[a as usize] + points[b as usize]).normalize());
                points.len() as u32 - 1
            })
        };
        faces = faces
            .iter()
            .flat_map(|&[a, b, c]| {
                let ab = middle(a, b, &mut points);
                let bc = middle(b, c, &mut points);
                let ca = middle(c, a, &mut points);
                [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]
            })
            .collect();
    }
    let mut random = Random(5);
    for p in &mut points {
        *p = centre + *p * radius * (1.0 + rough * (random.unit() - 0.5));
    }
    (points, faces)
}

/// Closed meshes from 1 mm to 1 km, near and far from the origin.
const BALLS: [(f32, [f32; 3], f32); 6] = [
    (1e-3, [0.0, 0.0, 0.0], 0.0),
    (0.03, [0.7, -0.2, 0.4], 0.5),
    (1.0, [0.0, 0.0, 0.0], 0.0),
    (2.5, [13.0, 4.0, -9.0], 0.6),
    (60.0, [-500.0, 20.0, 300.0], 0.3),
    (1000.0, [100.0, -50.0, 20.0], 0.4),
];

/// Aims `count` rays at the vertices and shared edges of each mesh, from its inside and
/// from outside toward its centre. Returns how many met no surface before the centre or,
/// from inside, none at all.
fn leaks(count: usize, levels: u32) -> (usize, usize) {
    let mut random = Random(9);
    let (mut rays, mut lost) = (0, 0);
    for (radius, centre, rough) in BALLS {
        let centre = Vec3::from(centre);
        let (points, faces) = ball(levels, centre, radius, rough);
        let triangles: Vec<_> = faces
            .iter()
            .map(|f| f.map(|i| points[i as usize]))
            .collect();
        let tree = Bvh::new(&boxes_of(&triangles)).unwrap();
        let mesh = TriangleBvh::new(&points, &faces).unwrap();
        for i in 0..count {
            let face = faces[(random.unit() * faces.len() as f32) as usize];
            let [a, b] = [face[i % 3], face[(i + 1) % 3]].map(|v| points[v as usize]);
            let target = match i % 4 {
                0 => a,
                1 => a.lerp(b, 0.5),
                _ => a.lerp(b, random.unit()),
            };
            let from_inside = i % 2 == 0;
            let origin = if from_inside {
                centre + random.point(radius * 0.2)
            } else {
                centre + (target - centre) * (2.0 + 6.0 * random.unit())
            };
            let toward = if from_inside { target } else { centre };
            // From outside the ray passes the target on its way to the centre.
            let through = if from_inside {
                toward - origin
            } else {
                target - origin
            };
            let ray = Ray::new(origin, through);
            let hit = tree.closest(&ray, f32::INFINITY, |p, limit| {
                let [a, b, c] = triangles[p as usize];
                ray_triangle(&ray, limit, a, b, c).map(|hit| hit.0)
            });
            let same = mesh.closest(&ray, f32::INFINITY);
            assert_eq!(bits(same.map(|(t, p, _)| (t, p))), bits(hit), "{ray:?}");
            rays += 1;
            // A hit on the far side from outside means a leak through the near side.
            let limit = if from_inside {
                f32::INFINITY
            } else {
                origin.distance(centre)
            };
            lost += usize::from(!hit.is_some_and(|h| h.0 < limit));
        }
    }
    (rays, lost)
}

#[test]
fn no_ray_slips_through_shared_edges_or_vertices() {
    assert_eq!(leaks(4000, 3), (24_000, 0));
}

#[test]
#[ignore = "slow: cargo test --release --test bvh -- --ignored --nocapture"]
fn no_ray_slips_through_in_millions() {
    for levels in [2, 4, 6] {
        let (rays, lost) = leaks(200_000, levels);
        println!("level {levels}: {rays} rays, {lost} lost");
        assert_eq!(lost, 0);
    }
}

#[test]
fn an_edge_that_single_precision_cannot_see_still_has_one_side() {
    let (up, twice) = (1.0 + f32::EPSILON, 1.0 + 2.0 * f32::EPSILON);
    // The edge from b to c passes the ray at a distance of 1e-7. Both products of its edge
    // function round to 1 + 2^-22, and their exact difference is 2^-46.
    let b = Vec3::new(-up, -twice, -2.0);
    let c = Vec3::new(1.0, up, -2.0);
    let ray = Ray::new(Vec3::ZERO, Vec3::NEG_Z);
    let below = Vec3::new(1.0, -1.0, -2.0);
    let above = Vec3::new(-1.0, 1.0, -2.0);
    let hit = |a, b, c| ray_triangle(&ray, 10.0, a, b, c).is_some();
    let (first, second) = (hit(below, b, c), hit(above, c, b));
    assert!(first != second, "one side: {first} {second}");
}

#[test]
fn triangle_distances_weights_and_both_sides() {
    let (a, b, c) = (
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(4.0, 0.0, 1.0),
        Vec3::new(0.0, 2.0, 1.0),
    );
    for (z, dz) in [(5.0, -1.0), (-3.0, 1.0)] {
        // The direction has length 2, so t is half the distance.
        let ray = Ray {
            origin: Vec3::new(1.0, 0.5, z),
            dir: Vec3::new(0.0, 0.0, 2.0 * dz),
        };
        let (t, u, v) = ray_triangle(&ray, 10.0, a, b, c).unwrap();
        assert_eq!((t, u, v), (2.0, 0.25, 0.25));
        assert_eq!(a * (1.0 - u - v) + b * u + c * v, ray.at(t));
        assert!(
            ray_triangle(&ray, 2.0, a, b, c).is_none(),
            "t_max is excluded"
        );
        assert!(ray_triangle(&ray, 2.1, c, b, a).is_some(), "other winding");
    }
    // Oblique, checked against the plane equation in double precision.
    let mut random = Random(4);
    let mut hits = 0;
    for _ in 0..20_000 {
        let p = [(); 3].map(|_| random.point(3.0));
        let ray = Ray::new(random.point(6.0), random.point(1.0));
        let Some((t, u, v)) = ray_triangle(&ray, 100.0, p[0], p[1], p[2]) else {
            continue;
        };
        let [a, b, c] = p.map(|p| p.as_dvec3());
        let normal = (b - a).cross(c - a).normalize();
        let steep = ray.dir.as_dvec3().dot(normal);
        if steep.abs() < 0.1 || (b - a).cross(c - a).length() < 0.5 {
            continue;
        }
        hits += 1;
        let exact = (a - ray.origin.as_dvec3()).dot(normal) / steep;
        assert!((f64::from(t) - exact).abs() < 1e-4, "{t} {exact}");
        let at = a * f64::from(1.0 - u - v) + b * f64::from(u) + c * f64::from(v);
        assert!(at.distance(ray.at(t).as_dvec3()) < 1e-4);
    }
    assert!(hits > 100, "{hits}");
}

#[test]
fn degenerate_parallel_and_surface_rays_miss() {
    let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Y);
    let hit =
        |origin, dir, p: [Vec3; 3]| ray_triangle(&Ray { origin, dir }, 10.0, p[0], p[1], p[2]);
    let above = Vec3::new(0.25, 0.25, 1.0);
    assert!(hit(above, Vec3::NEG_Z, [a, b, c]).is_some());
    // Behind the origin, origin on the surface, parallel above it and inside its plane.
    assert!(hit(above, Vec3::Z, [a, b, c]).is_none());
    assert!(hit(Vec3::new(0.25, 0.25, 0.0), Vec3::NEG_Z, [a, b, c]).is_none());
    assert!(hit(above, Vec3::X, [a, b, c]).is_none());
    assert!(hit(Vec3::new(-1.0, 0.25, 0.0), Vec3::X, [a, b, c]).is_none());
    // No area: equal corners at any angle, and corners on a line along an axis.
    let mut random = Random(6);
    for _ in 0..3000 {
        let (p, q) = (random.point(3.0), random.point(3.0));
        let origin = random.point(5.0);
        let aim = p.lerp(q, random.unit()) - origin;
        for corners in [[p, p, q], [p, q, p], [q, p, p], [p, p, p]] {
            assert!(hit(origin, aim, corners).is_none(), "{corners:?}");
        }
    }
    let line = [Vec3::ZERO, Vec3::X, Vec3::X * 2.0];
    assert!(hit(Vec3::new(0.5, 0.0, 1.0), Vec3::NEG_Z, line).is_none());
    // Input that is not finite, and no direction.
    for bad in [f32::NAN, f32::INFINITY] {
        assert!(hit(Vec3::splat(bad), Vec3::NEG_Z, [a, b, c]).is_none());
        assert!(hit(above, Vec3::splat(bad), [a, b, c]).is_none());
        assert!(hit(above, Vec3::NEG_Z, [a, Vec3::splat(bad), c]).is_none());
    }
    assert!(hit(above, Vec3::ZERO, [a, b, c]).is_none());
}

/// Runs `work` on a number of threads.
fn on<T: Send>(threads: usize, work: impl FnOnce() -> T + Send) -> T {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
    pool.build().unwrap().install(work)
}

fn mesh_of(triangles: &[[Vec3; 3]]) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let corners = (0..triangles.len() as u32).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]);
    (triangles.concat(), corners.collect())
}

/// The nearest triangle by a loop, with its weights.
fn brute_triangles(
    ray: &Ray,
    t_max: f32,
    triangles: &[[Vec3; 3]],
) -> Option<(f32, u32, (f32, f32))> {
    let test = |p: u32| {
        let [a, b, c] = triangles[p as usize];
        ray_triangle(ray, t_max, a, b, c)
    };
    let (t, p) = brute(triangles.len(), t_max, |p| test(p).map(|hit| hit.0))?;
    test(p).map(|(_, u, v)| (t, p, (u, v)))
}

fn mesh_bits(hit: Option<(f32, u32, (f32, f32))>) -> Option<[u32; 4]> {
    hit.map(|(t, p, (u, v))| [t.to_bits(), p, u.to_bits(), v.to_bits()])
}

/// Enough boxes that the threads divide the first levels of the tree together, and many
/// ties between them.
#[test]
fn trees_and_queries_have_the_same_bits_at_any_thread_count() {
    let mut random = Random(7);
    let mut triangles = triangle_soup(&mut random, 20_000);
    for i in (5..triangles.len()).step_by(5) {
        triangles[i] = triangles[i / 2];
    }
    let boxes = boxes_of(&triangles);
    let (positions, corners) = mesh_of(&triangles);
    let rays = rays(&mut random, &boxes, 4000);
    let run = |threads: Option<usize>| {
        on(threads.unwrap_or(1), || {
            use rayon::prelude::*;
            let (tree, mesh) = if threads.is_some() {
                (
                    Bvh::new_with(&CpuRayonBackend, &boxes).unwrap(),
                    TriangleBvh::new_with(&CpuRayonBackend, &positions, &corners).unwrap(),
                )
            } else {
                (
                    Bvh::new(&boxes).unwrap(),
                    TriangleBvh::new(&positions, &corners).unwrap(),
                )
            };
            let hits: Vec<_> = rays
                .par_iter()
                .map(|ray| {
                    let hit = tree.closest_with(ray, 50.0, |p, limit| {
                        let [a, b, c] = triangles[p as usize];
                        ray_triangle(ray, limit, a, b, c).map(|(t, u, v)| (t, (u, v)))
                    });
                    assert_eq!(mesh_bits(mesh.closest(ray, 50.0)), mesh_bits(hit));
                    mesh_bits(hit)
                })
                .collect();
            (format!("{tree:?} {mesh:?}"), hits)
        })
    };
    let one = run(None);
    assert!(one.1.iter().flatten().count() > 300);
    for (ray, hit) in rays.iter().zip(&one.1).take(300) {
        assert_eq!(*hit, mesh_bits(brute_triangles(ray, 50.0, &triangles)));
    }
    for threads in [1, 4, 11] {
        assert!(run(Some(threads)) == one, "{threads} threads");
    }
}

/// The reciprocal of such a direction is infinite. A [Ray] can be made without `Ray::new`,
/// which would give it unit length.
#[test]
fn directions_too_short_for_a_reciprocal_still_meet_their_boxes() {
    let start = Aabb::new(Vec3::X * 1e-39, Vec3::X * 2e-39);
    let ray = Ray {
        origin: Vec3::ZERO,
        dir: Vec3::X * 1e-39,
    };
    let tree = Bvh::new(&[start]).unwrap();
    assert!(tree.any(&ray, 10.0, |_, _| true));
    let hit = tree.closest(&ray, 10.0, |_, limit| entry(&ray, &start, limit));
    assert_eq!(hit, Some((1.0, 0)));

    // Every length from the smallest to one, with several axes, both signs and boxes on
    // each side. The middle of the box is where the ray is at 1, so only rounding or an
    // infinite reciprocal can lose it.
    let mut random = Random(11);
    for exponent in 0..150 {
        let length = (0..exponent).fold(1.0_f32, |v, _| v * 0.5);
        for i in 0..200 {
            let mut dir = random.point(1.0) * length;
            if i % 3 > 0 {
                dir[i % 3] *= random.unit() * 1e-3;
            }
            if i % 5 == 0 {
                dir[i % 3] = 0.0;
            }
            if dir == Vec3::ZERO {
                continue;
            }
            let origin = if i % 2 == 0 {
                Vec3::ZERO
            } else {
                random.point(1.0) * length
            };
            let ray = Ray { origin, dir };
            // The sum has the rounding of f32, which the box takes in.
            let (at, size) = (origin + dir, dir.abs() * 0.25);
            let target = Aabb::new(at - size, at + size);
            let away = Aabb::new(origin - dir * 3.0 - size, origin - dir * 3.0 + size);
            let tree = Bvh::new(&[away, target, away]).unwrap();
            let mut seen = false;
            tree.any(&ray, 2.0, |p, _| {
                seen |= p == 1;
                false
            });
            assert!(seen, "2^-{exponent}: {ray:?} {target:?}");
            // Nor may the shorter distances of a scaled ray cut off what lies in range.
            let near = tree.closest(&ray, 2.0, |p, _| (p == 1).then_some(1.0));
            assert_eq!(near, Some((1.0, 1)));
        }
    }
}

#[test]
fn a_hit_behind_its_box_does_not_hide_a_nearer_one() {
    // The first box is entered first, but what it holds is hit after that of the second.
    // The limit in between must be right for scaled rays as well.
    for exponent in 0..130 {
        let dir = Vec3::X * (0..exponent).fold(1.0_f32, |v, _| v * 0.5);
        let size = Vec3::splat(dir.x * 0.25);
        let boxes = [1.0, 3.0, 7.0].map(|t| Aabb::new(dir * t - size, dir * t + size));
        let tree = Bvh::new(&boxes).unwrap();
        let origin = Vec3::ZERO;
        let mut seen = Vec::new();
        let hit = tree.closest(&Ray { origin, dir }, 100.0, |i, _| {
            seen.push(i);
            Some([5.0, 3.5, 7.0][i as usize])
        });
        assert_eq!(hit, Some((3.5, 1)), "2^-{exponent}");
        assert_eq!(seen, [0, 1], "2^-{exponent}");
    }
}

#[test]
fn a_box_beyond_the_range_of_f32_from_the_origin_is_not_lost() {
    // The difference to the origin is infinite, and widening it gives NaN.
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for side in [axis, -axis] {
            let far = side * 3e38;
            let tree = Bvh::new(&[Aabb::new(far - Vec3::ONE, far + Vec3::ONE)]).unwrap();
            for across in [Vec3::ZERO, axis.yzx(), -axis.yzx()] {
                let ray = Ray {
                    origin: -far,
                    dir: side * 1e10 + across,
                };
                assert!(tree.any(&ray, 1e30, |_, _| true), "{ray:?}");
            }
        }
    }
}

#[test]
fn the_payload_of_the_nearest_hit_comes_back() {
    // Equal boxes in a tie, whichever is tested first.
    let boxes = vec![Aabb::new(Vec3::splat(-1.0), Vec3::ONE); 40];
    let tree = Bvh::new(&boxes).unwrap();
    let ray = Ray::new(Vec3::Z * 5.0, Vec3::NEG_Z);
    let name = |i: u32, _| Some((if i % 10 == 3 { 4.0 } else { 4.5 }, format!("box {i}")));
    let hit = tree.closest_with(&ray, 9.0, name);
    assert_eq!(hit, Some((4.0, 3, "box 3".to_string())));
    assert_eq!(tree.closest_with(&ray, 4.0, name), None);
}

#[test]
fn a_tie_still_passes_the_limit() {
    // The origin lies in all boxes, so each of them is tested. After a hit the limit is the
    // next number, which lets a test for less than the limit report a tie.
    let boxes = vec![Aabb::new(Vec3::splat(-1.0), Vec3::ONE); 40];
    let tree = Bvh::new(&boxes).unwrap();
    let ray = Ray::new(Vec3::ZERO, Vec3::X);
    for t in [0.0, 1e-45, 4.0, 1e30_f32] {
        let mut limits = Vec::new();
        let hit = tree.closest(&ray, f32::INFINITY, |_, limit| {
            limits.push(limit);
            (t < limit).then_some(t)
        });
        assert_eq!(hit, Some((t, 0)));
        assert_eq!((limits.len(), limits[0]), (40, f32::INFINITY));
        let next = f32::from_bits(t.to_bits() + 1);
        assert!(limits[1..].iter().all(|&limit| limit == next));
    }
}

/// Boxes moved by waves of a given height, still in contact with their old places.
fn wave(boxes: &[Aabb], height: f32) -> Vec<Aabb> {
    boxes
        .iter()
        .map(|b| {
            let shift = Vec3::new(sin(b.min.y), cos(b.min.z), sin(b.min.x)) * height;
            Aabb::new(b.min + shift, b.max + shift * 1.25 + height)
        })
        .collect()
}

#[test]
fn a_refitted_tree_gives_the_hits_of_a_new_one() {
    let mut random = Random(12);
    let boxes = lattice_boxes(&mut random, 6000);
    let mut tree = Bvh::new(&boxes).unwrap();
    for height in [0.1, 5.0, 0.0, 1e4] {
        let moved = wave(&boxes, height);
        tree.refit(&moved).unwrap();
        let fresh = Bvh::new(&moved).unwrap();
        let mut hits = 0;
        for (i, ray) in rays(&mut random, &moved, 600).iter().enumerate() {
            let test = |p: u32, limit| entry(ray, &moved[p as usize], limit);
            let hit = tree.closest(ray, 1e5, test);
            assert_eq!(bits(hit), bits(fresh.closest(ray, 1e5, test)));
            if i % 6 == 0 {
                let expected = brute(moved.len(), 1e5, |p| test(p, 1e5));
                assert_eq!(bits(hit), bits(expected), "height {height}, ray {i}");
            }
            hits += u32::from(hit.is_some());
        }
        assert!(hits > 200, "{hits}");
    }
}

#[test]
fn a_failed_refit_leaves_the_tree_as_it_was() {
    let mut random = Random(13);
    let boxes = lattice_boxes(&mut random, 500);
    let mut tree = Bvh::new(&boxes).unwrap();
    let before = format!("{tree:?}");
    let moved = wave(&boxes, 2.0);
    let with = |at: usize, b: Aabb| {
        let mut boxes = moved.clone();
        boxes[at] = b;
        boxes
    };
    let mut bad = vec![
        vec![],
        moved[1..].to_vec(),
        [&moved[..], &moved[..1]].concat(),
    ];
    for at in [0, 250, 499] {
        bad.push(with(at, Aabb::new(Vec3::NAN, Vec3::ONE)));
        bad.push(with(at, Aabb::new(Vec3::ZERO, Vec3::X * f32::INFINITY)));
        bad.push(with(at, Aabb::new(Vec3::ONE, Vec3::ZERO)));
    }
    for boxes in bad {
        let error = tree.refit(&boxes).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(format!("{tree:?}"), before);
    }
    tree.refit(&moved).unwrap();
    assert_ne!(format!("{tree:?}"), before);
    Bvh::new(&[]).unwrap().refit(&[]).unwrap();

    let (positions, corners) = mesh_of(&triangle_soup(&mut random, 100));
    let mut mesh = TriangleBvh::new(&positions, &corners).unwrap();
    let before = format!("{mesh:?}");
    let mut nan = positions.clone();
    nan[299].y = f32::NAN;
    let mut outside = corners.clone();
    outside[99][2] = 300;
    for (positions, corners) in [
        (&nan, &corners[..]),
        (&positions, &outside[..]),
        (&positions, &corners[1..]),
    ] {
        let error = mesh.refit(positions, corners).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(format!("{mesh:?}"), before);
    }
    for (positions, corners) in [(&nan, &corners), (&positions, &outside)] {
        let error = TriangleBvh::new(positions, corners).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    }
}

/// Triangles whose edges, corners and planes meet the rays exactly, copies in ties, and
/// triangles without area.
#[test]
fn a_mesh_gives_the_bits_of_a_loop_over_its_triangles() {
    let mut random = Random(14);
    for count in [1, 3, 4, 5, 900] {
        let mut triangles = triangle_soup(&mut random, count);
        for i in 0..count {
            let snap = |p: Vec3| (p * 2.0).round() * 0.5;
            match i % 6 {
                0..=2 => triangles[i] = triangles[i].map(snap),
                3 => triangles[i] = triangles[i / 2],
                4 => triangles[i][2] = triangles[i][i % 2],
                _ => {}
            }
        }
        let (mut positions, corners) = mesh_of(&triangles);
        let mut mesh = TriangleBvh::new(&positions, &corners).unwrap();
        for pass in 0..2 {
            if pass == 1 {
                positions
                    .iter_mut()
                    .for_each(|p| *p = Vec3::new(p.y, -p.x, p.z * 1.5));
                triangles = positions.chunks(3).map(|p| [p[0], p[1], p[2]]).collect();
                mesh.refit(&positions, &corners).unwrap();
            }
            let boxes = boxes_of(&triangles);
            let (mut hits, mut zero_edges) = (0, 0);
            for (i, ray) in rays(&mut random, &boxes, 1500).iter().enumerate() {
                let t_max = if i % 2 == 0 { 100.0 } else { 3.0 };
                let expected = brute_triangles(ray, t_max, &triangles);
                let hit = mesh.closest(ray, t_max);
                assert_eq!(mesh_bits(hit), mesh_bits(expected), "ray {i} {ray:?}");
                assert_eq!(mesh.any(ray, t_max), expected.is_some());
                hits += u32::from(hit.is_some());
                let on_edge = |(_, _, (u, v)): (f32, u32, (f32, f32))| u * v * (1.0 - u - v) == 0.0;
                zero_edges += u32::from(hit.is_some_and(on_edge));
            }
            if count == 900 {
                assert!(hits > 150 && zero_edges > 25, "{hits} {zero_edges}");
            }
        }
    }
    let empty = TriangleBvh::new(&[], &[]).unwrap();
    let ray = Ray::new(Vec3::ZERO, Vec3::X);
    assert!(empty.closest(&ray, 1.0).is_none() && !empty.any(&ray, 1.0));
}

/// Signed distance to a capsule in `f64`, without the formulas of [ray_capsule].
fn capsule_distance(p: DVec3, a: Vec3, b: Vec3, radius: f32) -> f64 {
    let (a, b) = (a.as_dvec3(), b.as_dvec3());
    let along = (p - a).dot(b - a) / (b - a).length_squared().max(f64::MIN_POSITIVE);
    p.distance(a + (b - a) * along.clamp(0.0, 1.0)) - f64::from(radius)
}

/// The first crossing by bisection. The distance to a convex body is convex along a ray, so
/// a search in thirds finds its minimum. `None` also comes with how closely the ray passes.
fn capsule_crossing(ray: &Ray, a: Vec3, b: Vec3, radius: f32) -> (Option<f64>, f64) {
    let at = |t: f64| ray.origin.as_dvec3() + ray.dir.as_dvec3() * t;
    let f = |t: f64| capsule_distance(at(t), a, b, radius);
    let (mut low, mut high) = (0.0, 1e3 / f64::from(ray.dir.length()));
    let end = high;
    for _ in 0..200 {
        let third = (high - low) / 3.0;
        if f(low + third) < f(high - third) {
            high -= third;
        } else {
            low += third;
        }
    }
    let closest = f(low);
    let (mut outside, mut inside) = if f(0.0) < 0.0 {
        (end, 0.0)
    } else if closest < 0.0 {
        (0.0, low)
    } else {
        return (None, closest);
    };
    for _ in 0..200 {
        let middle = 0.5 * (outside + inside);
        if f(middle) < 0.0 {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    (Some(outside), closest)
}

#[test]
fn capsules_are_hit_where_their_distance_is_zero() {
    let mut random = Random(15);
    let (mut sides, mut caps, mut inside, mut misses) = (0, 0, 0, 0);
    for i in 0..20_000 {
        let a = random.point(3.0);
        let mut b = a + random.point(2.0);
        let radius = [0.001, 0.05, 0.5, 2.0][i % 4] * (0.5 + random.unit());
        let target = a.lerp(b, random.unit() * 1.4 - 0.2) + random.point(1.0) * radius;
        let mut origin = random.point(6.0);
        if i % 5 == 0 {
            origin = target;
        }
        let mut dir = (target - origin) * (0.1 + random.unit());
        match i % 7 {
            0 => b = a,
            1 => dir = b - a,
            _ if i % 5 == 0 => dir = random.point(1.0),
            _ => {}
        }
        if dir.length() < 1e-3 {
            continue;
        }
        let ray = Ray { origin, dir };
        let (expected, closest) = capsule_crossing(&ray, a, b, radius);
        let start = capsule_distance(origin.as_dvec3(), a, b, radius);
        if closest.abs() < 1e-7 || start.abs() < 1e-7 {
            continue;
        }
        let hit = ray_capsule(&ray, f32::INFINITY, a, b, radius);
        let (Some((t, normal)), Some(exact)) = (hit, expected) else {
            assert_eq!(
                hit.is_some(),
                expected.is_some(),
                "{ray:?} {a} {b} {radius}"
            );
            misses += 1;
            continue;
        };
        let error = (f64::from(t) - exact).abs();
        assert!(error <= 1e-6 * exact + 1e-9, "{t} {exact}: {ray:?} {a} {b}");
        assert_eq!(
            ray_capsule(&ray, t, a, b, radius),
            None,
            "t_max is excluded"
        );
        // The normal is the direction in which the distance grows.
        let p = ray.origin.as_dvec3() + ray.dir.as_dvec3() * exact;
        let step = 1e-3 * f64::from(radius);
        let grown = capsule_distance(p + normal.as_dvec3() * step, a, b, radius);
        assert!((grown - step).abs() < 1e-3 * step, "{normal} {grown}");
        assert!((normal.length() - 1.0).abs() < 1e-6);
        let axis = (b - a).as_dvec3();
        let along = (p - a.as_dvec3()).dot(axis);
        if along > 0.0 && along < axis.length_squared() {
            sides += 1;
        } else {
            caps += 1;
        }
        inside += u32::from(start < 0.0);
        // The box holds the hit, with room for the rounding of the point itself.
        let bounds = capsule_box(a, b, radius);
        let slack = DVec3::splat(1e-9);
        assert!(p.cmpge(bounds.min.as_dvec3() - slack).all());
        assert!(p.cmple(bounds.max.as_dvec3() + slack).all());
    }
    let enough = sides > 2000 && caps > 2000 && inside > 1000 && misses > 1000;
    assert!(enough, "{sides} {caps} {inside} {misses}");
}

#[test]
fn capsule_corner_cases() {
    let (a, b) = (Vec3::ZERO, Vec3::Y * 2.0);
    let hit = |origin, dir| ray_capsule(&Ray { origin, dir }, 100.0, a, b, 0.5);
    // The side, both caps from outside and inside, and along the axis.
    let side = hit(Vec3::new(3.0, 1.0, 0.0), Vec3::NEG_X * 2.0);
    assert_eq!(side, Some((1.25, Vec3::X)));
    let below = hit(Vec3::NEG_Y * 3.0, Vec3::Y);
    assert_eq!(below, Some((2.5, Vec3::NEG_Y)));
    let above = hit(Vec3::Y * 5.0, Vec3::NEG_Y);
    assert_eq!(above, Some((2.5, Vec3::Y)));
    let within = hit(Vec3::Y, Vec3::Y);
    assert_eq!(within, Some((1.5, Vec3::Y)));
    assert_eq!(hit(Vec3::Y, Vec3::X), Some((0.5, Vec3::X)));
    // Behind the origin, beside it in parallel, and past the ends.
    assert_eq!(hit(Vec3::X * 3.0, Vec3::X), None);
    assert_eq!(hit(Vec3::new(0.6, -5.0, 0.0), Vec3::Y), None);
    assert_eq!(hit(Vec3::new(3.0, 2.6, 0.0), Vec3::NEG_X), None);
    // From the surface outward there is nothing left to hit.
    assert_eq!(hit(Vec3::new(0.5, 1.0, 0.0), Vec3::X), None);
    // Sizes at which f32 squares vanish or overflow.
    for scale in [1e-30_f32, 1e-10, 1e10, 1e30] {
        let ray = Ray {
            origin: Vec3::new(3.0, 1.0, 0.0) * scale,
            dir: Vec3::NEG_X * scale,
        };
        let (t, n) = ray_capsule(&ray, 9.0, a * scale, b * scale, 0.5 * scale).unwrap();
        assert!((t - 2.5).abs() < 1e-6 && n.distance(Vec3::X) < 1e-6);
    }
    let ray = Ray::new(Vec3::X * 3.0, Vec3::NEG_X);
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(ray_capsule(&ray, 100.0, a, b, bad), None);
    }
    for bad in [f32::NAN, f32::INFINITY] {
        assert_eq!(ray_capsule(&ray, 100.0, a * bad, b, 0.5), None);
        assert_eq!(ray_capsule(&ray, 100.0, a, b * bad, 0.5), None);
        assert_eq!(hit(Vec3::splat(bad), Vec3::X), None);
        assert_eq!(hit(Vec3::X * 3.0, Vec3::splat(bad)), None);
    }
    assert_eq!(ray_capsule(&ray, f32::NAN, a, b, 0.5), None);
    assert_eq!(hit(Vec3::X * 3.0, Vec3::ZERO), None);
}

#[test]
fn a_tree_of_capsules_matches_a_loop() {
    let mut random = Random(16);
    let threads: Vec<_> = (0..2000)
        .map(|_| {
            let a = random.point(4.0);
            (a, a + random.point(0.7), 0.002 + 0.05 * random.unit())
        })
        .collect();
    let boxes: Vec<_> = threads
        .iter()
        .map(|&(a, b, r)| capsule_box(a, b, r))
        .collect();
    let tree = Bvh::new_with(&CpuRayonBackend, &boxes).unwrap();
    let mut hits = 0;
    for ray in rays(&mut random, &boxes, 1500) {
        let test = |p: u32, limit| {
            let (a, b, r) = threads[p as usize];
            ray_capsule(&ray, limit, a, b, r)
        };
        let expected = brute(threads.len(), 50.0, |p| test(p, 50.0).map(|hit| hit.0));
        let hit = tree.closest_with(&ray, 50.0, test);
        assert_eq!(bits(hit.map(|(t, p, _)| (t, p))), bits(expected));
        if let Some((t, p, normal)) = hit {
            hits += 1;
            assert_eq!(test(p, 50.0), Some((t, normal)));
        }
    }
    assert!(hits > 300, "{hits}");
}

#[test]
#[ignore = "timing: cargo test --release --test bvh -- --ignored --nocapture"]
fn rays_per_second_for_100000_boxes() {
    let mut random = Random(8);
    let boxes: Vec<_> = (0..100_000)
        .map(|_| {
            let min = random.point(50.0);
            Aabb::new(min, min + random.point(0.4).abs())
        })
        .collect();
    let rays: Vec<_> = (0..200_000)
        .map(|_| {
            let origin = random.point(60.0);
            Ray::new(origin, random.point(30.0) - origin)
        })
        .collect();
    let test = |ray: &Ray, p: u32, limit| entry(ray, &boxes[p as usize], limit);
    let mut builds = [0.0; 3];
    let mut tree = None;
    for time in &mut builds {
        let start = Instant::now();
        tree = Some(Bvh::new(&boxes).unwrap());
        *time = start.elapsed().as_secs_f64() * 1e3;
    }
    builds.sort_by(f64::total_cmp);
    let tree = tree.unwrap();
    let measure = |count: usize, query: &dyn Fn(&Ray) -> Option<(f32, u32)>| {
        let start = Instant::now();
        let hits: Vec<_> = rays[..count].iter().map(query).collect();
        (count as f64 / start.elapsed().as_secs_f64(), hits)
    };
    let (fast, found) = measure(rays.len(), &|ray| {
        tree.closest(ray, 1000.0, |p, limit| test(ray, p, limit))
    });
    let (slow, expected) = measure(1000, &|ray| {
        brute(boxes.len(), 1000.0, |p| test(ray, p, 1000.0))
    });
    assert!(found[..1000] == expected[..]);
    println!(
        "build {:.1} ms, tree {fast:.0} rays/s, loop {slow:.0} rays/s, {:.0} times, {} of {} hit",
        builds[1],
        fast / slow,
        found.iter().flatten().count(),
        rays.len()
    );
}

#[test]
fn a_capsule_hit_that_rounds_onto_the_axis_has_a_unit_normal() {
    // 2^-55.
    let radius = 1.0 / (1_u64 << 55) as f32;
    let ray = Ray::new(Vec3::new(1.0, 0.5, 0.0), Vec3::NEG_X);
    for (a, b) in [(Vec3::ZERO, Vec3::Y), (Vec3::Y * 0.5, Vec3::Y * 0.5)] {
        let (t, normal) = ray_capsule(&ray, 2.0, a, b, radius).unwrap();
        assert_eq!(t, 1.0);
        assert_eq!(normal, Vec3::X, "{a} {b}");
    }
}

/// The distance from `p` to a triangle: to its plane if the foot lies inside, otherwise to
/// the nearest of its edges.
fn distance_to_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let normal = (b - a).cross(c - a);
    let edges = [(a, b), (b, c), (c, a)];
    let inside = |&(from, to): &(DVec3, DVec3)| (to - from).cross(p - from).dot(normal) >= 0.0;
    if normal != DVec3::ZERO && edges.iter().all(inside) {
        return ((p - a).dot(normal) / normal.length()).abs();
    }
    let to_edge = |(from, to): (DVec3, DVec3)| {
        let along = to - from;
        let t = (p - from).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        p.distance(from + along * t.clamp(0.0, 1.0))
    };
    edges.into_iter().map(to_edge).fold(f64::INFINITY, f64::min)
}

#[test]
fn the_closest_point_matches_a_loop_with_ties_to_the_lower_index() {
    let mut random = Random(11);
    let mut triangles = triangle_soup(&mut random, 300);
    // On a lattice many distances are equal. Some triangles are the same, some have no area.
    let snap = |v: Vec3| (v * 2.0).round() * 0.5;
    for _ in 0..300 {
        triangles.push([(); 3].map(|()| snap(random.point(3.0))));
    }
    for i in 0..60 {
        triangles.push(triangles[300 + i]);
        let [a, b, _] = triangles[i];
        triangles.push([a, b, a]);
    }
    // Shuffled, so that the lower index is not always met first.
    for i in (1..triangles.len()).rev() {
        triangles.swap(i, (random.unit() * i as f32) as usize);
    }
    let positions: Vec<Vec3> = triangles.iter().flatten().copied().collect();
    let indices: Vec<[u32; 3]> = (0..triangles.len() as u32)
        .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
        .collect();
    let tree = TriangleBvh::new(&positions, &indices).unwrap();
    let alone: Vec<_> = triangles
        .iter()
        .map(|t| TriangleBvh::new(t, &[[0, 1, 2]]).unwrap())
        .collect();
    let mut ties = 0;
    for i in 0..900 {
        let p = match i % 3 {
            0 => random.point(6.0),
            1 => snap(random.point(4.0)),
            _ => positions[(random.unit() * positions.len() as f32) as usize],
        };
        let near = tree.closest_point(p).unwrap();
        let each: Vec<_> = alone.iter().map(|t| t.closest_point(p).unwrap()).collect();
        let least = each.iter().map(|n| n.distance_squared);
        let least = least.fold(f64::INFINITY, f64::min);
        let first = each.iter().position(|n| n.distance_squared == least);
        let first = first.unwrap();
        ties += usize::from(
            each[first + 1..]
                .iter()
                .any(|n| n.distance_squared == least),
        );
        assert_eq!(near.triangle as usize, first, "{p:?}");
        assert_eq!(near.distance_squared.to_bits(), least.to_bits());
        assert_eq!(near.weights, each[first].weights);
        // Without this the result could depend on the boxes that the walk skips.
        for (n, t) in each.iter().zip(&triangles) {
            let [low, high] = [t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])];
            let p = p.as_dvec3();
            let outside = (low.as_dvec3() - p).max(p - high.as_dvec3());
            let bound = outside.max(DVec3::ZERO).length_squared();
            assert!(n.distance_squared >= bound, "nearer than the box");
        }

        let corners = triangles[first].map(|v| v.as_dvec3());
        let p = p.as_dvec3();
        let [u, v, w] = near.weights;
        assert!(near.weights.iter().all(|w| (0.0..=1.0).contains(w)));
        assert!((u + v + w - 1.0).abs() < 1e-14);
        let foot = corners[0] * u + corners[1] * v + corners[2] * w;
        let distance = near.distance_squared.sqrt();
        assert!((foot.distance(p) - distance).abs() < 1e-12);
        assert!((distance_to_triangle(p, corners) - distance).abs() < 1e-12);
        for t in &triangles {
            let other = distance_to_triangle(p, t.map(|v| v.as_dvec3()));
            assert!(distance <= other + 1e-12, "{distance} > {other}");
        }
    }
    assert!(ties > 200, "{ties} ties");
}

#[test]
fn the_closest_point_needs_a_mesh_and_a_finite_point() {
    let empty = TriangleBvh::new(&[], &[]).unwrap();
    assert_eq!(empty.closest_point(Vec3::ZERO), None);
    let tree = TriangleBvh::new(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[[0, 1, 2]]).unwrap();
    for bad in [f32::NAN, f32::INFINITY] {
        assert_eq!(tree.closest_point(Vec3::new(0.0, bad, 0.0)), None);
    }
    // The weights at a corner are exact, and there is no limit on the distance.
    let near = tree.closest_point(Vec3::new(1e12, -1.0, 0.0)).unwrap();
    assert_eq!(near.weights, [0.0, 1.0, 0.0]);
    assert!(near.distance_squared > 9e23);
}
