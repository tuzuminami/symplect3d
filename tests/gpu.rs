//! GPU kernels must return the bits of the CPU on every adapter of this machine.
//!
//! Machines without any adapter skip these tests. Set `SYMPLECT3D_REQUIRE_GPU=1` to
//! fail instead. Mesa's lavapipe and llvmpipe drivers run them without a GPU.
//!
//! On an adapter without native f32 that matches the CPU, the tests check integer
//! arithmetic only. Set `SYMPLECT3D_REQUIRE_NATIVE_F32=1` to fail there instead.
#![cfg(feature = "wgpu")]
// Powers of two are exact here, and the tests compare bits with the same process.
#![allow(clippy::disallowed_methods)]

use symplect3d::field::{ParticleField, WindField};
use symplect3d::glam::Vec3;
use symplect3d::gpu::{Gpu, GpuError, EXACT, NATIVE};
use symplect3d::math::{fbm3, hash3, hash_u32};

/// Opens every adapter in turn, because each driver compiles the kernels differently.
fn each_gpu(check: impl Fn(&Gpu)) {
    let list = Gpu::list();
    if list.is_empty() {
        let required = std::env::var("SYMPLECT3D_REQUIRE_GPU").as_deref() == Ok("1");
        assert!(!required, "no GPU adapter found");
        eprintln!("skipped: no GPU adapter");
    }
    for (index, wanted) in list.iter().enumerate() {
        // Two identical cards may expose the same name, API and device type.
        let mut adapters = 0..;
        let gpu = Gpu::open_where(|info| adapters.next() == Some(index) && info == wanted)
            .unwrap_or_else(|e| panic!("cannot open adapter {index} ({wanted}): {e}"));
        eprintln!("testing {wanted}");
        let required = std::env::var("SYMPLECT3D_REQUIRE_NATIVE_F32").as_deref() == Ok("1");
        assert!(
            !required || gpu.native(),
            "native f32 is required, but Gpu::open turned it off on {wanted}: no indirect \
             execution, or its f32 rounding or noise differs from the CPU"
        );
        check(&gpu);
    }
}

#[test]
fn scaled_integers_round_once_and_negation_canonicalizes_nan() {
    let inputs = [
        0,
        1,
        2,
        3,
        0x7f_ffff,
        0xff_ffff,
        0x100_0000,
        0x100_0001,
        0x100_0003,
        0x1ff_ffff,
        0x7f80_0001,
        0x8000_0000,
        0x8000_0081,
        0xffff_ff7f,
        u32::MAX,
    ];
    let mut data = Vec::new();
    let mut expected = Vec::new();
    for scale in (-184_i32..=130).chain([i32::MIN, i32::MAX]) {
        // f64 represents all 32 bits and the entire relevant exponent range exactly.
        let multiplier = 2.0_f64.powi(scale.clamp(-256, 256));
        for n in inputs {
            data.extend([n, scale as u32]);
            expected.extend([
                ((f64::from(n) * multiplier) as f32).to_bits(),
                canonical(-f32::from_bits(n)),
            ]);
        }
    }
    let source = "fn kernel(item: u32) {
        let at = 2u * item;
        let n = data[at];
        data[at] = from_u32(n, i32(data[at + 1u]));
        data[at + 1u] = neg(n);
    }";
    each_gpu(|gpu| {
        let kernel = gpu.kernel(&[EXACT, source]).unwrap();
        let result = gpu
            .launch(&kernel, data.len() as u32 / 2, &[[]], &data)
            .unwrap();
        for (i, (&got, &want)) in result.iter().zip(&expected).enumerate() {
            let at = i / 2 * 2;
            assert_eq!(got, want, "{:#x}, scale {}", data[at], data[at + 1] as i32);
        }
    });
}

/// The CPU may return any NaN. The kernels always return the same one.
fn canonical(x: f32) -> u32 {
    if x.is_nan() {
        0x7fc0_0000
    } else {
        x.to_bits()
    }
}

