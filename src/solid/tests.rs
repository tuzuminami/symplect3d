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

/// Like [tangle], with every kind of shape and with edges on most of the booleans.
fn soft_tangle(parts: &mut Parts, seed: &mut u64, count: u32) -> PartId {
    let edge = |seed: &mut u64, most: f32| {
        let size = between(seed, most * 0.1, most);
        if random(seed) % 2 == 0 {
            Edge::Chamfer(size)
        } else {
            Edge::Bevel(size)
        }
    };
    if count == 1 {
        let (r, s) = (between(seed, 0.1, 0.9), between(seed, 0.2, 1.8));
        let shape = match random(seed) % 6 {
            0 => parts.cuboid("box", Vec3::new(r, s, 1.0)),
            1 => {
                let edge = edge(seed, r.min(s) * 0.45);
                parts.cuboid_with_edge("soft box", Vec3::new(r, s, 1.0), edge)
            }
            2 => parts.sphere("ball", r),
            3 => parts.cylinder("cylinder", r, s),
            4 => {
                let (a, b) = (vector(seed, 0.8), vector(seed, 0.8));
                parts.capsule("capsule", a, b, r * 0.5)
            }
            _ => parts.torus("torus", s, r.min(s * 0.9)),
        };
        let offset = vector(seed, 1.0);
        return parts.moved("moved", shape.unwrap(), offset).unwrap();
    }
    let a = soft_tangle(parts, seed, count - count / 2);
    let b = soft_tangle(parts, seed, count / 2);
    let edge = (random(seed) % 4 != 0).then(|| edge(seed, 0.5));
    let made = match (random(seed) % 5, edge) {
        (0, None) => parts.intersection("both", a, b),
        (0, Some(edge)) => parts.intersection_with_edge("both", a, b, edge),
        (1, None) => parts.difference("rest", a, b),
        (1, Some(edge)) => parts.difference_with_edge("rest", a, b, edge),
        _ => Err(SolidError::Empty),
    };
    made.unwrap_or_else(|_| match edge {
        None => parts.union("all", a, b).unwrap(),
        Some(edge) => parts.union_with_edge("all", a, b, edge).unwrap(),
    })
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

/// Something to add to a boolean that changes nothing.
#[derive(Clone, Copy, Debug)]
enum Padding {
    /// More of the right part, where the left one is not. A ray may meet it.
    Right,
    /// A part behind the end of every ray, before or after the solid.
    Before,
    After,
    /// A cutter there.
    Cutter,
    /// A box around everything.
    Within,
    /// A piece of the solid itself.
    Piece,
}

const PADDINGS: [Padding; 6] = [
    Padding::Right,
    Padding::Before,
    Padding::After,
    Padding::Cutter,
    Padding::Within,
    Padding::Piece,
];

/// A tree with padding.
struct Padded<'a> {
    parts: Parts,
    seed: u64,
    shapes: u16,
    choose: &'a mut dyn FnMut() -> Option<Padding>,
}

/// A part with padding, the same part without any, and for each surface of the first one its
/// number in the second one, or 0.
struct Twin {
    part: PartId,
    plain: PartId,
    surfaces: Vec<u16>,
}

impl Padded<'_> {
    /// A block across all rays at this height.
    fn block(&mut self, height: f32) -> PartId {
        let size = Vec3::new(30.0, 2.0, 30.0);
        let block = self.parts.cuboid("other", size).unwrap();
        let place = Vec3::Y * height;
        self.parts.moved("other", block, place).unwrap()
    }

    /// Boxes with faces at all of the places where a shape near the center may have one, and a
    /// cutter that leaves nothing of them.
    fn nothing(&mut self) -> PartId {
        let parts = &mut self.parts;
        let mut all = Vec::new();
        for axis in 0..3 {
            let mut size = Vec3::splat(20.0);
            size[axis] = 2.0;
            let wall = parts.cuboid("wall", size).unwrap();
            for place in 0..2 {
                let (mut far, mut off) = (Vec3::ZERO, Vec3::ZERO);
                far[axis] = place as f32;
                let wall = parts.moved("wall", wall, far).unwrap();
                for step in 0..9 {
                    off[axis] = step as f32 / (1_u64 << 32) as f32;
                    all.push(parts.moved("wall", wall, off).unwrap());
                }
            }
        }
        let walls = join(parts, &all);
        let cutter = parts.cuboid("other", Vec3::splat(26.0)).unwrap();
        parts.difference("nothing", walls, cutter).unwrap()
    }

    /// Whole coordinates, off by a few steps of 0.23 nm along one axis.
    fn shape(&mut self) -> Twin {
        let (parts, seed) = (&mut self.parts, &mut self.seed);
        let mut whole = |count: u64| (random(seed) % count) as f32;
        let shape = if whole(4) == 0.0 {
            parts.sphere("ball", 5.0)
        } else {
            let size = Vec3::new(whole(3), whole(3), whole(3)) + Vec3::ONE;
            parts.cuboid("block", 2.0 * size)
        };
        let place = Vec3::new(whole(6), whole(6), whole(6)) - Vec3::splat(3.0);
        let mut off = Vec3::ZERO;
        off[whole(3) as usize] = whole(9) / (1_u64 << 32) as f32;
        let part = parts.moved("moved", shape.unwrap(), place).unwrap();
        self.shapes += 1;
        let part = parts.moved("moved", part, off).unwrap();
        Twin {
            part,
            plain: part,
            surfaces: vec![self.shapes],
        }
    }

    fn tree(&mut self, count: u32) -> Twin {
        if count == 1 {
            return self.shape();
        }
        let a = self.tree(count - count / 2);
        let mut b = self.tree(count / 2);
        let mut surfaces = a.surfaces;
        surfaces.append(&mut b.surfaces);
        let way = random(&mut self.seed) % 5;
        let padding = (self.choose)();
        let other = match padding {
            Some(Padding::Right) => self.block(12.0),
            _ => self.block(40.0),
        };
        let parts = &mut self.parts;
        let both = parts.intersection("both", a.plain, b.plain);
        let (plain, part) = if let (true, Ok(both)) = (way < 2, both) {
            if let Some(Padding::Right) = padding {
                b.part = parts.union("padded", b.part, other).unwrap();
                surfaces.push(0);
            }
            (both, parts.intersection("both", a.part, b.part))
        } else if way == 2 {
            if let Some(Padding::Right) = padding {
                b.part = parts.union("padded", b.part, other).unwrap();
                surfaces.push(0);
            }
            let rest = parts.difference("rest", a.plain, b.plain).unwrap();
            (rest, parts.difference("rest", a.part, b.part))
        } else {
            let all = parts.union("all", a.plain, b.plain).unwrap();
            (all, parts.union("all", a.part, b.part))
        };
        let part = part.unwrap();
        let part = match padding {
            None | Some(Padding::Right) => Ok(part),
            Some(Padding::Before) => {
                surfaces.insert(0, 0);
                parts.union("padded", other, part)
            }
            Some(Padding::After) => parts.union("padded", part, other),
            Some(Padding::Cutter) => parts.difference("padded", part, other),
            Some(Padding::Within) => {
                let all = parts.cuboid("other", Vec3::splat(26.0)).unwrap();
                parts.intersection("padded", part, all)
            }
            Some(Padding::Piece) => {
                let small = parts.cuboid("other", Vec3::splat(3.0)).unwrap();
                let piece = parts.intersection("other", part, small);
                piece.map_or(Ok(part), |piece| parts.union("padded", part, piece))
            }
        };
        let part = part.unwrap();
        surfaces.resize(usize::from(parts.node(part).surfaces), 0);
        Twin {
            part,
            plain,
            surfaces,
        }
    }
}

#[test]
fn what_changes_nothing_does_not_change_a_bit() {
    let (mut hits, mut close) = (0, 0);
    for case in 0..160 {
        let mut mix = 1000 + case;
        let mut some = || PADDINGS.get((random(&mut mix) % 9) as usize).copied();
        let mut choices: Vec<Box<dyn FnMut() -> Option<Padding> + '_>> = vec![Box::new(|| None)];
        for padding in PADDINGS {
            choices.push(Box::new(move || Some(padding)));
        }
        choices.push(Box::new(&mut some));
        let last = choices.len();
        if case % 4 == 0 {
            choices.push(Box::new(|| None));
        }
        let shift = Vec3::new(0.0, -4096.0, 262_144.0) * [0.0, 1.0][case as usize % 2];
        let solids = choices.iter_mut().enumerate().map(|(i, choose)| {
            let mut padded = Padded {
                parts: Parts::new(),
                seed: case,
                shapes: 0,
                choose,
            };
            let Twin {
                mut part,
                mut surfaces,
                ..
            } = padded.tree(2 + case as u32 % 15);
            if i == last {
                let nothing = padded.nothing();
                part = padded.parts.union("padded", part, nothing).unwrap();
                surfaces.resize(usize::from(padded.parts.node(part).surfaces), 0);
            }
            let root = padded.parts.moved("shift", part, shift).unwrap();
            (padded.parts, root, surfaces)
        });
        let solids: Vec<(Parts, PartId, Vec<u16>)> = solids.collect();
        let mut seed = 5000 + case;
        for _ in 0..100 {
            let mut whole =
                |low: i32, count: u64| (low + (random(&mut seed) % count) as i32) as f32;
            let way = Vec3::new(whole(-2, 5), whole(-2, 5), whole(-2, 5));
            if way == Vec3::ZERO {
                continue;
            }
            let target = Vec3::new(whole(-4, 9), whole(-4, 9), whole(-4, 9));
            // Near or far away, always with a range of 30 m around the solid.
            let back = [6.0, 131_072.0][whole(0, 2) as usize];
            let ray = Ray::new(shift + target - way * back, way);
            let start = back * way.length() - 12.0;
            let range = (start.max(0.0), start.max(0.0) + 30.0);
            let mut answers = solids.iter().flat_map(|(parts, root, surfaces)| {
                let solid = parts.solid(*root).unwrap();
                let on = bits(solid.trace_with::<true>(&ray, range.0, range.1));
                let off = bits(solid.trace_with::<false>(&ray, range.0, range.1));
                let source = |(hit, id): ([u32; 7], u16)| (hit, surfaces[usize::from(id) - 1]);
                [on.map(source), off.map(source)]
            });
            let first = answers.next().unwrap();
            for (i, answer) in answers.enumerate() {
                assert_eq!(answer, first, "case {case}, {ray:?}, {}", i + 1);
            }
            hits += u32::from(first.is_some());
            close += u32::from(back > 6.0 && first.is_some());
        }
    }
    assert!(hits > 5000 && close > 2500, "{hits} {close}");
}

