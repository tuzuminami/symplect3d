# Starter scene

[macOS setup](setup-macos.md) | [macOS の準備](setup-macos.ja.md) | [macOS 准备](setup-macos.zh-CN.md)

A complete `src/main.rs` for a separate scene crate that depends on symplect3d v0.3.0: two rocks in moving water, 15 seconds. It shows the program every recipe asks for: one-frame cuts between Beauty and Clay, a check of every frame, resuming, and sound. It is not one of the owner's works. The water does not react to the rocks, and there is no splash or foam.

*別クレートの `src/main.rs` の全文です。動く水に岩が2つある 15 秒の場面で、切り替え、検査、再開、音の作り方を示します。オーナーの作品ではありません。水は岩に反応せず、しぶきも泡もありません。*

*独立 crate 的完整 `src/main.rs`：流动的水中有两块岩石，15 秒。演示画面切换、检查、续渲和声音的写法。这不是所有者的作品。水不会对岩石作出反应，也没有飞溅和泡沫。*

```rust
use std::{collections::HashMap, error::Error, fs, path::Path, time::Instant};

use symplect3d::audio::save_wav;
use symplect3d::backend::CpuRayonBackend;
use symplect3d::camera::Camera;
use symplect3d::glam::{Vec2, Vec3};
use symplect3d::material::{LightingRig, Material};
use symplect3d::math::{Ray, fbm3};
use symplect3d::qa::QaReport;
use symplect3d::refraction::ClearMedium;
use symplect3d::render::{RenderConfig, RenderOptions, Scene, TimelineSchedule, try_render_with};
use symplect3d::sdf::{Hit, SdfSample, sd_sphere, soft_shadow, sphere_trace};

const FPS: u32 = 30;
const FRAMES: u32 = 450;
/// Clay from the first number up to, but not including, the second.
const CLAY: [(u32, u32); 1] = [(150, 255)];
const ROCK: u16 = 1;
const WATER: u16 = 2;

/// Height and slope of the water. Picture and sound both read this.
fn water(p: Vec2, t: f32) -> (f32, Vec2) {
    let (mut height, mut slope) = (0.0, Vec2::ZERO);
    for (dir, k, a) in [(0.2, 5.0, 0.030), (0.9, 9.0, 0.012), (-0.6, 15.0, 0.005)] {
        let dir = Vec2::from_angle(dir);
        let phase = k * dir.dot(p) - (9.81_f32 * k).sqrt() * t;
        height += a * phase.cos();
        slope -= dir * (a * k * phase.sin());
    }
    (height, slope)
}

/// Two rocks on a flat bed 0.35 m below the water.
fn ground(p: Vec3) -> SdfSample {
    let rocks = sd_sphere(p - Vec3::new(-0.45, -0.15, 0.0), 0.42)
        .min(sd_sphere(p - Vec3::new(0.55, -0.40, 0.35), 0.28));
    let rough = if rocks < 0.1 {
        0.08 * (fbm3(p * 6.0, 4) - 0.5)
    } else {
        0.0
    };
    SdfSample::new((rocks + rough).min(p.y + 0.35) * 0.7, ROCK)
}

struct Starter(LightingRig);

impl Starter {
    fn solid(&self, ray: &Ray) -> Option<Hit> {
        sphere_trace(ray, 0.0, 12.0, 400, 5e-4, ground)
    }

    fn rock(&self, ray: &Ray, hit: &Hit, t: f32) -> (Vec3, f32) {
        let p = hit.position;
        let above = p.y - water(Vec2::new(p.x, p.z), t).0;
        let wet = 1.0 - (above / 0.12).clamp(0.0, 1.0);
        let grain = 0.7 + 0.6 * fbm3(p * 40.0, 3);
        let mut stone = Material::matte(Vec3::splat(0.16 - 0.11 * wet) * grain, 0.9 - 0.6 * wet);
        stone.specular = if above > 0.0 { 0.5 } else { 0.0 };
        let start = p + hit.normal * 2e-3;
        let shadow = soft_shadow(start, self.0.sun_dir, 0.01, 3.0, 20.0, 64, ground);
        let ao = 0.4 + 0.6 * (ground(p + hit.normal * 0.05).dist / 0.035).clamp(0.0, 1.0);
        (
            self.0
                .shade_beauty(&stone, hit.normal, -ray.dir, shadow, ao),
            0.8 * self.0.shade_clay(hit.normal, -ray.dir, shadow, ao),
        )
    }
}

impl Scene for Starter {
    fn name(&self) -> &'static str {
        "starter"
    }
    fn description(&self) -> &'static str {
        "two rocks in moving water"
    }
    fn camera(&self, _: f32) -> Camera {
        Camera::look_at(
            Vec3::new(0.0, 0.75, 2.4),
            Vec3::new(0.0, -0.05, 0.0),
            Vec3::Y,
            34.0,
        )
    }

    fn trace_primary(&self, ray: &Ray, t: f32) -> Option<Hit> {
        let solid = self.solid(ray);
        if ray.dir.y >= -1e-3 {
            return solid;
        }
        let mut far = -ray.origin.y / ray.dir.y;
        for _ in 0..4 {
            let p = ray.at(far);
            let (height, slope) = water(Vec2::new(p.x, p.z), t);
            let rate = ray.dir.y - slope.dot(Vec2::new(ray.dir.x, ray.dir.z));
            far -= (p.y - height) / rate.min(-0.05);
        }
        if far <= 0.0 || solid.is_some_and(|s| s.t < far) {
            return solid;
        }
        let position = ray.at(far);
        let slope = water(Vec2::new(position.x, position.z), t).1;
        let normal = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
        Some(Hit {
            t: far,
            position,
            normal,
            surface_id: WATER,
        })
    }

    fn shade_beauty(&self, ray: &Ray, hit: Option<&Hit>, t: f32) -> Vec3 {
        let Some(hit) = hit else {
            return self.0.sample_sky(ray.dir);
        };
        if hit.surface_id == ROCK {
            return self.rock(ray, hit, t).0;
        }
        let sea = ClearMedium::WATER;
        let split = sea.split(ray.dir, hit.normal);
        let below = split.refracted.map_or(Vec3::ZERO, |dir| {
            let down = Ray::new(hit.position + dir * 1e-3, dir);
            let deep = Vec3::new(0.01, 0.05, 0.06);
            self.solid(&down).map_or(deep, |bed| {
                self.rock(&down, &bed, t).0 * sea.transmittance(2.0 * bed.t)
            })
        });
        let sky = self.0.sample_sky(split.reflected);
        sky * split.reflectance + below * (1.0 - split.reflectance)
    }

    fn shade_clay(&self, ray: &Ray, hit: Option<&Hit>, t: f32) -> f32 {
        match hit {
            None => 0.5,
            Some(hit) if hit.surface_id == ROCK => self.rock(ray, hit, t).1,
            Some(hit) => self.0.shade_clay(hit.normal, -ray.dir, 1.0, 1.0),
        }
    }
}

/// Noise that follows the level of the water in front of the rock.
fn sound(path: &str) -> Result<(), Box<dyn Error>> {
    let (mut seed, mut low) = (1_u32, [0.0_f32; 2]);
    let samples: Vec<[f32; 2]> = (0..FRAMES * 48_000 / FPS)
        .map(|i| {
            let level = water(Vec2::new(-0.1, 0.4), i as f32 / 48_000.0).0;
            let loud = 0.1 + (level / 0.03).max(0.0);
            low = low.map(|old| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                old + 0.12 * ((seed >> 16) as f32 / 32_768.0 - 1.0 - old)
            });
            low.map(|x| x * loud)
        })
        .collect();
    save_wav(&samples, path)?;
    println!("{path}");
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, options)) = args.split_first() else {
        return Err("use: render --out DIR [options] or audio --out FILE.wav".into());
    };
    let mut given: HashMap<&str, &str> = HashMap::new();
    for pair in options.chunks(2) {
        let [key, value] = pair else {
            return Err("every option needs a value".into());
        };
        given.insert(key, value);
    }
    let number = |key: &str, default: u32| given.get(key).map_or(Ok(default), |v| v.parse());
    let out = *given.get("--out").ok_or("--out is missing")?;
    match command.as_str() {
        "audio" => return sound(out),
        "render" => {}
        other => return Err(format!("unknown command {other}").into()),
    }
    let (start, end) = (number("--start", 0)?, number("--end", FRAMES)?);
    let resume = number("--resume", 0)? == 1;
    let schedule = TimelineSchedule {
        fps: FPS,
        total_frames: FRAMES,
        clay_windows: CLAY.to_vec(),
    };
    let sun_dir = Vec3::new(0.6, 0.45, -0.5).normalize();
    let scene = Starter(LightingRig {
        sun_dir,
        sun_color: Vec3::new(3.4, 2.9, 2.3),
        sky_zenith: Vec3::new(0.22, 0.34, 0.52),
        sky_horizon: Vec3::new(0.66, 0.70, 0.74),
        ground_bounce: Vec3::new(0.10, 0.10, 0.09),
        fog_density: 0.0,
    });
    let dir = Path::new(out);
    fs::create_dir_all(dir)?;
    for frame in start..end {
        let name = |pass: &str| dir.join(format!("{pass}_{frame:04}.png"));
        // cut_ is made last, so a frame with a cut_ file is complete.
        if resume && name("cut").exists() {
            continue;
        }
        let clock = Instant::now();
        let cfg = RenderConfig {
            width: number("--width", 640)?,
            height: number("--height", 360)?,
            frame,
            fps: FPS,
            samples: number("--samples", 4)?,
        };
        let pair = try_render_with(
            &scene,
            &CpuRayonBackend::new(),
            cfg,
            RenderOptions::default(),
        )?;
        let qa = QaReport::evaluate(scene.name(), frame, &pair);
        qa.save_json(dir.join(format!("qa_{frame:04}.json")))?;
        if !qa.pass {
            return Err(format!("QA failed in frame {frame}").into());
        }
        pair.beauty.save_png(name("beauty"))?;
        pair.clay.save_png(name("clay"))?;
        let shown = if schedule.is_clay_frame(frame) {
            "clay"
        } else {
            "beauty"
        };
        let _ = fs::remove_file(name("cut"));
        fs::hard_link(name(shown), name("cut"))?;
        println!(
            "frame {frame} {shown} {:.2} s",
            clock.elapsed().as_secs_f32()
        );
    }
    Ok(())
}
```