#[test]
fn arithmetic_is_exactly_rounded_for_every_kind_of_operand() {
    // Zero, subnormals, the smallest normals, neighbours of 1 and 2^24, the largest
    // finite values, infinity and NaN, with both signs.
    let magnitudes = [
        0,
        1,
        2,
        3,
        0x0000_0fff,
        0x003f_ffff,
        0x0040_0000,
        0x007f_ffff,
        0x0080_0000,
        0x0080_0001,
        0x00ff_ffff,
        0x0100_0000,
        0x1a00_0001,
        0x3300_0000,
        0x3380_0000,
        0x3380_0001,
        0x3f00_0000,
        0x3f7f_ffff,
        0x3f80_0000,
        0x3f80_0001,
        0x3fff_ffff,
        0x4040_0000,
        0x4b7f_ffff,
        0x4b80_0000,
        0x5f00_0000,
        0x7f00_0000,
        0x7f7f_fffe,
        0x7f7f_ffff,
        0x7f80_0000,
        0x7f80_0001,
        0x7fc0_0000,
    ];
    let special: Vec<u32> = magnitudes
        .iter()
        .flat_map(|&m| [m, m | (1 << 31)])
        .collect();
    let mut pairs: Vec<[u32; 2]> = special
        .iter()
        .flat_map(|&a| special.iter().map(move |&b| [a, b]))
        .collect();
    for i in 0..200_000_u32 {
        let (a, b) = (hash_u32(2 * i), hash_u32(2 * i + 1));
        // Any two bit patterns, then exponents close enough to round or cancel.
        pairs.push([a, b]);
        pairs.push([a, (a & 0x7f80_0000) ^ (b & 0x81ff_ffff)]);
        pairs.push([a, a ^ (b >> 28)]);
    }
    let data: Vec<u32> = pairs.iter().flat_map(|&[a, b]| [a, b, 0, 0, 0]).collect();
    let source = "fn kernel(item: u32) {
        let at = 5u * item;
        let a = data[at];
        let b = data[at + 1u];
        let results = vec4(add(a, b), sub(a, b), mul(a, b), div(a, b));
        let root = square_root(a);
        if retry(item) { return; }
        data[at] = results.x;
        data[at + 1u] = results.y;
        data[at + 2u] = results.z;
        data[at + 3u] = results.w;
        data[at + 4u] = root;
    }";
    each_gpu(|gpu| {
        for arithmetic in [EXACT, NATIVE] {
            let kernel = gpu.kernel(&[arithmetic, source]).unwrap();
            let results = gpu
                .launch(&kernel, pairs.len() as u32, &[[]], &data)
                .unwrap();
            for (&[a, b], actual) in pairs.iter().zip(results.chunks_exact(5)) {
                let (x, y) = (f32::from_bits(a), f32::from_bits(b));
                let expected = [x + y, x - y, x * y, x / y, x.sqrt()].map(canonical);
                assert_eq!(actual, expected, "{a:#010x} and {b:#010x}");
            }
        }
    });
}

#[test]
fn drivers_cannot_fuse_or_reorder_native_operations() {
    // Each line has a shortcut that changes the last bits: a fused product, a sum taken
    // in another order, a difference that cancels, and a constant folded into another.
    let source = "fn kernel(item: u32) {
        let a = data[4u * item];
        let b = data[4u * item + 1u];
        let c = data[4u * item + 2u];
        let product = add(mul(a, b), c);
        let sum = add(add(a, b), c);
        let lost = sub(sub(add(a, b), a), b);
        let scaled = mul(mul(c, 0x3dcccccdu), 0x40400000u);
        if retry(item) { return; }
        store3(4u * item, vec3(product, sum, lost));
        data[4u * item + 3u] = scaled;
    }";
    // Random signs and significands, with exponents close enough to round.
    let operands: Vec<[f32; 3]> = (0..50_000)
        .map(|i| {
            [0, 1, 2].map(|k| {
                let hash = hash_u32(3 * i + k);
                f32::from_bits((hash & (1 << 31)) | (0x3c00_0000 + hash % 0x0600_0000))
            })
        })
        .collect();
    let data: Vec<u32> = operands
        .iter()
        .flat_map(|&[a, b, c]| [a.to_bits(), b.to_bits(), c.to_bits(), 0])
        .collect();
    // The operands must be able to tell the difference.
    let changed = |shortcut: fn(f32, f32, f32) -> bool| {
        operands
            .iter()
            .filter(|[a, b, c]| shortcut(*a, *b, *c))
            .count()
    };
    assert!(changed(|a, b, c| a.mul_add(b, c) != a * b + c) > 5000);
    assert!(changed(|a, b, c| a + (b + c) != a + b + c) > 5000);
    assert!(changed(|a, b, _| (a + b) - a - b != 0.0) > 5000);
    assert!(changed(|_, _, c| c * (0.1 * 3.0) != c * 0.1 * 3.0) > 5000);
    each_gpu(|gpu| {
        let kernel = gpu.kernel(&[NATIVE, source]).unwrap();
        let items = operands.len() as u32;
        let results = gpu.launch(&kernel, items, &[[]], &data).unwrap();
        for ([a, b, c], actual) in operands.iter().zip(results.chunks_exact(4)) {
            let expected = [a * b + c, a + b + c, (a + b) - a - b, c * 0.1 * 3.0];
            assert_eq!(actual, expected.map(f32::to_bits), "{a}, {b}, {c}");
        }
    });
}

