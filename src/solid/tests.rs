use super::*;

/// The next larger `f32`.
fn next_up(x: f32) -> f32 {
    -next_down(-x)
}

/// Random bits, the same everywhere.
fn random(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (*seed ^ (*seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn between(seed: &mut u64, low: f32, high: f32) -> f32 {
    low + (high - low) * ((random(seed) >> 40) as f32 / (1_u32 << 24) as f32)
}

fn vector(seed: &mut u64, size: f32) -> Vec3 {
    Vec3::from_array([0; 3].map(|_| between(seed, -size, size)))
}

fn field(value: f32, lipschitz: f32, error: f32) -> Field {
    Field {
        value,
        lipschitz,
        error,
        surface_id: 1,
    }
}

#[test]
fn clearance_is_the_largest_f32_below_the_exact_bound() {
    let mut seed = 1;
    for _ in 0..20_000 {
        let value = between(&mut seed, -8.0, 8.0);
        let error = between(&mut seed, 1e-7, 1e-5);
        let exact = f64::from(value.abs()) - f64::from(error);
        if exact <= 0.0 {
            continue;
        }
        let clearance = field(value, 1.0, error).clearance();
        assert!(f64::from(clearance) <= exact, "{clearance} above {exact}");
        assert!(
            f64::from(next_up(clearance)) > exact,
            "{clearance} is not the largest"
        );
        // With a slope the product shows whether the quotient is too large.
        let lipschitz = between(&mut seed, 1.0, 3.0);
        let clearance = field(value, lipschitz, error).clearance();
        assert!(f64::from(clearance) * f64::from(lipschitz) <= exact);
    }
}

#[test]
fn rounding_to_nearest_would_go_past_the_exact_value() {
    // From the design of the fillets: the nearest f32 to this half sum is above it.
    let (a, b, w) = (1.0_f32, 1.0_f32, 0.01_f32);
    let exact = (f64::from(a) + f64::from(b) - f64::from(w)) * 0.5;
    assert!(f64::from(((a + b) - w) * 0.5) > exact);
    let down = add_down(add_down(a, b), -w) * 0.5;
    assert!(f64::from(down) <= exact);
    assert!(f64::from(next_up(down)) > exact);

    let mut seed = 2;
    for _ in 0..20_000 {
        let (a, b) = (
            between(&mut seed, -4.0, 4.0),
            between(&mut seed, -1e-3, 1e-3),
        );
        let exact = f64::from(a) + f64::from(b);
        let (down, up) = (add_down(a, b), add_up(a, b));
        assert!(f64::from(down) <= exact && exact <= f64::from(up));
        assert!(up == down || up == next_up(down));
    }
}

#[test]
fn clearance_is_safe_at_zero_and_below_the_normal_numbers() {
    let least = f32::from_bits(1);
    assert_eq!(next_down(0.0), -least);
    assert_eq!(next_down(-0.0), -least);
    assert_eq!(next_down(least), 0.0);
    assert_eq!(next_down(f32::MIN), f32::NEG_INFINITY);
    assert_eq!(next_down(f32::MIN_POSITIVE), f32::from_bits(0x007f_ffff));
    for value in [0.0, -0.0, least, -least, 1e-3, -1e-3] {
        // The error is as large as the value, so its sign says nothing.
        assert_eq!(field(value, 1.0, 1e-3).clearance().to_bits(), 0, "{value}");
    }
    assert_eq!(field(least, 1.0, 0.0).clearance(), least);
    assert_eq!(field(least, 2.0, 0.0).clearance(), 0.0);
    assert_eq!(
        field(next_up(1e-3), 1.0, 1e-3).clearance(),
        next_up(1e-3) - 1e-3
    );
    for bad in [f32::NAN, f32::INFINITY] {
        assert_eq!(field(bad, 1.0, 1e-3).clearance(), 0.0);
        assert_eq!(field(1.0, 1.0, bad).clearance(), 0.0);
    }
    assert_eq!(field(1.0, 0.0, 0.0).clearance(), 0.0);
}

/// The value and the surface of two boxes whose faces are at `a` and `b` along x.
fn faces(make: fn(&mut Parts, PartId, PartId) -> PartId, a: f32, b: f32, x: f32) -> (f32, u16) {
    let mut parts = Parts::new();
    let mut slab = |half: f32| {
        let size = Vec3::new(2.0 * half, 64.0, 64.0);
        parts.cuboid("slab", size).unwrap()
    };
    let (a, b) = (slab(a), slab(b));
    let root = make(&mut parts, a, b);
    let fields = [true, false].map(|prune| {
        let solid = parts.solid(root).unwrap();
        let p = Vec3::new(x, 0.0, 0.0);
        if prune {
            solid.field_at::<true>(p)
        } else {
            solid.field_at::<false>(p)
        }
    });
    assert_eq!(fields[0].value.to_bits(), fields[1].value.to_bits());
    assert_eq!(fields[0], fields[1]);
    (fields[0].value, fields[0].surface_id)
}

#[test]
fn the_left_part_wins_a_tie_and_one_ulp_decides() {
    let union = |p: &mut Parts, a, b| p.union("union", a, b).unwrap();
    let difference = |p: &mut Parts, a, b| p.difference("difference", a, b).unwrap();
    let intersection = |p: &mut Parts, a, b| p.intersection("intersection", a, b).unwrap();
    let above = next_up(1.0);
    for x in [0.5, 1.0, 2.0] {
        assert_eq!(faces(union, 1.0, 1.0, x), (x - 1.0, 1));
        assert_eq!(faces(intersection, 1.0, 1.0, x), (x - 1.0, 1));
    }
    // A larger half width gives a smaller value.
    assert_eq!(faces(union, 1.0, above, 1.0), (1.0 - above, 2));
    assert_eq!(faces(union, above, 1.0, 1.0), (1.0 - above, 1));
    assert_eq!(faces(intersection, 1.0, above, 1.0), (0.0, 1));
    assert_eq!(faces(intersection, above, 1.0, 1.0), (0.0, 2));
    // On the common face the values are 0 and -0. They are equal, so the left one stays.
    assert_eq!(faces(difference, 1.0, 1.0, 1.0), (0.0, 1));
    assert_eq!(faces(difference, 2.0, 1.0, 1.5), (-0.5, 1));
    assert_eq!(faces(difference, 2.0, next_down(1.0), 1.5), (-0.5, 1));
    assert_eq!(faces(difference, 2.0, above, 1.5), (above - 1.5, 2));

    let zero = SdfSample::new(0.0, 1);
    let negative = SdfSample::new(-0.0, 2);
    assert_eq!(zero.union(negative).surface_id, 1);
    assert_eq!(overlap(negative, zero).surface_id, 2);
    let least = SdfSample::new(f32::from_bits(1), 3);
    assert_eq!(overlap(zero, least).surface_id, 3);
    assert_eq!(least.union(zero).surface_id, 1);
}

/// A balanced union.
fn join(parts: &mut Parts, plates: &[PartId]) -> PartId {
    match plates {
        [one] => *one,
        _ => {
            let (a, b) = plates.split_at(plates.len() / 2);
            let (a, b) = (join(parts, a), join(parts, b));
            parts.union("row", a, b).unwrap()
        }
    }
}

/// A row of plates with a hole each, in a balanced tree of unions.
fn row(parts: &mut Parts, count: u32, offset: f32) -> PartId {
    let plate = parts.cuboid("plate", Vec3::new(1.0, 1.0, 0.2)).unwrap();
    let drill = parts.sphere("drill", 0.3).unwrap();
    let plate = parts.difference("drilled", plate, drill).unwrap();
    let plates: Vec<PartId> = (0..count)
        .map(|i| {
            let middle = (count - 1) as f32 * 0.5;
            let place = Vec3::new((i as f32 - middle) * 1.5 + offset, 0.0, 0.0);
            parts.moved("place", plate, place).unwrap()
        })
        .collect();
    join(parts, &plates)
}

/// A random tree of `count` shapes.
fn tangle(parts: &mut Parts, seed: &mut u64, count: u32) -> PartId {
    if count == 1 {
        let shape = if random(seed) % 2 == 0 {
            let size = (vector(seed, 0.9) + Vec3::ONE).max(Vec3::splat(0.1));
            parts.cuboid("box", size)
        } else {
            parts.sphere("ball", between(seed, 0.1, 0.9))
        };
        let offset = vector(seed, 3.0);
        return parts.moved("moved", shape.unwrap(), offset).unwrap();
    }
    let a = tangle(parts, seed, count - count / 2);
    let b = tangle(parts, seed, count / 2);
    let made = match random(seed) % 5 {
        0 => parts.intersection("both", a, b),
        1 => parts.difference("rest", a, b),
        _ => Err(SolidError::Empty),
    };
    made.unwrap_or_else(|_| parts.union("all", a, b).unwrap())
}

/// Every bit of a hit.
fn bits(hit: Result<Option<Hit>, SolidError>) -> Option<([u32; 7], u16)> {
    hit.unwrap().map(|hit| {
        let ([x, y, z], [a, b, c]) = (hit.position.to_array(), hit.normal.to_array());
        ([hit.t, x, y, z, a, b, c].map(f32::to_bits), hit.surface_id)
    })
}

#[test]
fn pruning_changes_neither_bits_nor_surfaces() {
    let mut seed = 3;
    for case in 0..80 {
        let mut parts = Parts::new();
        let root = if case % 8 == 0 {
            // The same part twice ties everywhere.
            let row = row(&mut parts, 9, 0.0);
            let far = parts.sphere("far", 1.0).unwrap();
            let far = parts.moved("far", far, Vec3::splat(9.0)).unwrap();
            // The box of the right part is larger, so pruning looks at that part first.
            let wide = parts.union("wide", row, far).unwrap();
            parts.union("twice", row, wide).unwrap()
        } else {
            tangle(&mut parts, &mut seed, 2 + case % 20)
        };
        let shift = vector(&mut seed, [1.0, 1000.0][case as usize % 2]);
        let root = parts.moved("shift", root, shift).unwrap();
        let solid = parts.solid(root).unwrap();
        for _ in 0..300 {
            let p = shift + vector(&mut seed, 6.0);
            let (on, off) = (solid.field_at::<true>(p), solid.field_at::<false>(p));
            assert_eq!(on.value.to_bits(), off.value.to_bits(), "{p}");
            assert_eq!(on, off, "{p}");
        }
        for _ in 0..30 {
            let origin = shift + vector(&mut seed, 6.0);
            let ray = Ray::new(origin, shift + vector(&mut seed, 2.0) - origin);
            let on = bits(solid.trace_with::<true>(&ray, 0.0, 50.0));
            assert_eq!(on, bits(solid.trace_with::<false>(&ray, 0.0, 50.0)));
        }
    }
}

#[test]
fn pruning_keeps_hits_on_faces_that_share_a_place() {
    let mut seed = 7;
    let mut hits = 0;
    for case in 0..120 {
        let mut parts = Parts::new();
        let mut row: Vec<PartId> = (0..12)
            .map(|_| {
                // Whole coordinates, half of them off by less than a point resolves far away.
                let mut whole = |count: u64| (random(&mut seed) % count) as f32;
                let size = Vec3::new(1.0 + whole(3), 1.0 + whole(3), 1.0 + whole(3));
                let place = Vec3::new(whole(4), whole(4), whole(4)) + size * 0.5;
                let off = whole(2) * 7.0 / (1_u32 << 27) as f32;
                let part = parts.cuboid("box", size - Vec3::splat(off)).unwrap();
                parts.moved("moved", part, place).unwrap()
            })
            .collect();
        while row.len() > 1 {
            let i = (random(&mut seed) % (row.len() as u64 - 1)) as usize;
            let b = row.remove(i + 1);
            row[i] = if random(&mut seed) % 4 == 0 {
                parts.difference("rest", row[i], b).unwrap()
            } else {
                parts.union("all", row[i], b).unwrap()
            };
        }
        let shift = Vec3::Z * [0.0, 524_288.0][case % 2];
        let root = parts.moved("shift", row[0], shift).unwrap();
        let solid = parts.solid(root).unwrap();
        for _ in 0..100 {
            let mut whole = || (random(&mut seed) % 8) as f32 - 1.0;
            let origin = Vec3::new(whole(), whole(), whole());
            let way = Vec3::new(whole(), whole(), whole()) - Vec3::splat(2.0);
            if way == Vec3::ZERO {
                continue;
            }
            let ray = Ray::new(shift + origin, way);
            let on = bits(solid.trace_with::<true>(&ray, 0.0, 50.0));
            assert_eq!(on, bits(solid.trace_with::<false>(&ray, 0.0, 50.0)));
            hits += u32::from(on.is_some());
        }
    }
    assert!(hits > 1500, "{hits}");
}

#[test]
fn boxes_hold_the_solid_and_bound_its_values() {
    let mut seed = 4;
    let mut outside = 0;
    for case in 0..80 {
        let mut parts = Parts::new();
        tangle(&mut parts, &mut seed, 1 + case % 12);
        for i in 0..parts.nodes.len() {
            let node = &parts.nodes[i];
            let id = PartId {
                index: i as u32,
                stamp: node.stamp,
            };
            for _ in 0..50 {
                let p = vector(&mut seed, 6.0);
                let value = parts.sample::<false>(id, p, 1).dist;
                assert!(node.least_value(p) <= value, "{p} in {node:?}");
                if value < 0.0 {
                    let Aabb { min, max } = node.bounds;
                    assert!(min.cmple(p).all() && p.cmple(max).all(), "{p} in {node:?}");
                }
                outside += u32::from(node.least_value(p) > 0.0);
            }
        }
    }
    assert!(outside > 10_000);
}

/// Plates in a row without gaps. All but the last have a hole, where the ray goes through.
fn frames(parts: &mut Parts, count: u32) -> PartId {
    let width = 1.0 / 2048.0;
    let plate = parts.cuboid("plate", Vec3::new(width, 1.0, 1.0)).unwrap();
    let hole = parts.cuboid("hole", Vec3::new(width, 0.5, 0.5)).unwrap();
    let frame = parts.difference("frame", plate, hole).unwrap();
    let row = (0..count).map(|i| {
        let part = if i + 1 == count { plate } else { frame };
        let place = Vec3::X * (i as f32 * width);
        parts.moved("place", part, place).unwrap()
    });
    let row: Vec<PartId> = row.collect();
    join(parts, &row)
}

#[test]
fn the_work_of_a_ray_grows_with_its_shapes_and_not_their_square() {
    let steps = |count: u32, from: f32| {
        let mut parts = Parts::new();
        let root = frames(&mut parts, count);
        let ray = Ray::new(Vec3::X * from, Vec3::X);
        let hit = parts.solid(root).unwrap().trace(&ray, 0.0, 9.0);
        let hit = hit.unwrap().unwrap();
        // The front of the last plate, or the end of its hole from inside of that.
        let front = (f64::from(count) - 1.5) / 2048.0 - f64::from(from);
        assert!((f64::from(hit.t) - front).abs() < 1e-6, "{hit:?}");
        assert_eq!(u32::from(hit.surface_id), 2 * count - 1);
        crossing::count_steps(&parts, root, &ray, 9.0)
    };
    for from in [-1.0, 0.0] {
        let counts = [64, 128, 256, 512, 1024, 2048].map(|count| (count, steps(count, from)));
        for (count, steps) in counts {
            // Two shapes, a boolean and a move for each plate, a union, and four changes of the
            // boolean of the plate. At most two of these go on into the unions.
            let most = count as usize * (5 + 4 + 2 * (count.ilog2() as usize + 1));
            assert!(steps > 2 * count as usize, "{steps} steps");
            assert!(steps <= most, "{count} plates: {steps} steps above {most}");
        }
        println!("{counts:?}");
    }
}

#[test]
fn a_ray_skips_the_parts_that_it_misses() {
    let mut parts = Parts::new();
    let root = row(&mut parts, 256, 0.0);
    // Through one of the plates, next to its hole. Along an axis and at an angle to all three.
    for dir in [Vec3::NEG_Z, Vec3::new(0.1, 0.05, -1.0).normalize()] {
        let ray = Ray::new(Vec3::new(0.35, 0.0, 0.0) - 9.0 * dir, dir);
        let hit = parts.solid(root).unwrap().trace(&ray, 0.0, 99.0).unwrap();
        assert!(hit.is_some());
        let steps = crossing::count_steps(&parts, root, &ray, 99.0);
        assert!(steps < 40, "{steps} steps");
    }

    // The ray meets the box of the ball and not the ball. Then nothing of the cutter matters.
    let ball = parts.sphere("ball", 1.0).unwrap();
    let long = frames(&mut parts, 256);
    let rest = parts.difference("rest", ball, long).unwrap();
    let both = parts.intersection("both", ball, long).unwrap();
    let way = Vec3::new(-0.3, 0.3, 0.0);
    let ray = Ray::new(Vec3::new(0.95, 0.95, 0.0) - way, way);
    for part in [rest, both] {
        assert!(parts
            .solid(part)
            .unwrap()
            .trace(&ray, 0.0, 9.0)
            .unwrap()
            .is_none());
        let steps = crossing::count_steps(&parts, part, &ray, 9.0);
        assert!(steps <= 2, "{steps} steps");
    }
}

/// Run with `cargo test --release --lib solid::tests::measure -- --ignored --nocapture`.
#[test]
#[ignore = "measures time"]
fn measure_pruning() {
    use std::hint::black_box;
    use std::time::Instant;
    const SAMPLES: usize = 41;
    let report = |name: &str, run: &mut dyn FnMut(bool)| {
        let mut times = [Vec::new(), Vec::new()];
        for sample in 0..SAMPLES * 2 {
            // On, off, off, on: a steady drift of the machine hits both alike.
            let off = sample % 4 == 1 || sample % 4 == 2;
            let start = Instant::now();
            run(!off);
            times[usize::from(off)].push(start.elapsed().as_secs_f64() * 1e3);
        }
        for (times, label) in times.iter_mut().zip(["on", "off"]) {
            times.sort_by(f64::total_cmp);
            let (median, p95) = (times[SAMPLES / 2], times[SAMPLES * 95 / 100]);
            println!("{name}, pruning {label}: median {median:.3} ms, p95 {p95:.3} ms");
        }
        println!(
            "{name}: {:.2} times as fast",
            times[1][SAMPLES / 2] / times[0][SAMPLES / 2]
        );
    };
    for count in [1, 2, 8, 64] {
        let mut parts = Parts::new();
        let root = row(&mut parts, count, 0.0);
        let solid = parts.solid(root).unwrap();
        let width = count as f32 * 0.75 + 1.0;
        let mut seed = 6;
        let points: Vec<Vec3> = (0..20_000)
            .map(|_| vector(&mut seed, 1.0) * Vec3::new(width, 1.0, 1.0))
            .collect();
        report(&format!("{count} plates, 20000 fields"), &mut |prune| {
            for &p in &points {
                if prune {
                    black_box(solid.field_at::<true>(black_box(p)));
                } else {
                    black_box(solid.field_at::<false>(black_box(p)));
                }
            }
        });
        let rays: Vec<Ray> = points[..2000]
            .iter()
            .map(|&p| {
                let origin = Vec3::new(p.x * 0.3, -3.0, 6.0);
                Ray::new(origin, p * Vec3::new(1.0, 0.6, 0.0) - origin)
            })
            .collect();
        report(&format!("{count} plates, 2000 rays"), &mut |prune| {
            for ray in &rays {
                if prune {
                    let _ = black_box(solid.trace_with::<true>(black_box(ray), 0.0, 1e3));
                } else {
                    let _ = black_box(solid.trace_with::<false>(black_box(ray), 0.0, 1e3));
                }
            }
        });
    }
}