/// Trees of shapes with faces a few steps apart, and the same trees written in other ways.
mod close_places {
    use super::*;
    use crossing::crossings;

    /// Places of the reference per meter.
    const FINE: f64 = (1_u128 << 80) as f64;
    /// Places of [crossing] in those of the reference.
    const PLACE: i128 = 1 << 40;

    #[derive(Clone, Copy, PartialEq)]
    enum Way {
        Or,
        And,
        Not,
    }

    #[derive(Clone)]
    enum Tree {
        Leaf(usize),
        Node(Way, Box<Tree>, Box<Tree>),
    }

    use Way::{And, Not, Or};

    fn node(way: Way, a: Tree, b: Tree) -> Tree {
        Tree::Node(way, Box::new(a), Box::new(b))
    }

    /// A tree of the leaves from `first` on.
    fn plant(seed: &mut u64, first: usize, count: usize) -> Tree {
        if count == 1 {
            return Tree::Leaf(first);
        }
        // Half of the trees are balanced, and the others lists that lean to either side.
        let left = [count / 2, count / 2, 1, count - 1][(random(seed) % 4) as usize];
        let way = [Or, Or, And, And, Not][(random(seed) % 5) as usize];
        let (a, b) = (
            plant(seed, first, left),
            plant(seed, first + left, count - left),
        );
        node(way, a, b)
    }

    /// The same way over and over, in any order.
    fn chain(seed: &mut u64, way: Way, first: usize, count: usize) -> Tree {
        if count == 1 {
            return Tree::Leaf(first);
        }
        let left = [1, count / 2, count - 1][(random(seed) % 3) as usize];
        let a = chain(seed, way, first, left);
        node(way, a, chain(seed, way, first + left, count - left))
    }

    impl Tree {
        fn size(&self) -> usize {
            match self {
                Self::Leaf(_) => 1,
                Self::Node(_, a, b) => a.size() + b.size(),
            }
        }

        fn holds(&self, leaf: &dyn Fn(usize) -> bool) -> bool {
            match self {
                Self::Leaf(i) => leaf(*i),
                Self::Node(Or, a, b) => a.holds(leaf) || b.holds(leaf),
                Self::Node(And, a, b) => a.holds(leaf) && b.holds(leaf),
                Self::Node(Not, a, b) => a.holds(leaf) && !b.holds(leaf),
            }
        }

        /// The same set by the laws of sets, with the leaves in another order and with parts that
        /// change nothing. There are `count` leaves to choose from.
        fn rewritten(self, seed: &mut u64, count: usize) -> Self {
            let Self::Node(way, a, b) = self else {
                return self;
            };
            let (a, b) = (a.rewritten(seed, count), b.rewritten(seed, count));
            let mut any = || {
                let size = 1 + random(seed) as usize % 3;
                let first = random(seed) as usize % count;
                plant(seed, first, size.min(count - first))
            };
            let (x, y) = (any(), any());
            let small = a.size() + b.size() < 9;
            match (random(seed) % 12, way, a, b) {
                (0..=2, Or | And, a, b) => node(way, b, a),
                (3 | 4, Or | And, Self::Node(other, a, b), c) if other == way => {
                    node(way, *a, node(way, *b, c))
                }
                (3 | 4, Or | And, a, Self::Node(other, b, c)) if other == way => {
                    node(way, node(way, a, *b), *c)
                }
                (3 | 4, Not, Self::Node(Not, a, b), c) => node(Not, *a, node(Or, *b, c)),
                (3 | 4, Not, a, Self::Node(Or, b, c)) => node(Not, node(Not, a, *b), *c),
                (5, And, a, Self::Node(Or, b, c)) if small => {
                    node(Or, node(And, a.clone(), *b), node(And, a, *c))
                }
                (5, Not, a, Self::Node(And, b, c)) if small => {
                    node(Or, node(Not, a.clone(), *b), node(Not, a, *c))
                }
                (6, _, a, b) if small => {
                    let all = node(way, a, b);
                    node(Or, all.clone(), node(And, all, x))
                }
                (7, _, a, b) if small => {
                    let all = node(way, a, b);
                    node(And, all.clone(), node(Or, x, all))
                }
                (8, _, a, b) => {
                    let nothing = node(Not, x.clone(), node(Or, y, x));
                    node(Or, nothing, node(way, a, b))
                }
                (9, _, a, b) => {
                    let nothing = node(Not, x.clone(), node(Or, x, y));
                    node(Not, node(way, a, b), nothing)
                }
                (_, _, a, b) => node(way, a, b),
            }
        }
    }

    /// A tree as a solid, and the leaf of every surface.
    struct Built {
        parts: Parts,
        root: PartId,
        leaves: Vec<usize>,
    }

    impl Built {
        fn new(parts: &Parts, shapes: &[PartId], tree: &Tree, shift: Vec3) -> Option<Self> {
            let mut built = Self {
                parts: parts.clone(),
                root: shapes[0],
                leaves: Vec::new(),
            };
            let root = built.grow(shapes, tree).and_then(|root| {
                let parts = &mut built.parts;
                parts.moved("shift", root, shift)
            });
            match root {
                Ok(root) => Some(Self { root, ..built }),
                Err(SolidError::Depth) => None,
                Err(error) => panic!("{error}"),
            }
        }

        fn grow(&mut self, shapes: &[PartId], tree: &Tree) -> Result<PartId, SolidError> {
            match tree {
                Tree::Leaf(i) => {
                    let surfaces = self.parts.node(shapes[*i]).surfaces;
                    self.leaves.extend((0..surfaces).map(|_| *i));
                    // A new part each time, since a part without itself is refused.
                    self.parts.moved("leaf", shapes[*i], Vec3::ZERO)
                }
                Tree::Node(way, a, b) => {
                    let (a, b) = (self.grow(shapes, a)?, self.grow(shapes, b)?);
                    match way {
                        Or => self.parts.union("or", a, b),
                        And => self.parts.intersection("and", a, b),
                        Not => self.parts.difference("not", a, b),
                    }
                }
            }
        }

        fn trace(&self, ray: &Ray, a: f32, b: f32) -> Option<Hit> {
            let solid = self.parts.solid(self.root).unwrap();
            let hit = solid.trace_with::<true>(ray, a, b);
            assert_eq!(bits(hit), bits(solid.trace_with::<false>(ray, a, b)));
            let hit = hit.unwrap();
            assert!(hit.is_none_or(|hit| (a..=b).contains(&hit.t)), "{hit:?}");
            hit
        }
    }

    /// Where the line y = z = 0 goes into a shape and out of it.
    type Chord = [i128; 2];

    /// A shape with a face within 16 steps of the origin.
    fn shape(parts: &mut Parts, seed: &mut u64, step: f32) -> (PartId, Chord) {
        let mut pick = |count: u64| (random(seed) % count) as f32;
        let face = (pick(129) - 64.0) * step * 0.25;
        // Whether the shape is behind the face or before it.
        let side = [1.0, -1.0][pick(2) as usize];
        let (shape, center, half) = match pick(5) as u32 {
            0 | 1 => {
                // The line is just below the top of a ball.
                let depth = (1.0 + pick(64)) / (1_u64 << 59) as f32;
                let below = f64::from(depth);
                let half = (below * (2.0 - below)).sqrt();
                let center = Vec3::new(face + side * half as f32, 0.0, 0.0);
                let ball = parts.sphere("top", 1.0).unwrap();
                let ball = parts.moved("top", ball, Vec3::NEG_Y).unwrap();
                let ball = parts.moved("top", ball, Vec3::Y * depth).unwrap();
                (ball, center, half)
            }
            2 => (parts.sphere("ball", 1.0).unwrap(), Vec3::X * side, 1.0),
            _ => {
                let size = Vec3::new(2.0, 6.0, 6.0);
                (parts.cuboid("box", size).unwrap(), Vec3::X * side, 1.0)
            }
        };
        let (mut part, mut middle) = (parts.moved("at", shape, center).unwrap(), center.x.into());
        if half == 1.0 {
            part = parts.moved("at", part, Vec3::X * face).unwrap();
            middle += f64::from(face);
        }
        // Another piece away from the line, so that the boxes of any two shapes overlap.
        let stud = parts.cuboid("stud", Vec3::new(6.0, 0.5, 0.5)).unwrap();
        let stud = parts.moved("stud", stud, Vec3::Y * -4.0).unwrap();
        part = parts.union("leaf", part, stud).unwrap();
        // The square root has an error of 2^-76 m, and the rest has none.
        let [middle, half] = [middle, half].map(|x: f64| (x * FINE) as i128);
        (part, [middle - half, middle + half])
    }

    /// The crossings of the whole solid on the line, in order.
    fn reference(tree: &Tree, chords: &[Chord]) -> Vec<i128> {
        let mut places: Vec<i128> = chords.iter().flatten().copied().collect();
        places.sort_unstable();
        places.dedup();
        let mut inside = false;
        places.retain(|&place| {
            let holds = |i: usize| chords[i][0] <= place && place < chords[i][1];
            let before = std::mem::replace(&mut inside, tree.holds(&holds));
            inside != before
        });
        places
    }

    #[derive(Default, Debug)]
    pub(super) struct Count {
        pub(super) rays: u32,
        pub(super) hits: u32,
        pub(super) splits: u32,
        pub(super) rewritten: u32,
        /// Crossings that belong to another shape when the order changes.
        pub(super) ties: u32,
        /// Ranges that the reference decides, and those too close to call.
        pub(super) compared: u32,
        pub(super) close: u32,
    }