#[test]
fn only_doubtful_items_run_again_in_every_pass() {
    // Every pass scales by 2^-20 and adds an offset, so the items reach the subnormals
    // in different passes. The list must start empty each time.
    let source = "fn kernel(item: u32) {
        let next = add(mul(data[item], param(0u)), param(1u));
        if retry(item) { return; }
        data[item] = next;
    }";
    let scale = 2.0_f32.powi(-20);
    let start: Vec<f32> = (0..10_000)
        .map(|i| (hash3(i, 0, 5) - 0.5) * 2.0_f32.powi(i % 90))
        .collect();
    let offsets = [0.0_f32, 0.0, 1e-39, 0.0, 0.0, 3.0, 0.0, -0.0, 0.0];
    let passes = offsets.map(|x| [scale.to_bits(), x.to_bits()]);
    let mut expected = start.clone();
    for offset in offsets {
        for x in &mut expected {
            *x = *x * scale + offset;
        }
    }
    // More doubtful items than one row of the second dispatch can hold.
    let many = 65_535 * 64 + 1000;
    let tiny = vec![1e-38_f32.to_bits(); many as usize];
    // Zeros and steady states must not count as doubtful, or calm air would be slow.
    let certain = "fn kernel(item: u32) {
        let x = data[item];
        let y = add(mul(x, 0u), mul(sub(x, x), 0x3fc00000u));
        data[item] = add(y, x) ^ x ^ u32(doubtful);
        doubtful = false;
    }";
    each_gpu(|gpu| {
        let kernel = gpu.kernel(&[NATIVE, source]).unwrap();
        let data: Vec<u32> = start.iter().map(|x| x.to_bits()).collect();
        let items = data.len() as u32;
        let results = gpu.launch(&kernel, items, &passes, &data).unwrap();
        for (i, (x, bits)) in expected.iter().zip(results).enumerate() {
            assert_eq!(bits, x.to_bits(), "item {i}");
        }
        let halve = [[0.5_f32.to_bits(), 0]];
        let results = gpu.launch(&kernel, many, &halve, &tiny).unwrap();
        let half = (1e-38_f32 * 0.5).to_bits();
        assert!(results.iter().all(|&bits| bits == half));

        let kernel = gpu.kernel(&[NATIVE, certain]).unwrap();
        let data: Vec<u32> = [0.0, -0.0, 1.5, -7e-20, 3e30].map(f32::to_bits).to_vec();
        let results = gpu.launch(&kernel, 5, &[[]], &data).unwrap();
        assert_eq!(results, [0, 1 << 31, 0, 0, 0]);
    });
}

