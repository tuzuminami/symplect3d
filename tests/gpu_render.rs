//! The GPU renderer has to come close to the CPU on every adapter of this machine.
//!
//! Machines without any adapter skip these tests. Set `SYMPLECT3D_REQUIRE_GPU=1` to
//! fail instead.
#![cfg(feature = "wgpu")]

use std::io::ErrorKind;
use std::num::NonZeroU32;

use symplect3d::backend::CpuRayonBackend;
use symplect3d::color::ToneMapper;
use symplect3d::glam::{Vec2, Vec3};
use symplect3d::gpu::{Gpu, GpuScene};
use symplect3d::post::ExposureSettings;
use symplect3d::qa::{ParityReport, QaReport};
use symplect3d::render::{try_render_with, DualRenderOutput, Region, RenderConfig, RenderOptions};
use symplect3d::scenes::{BuiltinScene, SnowShoreMacroScene, SunsetPoleCloudsScene};

fn each_gpu(check: impl Fn(&Gpu)) {
    let list = Gpu::list();
    if list.is_empty() {
        let required = std::env::var("SYMPLECT3D_REQUIRE_GPU").as_deref() == Ok("1");
        assert!(!required, "no GPU adapter found");
        eprintln!("skipped: no GPU adapter");
    }
    for (index, wanted) in list.iter().enumerate() {
        let mut adapters = 0..;
        let gpu = Gpu::open_where(|info| adapters.next() == Some(index) && info == wanted)
            .unwrap_or_else(|e| panic!("cannot open adapter {index} ({wanted}): {e}"));
        eprintln!("testing {wanted}");
        check(&gpu);
    }
}

fn config(frame: u32, samples: u32) -> RenderConfig {
    RenderConfig {
        width: 320,
        height: 180,
        frame,
        fps: 30,
        samples,
    }
}

fn cpu(scene: &dyn GpuScene, cfg: RenderConfig, options: RenderOptions) -> DualRenderOutput {
    try_render_with(scene, &CpuRayonBackend::new(), cfg, options).unwrap()
}

fn gpu(
    gpu: &Gpu,
    scene: &dyn GpuScene,
    cfg: RenderConfig,
    options: RenderOptions,
) -> DualRenderOutput {
    gpu.render(scene, &CpuRayonBackend::new(), cfg, options)
        .unwrap()
}

/// The picture passes the comparison with its reference and the QA of every render.
fn assert_close(reference: &DualRenderOutput, picture: &DualRenderOutput, what: &str) {
    let report = ParityReport::compare(reference, picture);
    assert!(report.pass, "{what}: {}", report.to_json());
    let qa = QaReport::evaluate("gpu", 0, picture);
    assert!(qa.pass, "{what}: {}", qa.to_json());
    assert_eq!(qa.geometry_parity_mismatch_px, 0, "{what}");
    assert_eq!(qa.clay_max_chroma_diff, 0, "{what}");
    eprintln!("compared {what} with the CPU: {}", report.to_json());
}

/// Without this, a test could pass because the change it is about is not visible at all.
fn assert_apart(reference: &DualRenderOutput, other: &DualRenderOutput, what: &str) {
    let report = ParityReport::compare(reference, other);
    assert!(!report.pass, "{what} changes nothing: {}", report.to_json());
}

#[test]
fn both_scenes_match_the_cpu_over_time_and_with_more_samples() {
    let frames = [config(0, 1), config(0, 4), config(47, 1), config(200, 2)];
    let options = RenderOptions::default();
    let scenes = BuiltinScene::all().iter().map(BuiltinScene::build_gpu);
    let references: Vec<_> = scenes
        .flat_map(|scene| frames.map(|cfg| (cpu(scene.as_ref(), cfg, options), cfg)))
        .collect();
    each_gpu(|device| {
        for (id, references) in BuiltinScene::all().iter().zip(references.chunks(4)) {
            let scene = id.build_gpu();
            for (reference, cfg) in references {
                let picture = gpu(device, scene.as_ref(), *cfg, options);
                assert_close(reference, &picture, &format!("{} {cfg:?}", id.name()));
            }
        }
    });
}

#[test]
fn changes_to_the_public_fields_of_the_scenes_reach_the_shader() {
    let mut pole = SunsetPoleCloudsScene::new();
    pole.wind.base_velocity = Vec3::new(-2.0, 0.3, 4.0);
    pole.wind.gust_amplitude = 1.5;
    pole.clouds.coverage = 0.8;
    pole.clouds.density_scale *= 0.5;
    pole.clouds.top_altitude += 200.0;
    pole.lighting.sun_dir = Vec3::new(-0.5, 0.6, -0.4).normalize();
    pole.lighting.sky_zenith = Vec3::new(0.1, 0.5, 0.2);
    let mut shore = SnowShoreMacroScene::new();
    shore.waves.amplitude *= 1.6;
    shore.waves.wavelength *= 0.7;
    shore.waves.direction = Vec2::new(-0.3, 1.0);
    shore.lighting.fog_density *= 4.0;
    shore.lighting.sun_color = Vec3::new(2.0, 1.0, 0.5);
    let mut shaded = SnowShoreMacroScene::new();
    shaded.contact_shadows = !shaded.contact_shadows;

    let (cfg, options) = (config(33, 1), RenderOptions::default());
    let original = [
        cpu(&SunsetPoleCloudsScene::new(), cfg, options),
        cpu(&SnowShoreMacroScene::new(), cfg, options),
    ];
    let scenes: [(&dyn GpuScene, _, _); 3] = [
        (&pole, &original[0], "the sky, wind and light of the pole"),
        (
            &shore,
            &original[1],
            "the waves, fog and light of the shore",
        ),
        (&shaded, &original[1], "contact shadows"),
    ];
    let references = scenes.map(|(scene, _, _)| cpu(scene, cfg, options));
    for ((_, original, what), reference) in scenes.iter().zip(&references) {
        assert_apart(original, reference, what);
    }
    each_gpu(|device| {
        for ((scene, _, what), reference) in scenes.iter().zip(&references) {
            assert_close(reference, &gpu(device, *scene, cfg, options), what);
        }
    });
}