    impl Count {
        pub(super) fn add(self, other: Self) -> Self {
            Self {
                rays: self.rays + other.rays,
                hits: self.hits + other.hits,
                splits: self.splits + other.splits,
                rewritten: self.rewritten + other.rewritten,
                ties: self.ties + other.ties,
                compared: self.compared + other.compared,
                close: self.close + other.close,
            }
        }
    }

    pub(super) fn check(case: u64) -> Count {
        let (seed, mut count) = (&mut (case << 20), Count::default());
        let size = 2 + random(seed) as usize % [6, 40][case as usize % 2];
        // From 1024 places to one.
        let step = 1.0 / (1_u64 << [30, 35, 38, 40][case as usize / 2 % 4]) as f32;
        let mut parts = Parts::new();
        let (shapes, chords): (Vec<PartId>, Vec<Chord>) =
            (0..size).map(|_| shape(&mut parts, seed, step)).unzip();
        let tree = match random(seed) % 4 {
            0 => chain(seed, [Or, And][case as usize / 8 % 2], 0, size),
            1 if size > 2 => {
                let (a, b) = [(Or, And), (Or, Not), (And, Or), (And, Not)][case as usize / 8 % 4];
                let all = chain(seed, a, 1, size - 1);
                match b {
                    Not => node(b, Tree::Leaf(0), all),
                    _ => node(b, all, Tree::Leaf(0)),
                }
            }
            _ => plant(seed, 0, size),
        };
        let mut trees = vec![tree.clone()];
        for _ in 0..3 {
            trees.push(tree.clone().rewritten(seed, size));
        }

        let far = MAX_COORDINATE - 8.0;
        let back = 1.0 / (1_u32 << 25) as f32;
        let rays = [(0.0, 4.0), (0.0, back), (far, MAX_COORDINATE)].map(|(shift, back)| {
            let ray = Ray::new(Vec3::X * -back, Vec3::X);
            (Vec3::X * shift, ray, back + shift, true)
        });
        let mut rays = rays.to_vec();
        for back in [back, 1.0, 1_048_576.0] {
            // At an angle, through the origin.
            let dir = vector(seed, 1.0).normalize();
            if dir.x.abs() > 0.1 {
                let origin = dir * -back;
                rays.push((Vec3::ZERO, Ray { origin, dir }, back, false));
            }
        }
        for (shift, ray, middle, straight) in rays {
            let what = || format!("case {case}, {shift}, {ray:?}");
            let end = middle + 8.0;
            let built = trees.iter();
            let built: Vec<Built> = built
                .filter_map(|tree| Built::new(&parts, &shapes, tree, shift))
                .collect();
            let places = |built: &Built| crossings::<false>(&built.parts, built.root, &ray, end);
            // What each shape alone says.
            let alone: Vec<Vec<i64>> = (0..size)
                .map(|i| {
                    let leaf = Built::new(&parts, &shapes, &Tree::Leaf(i), shift).unwrap();
                    places(&leaf).iter().map(|&(place, _)| place).collect()
                })
                .collect();
            let first = places(&built[0]);
            for other in &built {
                let list = places(other);
                assert_eq!(list.len(), first.len(), "{}", what());
                for (&(place, surface), &(known, source)) in list.iter().zip(&first) {
                    assert_eq!(place, known, "{}", what());
                    // Any other surface has to be there as well.
                    let leaf = other.leaves[usize::from(surface) - 1];
                    assert!(alone[leaf].contains(&place), "{}", what());
                    let source = built[0].leaves[usize::from(source) - 1];
                    count.ties += u32::from(leaf != source);
                }
            }
            count.rewritten += built.len() as u32 - 1;

            // Ranges with ends at the crossings and between them.
            let mut ends = vec![0.0, end];
            for _ in 0..6 {
                let list = &alone[random(seed) as usize % size];
                if let Some(&place) = list.get(random(seed) as usize % 2) {
                    let t = (place as f64 / (1_u64 << 40) as f64) as f32;
                    let t = f32::from_bits(
                        (t.max(0.0).to_bits() + random(seed) as u32 % 3).saturating_sub(1),
                    );
                    ends.push(t.clamp(0.0, end));
                }
            }
            ends.sort_by(f32::total_cmp);
            let what_is = |built: &Built, a: f32, b: f32| {
                let hit = built.trace(&ray, a, b);
                hit.map(|hit| (hit.t.to_bits(), hit.position.to_array().map(f32::to_bits)))
            };
            for (i, &start) in ends.iter().enumerate() {
                let hit = built[0].trace(&ray, start, end);
                let key = what_is(&built[0], start, end);
                for other in &built[1..] {
                    assert_eq!(what_is(other, start, end), key, "{} from {start}", what());
                }
                for &middle in &ends[i..] {
                    let parts = built[0].trace(&ray, start, middle);
                    let parts = parts.or_else(|| built[0].trace(&ray, middle, end));
                    assert_eq!(bits(Ok(parts)), bits(Ok(hit)), "{} {middle}", what());
                    count.splits += 1;
                }
                count.rays += 1;
                count.hits += u32::from(hit.is_some());
                if !straight {
                    continue;
                }
                let exact = |x: f32| (f64::from(x) * FINE) as i128;
                let all = reference(&tree, &chords);
                let all: Vec<i128> = all.iter().map(|x| x + exact(middle)).collect();
                // The square root of a shape errs by less than 2^-76 m.
                let apart = |a: i128, b: i128| (a - b).abs() >= PLACE + 64;
                if all.windows(2).any(|pair| !apart(pair[0], pair[1]))
                    || all.iter().any(|&place| !apart(place, exact(start)))
                {
                    count.close += 1;
                    continue;
                }
                count.compared += 1;
                let next = all.iter().find(|&&place| place > exact(start));
                let Some((hit, &next)) = hit.zip(next) else {
                    assert_eq!(hit.is_some(), next.is_some(), "{} from {start}", what());
                    continue;
                };
                let t = next as f64 / FINE;
                let most = 1e-12 + t * f64::from(ROUNDOFF);
                assert!(
                    (f64::from(hit.t) - t).abs() <= most,
                    "{}: {t} {hit:?}",
                    what()
                );
                let leaf = built[0].leaves[usize::from(hit.surface_id) - 1];
                let mut own = chords[leaf].iter().map(|x| x + exact(middle));
                assert!(own.any(|place| (place - next).abs() <= PLACE), "{}", what());
            }
        }
        count
    }

    /// One unit of the exact reference below is 2^-78 m.
    const UNIT: u32 = 78;

    /// The offsets whose exact sum is a number of units. None of them is below 2^-60 m.
    pub(super) fn offsets(mut units: i128) -> Vec<f32> {
        let least = 1_i128 << (UNIT - 60);
        let mut all = Vec::new();
        while units != 0 {
            let part = if units.abs() < least {
                // What is left then has few digits.
                -units.signum() * least
            } else {
                units
            } as f32;
            all.push(part);
            units -= part as i128;
        }
        let meters = |x: f32| (f64::from(x) / (1_u128 << UNIT) as f64) as f32;
        all.into_iter().map(meters).collect()
    }

    /// A shape with its surface next to a point on the ray.
    enum Near {
        /// From the point of contact to the center, in units.
        Ball([i128; 3]),
        /// The side of the face on which the box is, and 0 for the axes of other faces.
        Box([i128; 3]),
    }

    struct Contact {
        shape: Near,
        /// From the point on the ray to the point of contact, in units.
        miss: [i128; 3],
    }

    impl Contact {
        /// Whether the shape holds a place `steps` places behind the point. The direction is in
        /// 1/256. A ray in the plane of a face is above it on the axes of `above`.
        fn holds(&self, dir: [i128; 3], steps: i128, above: usize) -> bool {
            // From the point of contact to the place.
            let way = [0, 1, 2].map(|i| ((dir[i] * steps) << (UNIT - 48)) - self.miss[i]);
            let dot = |a: [i128; 3], b: [i128; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            match self.shape {
                Near::Ball(center) => {
                    // |way - center|² - |center|², and half its slope.
                    let outside = dot(way, way) - 2 * dot(way, center);
                    let slope = dot(way, dir) - dot(center, dir);
                    outside < 0 || (outside == 0 && slope < 0)
                }
                Near::Box(sides) => (0..3).all(|i| {
                    let (inner, goes) = (way[i] * sides[i], dir[i] * sides[i]);
                    let up = (above >> i) & 1 != 0;
                    let level = if goes == 0 {
                        up == (sides[i] > 0)
                    } else {
                        goes > 0
                    };
                    sides[i] == 0 || inner > 0 || (inner == 0 && level)
                }),
            }
        }
    }

    /// The leaf of the surface where a tree changes, by the rule that the left part comes first.
    fn owner(tree: &Tree, changes: &dyn Fn(&Tree) -> bool) -> usize {
        match tree {
            Tree::Leaf(i) => *i,
            Tree::Node(_, a, b) => owner(if changes(a) { a } else { b }, changes),
        }
    }