#[test]
fn a_native_kernel_that_ignores_doubtful_results_is_rejected() {
    // Neither kernel may hand out bits that the device could have flushed.
    let forgetful = "fn kernel(item: u32) { data[item] = mul(data[item], 0x3f000000u); }";
    let hasty = "fn kernel(item: u32) {
        if retry(item) { return; }
        data[item] = mul(data[item], 0x3f000000u);
    }";
    let mut data = vec![1.0_f32.to_bits(); 300];
    data[137] = 1e-38_f32.to_bits();
    data[290] = 1;
    each_gpu(|gpu| {
        for source in [forgetful, hasty] {
            let exact = gpu.kernel(&[EXACT, source]).unwrap();
            let results = gpu.launch(&exact, 300, &[[]], &data).unwrap();
            assert_eq!(results[137], (1e-38_f32 * 0.5).to_bits());
            if gpu.native() {
                let native = gpu.kernel(&[NATIVE, source]).unwrap();
                let error = gpu.launch(&native, 300, &[[]], &data).unwrap_err();
                assert_eq!(error, GpuError::Rejected { pass: 0, item: 137 });
            }
        }
    });
}

#[test]
fn native_arithmetic_is_recognized_in_any_module_that_holds_it() {
    let source = "fn kernel(item: u32) {
        let half = mul(data[item], 0x3f000000u);
        if retry(item) { return; }
        data[item] = half;
    }";
    // Every item is doubtful, far more than a list of no room would hold.
    let data = vec![1e-38_f32.to_bits(); 300];
    let halves = vec![(1e-38_f32 * 0.5).to_bits(); 300];
    let newline = format!("{NATIVE}\n");
    let joined = format!("{NATIVE}{source}");
    let modules: [&[&str]; 3] = [
        &[&newline, source],
        &[&joined],
        &[NATIVE.trim_end(), source],
    ];
    // A changed copy is not recognized, so it gets no second dispatch and no list.
    let changed = NATIVE.replace("IEEE 754", "IEEE-754");
    assert_ne!(changed, NATIVE);
    each_gpu(|gpu| {
        for modules in modules {
            let kernel = gpu.kernel(modules).unwrap();
            let results = gpu.launch(&kernel, 300, &[[]], &data).unwrap();
            assert_eq!(results, halves);
        }
        let kernel = gpu.kernel(&[&changed, source]).unwrap();
        let error = gpu.launch(&kernel, 300, &[[]], &data).unwrap_err();
        assert_eq!(error, GpuError::Rejected { pass: 0, item: 0 });
    });
}

#[test]
fn operands_that_could_overflow_never_reach_native_arithmetic() {
    // WGSL leaves an overflow open. The results here are ordinary, so only the operands can
    // make the items doubtful.
    let source = "fn kernel(item: u32) {
        let at = 3u * item;
        let sum = add(data[at], data[at + 1u]);
        let summed = doubtful;
        doubtful = false;
        let product = mul(data[at], data[at + 2u]);
        data[at] = sum;
        data[at + 1u] = product;
        data[at + 2u] = u32(summed) + 2u * u32(doubtful);
        doubtful = false;
    }";
    let huge = 2.0_f32.powi(127);
    let data = [[huge, -0.5 * huge, 0.5], [0.5 * huge, -0.25 * huge, 0.5]];
    let data: Vec<u32> = data.concat().into_iter().map(f32::to_bits).collect();
    each_gpu(|gpu| {
        if !gpu.native() {
            return;
        }
        let kernel = gpu.kernel(&[NATIVE, source]).unwrap();
        let results = gpu.launch(&kernel, 2, &[[]], &data).unwrap();
        // The first item is doubtful in both, the second one in neither.
        assert_eq!([results[2], results[5]], [3, 0]);
        let ordinary = [0.25 * huge, 0.25 * huge].map(f32::to_bits);
        assert_eq!(results[3..5], ordinary);
    });
}