/// The CPU rounds the angle of a wave to steps that grow with the phase, and so must the GPU.
#[test]
fn waves_with_a_large_phase_match_the_cpu() {
    let shore = |speed, direction| {
        let mut scene = SnowShoreMacroScene::new();
        scene.waves.speed = speed;
        scene.waves.wavelength = std::f32::consts::TAU;
        scene.waves.direction = direction;
        scene
    };
    let slanted = SnowShoreMacroScene::new().waves.direction;
    let scenes = [
        (shore(1e8, Vec2::ZERO), "phase 1e8 without a direction"),
        (shore(1e8, slanted), "phase 1e8"),
        (shore(-3e30, slanted), "phase -3e30"),
        (shore(6e3, slanted), "phase 6e3"),
        (
            shore(16_777_215.0, Vec2::NEG_Y),
            "phase just below a power of two",
        ),
    ];
    // At one second.
    let (cfg, options) = (config(30, 1), RenderOptions::default());
    let references = scenes.each_ref().map(|(scene, _)| cpu(scene, cfg, options));
    each_gpu(|device| {
        for ((scene, what), reference) in scenes.iter().zip(&references) {
            assert_close(reference, &gpu(device, scene, cfg, options), what);
        }
    });
}

#[test]
fn the_supported_options_work_as_on_the_cpu() {
    let plain = RenderOptions::default();
    let whole = NonZeroU32::MIN;
    let shore = SnowShoreMacroScene::new();
    let pole = SunsetPoleCloudsScene::new();
    let cases: [(&dyn GpuScene, _, _); 4] = [
        (&shore, plain.shutter(whole), "shutter"),
        (&pole, plain.shutter(whole).moving_camera(), "moving camera"),
        (
            &pole,
            plain.exposure(ExposureSettings::NEUTRAL.brighter(-1.0)),
            "exposure",
        ),
        (&shore, plain.tone_mapper(ToneMapper::Agx), "tone mapper"),
    ];
    // Slow frames, so that the scene moves far while the shutter is open.
    let cfg = RenderConfig {
        fps: 2,
        ..config(3, 4)
    };
    let references = cases.map(|(scene, options, _)| cpu(scene, cfg, options));
    for ((scene, _, what), reference) in cases.iter().zip(&references) {
        assert_apart(&cpu(*scene, cfg, plain), reference, what);
    }
    each_gpu(|device| {
        for ((scene, options, what), reference) in cases.iter().zip(&references) {
            assert_close(reference, &gpu(device, *scene, cfg, *options), what);
        }
    });
}

/// The frame has more pixels than one launch takes, and the regions lie across the border.
#[test]
fn a_region_has_the_pixels_of_the_whole_frame() {
    let cfg = RenderConfig {
        width: 1201,
        height: 1000,
        ..config(0, 1)
    };
    let scene = SunsetPoleCloudsScene::new();
    each_gpu(|device| {
        let whole = gpu(device, &scene, cfg, RenderOptions::default());
        let again = gpu(device, &scene, cfg, RenderOptions::default());
        assert!(
            whole.beauty.rgb == again.beauty.rgb,
            "a second render differs"
        );
        for (x, y, width, height) in [(0, 0, 1201, 1), (513, 850, 101, 47), (1200, 3, 1, 997)] {
            let region = Region {
                x,
                y,
                width,
                height,
            };
            let part = gpu(device, &scene, cfg, RenderOptions::default().region(region));
            assert_eq!((part.beauty.width, part.beauty.height), (width, height));
            for row in 0..height {
                let from = ((y + row) * cfg.width + x) as usize;
                let to = (row * width) as usize;
                let n = width as usize;
                for (part, whole) in [(&part.beauty, &whole.beauty), (&part.clay, &whole.clay)] {
                    let (part, whole) = (&part.rgb[to * 3..], &whole.rgb[from * 3..]);
                    assert!(part[..n * 3] == whole[..n * 3], "{region:?} row {row}");
                }
                let hits = part.geometry[to..].iter().zip(&whole.geometry[from..]);
                for (part, whole) in hits.take(n) {
                    assert_eq!(part.surface_id, whole.surface_id, "{region:?} row {row}");
                    assert_eq!(part.depth, whole.depth, "{region:?} row {row}");
                }
            }
        }
    });
}

#[test]
fn a_refused_render_leaves_the_gpu_usable() {
    each_gpu(|device| {
        let scene = SunsetPoleCloudsScene::new();
        let backend = CpuRayonBackend::new();
        let outside = Region {
            x: 319,
            y: 0,
            width: 2,
            height: 1,
        };
        let mut broken = SunsetPoleCloudsScene::new();
        broken.lighting.fog_density = f32::NAN;
        let plain = RenderOptions::default();
        for (scene, cfg, options) in [
            (&scene, config(0, 1), plain.hdr()),
            (&scene, config(0, 1), plain.region(outside)),
            (&scene, config(0, 0), plain),
            (&broken, config(0, 1), plain),
        ] {
            let e = device.render(scene, &backend, cfg, options).unwrap_err();
            assert_eq!(e.kind(), ErrorKind::InvalidInput, "{e}");
        }
        gpu(device, &scene, config(0, 1), plain);
    });
}