    /// Solids whose surfaces meet at one of the fixed places of a ray, or next to it.
    /// Returns how many of them the ray enters or leaves there, and how many shapes change at
    /// the same place as another one.
    pub(super) fn check_contacts(case: u64) -> (u32, u32) {
        let seed = &mut (case << 20);
        // A direction with few digits. Some rays are parallel to one or two planes.
        let flat = random(seed) % 12;
        let dir = loop {
            let dir = [0, 1, 2].map(|i| {
                let x = i128::from(random(seed) % 513) - 256;
                if flat == i || flat == i + 3 || (flat < 3 && flat == (i + 1) % 3) {
                    0
                } else {
                    x
                }
            });
            let square: i128 = dir.iter().map(|x| x * x).sum();
            if (64_300..66_800).contains(&square) {
                break dir;
            }
        };
        let size = (1_u64 << (random(seed) % 20)) as f32;
        let origin = vector(seed, size);
        let ray = Ray {
            origin,
            dir: Vec3::from_array(dir.map(|x| x as f32 / 256.0)),
        };
        // The point is at the place with this number.
        let number = 64 + i128::from(random(seed) >> 1) % (1 << (20 + random(seed) % 39));
        let origin = origin.to_array();
        let point = [0, 1, 2].map(|i| {
            let from = f64::from(origin[i]) * (1_u128 << UNIT) as f64;
            from as i128 + ((dir[i] * (8 * number + 3)) << (UNIT - 51))
        });

        let count = 2 + random(seed) as usize % 4;
        let mut parts = Parts::new();
        // Every shape gets this piece beside the ray, so that the boxes of any two overlap.
        let beside = ray.dir.any_orthonormal_vector() * 8.0;
        let stud = parts.cuboid("stud", Vec3::ONE).unwrap();
        let stud = parts.moved("stud", stud, beside).unwrap();
        let mut contacts = Vec::new();
        let mut shapes = Vec::new();
        for _ in 0..count {
            let mut miss = [0; 3];
            if random(seed) % 2 == 0 {
                // Half of them are so small that only the exact numbers tell the side.
                let (digits, shift) = [(16, 1), (4096, 26)][random(seed) as usize % 2];
                let digits = 1 + i128::from(random(seed) % digits);
                let way = [digits, -digits][random(seed) as usize % 2];
                miss[random(seed) as usize % 3] = way << (random(seed) % shift);
            }
            let side = |seed: &mut u64| [1, -1][random(seed) as usize % 2];
            let (part, shape, center) = if random(seed) % 2 == 0 {
                // The squares of the first three add up to that of the last one.
                let [x, y, z, radius] = [
                    [1, 0, 0, 1],
                    [3, 4, 0, 5],
                    [1, 2, 2, 3],
                    [2, 3, 6, 7],
                    [1, 4, 8, 9],
                    [4, 4, 7, 9],
                ][random(seed) as usize % 6];
                let scale =
                    (1 + random(seed) % 1024) as f32 / (1_u32 << (random(seed) % 12)) as f32;
                let scale = scale / 256.0;
                let mut center = [x, y, z].map(|x: i128| x * side(seed));
                center.rotate_left(random(seed) as usize % 3);
                let units = (f64::from(scale) * (1_u128 << UNIT) as f64) as i128;
                let ball = parts.sphere("ball", radius as f32 * scale).unwrap();
                (
                    ball,
                    Near::Ball(center.map(|x| x * units)),
                    center.map(|x| x as f32 * scale),
                )
            } else {
                // A face, an edge or a corner.
                let mut sides = [0; 3];
                for _ in 0..1 + random(seed) % 3 {
                    sides[random(seed) as usize % 3] = side(seed);
                }
                let block = parts.cuboid("block", Vec3::splat(4.0)).unwrap();
                (block, Near::Box(sides), sides.map(|x| 2.0 * x as f32))
            };
            let part = parts
                .moved("center", part, Vec3::from_array(center))
                .unwrap();
            let mut part = parts.union("leaf", part, stud).unwrap();
            for way in [point, miss] {
                let way = way.map(offsets);
                for i in 0..way.iter().map(Vec::len).max().unwrap() {
                    let offset = [0, 1, 2].map(|axis| way[axis].get(i).copied().unwrap_or(0.0));
                    let offset = Vec3::from_array(offset);
                    part = parts.moved("contact", part, offset).unwrap();
                }
            }
            contacts.push(Contact { shape, miss });
            shapes.push(part);
        }

        let (mut met, mut ties) = (0, 0);
        for _ in 0..4 {
            let tree = plant(seed, 0, count);
            let built = Built::new(&parts, &shapes, &tree, Vec3::ZERO).unwrap();
            let end = 4.2e6;
            let list = crossings::<true>(&built.parts, built.root, &ray, end);
            let all = crossings::<false>(&built.parts, built.root, &ray, end);
            // What is before the range only tells whether the ray begins inside.
            let in_range = |list: &[(i64, u16)]| {
                let (before, rest) = list.split_at(list.partition_point(|change| change.0 < 0));
                (before.len() % 2, rest.to_vec())
            };
            assert_eq!(in_range(&list), in_range(&all), "case {case}");
            let holds = |tree: &Tree, steps: i128| {
                (0..8).all(|above| tree.holds(&|i| contacts[i].holds(dir, steps, above)))
            };
            for steps in -6..=6 {
                let place = i64::try_from(number + steps).unwrap();
                let before = list.iter().filter(|change| change.0 <= place).count();
                let what = || format!("case {case}, {steps} of {list:?}");
                assert_eq!(before % 2 == 1, holds(&tree, steps), "{}", what());
                let changes = |tree: &Tree| holds(tree, steps) != holds(tree, steps - 1);
                if !changes(&tree) {
                    continue;
                }
                met += 1;
                let here = (0..count).filter(|&i| changes(&Tree::Leaf(i))).count();
                ties += here.saturating_sub(1) as u32;
                let found = list.iter().find(|change| change.0 == place).unwrap();
                // Along a face, the sides of it have their own order.
                if dir.iter().all(|&x| x != 0) {
                    let leaf = built.leaves[usize::from(found.1) - 1];
                    assert_eq!(leaf, owner(&tree, &changes), "{}", what());
                }
            }

            // The distance is the nearest `f32` to the place.
            let hit = built.trace(&ray, 0.0, end);
            let place = list.iter().find(|change| change.0 > 0);
            assert_eq!(hit.is_some(), place.is_some(), "case {case}");
            if let Some((hit, &(place, _))) = hit.zip(place) {
                let away = |t: f32| {
                    let t = (f64::from(t) * (1_u128 << UNIT) as f64) as i128;
                    (t - (i128::from(place) << (UNIT - 40))).abs()
                };
                for next in [hit.t.to_bits() - 1, hit.t.to_bits() + 1].map(f32::from_bits) {
                    assert!(away(hit.t) <= away(next), "case {case}: {} {place}", hit.t);
                }
            }
        }
        (met, ties)
    }
}

#[test]
fn contacts_at_the_fixed_places_follow_exact_numbers() {
    let counts = (0..3000).map(close_places::check_contacts);
    let (met, ties) = counts.fold((0, 0), |sum, next| (sum.0 + next.0, sum.1 + next.1));
    // The seeds are fixed, so this only fails if the cases stop reaching what they are for.
    assert!(met > 5000 && ties > 5000, "{met} {ties}");
}

#[test]
fn a_ball_almost_along_the_ray_holds_the_place_where_it_begins() {
    use close_places::offsets;
    // The direction and the way to the center are a few whole numbers whose products almost
    // cancel: 4379 * 16774012 * 2^11 - 9587820 * 15689965 = 4. So the ray is inside for
    // 2^-75 m only, which is less than the error of the two crossings.
    let dir = [16_774_012_i64 << 11, -15_689_965, 0];
    let ray = Ray {
        origin: Vec3::ZERO,
        dir: Vec3::from_array(dir.map(|x| (x as f64 / (1_u64 << 35) as f64) as f32)),
    };
    let meters = |x: i32| x as f32 / (1_u64 << 43) as f32;
    let way = Vec3::new(meters(4379), meters(9_587_820), 0.0);
    for number in [1000, 1 << 30, (1 << 50) + 1] {
        // The place with this number is exactly on the ball. The ray enters there or leaves.
        let [x, y, _] = dir.map(|x| offsets(i128::from(x) * (8 * number + 3)));
        let place = (0..x.len().max(y.len())).map(|i| {
            let [x, y] = [&x, &y].map(|all| all.get(i).copied().unwrap_or(0.0));
            Vec3::new(x, y, 0.0)
        });
        let place: Vec<Vec3> = place.collect();
        for (side, enters) in [(1.0, true), (-1.0, false)] {
            let mut parts = Parts::new();
            let ball = parts.sphere("ball", meters(9_587_821)).unwrap();
            let ball = moved_by(&mut parts, ball, &place);
            let ball = moved_by(&mut parts, ball, &[way * side]);
            let number = number as i64;
            let all = [(number, 1), (number + 1, 1)];
            let list = crossing::crossings::<true>(&parts, ball, &ray, 4e6);
            assert_eq!(list, all[..if enters { 2 } else { 0 }], "{number}");
        }
    }
}

#[test]
fn close_places_follow_the_laws_of_sets() {
    let counts = (0..96).map(close_places::check);
    let count = counts.reduce(close_places::Count::add).unwrap();
    // The seeds are fixed, so these only fail if the cases stop reaching what they are for.
    assert!(count.rays > 4000 && count.hits > 1800, "{count:?}");
    assert!(count.splits > 18_000 && count.rewritten > 1500, "{count:?}");
    assert!(count.ties > 30 && count.compared > 2000, "{count:?}");
    assert!(count.close < count.compared / 10, "{count:?}");
}

/// Run with `cargo test --release --lib solid::tests::many_close -- --ignored --nocapture`.
#[test]
#[ignore = "takes a minute"]
fn many_close_places_follow_the_laws_of_sets() {
    use rayon::prelude::*;
    let counts = (1000..60_000).into_par_iter().map(close_places::check);
    let count = counts.reduce(Default::default, close_places::Count::add);
    println!("{count:?}");
}

/// The distance between two of the fixed places on a ray, and where the first of them is.
const GAP: f64 = 1.0 / (1_u64 << 40) as f64;
const FIRST_PLACE: f64 = 0.375 * GAP;

/// A copy of a part, moved by the exact sum of the offsets.
fn moved_by(parts: &mut Parts, part: PartId, offsets: &[Vec3]) -> PartId {
    offsets.iter().fold(part, |part, &offset| {
        parts.moved("part", part, offset).unwrap()
    })
}

#[test]
fn a_piece_or_a_gap_counts_if_it_holds_a_place() {
    let ray = Ray::new(Vec3::NEG_X, Vec3::X);
    for (from, width) in (0..16).flat_map(|from| (1..20).map(move |width| (from, width))) {
        let mut parts = Parts::new();
        let cube = parts.cuboid("cube", Vec3::ONE).unwrap();
        // The cube before a face or behind it, which is at some eighths of a distance.
        let mut block = |side: f32, eighths: u8| {
            let face = f32::from(eighths) * (GAP * 0.125) as f32;
            moved_by(&mut parts, cube, &[Vec3::X * side * 0.5, Vec3::X * face])
        };
        let (before, after) = (block(-1.0, from), block(1.0, from + width));
        let (begins, ends) = (block(1.0, from), block(-1.0, from + width));
        let piece = parts.intersection("piece", begins, ends).unwrap();
        let around = parts.union("around", before, after).unwrap();
        let [piece, gap] = [(piece, 0.0), (around, 0.5)].map(|(part, start)| {
            let hit = parts.solid(part).unwrap().trace(&ray, start, 1.25);
            hit.unwrap().map(|hit| (hit.t, hit.surface_id))
        });
        // A place at the start belongs to the piece, and one at the end does not.
        let stays = (from..from + width).any(|eighths| eighths % 8 == 3);
        assert!(stays || width < 8);
        let stays = stays.then_some((1.0, 1));
        assert_eq!((piece, gap), (stays, stays), "{width} eighths from {from}");
    }
}

#[test]
fn a_contact_next_to_a_fixed_place_leaves_neither_a_seam_nor_a_film() {
    // A box ends where a ball begins, closer to a fixed place than the error of the ball.
    let mut seed = 9;
    let ray = Ray::new(Vec3::X * -MAX_COORDINATE, Vec3::X);
    for case in 0..400 {
        // The last two add up to less than 2^-61 m, and to nothing in every fourth case.
        let tiny = 1.0 / (1_u64 << 58) as f32;
        let near = [0.0, between(&mut seed, -0.0625, 0.0625)][usize::from(case % 4 != 0)];
        let count = (random(&mut seed) % 4096) as f32;
        let place = [
            MAX_COORDINATE - 8.0,
            count * GAP as f32,
            FIRST_PLACE as f32,
            tiny,
            (near - 1.0) * tiny,
        ]
        .map(|x| Vec3::X * x);

        // The ray goes through the ball 4 units beside its center, so it is inside for 6 units.
        let unit = 1.0 / 256.0;
        let mut parts = Parts::new();
        let ball = parts.sphere("ball", 5.0 * unit).unwrap();
        let ball = moved_by(&mut parts, ball, &[Vec3::new(3.0, 4.0, 0.0) * unit]);
        let ball = moved_by(&mut parts, ball, &place);
        let block = parts.cuboid("block", Vec3::splat(4.0)).unwrap();
        let block = moved_by(&mut parts, block, &[Vec3::X * -2.0]);
        let block = moved_by(&mut parts, block, &place);
        let both = parts.union("both", block, ball).unwrap();
        let common = parts.intersection("common", block, ball).unwrap();

        let list = |part| {
            let all = crossing::crossings::<false>(&parts, part, &ray, 4e6);
            assert_eq!(crossing::crossings::<true>(&parts, part, &ray, 4e6), all);
            all.into_iter().map(|change| change.1).collect::<Vec<_>>()
        };
        assert_eq!(list(both), [1, 2], "case {case}");
        assert_eq!(list(common), [], "case {case}");
    }
}

#[test]
fn slanted_rays_along_the_top_of_a_ball_keep_all_digits() {
    // Along (3, 4) and with a length of 255/256, both as exact numbers. The ball is beside the
    // ray, `deep` units of 5 times 2^-59 m over the line that only touches it.
    let dir = Vec3::new(153.0, 204.0, 0.0) / 256.0;
    let from = -262_144.0;
    let ray = Ray {
        origin: Vec3::new(from, from, 0.0),
        dir,
    };
    let unit = |x: f64| (x * (1_u128 << 80) as f64) as i128;
    let mut seed = 5;
    let mut found = 0;
    for case in 0..600 {
        // All of these have so few digits that 3, 4 and 5 times them are exact.
        let way = 131_072.0 - (random(&mut seed) % 4096) as f32 / 32.0;
        let radius = (524_288 + random(&mut seed) % 524_288) as f32;
        let radius = radius / [1_u32 << 26, 1 << 20, 1 << 8][case % 3] as f32;
        // From 2^-80 to 2^-36 m. The small ones are the difference of two offsets.
        let digits = 1 + random(&mut seed) % (1 << (1 + random(&mut seed) % 20));
        let exponent = if digits < 1 << 10 {
            0
        } else {
            case as i32 % 24
        };
        let deep = digits as f32 * 2.0_f32.powi(exponent - 80);
        let more = 1.0 / (1_u64 << 58) as f32;
        let (down, up) = if deep < more {
            (deep + more, more)
        } else {
            (deep, 0.0)
        };
        let mut parts = Parts::new();
        let ball = parts.sphere("ball", 5.0 * radius).unwrap();
        let beside = Vec3::new(-4.0, 3.0, 0.0);
        let offsets = [
            ray.origin,
            Vec3::new(3.0, 4.0, 0.0) * way,
            beside * radius,
            beside * -down,
            beside * up,
        ];
        let ball = moved_by(&mut parts, ball, &offsets);
        let (deep, radius) = (f64::from(deep), f64::from(radius));
        let half = 5.0 * (deep * (2.0 * radius - deep)).sqrt();
        let all = crossing::crossings::<true>(&parts, ball, &ray, 4e6);
        if all.is_empty() {
            // No fixed place is between the two crossings.
            assert!(half * 512.0 / 255.0 < 1.000_01 * GAP, "case {case}: {half}");
            continue;
        }
        found += 1;
        for ((place, _), half) in all.into_iter().zip([-half, half]) {
            let t = (unit(5.0 * f64::from(way)) + unit(half)) * 256 / 255;
            // The first fixed place behind the crossing. The square root of the test has an error.
            let behind = i128::from(place) * (1 << 40) + unit(FIRST_PLACE) - t;
            let behind = behind as f64 / (1_u64 << 40) as f64;
            assert!((-1e-5..1.000_01).contains(&behind), "case {case}: {behind}");
        }
    }
    assert!(found > 500, "{found}");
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
            // For each plate two shapes, a boolean, a move, a union and the four changes that the
            // boolean merges. At most two of these go on into the unions above it.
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

/// A ray from a few meters away, or from nearby, to a place near the origin.
fn aimed(seed: &mut u64) -> Ray {
    loop {
        let (origin, target) = (vector(seed, 5.0), vector(seed, 1.2));
        if origin.distance(target) > 0.1 {
            return Ray::new(origin, (target - origin).normalize());
        }
    }
}

#[test]
fn the_search_finds_the_same_places_as_the_formulas() {
    let mut seed = 30;
    let mut found = 0;
    for case in 0..60 {
        let mut parts = Parts::new();
        let size = [1e-3, 0.05, 1.0, 300.0][case % 4];
        let part = if case % 8 < 4 {
            parts.sphere("ball", size * between(&mut seed, 0.3, 1.0))
        } else {
            let size = vector(&mut seed, size).abs() + Vec3::splat(size * 0.1);
            parts.cuboid("box", size)
        };
        let far = vector(&mut seed, [0.0, 1.0, 1000.0, 1e5][case / 4 % 4]);
        let part = parts.moved("moved", part.unwrap(), far).unwrap();
        let bounds = parts.node(part).bounds;
        for i in 0..40 {
            let target = far + vector(&mut seed, size * 0.7);
            let mut dir = vector(&mut seed, 1.0);
            if i % 5 == 0 {
                // No face is in the way of an exact comparison, since the target is random.
                dir[i / 5 % 3] = 0.0;
            }
            let dir = dir.normalize();
            let away = [0.0, 1.0, 1000.0][i % 3];
            let ray = Ray::new(target - dir * away, dir);
            let exact = crossing::crossings::<false>(&parts, part, &ray, f32::INFINITY);
            let searched = crossing::searched(&parts, part, &ray);
            assert_eq!(searched, exact, "{ray:?} {bounds:?}");
            found += exact.len();
        }
    }
    assert!(found > 1500, "{found}");
}

#[test]
fn curved_shapes_that_touch_at_a_place_leave_neither_a_gap_nor_a_film() {
    let mut parts = Parts::new();
    let size = Vec3::splat(2.0);
    let end = Vec3::Z * 0.5;
    let shapes = [
        parts.cuboid("box", size).unwrap(),
        parts.sphere("ball", 1.0).unwrap(),
        parts.cylinder("cylinder", 1.0, 2.0).unwrap(),
        parts.capsule("capsule", -end, end, 0.5).unwrap(),
        parts
            .cuboid_with_edge("a", size, Edge::Chamfer(0.25))
            .unwrap(),
        parts
            .cuboid_with_edge("b", size, Edge::Bevel(0.25))
            .unwrap(),
    ];
    for a in shapes {
        for b in shapes {
            let below = parts.moved("below", a, Vec3::NEG_Z).unwrap();
            let above = parts.moved("above", b, Vec3::Z).unwrap();
            let all = parts.union("all", below, above).unwrap();
            // The plane between the two parts is exactly at a place of the ray, or next to one.
            for number in [0, 1, 2, 6, 77, 4_096, 1_234_567] {
                for eighths in [2, 3, 4] {
                    let before = (number * 8 + eighths) as f32 / (1_u64 << 43) as f32;
                    for side in [1.0, -1.0] {
                        let ray = Ray::new(Vec3::Z * (-before * side), Vec3::Z * side);
                        let touch = number + i64::from(eighths == 4);
                        let places = |part| {
                            let all = crossing::crossings::<false>(&parts, part, &ray, 9.0);
                            all.iter().map(|change| change.0).collect::<Vec<_>>()
                        };
                        let [first, last] = [below, above].map(places);
                        let (first, last) = if side > 0.0 {
                            (first, last)
                        } else {
                            (last, first)
                        };
                        let what = parts.node(a).shape;
                        assert_eq!((first.len(), last.len()), (2, 2), "{what:?}");
                        assert_eq!((first[1], last[0]), (touch, touch), "{what:?}");
                        assert_eq!(places(all), [first[0], last[1]], "{what:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn pruning_changes_no_bit_of_soft_solids() {
    let mut seed = 31;
    let (mut hits, mut edges) = (0, 0);
    for case in 0..150 {
        let mut parts = Parts::new();
        let root = soft_tangle(&mut parts, &mut seed, 1 + case % 12);
        let shift = vector(&mut seed, [0.0, 1.0, 1000.0][case as usize % 3]);
        let root = parts.moved("shifted", root, shift).unwrap();
        let solid = parts.solid(root).unwrap();
        for _ in 0..100 {
            let p = shift + vector(&mut seed, 5.0);
            let (pruned, whole) = (solid.field_at::<true>(p), solid.field_at::<false>(p));
            assert_eq!(pruned.value.to_bits(), whole.value.to_bits(), "{p}");
            assert_eq!(pruned, whole, "{p}");
        }
        for i in 0..25 {
            let mut ray = aimed(&mut seed);
            ray.origin += shift;
            if i % 5 == 0 {
                ray.dir = Vec3::AXES[i / 5 % 3];
            }
            let (from, to) = (between(&mut seed, 0.0, 2.0), between(&mut seed, 2.0, 12.0));
            let pruned = solid.trace_with::<true>(&ray, from, to);
            let whole = solid.trace_with::<false>(&ray, from, to);
            assert_eq!(bits(pruned), bits(whole), "{ray:?} from {from} to {to}");
            if let Some(hit) = pruned.unwrap() {
                hits += 1;
                let source = solid.provenance(hit.surface_id).unwrap();
                edges += u32::from(source.between.is_some());
            }
        }
    }
    assert!(hits > 500 && edges > 100, "{hits} hits, {edges} on edges");
}

#[test]
fn boxes_hold_soft_solids_and_bound_their_values() {
    let mut seed = 32;
    let (mut outside, mut filled) = (0, 0);
    for case in 0..120 {
        let mut parts = Parts::new();
        soft_tangle(&mut parts, &mut seed, 1 + case % 8);
        for i in 0..parts.nodes.len() {
            let node = &parts.nodes[i];
            let (index, stamp) = (i as u32, node.stamp);
            let id = PartId { index, stamp };
            for i in 0..50 {
                let p = vector(&mut seed, [1.5, 4.0][i % 2]);
                let sample = parts.sample::<false>(id, p, 1);
                let value = sample.dist;
                assert!(node.least_value(p) <= value, "{p} in {node:?}");
                let largest = p.abs().max_element();
                let most = node.growth * (largest + node.extent);
                assert!(value.abs() <= most, "{p}: {value} in {node:?}");
                if value < 0.0 {
                    let Aabb { min, max } = node.bounds;
                    assert!(min.cmple(p).all() && p.cmple(max).all(), "{p} in {node:?}");
                    if matches!(node.shape, Shape::Edged(Boolean::Union, ..)) {
                        filled += u32::from(sample.surface_id == node.surfaces);
                    }
                }
                outside += u32::from(node.least_value(p) > 0.0);
            }
        }
    }
    assert!(outside > 5_000 && filled > 50, "{outside} {filled}");
}

#[test]
fn the_search_takes_few_steps_for_grazing_rays() {
    let mut parts = Parts::new();
    let plate = parts.cuboid("plate", Vec3::new(4.0, 4.0, 1.0)).unwrap();
    let post = parts.cylinder("post", 0.5, 3.0).unwrap();
    let make = [Edge::Chamfer(0.25), Edge::Bevel(0.25)];
    let size = Vec3::new(2.0, 2.0, 2.0);
    let mut solids = vec![
        parts.cylinder("cylinder", 1.0, 2.0).unwrap(),
        parts.torus("torus", 1.0, 0.25).unwrap(),
        parts
            .capsule("capsule", -Vec3::ONE, Vec3::ONE, 0.5)
            .unwrap(),
    ];
    for edge in make {
        solids.push(parts.cuboid_with_edge("block", size, edge).unwrap());
        solids.push(parts.union_with_edge("all", plate, post, edge).unwrap());
        solids.push(
            parts
                .difference_with_edge("rest", plate, post, edge)
                .unwrap(),
        );
    }
    let mut seed = 33;
    let mut most = 0;
    for part in solids {
        let solid = parts.solid(part).unwrap();
        for i in 0..80 {
            let aimed = aimed(&mut seed);
            let hit = solid.trace(&aimed, 0.0, 99.0).unwrap();
            let Some(hit) = hit else { continue };
            // Along the surface at a hit: as close as the rounding allows, or less so.
            let along = hit.normal.cross(vector(&mut seed, 1.0)).normalize();
            let lift = [0.0, 1e-7, -1e-7, 1e-4, -1e-4][i % 5];
            let origin = hit.position + hit.normal * lift - along * 3.0;
            let steps = crossing::count_steps(&parts, part, &Ray::new(origin, along), 99.0);
            most = most.max(steps);
            // Where the ray runs along the surface, the whole line counts, and not only its range.
            assert!(steps < 4000, "{steps} steps in {:?}", parts.node(part));
        }
    }
    // Exactly along flat faces, and touching round ones in one point or two.
    for part in 0..parts.nodes.len() {
        let (index, stamp) = (part as u32, parts.nodes[part].stamp);
        let id = PartId { index, stamp };
        for (i, side) in [0.5, 1.0, 0.75, 1.25, 0.25].into_iter().enumerate() {
            let axis = |k: usize| Vec3::AXES[k % 3];
            for k in 0..3 {
                let origin = axis(k) * side + axis(k + 1) * 0.3 - axis(k + 2) * 5.0;
                let ray = Ray::new(origin, axis(k + 2));
                let steps = crossing::count_steps(&parts, id, &ray, 99.0);
                most = most.max(steps);
                assert!(steps < 6000, "{i}: {steps} steps in {:?}", parts.node(id));
            }
        }
    }
    println!("at most {most} steps");
}

#[test]
fn what_is_deep_inside_a_bevel_is_not_skipped() {
    let mut seed = 34;
    let mut deep = 0;
    for case in 0..60 {
        let mut parts = Parts::new();
        let size = between(&mut seed, 1.5, 2.5);
        let radius = between(&mut seed, 0.05, 0.5);
        let a = parts.cuboid("one", Vec3::splat(size + 2.0 * radius));
        // Where two equal faces meet, a bevel is deeper than both of them by almost its radius.
        let b = [(); 2].map(|()| parts.cuboid("two", Vec3::splat(size)).unwrap());
        let b = parts.union_with_edge("twice", b[0], b[1], Edge::Bevel(radius));
        let (a, b) = (a.unwrap(), b.unwrap());
        let cut = parts.cuboid("cut", Vec3::new(size, size, 0.25)).unwrap();
        let edge = [Edge::Chamfer(1.0), Edge::Bevel(1.0)][case % 2];
        let roots = [(a, b), (b, a)].map(|(a, b)| {
            let all = parts.union("all", a, b).unwrap();
            parts.difference_with_edge("rest", all, cut, edge).unwrap()
        });
        for _ in 0..20 {
            let to = vector(&mut seed, 0.9);
            let ray = Ray::new(to * Vec3::new(1.0, 1.0, 0.0), Vec3::Z + to * 0.2);
            let places = |root, pruned| {
                let found = if pruned {
                    crossing::crossings::<true>(&parts, root, &ray, 9.0)
                } else {
                    crossing::crossings::<false>(&parts, root, &ray, 9.0)
                };
                // Before the start, only the state counts and not the place.
                let places = found.into_iter().map(|(place, _)| place);
                places.filter(|&place| place >= 0).collect()
            };
            let first: Vec<i64> = places(roots[0], false);
            for (root, pruned) in [(roots[0], true), (roots[1], false), (roots[1], true)] {
                assert_eq!(places(root, pruned), first, "{case}: {ray:?}, {pruned}");
            }
            deep += u32::from(!first.is_empty());
        }
    }
    assert!(deep > 500, "{deep} rays");
}

/// Blocks and cylinders whose faces and strips meet along straight lines.
fn flush_blocks(parts: &mut Parts) -> PartId {
    let v = Vec3::new;
    let edge = Edge::Chamfer;
    let post = parts.cylinder("post", 0.75, 1.5).unwrap();
    let bar = parts.cuboid("bar", v(2.0, 1.0, 1.0)).unwrap();
    let mut block = |size: Vec3, width: f32, offset: Vec3| {
        let part = parts.cuboid_with_edge("block", size, edge(width)).unwrap();
        parts.moved("moved", part, offset).unwrap()
    };
    let first = block(v(1.5, 1.5, 0.5), 0.125, v(-0.75, 1.0, 0.0));
    let second = block(v(2.0, 2.0, 1.5), 0.375, v(-0.5, -0.75, 0.5));
    let third = block(v(1.0, 0.5, 0.5), 0.125, v(-1.0, -0.25, -1.0));
    let cut = block(v(1.0, 1.5, 2.0), 0.25, v(0.25, -0.5, -0.75));
    let post = parts.moved("moved", post, v(-0.5, 0.5, -0.75)).unwrap();
    let bar = parts.moved("moved", bar, v(-0.5, -0.75, -1.0)).unwrap();
    let all = [post, second, bar, third]
        .into_iter()
        .fold(first, |a, b| parts.union("all", a, b).unwrap());
    let rest = parts.difference_with_edge("rest", all, cut, edge(0.25));
    rest.unwrap()
}

/// Cylinders whose strips hold the ray but turn around it.
fn twisted_strips(parts: &mut Parts) -> PartId {
    let v = Vec3::new;
    let edge = Edge::Chamfer(0.25);
    let block = parts.cuboid("block", v(0.5, 0.5, 1.5)).unwrap();
    let wall = parts.cuboid_with_edge("wall", v(0.5, 2.0, 2.0), Edge::Chamfer(0.125));
    let wall = parts.moved("moved", wall.unwrap(), v(-0.75, 0.75, -0.75));
    let wall = wall.unwrap();
    let mut post = |radius: f32, height: f32, offset: Vec3| {
        let part = parts.cylinder("post", radius, height).unwrap();
        parts.moved("moved", part, offset).unwrap()
    };
    let first = post(0.5, 1.5, v(-0.25, 0.75, 1.0));
    let second = post(0.5, 2.0, v(0.0, 0.5, 0.5));
    let hole = post(0.25, 1.0, v(0.0, 1.0, 0.25));
    let third = post(0.75, 1.0, v(0.5, 0.25, 0.5));
    let all = parts.moved("moved", block, v(0.25, 0.0, 0.5)).unwrap();
    let all = parts.union_with_edge("all", all, first, edge).unwrap();
    let all = parts.union_with_edge("all", all, second, edge).unwrap();
    let all = parts.difference_with_edge("all", all, hole, edge).unwrap();
    let all = parts.union_with_edge("all", all, third, edge).unwrap();
    parts.union("all", all, wall).unwrap()
}

#[test]
fn the_search_ends_where_a_strip_is_zero_along_the_ray() {
    let v = Vec3::new;
    let mut parts = Parts::new();
    // In the wall of this tube, the distances to both sides add up to the width of the edge.
    let post = parts.cylinder("post", 1.0, 2.0).unwrap();
    let hole = parts.cylinder("hole", 0.5, 4.0).unwrap();
    let tube = parts.difference_with_edge("tube", post, hole, Edge::Chamfer(0.5));
    let tube = tube.unwrap();
    let blocks = flush_blocks(&mut parts);
    let twisted = twisted_strips(&mut parts);
    for (part, origin, dir, most) in [
        (tube, v(-3.0, 0.3, 0.2), v(1.0, 0.1, 0.05), 300),
        (blocks, v(-0.75, -1.25, -0.5), v(1.0, 0.0, 1.0), 1_000),
        (blocks, v(0.25, 0.5, -1.25), v(-1.0, -1.0, 1.0), 5_000),
        (twisted, v(1.5, 0.75, -0.25), v(-1.0, 0.0, 0.0), 5_500),
    ] {
        let ray = Ray::new(origin, dir.normalize());
        let steps = crossing::count_steps(&parts, part, &ray, 9.0);
        println!("{steps} steps");
        assert!(steps <= most, "{steps} steps for {ray:?}");
    }
}

#[test]
fn surfaces_around_a_ray_count_in_every_range_and_order() {
    let mut parts = Parts::new();
    let mut posts = |centers: &[(f32, f32)], z: f32| -> Vec<PartId> {
        let post = |&(x, y): &(f32, f32)| {
            // All of these touch the ray along a line, and the radius is a whole number.
            let radius = (x * x + y * y).sqrt();
            let post = parts.cylinder("post", radius, 2.0).unwrap();
            parts.moved("moved", post, Vec3::new(x, y, z)).unwrap()
        };
        centers.iter().map(post).collect()
    };
    let right = [
        (3.0, 4.0),
        (3.0, -4.0),
        (4.0, 3.0),
        (4.0, -3.0),
        (5.0, 12.0),
        (5.0, -12.0),
        (12.0, 5.0),
        (12.0, -5.0),
    ];
    let first = posts(&right, 0.0);
    // Each of these groups leaves a sector next to the ray open.
    let second = posts(&[(24.0, 7.0), (-40.0, -9.0)], 5.0);
    let third = posts(&right.map(|(x, y)| (-x, y)), 0.0);
    let ray = Ray::new(Vec3::NEG_Z * 2.0, Vec3::Z);
    let mut check = |groups: &[&[PartId]], spans: &[(f32, f32)]| {
        let mut all = groups.concat();
        for _ in 0..all.len() {
            all.rotate_left(1);
            let union = join(&mut parts, &all);
            let solid = parts.solid(union).unwrap();
            for start in [0.0, 1.0, 2.0, 2.5, 5.0, 7.0] {
                // The ray may enter right at the start, but not leave there.
                let ends = spans
                    .iter()
                    .flat_map(|&(a, b)| [(a, a >= start), (b, b > start)]);
                let hit = ends.into_iter().find(|end| end.1).map(|end| end.0);
                let on = bits(solid.trace_with::<true>(&ray, start, 10.0));
                let off = bits(solid.trace_with::<false>(&ray, start, 10.0));
                assert_eq!(on, off, "{} parts from {start}", all.len());
                let found = on.map(|(hit, _)| f32::from_bits(hit[0]));
                assert_eq!(found, hit, "{} parts from {start}", all.len());
            }
        }
    };
    check(&[&first], &[]);
    check(&[&second], &[]);
    check(&[&first, &second], &[]);
    // Together, both sides leave nothing open.
    check(&[&first, &third], &[(1.0, 3.0)]);
    check(&[&first, &third, &second], &[(1.0, 3.0)]);
}

#[test]
fn a_hole_slightly_off_the_center_takes_few_steps() {
    let v = Vec3::new;
    let edge = Edge::Chamfer(0.5);
    let small = |exponent: i32| (0..exponent).fold(1.0_f32, |x, _| x * 0.5);
    let mut cases = vec![(0.5, Vec3::ZERO), (0.49999997, Vec3::ZERO)];
    for exponent in [60, 58, 55, 50, 45, 40, 35, 30, 25, 20, 10] {
        let off = small(exponent);
        cases.extend([(0.5, v(0.0, off, 0.0)), (0.5, v(-off, off, 0.0))]);
        cases.push((0.49999997, v(0.0, off, 0.0)));
    }
    for (radius, off) in cases {
        let mut parts = Parts::new();
        let post = parts.cylinder("post", 1.0, 2.0).unwrap();
        let hole = parts.cylinder("hole", radius, 4.0).unwrap();
        let hole = parts.moved("hole", hole, off).unwrap();
        let tube = parts.difference_with_edge("tube", post, hole, edge);
        let tube = tube.unwrap();
        for (origin, dir, limit) in [
            (v(0.625, 0.375, 0.0), Vec3::X, 400),
            (v(0.625, 0.375, 0.0), Vec3::Y, 400),
            (v(-3.0, 0.3, 0.2), v(1.0, 0.1, 0.05), 1_200),
            // Along the axis, all of the wall is a surface.
            (v(0.625, 0.375, -3.0), Vec3::Z, 2_000),
        ] {
            let ray = Ray::new(origin, dir.normalize());
            let steps = [1e-6, 2e-6, 4e-6, 9.0]
                .map(|t_max| crossing::count_steps(&parts, tube, &ray, t_max));
            println!("{radius} {:e} {dir}: {steps:?}", off.y);
            let most = steps.into_iter().max().unwrap();
            assert!(most <= limit, "{radius} {off:?} {dir}: {most} steps");
        }
    }
}

#[test]
fn a_long_slanted_capsule_keeps_its_axis() {
    let mut parts = Parts::new();
    // No `f64` holds the difference of the two ends in x.
    let (short, long) = (2.0_f32.powi(-35), 2.0_f32.powi(19));
    let (a, b) = (Vec3::new(short, 0.0, 0.0), Vec3::new(long, long, 0.0));
    let origin = Vec3::new(long / 2.0, long / 2.0, 0.0);
    for (a, b) in [(a, b), (b, a)] {
        let part = parts.capsule("capsule", a, b, 0.125).unwrap();
        let found = crossing::searched(&parts, part, &Ray::new(origin, Vec3::X));
        let [(near, _), (far, _)] = found[..] else {
            panic!("{found:?}");
        };
        // The axis is half of the short length away from the origin of the ray, or 16 places.
        assert!((31..=33).contains(&(near + far)), "{near} and {far}");
        let width = (far - near) as f64 / (1_u64 << 40) as f64;
        assert!((width - 0.25 * 2.0_f64.sqrt()).abs() < 2e-12, "{width}");
    }
}

/// A gap that opens next to the line y = 0, z = 1/8 times the scale, where the face of a chamfer
/// turns away from a rod. A block fills the other side of the line.
fn gap_by_a_strip(parts: &mut Parts, side: f32, scale: f32) -> PartId {
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) * scale;
    let mut post = |y: f32| {
        let post = parts.cylinder("post", 0.75 * scale, 2.0 * scale).unwrap();
        parts.moved("moved", post, v(0.0, y, 0.0)).unwrap()
    };
    let (one, other) = (post(-0.5 * side), post(0.5 * side));
    let one = parts
        .difference_with_edge("one", one, other, Edge::Chamfer(0.75 * scale))
        .unwrap();
    let plate = parts.cuboid("plate", v(6.0, 6.0, 1.0)).unwrap();
    let plate = parts.moved("plate", plate, v(0.0, 0.0, -0.5)).unwrap();
    let strip = parts
        .union_with_edge("strip", one, plate, Edge::Chamfer(0.5 * scale))
        .unwrap();
    let center = |x: f32| v(x, 0.375 * side, 0.625);
    let rod = parts
        .capsule("rod", center(-4.0), center(4.0), 0.625 * scale)
        .unwrap();
    let block = parts.cuboid("block", v(8.0, 3.0, 8.0)).unwrap();
    let block = parts
        .moved("block", block, v(0.0, -1.5 * side, 0.0))
        .unwrap();
    let all = parts.union("all", strip, rod).unwrap();
    parts.union("all", block, all).unwrap()
}

/// The same with a ball far away from the gap.
fn gap_next_to_a_ball(parts: &mut Parts, side: f32) -> PartId {
    let all = gap_by_a_strip(parts, side, 1.0);
    let ball = parts.sphere("ball", 0.1).unwrap();
    let ball = parts
        .moved("ball", ball, Vec3::new(3.0, 0.05, 0.125))
        .unwrap();
    parts.union("all", ball, all).unwrap()
}

#[test]
fn a_gap_that_opens_has_the_surface_that_turns_away() {
    // The ball is 1, the block 2, the posts 3 and 4, their chamfer 5 and the plate 6.
    let strip = 7;
    for side in [1.0, -1.0] {
        let mut parts = Parts::new();
        let all = gap_next_to_a_ball(&mut parts, side);
        let solid = parts.solid(all).unwrap();
        let gap = 7.0_f32.sqrt() / 6.0;
        for dir in [Vec3::X, Vec3::NEG_X] {
            // The ray goes out where the gap opens, and in where it closes.
            for (from, to) in [(-0.75, -gap), (-0.4, gap)] {
                let ray = Ray::new(0.125 * Vec3::Z + dir * from, dir);
                let whole = solid.trace_with::<false>(&ray, 0.0, 5.0).unwrap();
                let hit = whole.unwrap();
                assert!((hit.t - (to - from)).abs() < 1e-6, "{hit:?}");
                assert_eq!(hit.surface_id, strip, "{side} {ray:?}: {hit:?}");
                // There, the face of the chamfer falls by 3/4, as the rod does.
                let apart = hit.normal - Vec3::new(0.0, 0.6 * side, 0.8);
                assert!(apart.length() < 1e-6, "{hit:?}");
                for found in [
                    solid.trace_with::<true>(&ray, 0.0, 0.9),
                    solid.trace_with::<true>(&ray, 0.0, 2.0),
                    solid.trace_with::<true>(&ray, 0.0, 5.0),
                    solid.trace_with::<false>(&ray, 0.0, 2.0),
                ] {
                    assert_eq!(bits(found), bits(Ok(whole)), "{side} {ray:?}");
                }
            }
        }
    }
}

#[test]
fn a_ray_in_the_face_between_two_parts_hits_one_that_begins() {
    // The ray runs along an edge of a step until two boxes begin that touch in a face with the ray
    // in it.
    for (up, across) in [(Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::Y)] {
        for quarter in 0..4 {
            check_face_between_parts(up, across, quarter, Vec3::X);
            check_face_between_parts(up, across, quarter, Vec3::NEG_X);
        }
    }
}

fn check_face_between_parts(up: Vec3, across: Vec3, quarter: u8, dir: Vec3) {
    let signs = [quarter & 1, quarter >> 1].map(|bit| f32::from(bit) * 2.0 - 1.0);
    let corner = up * signs[0] + across * signs[1];
    let mut parts = Parts::new();
    let mut place = |name: &str, size: Vec3, at: Vec3| {
        let part = parts.cuboid(name, size).unwrap();
        parts.moved(name, part, at).unwrap()
    };
    let step = place("step", Vec3::ONE, 0.5 * (corner - Vec3::X));
    let [lower, upper] =
        [-0.5, 0.5].map(|by| place("half", Vec3::ONE + across, 0.5 * Vec3::X + by * up));
    let all = parts.union("all", lower, upper).unwrap();
    let all = parts.union("all", step, all).unwrap();
    let ball = parts.sphere("ball", 0.1).unwrap();
    let ball = parts.moved("ball", ball, 3.0 * dir + 0.05 * up).unwrap();
    let all = parts.union("all", ball, all).unwrap();
    let solid = parts.solid(all).unwrap();
    let ray = Ray::new(-0.5 * dir, dir);
    let whole = solid.trace_with::<false>(&ray, 0.0, 5.0).unwrap();
    let hit = whole.unwrap();
    assert_eq!((hit.t, hit.normal), (0.5, Vec3::NEG_X), "{corner} {ray:?}");
    // The ball is 1 and the step 2.
    assert!(
        [3, 4].contains(&hit.surface_id),
        "{corner} {ray:?}: {hit:?}"
    );
    for range in [0.75, 2.0, 5.0] {
        let found = solid.trace_with::<true>(&ray, 0.0, range);
        assert_eq!(bits(found), bits(Ok(whole)), "{corner} {ray:?} {range}");
    }
}

/// The ray of the next tests. Where it goes out, the gap opens so slowly that it takes more than
/// 100,000 places until it is wide enough to be seen.
fn ray_to_a_large_gap() -> Ray {
    Ray::new(Vec3::new(-28_898.662, 0.0, 8192.0), Vec3::X)
}

/// The number of the place where the ray goes out in a range that begins at 0, with and without
/// pruning. An `f32` would hide small differences.
fn places_of_the_gap(parts: &Parts, part: PartId, to: f32) -> [Option<(i64, u16)>; 2] {
    let ray = ray_to_a_large_gap();
    let lists = [
        crossing::crossings::<true>(parts, part, &ray, to),
        crossing::crossings::<false>(parts, part, &ray, to),
    ];
    lists.map(|list| list.into_iter().find(|&(place, _)| place > 0))
}

#[test]
fn a_slow_gap_opens_at_the_same_place_in_every_range() {
    let mut parts = Parts::new();
    let all = gap_by_a_strip(&mut parts, 1.0, 65_536.0);
    let solid = parts.solid(all).unwrap();
    let ray = ray_to_a_large_gap();
    let whole = solid.trace_with::<false>(&ray, 0.0, 0.1).unwrap();
    let t = whole.unwrap().t;
    // The chamfer is as steep as the rod at x = -65,536 sqrt(7) / 6.
    let gap = 28_898.662_109_375 - 65_536.0 * 7.0_f64.sqrt() / 6.0;
    assert!((f64::from(t) - gap).abs() < 1e-6, "{t}, not {gap}");
    let check = |from: f32, to: f32| {
        // A crossing between two values of `f32` is in the range that holds its own place.
        let [on, off] = [
            solid.trace_with::<true>(&ray, from, to),
            solid.trace_with::<false>(&ray, from, to),
        ]
        .map(bits);
        assert_eq!(on, off, "{from} to {to}");
        on
    };
    for (from, to) in [
        (0.0, 0.002_46),
        (0.0, 0.01),
        (0.0, 0.1),
        (0.0, 1e5),
        (0.001, 0.003),
        (0.002_455, 0.03),
    ] {
        assert_eq!(check(from, to), bits(Ok(whole)), "{from} to {to}");
    }
    let places = places_of_the_gap(&parts, all, 1e5);
    assert!(places[0].is_some());
    for to in [0.002_46, 0.0025, 0.003, 0.01, 0.1, 7.0] {
        assert_eq!(places_of_the_gap(&parts, all, to), [places[0]; 2], "{to}");
    }
    // Two ranges side by side have the crossing once, wherever they meet.
    let mut cuts = vec![0.002_455_65, 0.002_455_6, 0.0025];
    let close = [-20, -2, -1, 0, 1, 2, 20];
    cuts.extend(close.map(|i: i32| f32::from_bits(t.to_bits().wrapping_add_signed(i))));
    for cut in cuts {
        let found = [check(0.0, cut), check(cut, 0.1)];
        let hits = found.iter().filter(|hit| hit.is_some()).count();
        assert_eq!(hits, 1, "{cut}: {found:?}");
        assert!(found.contains(&bits(Ok(whole))), "{cut}: {found:?}");
    }
}

#[test]
fn a_ball_close_to_a_slow_gap_keeps_its_surface_to_itself() {
    // The ball ends 170 nm before the gap, or only 70 or 10 nm. Up to there, the last two gaps are
    // too narrow to be seen. The ball is 1, the block 2, and the strip is 7.
    let place = Vec3::new(-28_898.66, 0.0, 8192.0);
    let along = 0.000_487_154_47;
    let ray = ray_to_a_large_gap();
    for side in [1.0, -1.0] {
        for (ball_first, by) in [
            (true, along),
            (false, along),
            (true, along + 1e-7),
            (true, along + 1.6e-7),
        ] {
            let mut parts = Parts::new();
            let all = gap_by_a_strip(&mut parts, side, 65_536.0);
            let ball = parts.sphere("ball", 1.0 / 65_536.0).unwrap();
            let ball = parts.moved("ball", ball, Vec3::X * by).unwrap();
            let ball = parts.moved("ball", ball, place).unwrap();
            let (a, b) = if ball_first { (ball, all) } else { (all, ball) };
            let all = parts.union("all", a, b).unwrap();
            let solid = parts.solid(all).unwrap();
            let whole = solid.trace_with::<false>(&ray, 0.0, 0.1).unwrap();
            let hit = whole.unwrap();
            assert_eq!(hit.surface_id, 6 + u16::from(ball_first), "{side} {hit:?}");
            let apart = hit.normal - Vec3::new(0.0, 0.6 * side, 0.8);
            assert!(apart.length() < 1e-6, "{side} {hit:?}");
            for to in [0.0025, 0.01, 0.1, 9.0] {
                let found = solid.trace_with::<true>(&ray, 0.0, to);
                assert_eq!(bits(found), bits(Ok(whole)), "{side} {to}");
            }
        }
    }
}

#[test]
fn what_the_ray_misses_does_not_move_a_slow_gap() {
    let mut parts = Parts::new();
    let all = gap_by_a_strip(&mut parts, 1.0, 65_536.0);
    let ray = ray_to_a_large_gap();
    let alone = parts.solid(all).unwrap().trace(&ray, 0.0, 0.1);
    let alone = bits(alone);
    let [place, _] = places_of_the_gap(&parts, all, 0.1);
    assert!(alone.is_some() && place.is_some());
    // The ray goes through the block, but what the ball leaves of it is next to the ray. It misses
    // the box of the first ball, and only the second ball itself.
    for center in [Vec3::new(0.0, 0.0, 1.5), Vec3::new(0.0, 0.8, 0.8)] {
        let center = center + Vec3::new(-28_898.0, 0.0, 8192.0);
        let ball = parts.sphere("ball", 1.0).unwrap();
        let ball = parts.moved("ball", ball, center).unwrap();
        for size in [0.0005, 0.0016, 0.003] {
            let block = parts.cuboid("block", Vec3::new(size, 4.0, 4.0)).unwrap();
            let block = parts
                .moved("block", block, Vec3::new(-28_898.66, 0.0, 8192.0))
                .unwrap();
            let rest = parts.intersection("rest", ball, block).unwrap();
            let both = parts.union("both", all, rest).unwrap();
            let solid = parts.solid(both).unwrap();
            let on = solid.trace_with::<true>(&ray, 0.0, 0.1);
            let off = solid.trace_with::<false>(&ray, 0.0, 0.1);
            assert_eq!([on, off].map(bits), [alone; 2], "{center} {size}");
            let places = places_of_the_gap(&parts, both, 0.1);
            assert_eq!(places, [place; 2], "{center} {size}");
        }
    }
}