#[test]
fn noise_matches_the_cpu_at_every_magnitude() {
    let mut points: Vec<Vec3> = (0..60_000)
        .map(|i| {
            let r = Vec3::new(hash3(i, 0, 1), hash3(i, 1, 1), hash3(i, 2, 1));
            (r - Vec3::splat(0.5)) * 2.0_f32.powi(i % 60 - 20)
        })
        .collect();
    let edges = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        -1e-9,
        -1e-40,
        0.999_999_94,
        8_388_607.5,
        -8_388_607.5,
        8_388_608.0,
        -2_147_483_648.0,
        2_147_483_648.0,
        f32::MAX,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for x in edges {
        points.extend(edges.map(|y| Vec3::new(x, y, 0.3)));
        points.extend(edges.map(|z| Vec3::new(7.25, x, z)));
    }
    each_gpu(|gpu| {
        // Amplitudes underflow to zero after 150 octaves.
        for (octaves, count) in [(0, 20), (1, points.len()), (5, points.len()), (200, 300)] {
            let points = &points[..count];
            let values = gpu.fbm3(points, octaves).unwrap();
            assert_eq!(values.len(), points.len());
            for (p, value) in points.iter().zip(values) {
                let expected = fbm3(*p, octaves);
                assert_eq!(value.to_bits(), expected.to_bits(), "{p}, {octaves}");
            }
        }
        assert!(gpu.fbm3(&[], 3).unwrap().is_empty());
    });
}

const WIND: WindField = WindField {
    base_velocity: Vec3::new(9.5, 0.0, 2.5),
    gust_amplitude: 3.5,
    gust_frequency_hz: 0.28,
    turbulence_scale: 0.08,
};
const GRAVITY: Vec3 = Vec3::new(0.0, -9.81, 0.0);

fn snow(count: usize) -> ParticleField {
    let mut field = ParticleField::with_capacity(count);
    for i in 0..count {
        let i = i as f32;
        let position = Vec3::new(i * 0.37 - 90.0, 9.0 - i * 0.02, i * -0.11);
        field.push(position, Vec3::Y * 0.01 * i, 0.01);
    }
    field
}

fn bits(field: &ParticleField) -> Vec<u32> {
    [&field.positions, &field.velocities]
        .into_iter()
        .flat_map(|v| [&v.x, &v.y, &v.z])
        .flatten()
        .map(|x| x.to_bits())
        .collect()
}

#[test]
fn particles_match_the_cpu_bit_for_bit_after_many_steps() {
    let (dt, drag) = (1.0 / 30.0, 0.8);
    let times: Vec<f32> = (0..40).map(|i| i as f32 / 30.0).collect();
    // The last workgroup is only partly filled.
    let start = snow(3001);
    let mut expected = start.clone();
    for &t in &times {
        expected.step(&WIND, GRAVITY, drag, dt, t);
    }
    assert_ne!(bits(&expected), bits(&start));
    each_gpu(|gpu| {
        eprintln!("native f32: {}", gpu.native());
        // One long launch, then the same steps split over several launches.
        for split in [times.len(), 13] {
            let mut actual = start.clone();
            for times in times.chunks(split) {
                gpu.step_particles(&mut actual, &WIND, GRAVITY, drag, dt, times)
                    .unwrap();
            }
            assert!(bits(&actual) == bits(&expected), "{}", gpu.info());
            eprintln!(
                "compared {} words of particle state with the CPU on {}: equal",
                bits(&actual).len(),
                gpu.info()
            );
            assert_eq!(actual.radii, start.radii);
        }
    });
}

#[test]
fn a_failed_step_names_the_first_item_and_keeps_the_particles() {
    let mut start = snow(700);
    // These two overflow in the second step, and others would only fail later.
    for i in [650, 333] {
        start.velocities.set(i, Vec3::X * 3e38);
        start.positions.set(i, Vec3::ZERO);
    }
    let times = [0.0; 5];
    each_gpu(|gpu| {
        gpu.check_particle_batch(start.len(), times.len()).unwrap();
        for (particles, steps) in [(usize::MAX, 1), (1, usize::MAX)] {
            assert!(matches!(
                gpu.check_particle_batch(particles, steps),
                Err(GpuError::Input(_))
            ));
        }
        let mut field = start.clone();
        let result = gpu.step_particles(&mut field, &WIND, GRAVITY, 0.0, 1.0, &times);
        assert_eq!(result, Err(GpuError::Rejected { pass: 1, item: 333 }));
        assert_eq!(bits(&field), bits(&start));
        for dt in [f32::NAN, f32::INFINITY, -1.0] {
            let result = gpu.step_particles(&mut field, &WIND, GRAVITY, 0.0, dt, &times);
            assert!(matches!(result, Err(GpuError::Input(_))), "{dt}");
        }
        gpu.step_particles(&mut field, &WIND, GRAVITY, 0.0, 0.0, &times)
            .unwrap();
        gpu.step_particles(&mut field, &WIND, GRAVITY, 0.0, 1.0, &[])
            .unwrap();
        assert_eq!(bits(&field), bits(&start));
        let mut nothing = ParticleField::with_capacity(0);
        gpu.step_particles(&mut nothing, &WIND, GRAVITY, 0.0, 1.0, &times)
            .unwrap();
        field.velocities.z.pop();
        let result = gpu.step_particles(&mut field, &WIND, GRAVITY, 0.0, 1.0, &times);
        assert!(matches!(result, Err(GpuError::Input(_))));
    });
}

#[test]
fn a_kernel_cannot_launch_on_another_device_of_the_same_adapter() {
    each_gpu(|a| {
        let b = Gpu::open_where(|info| info == a.info()).unwrap();
        let first = a.kernel(&["fn kernel(i: u32) { data[i] = 10u; }"]).unwrap();
        let second = b.kernel(&["fn kernel(i: u32) { data[i] = 20u; }"]).unwrap();
        assert!(matches!(
            b.launch(&first, 1, &[[]], &[0]),
            Err(GpuError::Input(_))
        ));
        assert_eq!(a.launch(&first, 1, &[[]], &[0]).unwrap(), [10]);
        assert_eq!(b.launch(&second, 1, &[[]], &[0]).unwrap(), [20]);
    });
}

#[test]
fn launch_checks_pass_sizes_and_orders_rejections_by_pass_then_item() {
    each_gpu(|gpu| {
        let kernel = gpu
            .kernel(&["fn kernel(item: u32) {
            if item == param(0u) || item == param(1u) { fail(item); }
        }"])
            .unwrap();
        // Different lengths force a stride of more than one alignment block.
        let passes: &[&[u32]] = &[&[999; 72], &[570, 95], &[0, 1]];
        assert_eq!(
            gpu.launch(&kernel, 600, passes, &[0]),
            Err(GpuError::Rejected { pass: 1, item: 95 })
        );
        assert_eq!(
            gpu.launch(&kernel, 0, passes, &[]).unwrap(),
            Vec::<u32>::new()
        );
        assert_eq!(gpu.launch(&kernel, 1, &passes[..0], &[3]).unwrap(), [3]);
        assert!(matches!(
            gpu.launch(&kernel, 1, passes, &[]),
            Err(GpuError::Input(_))
        ));
        // Zero-sized parameters let us exercise the limit without a large allocation.
        assert!(matches!(
            gpu.launch(&kernel, 1, &[[]; 1 << 30], &[0]),
            Err(GpuError::Input(_))
        ));
    });
}

#[test]
fn custom_kernels_chain_passes_and_report_bad_source() {
    each_gpu(|gpu| {
        let source = "fn kernel(item: u32) { data[item] = data[item] * param(0u) + param(1u); }";
        let kernel = gpu.kernel(&[source]).unwrap();
        // More workgroups than one row of a dispatch can hold.
        let items = 65_535 * 64 + 1000;
        let data: Vec<u32> = (0..items + 5).collect();
        let result = gpu
            .launch(&kernel, items, &[[3, 1], [5, 2]], &data)
            .unwrap();
        for (i, &value) in result.iter().enumerate() {
            let i = i as u32;
            // Words beyond the last item stay as they are.
            let expected = if i < items {
                i.wrapping_mul(15).wrapping_add(7)
            } else {
                i
            };
            assert_eq!(value, expected, "{i}");
        }
        for source in ["fn kernel(item: u32) { data[item] = 1.5; }", "", "fn"] {
            let error = gpu.kernel(&[source]).unwrap_err();
            assert!(matches!(error, GpuError::Kernel(_)), "{error}");
        }
        // The device stays usable after an error.
        assert_eq!(gpu.launch(&kernel, 1, &[[2, 1]], &[4]).unwrap(), [9]);
    });
    assert!(matches!(
        Gpu::open_where(|_| false),
        Err(GpuError::NoAdapter)
    ));
}
