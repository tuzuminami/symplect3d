//! Stones fall onto a paved ramp, roll down and hit each other. The contacts of the simulation
//! place every sound, so that the picture, the sound and the list of events agree. Writes
//! Beauty and Clay as PNG sequences at 30 fps, `mix.wav` and `events.json`. The hashes that it
//! prints must not depend on RAYON_NUM_THREADS.
//!
//! ```bash
//! cargo run --release --example falling_stones -- [DIR] [WIDTH] [HEIGHT] [SAMPLES] [EVERY]
//! # The sound and the list of events without pictures.
//! cargo run --release --example falling_stones -- out/falling_stones 640 360 4 0
//! python3 scripts/sound_sheet.py out/falling_stones/mix.wav out/falling_stones/events.json sheet.png
//! ```
//!
//! The sounds are models that were fitted to no recording. Stones that roll without bouncing
//! are silent, because only collisions make a sound here.
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
#[cfg(unix)]
use std::{
    fs::Permissions,
    os::unix::fs::{chown, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _},
};

use symplect3d::audio::{
    save_wav_at_loudness, EventStatus, ImpactMaterial, Listener, Loudness, LoudnessMeasure,
    LoudnessTarget, Sound, SoundBed, SoundEntry, SoundMix, SoundTimeline,
};
use symplect3d::backend::CpuRayonBackend;
use symplect3d::camera::Camera;
use symplect3d::glam::{Quat, Vec2, Vec3};
use symplect3d::heightmap::HeightMap;
use symplect3d::material::LightingRig;
use symplect3d::math::portable::{cos, sin};
use symplect3d::math::{hash2, smoothstep, Ray};
use symplect3d::qa::QaReport;
use symplect3d::render::{try_render_dual, RenderConfig, Scene, SceneFrame};
use symplect3d::rigid::{
    impacts, ContactEvent, ContactMaterial, Impact, RigidBody, RigidShape, RigidWorld,
};
use symplect3d::sdf::Hit;
use symplect3d::surface::{Surface, SurfaceKind};

/// Frames per second of all sounds of the library.
const SAMPLE_RATE: u32 = 48_000;
const FPS: u32 = 30;
const SECONDS: u32 = 8;
const FRAMES: u32 = FPS * SECONDS;
/// Steps of the stones per frame.
const STEPS: u32 = 32;

const DENSITY: f32 = 2600.0;
/// Stiffness of a contact in N/m^1.5, and the time in s in which contacts are one collision.
const STIFFNESS: f32 = 1e9;
const WINDOW: f64 = 0.02;
/// Speed in m/s of a blow at full strength. A fall of 2 m ends at 6.3 m/s.
const FULL_SPEED: f32 = 7.0;
/// Length in m of the stone whose sound has size 1.
const USUAL_LENGTH: f32 = 0.3;

/// Fall of the ramp per metre, and half the width of the bend into the flat.
const GRADE: f32 = 0.42;
const BEND: f32 = 0.5;
/// Length and width of the paving slabs in m.
const SLAB: Vec2 = Vec2::new(1.1, 0.7);

/// When a stone is let go in s, its place x, its height above the ground and z in m, and its
/// length in m.
const CAST: [(f32, [f32; 3], f32); 6] = [
    (0.0, [-2.3, 1.7, -0.5], 0.34),
    (0.9, [-1.9, 2.1, 0.3], 0.22),
    (1.7, [-2.5, 1.9, -0.7], 0.50),
    (2.8, [-1.5, 2.3, -0.5], 0.16),
    (3.5, [-2.2, 1.8, -0.2], 0.28),
    (4.3, [1.2, 2.2, -0.4], 0.40),
];

/// The paved ground: a ramp that falls toward +x and bends into the flat, with slabs that lie
/// up to 3 mm too high or too low and joints between them.
fn paving(p: Vec2) -> f32 {
    let mean = if p.x >= BEND {
        0.0
    } else if p.x <= -BEND {
        -GRADE * p.x
    } else {
        GRADE * (BEND - p.x) * (BEND - p.x) / (4.0 * BEND)
    };
    let (slab, edge) = slab_at(p);
    let uneven = 0.006 * (hash2(slab.0, slab.1) - 0.5);
    mean + uneven - 0.012 * (1.0 - smoothstep(0.006, 0.022, edge))
}

/// The slab at a place, with every second row shifted by half a slab, and the distance to its
/// edge in m.
fn slab_at(p: Vec2) -> ((i32, i32), f32) {
    let row = (p.y / SLAB.y).floor();
    let shift = 0.5 * row.rem_euclid(2.0);
    let along = p.x / SLAB.x + shift;
    let column = along.floor();
    let inside = Vec2::new(along - column, p.y / SLAB.y - row);
    let edge = inside.min(Vec2::ONE - inside) * SLAB;
    ((column as i32, row as i32), edge.min_element())
}

/// A stone with 6 rings of 9 vertices that hashes move in and out. Its longest axis is close
/// to `length`.
fn stone_mesh(index: usize, length: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    const RINGS: u32 = 6;
    const SECTORS: u32 = 9;
    let axes = Vec3::new(1.0, 0.80, 0.88) * 0.5 * length;
    let point = |ring: u32, sector: u32| {
        let polar = ring as f32 / (RINGS + 1) as f32 * PI;
        let turn = (sector as f32 + 0.5 * (ring % 2) as f32) / SECTORS as f32 * TAU;
        let key = (ring * SECTORS + sector) as i32;
        let out = 0.86 + 0.22 * hash2(key, index as i32 * 17 + 5);
        Vec3::new(cos(polar), sin(polar) * sin(turn), sin(polar) * cos(turn)) * out * axes
    };
    let mut points = vec![point(0, 0)];
    for ring in 1..=RINGS {
        points.extend((0..SECTORS).map(|sector| point(ring, sector)));
    }
    points.push(point(RINGS + 1, 0));

    let at = |ring: u32, sector: u32| 1 + (ring - 1) * SECTORS + sector % SECTORS;
    let last = points.len() as u32 - 1;
    let mut triangles = Vec::new();
    for s in 0..SECTORS {
        triangles.push([0, at(1, s + 1), at(1, s)]);
        triangles.push([last, at(RINGS, s), at(RINGS, s + 1)]);
        for ring in 1..RINGS {
            // Odd rings are turned by half a sector.
            let (a, b) = (at(ring, s), at(ring, s + 1));
            let (c, d) = (at(ring + 1, s), at(ring + 1, s + 1));
            if ring % 2 == 1 {
                triangles.extend([[a, b, d], [a, d, c]]);
            } else {
                triangles.extend([[a, b, c], [b, d, c]]);
            }
        }
    }
    (points, triangles)
}

/// The simulated motion: the place and the turn of every stone in each frame, and the contacts.
struct Film {
    ground: HeightMap,
    shapes: Vec<RigidShape>,
    /// For each frame, the stones that have been let go so far.
    poses: Vec<Vec<(Vec3, Quat)>>,
    /// Contacts with the times of their steps in s.
    contacts: Vec<(f64, ContactEvent)>,
    state_hash: u64,
}

impl Film {
    fn simulate() -> io::Result<Self> {
        let ground = HeightMap::from_fn(Vec2::new(-7.0, -7.0), 0.0125, 1121, 881, paving)
            .map_err(io::Error::other)?;
        let shapes = CAST
            .iter()
            .enumerate()
            .map(|(i, &(_, _, length))| {
                let (points, triangles) = stone_mesh(i, length);
                RigidShape::from_mesh(&points, &triangles)
            })
            .collect::<io::Result<Vec<_>>>()?;
        let stone = |rolling| ContactMaterial {
            restitution: 0.32,
            friction: 0.6,
            rolling,
        };
        let mut world = RigidWorld::default();
        world.ground = stone(0.0);
        let mut film = Self {
            ground,
            shapes,
            poses: Vec::new(),
            contacts: Vec::new(),
            state_hash: 0,
        };
        let rate = FPS * STEPS;
        let mut events = Vec::new();
        for step in 0..FRAMES * STEPS {
            let next = world.bodies().len();
            if let Some(&(start, [x, above, z], length)) = CAST.get(next) {
                if step as f32 >= start * rate as f32 {
                    let place = Vec3::new(x, film.ground.height(Vec2::new(x, z)) + above, z);
                    let u = |k: i32| hash2(next as i32 * 31 + k, 7) - 0.5;
                    let spin = Vec3::new(5.0 * u(1), 3.0 * u(2), -2.0 + 4.0 * u(3));
                    let body = RigidBody::new(&film.shapes[next], DENSITY, place)
                        .and_then(|b| b.with_velocity(Vec3::ZERO, spin))
                        .and_then(|b| b.with_material(stone(0.02 * length)))
                        .map_err(io::Error::other)?;
                    world.add(body).map_err(io::Error::other)?;
                }
            }
            if step % STEPS == 0 {
                let bodies = world.bodies().iter();
                let poses = bodies.map(|b| (b.position(), b.orientation())).collect();
                film.poses.push(poses);
            }
            let ground = |p: Vec2| (film.ground.height(p), film.ground.normal(p));
            world
                .step(&ground, 1.0 / rate as f32, &mut events)
                .map_err(io::Error::other)?;
            let time = f64::from(step) / f64::from(rate);
            film.contacts.extend(events.drain(..).map(|e| (time, e)));
        }
        film.state_hash = world.state_hash();
        Ok(film)
    }

    fn collisions(&self) -> io::Result<Vec<Impact>> {
        impacts(&self.contacts, STIFFNESS, WINDOW).map_err(io::Error::other)
    }
}

/// The sound of every collision at its time and place, over a quiet sea out of the picture.
fn soundtrack(collisions: &[Impact]) -> SoundTimeline {
    let mut timeline = SoundTimeline::new(SECONDS as f32);
    timeline.reference_distance = 2.0;
    timeline.beds.push(SoundBed {
        sound: SoundEntry::from_id("asmr-surf")
            .expect("in the catalog")
            .sound,
        gain_db: -26.0,
    });
    timeline.events.extend(collisions.iter().map(|impact| {
        // Of two stones that meet, the smaller one rings.
        let (a, b) = impact.bodies;
        let length = |body: u32| CAST[body as usize].2;
        let struck = b.map_or(length(a), |b| length(a).min(length(b)));
        impact.sound(ImpactMaterial::Stone, struck / USUAL_LENGTH, FULL_SPEED)
    }));
    timeline
}

/// The frame of the picture closest to a time in s.
fn video_frame(time: f64) -> u32 {
    (time * f64::from(FPS)).round() as u32
}

/// Every event of the mix as JSON, one per line, with what is needed to find it in the picture
/// and in the WAV file.
fn events_json(
    collisions: &[Impact],
    timeline: &SoundTimeline,
    mix: &SoundMix,
    gain_db: f64,
    loudness: &Loudness,
) -> String {
    let level = |v: Option<f64>| v.map_or("null".to_string(), |v| v.to_string());
    let mut json = format!(
        "{{\n  \"schema_version\": 1,\n  \"scene\": \"falling_stones\",\n  \"video\": \
         {{\"fps\": {FPS}, \"frames\": {FRAMES}}},\n  \"audio\": {{\"sample_rate_hz\": \
         {SAMPLE_RATE}, \"frames\": {}, \"gain_db\": {}, \"integrated_lufs\": {}, \
         \"true_peak_dbtp\": {}}},\n  \"events\": [",
        mix.samples.len(),
        gain_db,
        level(loudness.integrated_lufs),
        level(loudness.true_peak_dbtp),
    );
    let events = collisions.iter().zip(&timeline.events).zip(&mix.events);
    for (i, ((impact, event), placed)) in events.enumerate() {
        let Sound::Effect(_, params) = event.sound else {
            unreachable!("only effects are events");
        };
        let status = match placed.status {
            EventStatus::Whole => "whole",
            EventStatus::Cut => "cut",
            EventStatus::Outside => "outside",
            _ => "over_limit",
        };
        let (a, b) = impact.bodies;
        let other = b.map_or("null".to_string(), |b| b.to_string());
        let [x, y, z] = impact.position.to_array();
        let _ = write!(
            json,
            "{}\n    {{\"time_s\": {}, \"audio_frame\": {}, \"video_frame\": {}, \"sound\": \
             \"{}\", \"strength\": {}, \"size\": {}, \"seed\": {}, \"bodies\": [{a}, {other}], \
             \"speed_m_s\": {}, \"position_m\": [{x}, {y}, {z}], \"gains\": [{}, {}], \
             \"status\": \"{status}\"}}",
            if i == 0 { "" } else { "," },
            event.time,
            placed.frame,
            video_frame(event.time),
            event.sound.entry().id,
            params.strength,
            params.size,
            params.seed,
            impact.speed,
            placed.gains[0],
            placed.gains[1],
        );
    }
    json.push_str("\n  ]\n}\n");
    json
}

struct Drawn {
    centre: Vec3,
    turn: Quat,
    radius: f32,
    planes: Vec<(Vec3, f32)>,
    tone: f32,
}

impl Drawn {
    /// Entry of the ray into the hull, with the world normal of the face.
    fn hit(&self, ray: &Ray) -> Option<(f32, Vec3)> {
        let o = ray.origin - self.centre;
        let b = o.dot(ray.dir);
        if b * b < o.length_squared() - self.radius * self.radius {
            return None;
        }
        let back = self.turn.conjugate();
        let (o, d) = (back * o, back * ray.dir);
        let (mut enter, mut leave, mut face) = (0.0_f32, f32::MAX, Vec3::ZERO);
        for &(n, offset) in &self.planes {
            let (along, inside) = (n.dot(d), offset - n.dot(o));
            if along < 0.0 {
                if inside / along > enter {
                    (enter, face) = (inside / along, n);
                }
            } else if along > 0.0 {
                leave = leave.min(inside / along);
            } else if inside < 0.0 {
                return None;
            }
        }
        (enter < leave && face != Vec3::ZERO).then(|| (enter, self.turn * face))
    }
}

struct Picture<'a> {
    ground: &'a HeightMap,
    stones: Vec<Drawn>,
    slabs: Surface,
    rock: Surface,
    lighting: LightingRig,
}

impl<'a> Picture<'a> {
    fn of(film: &'a Film, frame: u32) -> Self {
        let last = film.poses.len() - 1;
        let stones = film.poses[(frame as usize).min(last)]
            .iter()
            .zip(&film.shapes)
            .enumerate()
            .map(|(i, (&(centre, turn), shape))| Drawn {
                centre,
                turn,
                radius: shape.radius(),
                planes: shape.planes().collect(),
                tone: hash2(i as i32, 91),
            })
            .collect();
        let mut dry = SurfaceKind::Basalt.defaults();
        dry.wetness = 0.05;
        dry.weathering = 0.15;
        dry.scale = 0.6;
        dry.tint = Vec3::new(2.6, 2.35, 2.1);
        Self {
            ground: &film.ground,
            stones,
            slabs: Surface::preset(SurfaceKind::Limestone),
            rock: Surface::new(SurfaceKind::Basalt, dry).expect("settings in range"),
            lighting: LightingRig {
                sun_dir: Vec3::new(0.55, 0.62, 0.40).normalize(),
                sun_color: Vec3::new(2.7, 2.35, 1.9),
                sky_zenith: Vec3::new(0.20, 0.31, 0.55),
                sky_horizon: Vec3::new(0.50, 0.54, 0.60),
                ground_bounce: Vec3::new(0.20, 0.18, 0.15),
                fog_density: 0.004,
            },
        }
    }

    fn nearest(&self, ray: &Ray) -> Option<(f32, Vec3, usize)> {
        let mut best: Option<(f32, Vec3, usize)> = None;
        for (i, stone) in self.stones.iter().enumerate() {
            if let Some((t, n)) = stone.hit(ray) {
                if best.is_none_or(|b| t < b.0) {
                    best = Some((t, n, i));
                }
            }
        }
        best
    }

    fn shadow(&self, origin: Vec3) -> f32 {
        let ray = Ray {
            origin,
            dir: self.lighting.sun_dir,
        };
        let blocked = self.stones.iter().any(|s| s.hit(&ray).is_some());
        if blocked || self.ground.intersect(&ray, 0.0, 20.0, 1).is_some() {
            0.0
        } else {
            1.0
        }
    }

    /// Share of the sky that nearby stones and, for a stone, the ground leave open.
    fn open(&self, p: Vec3, n: Vec3, own: Option<usize>) -> f32 {
        let mut open = 1.0;
        for (i, stone) in self.stones.iter().enumerate() {
            if Some(i) == own {
                continue;
            }
            let to = stone.centre - p;
            let d2 = to.length_squared().max(1e-4);
            let size = 0.85 * stone.radius;
            let facing = (n.dot(to) / d2.sqrt()).max(0.0);
            open *= 1.0 - 0.85 * facing * (size * size / d2).min(1.0);
        }
        if let Some(i) = own {
            let above = p.y - self.ground.height(Vec2::new(p.x, p.z));
            let near = 1.0 - smoothstep(0.0, self.stones[i].radius, above);
            open *= 1.0 - 0.6 * near * (0.5 - 0.5 * n.y);
        }
        open
    }
}

impl SceneFrame for Picture<'_> {
    fn trace_primary(&self, ray: &Ray) -> Option<Hit> {
        let stone = self.nearest(ray);
        let far = stone.map_or(60.0, |s| s.0);
        self.ground.intersect(ray, 0.0, far, 1).or_else(|| {
            stone.map(|(t, normal, i)| Hit {
                t,
                position: ray.at(t),
                normal,
                surface_id: 2 + i as u16,
            })
        })
    }

    fn shade_pair(&self, ray: &Ray, hit: Option<&Hit>) -> (Vec3, f32) {
        let light = &self.lighting;
        let Some(hit) = hit else {
            let sky = light.sample_sky(ray.dir);
            return (sky, 0.62 + 0.12 * ray.dir.y.clamp(0.0, 1.0));
        };
        let p = hit.position;
        // About the width of a pixel at 640x360.
        let footprint = 0.0018 * hit.t;
        let own = (hit.surface_id >= 2).then(|| usize::from(hit.surface_id - 2));
        let (mut material, normal) = match own {
            None => {
                let (slab, edge) = slab_at(Vec2::new(p.x, p.z));
                // Each slab is cut from another part of the rock.
                let tone = hash2(slab.0 + 40, slab.1 + 90);
                let at = p + Vec3::new(3.7, 1.3, 2.9) * (8.0 * tone).floor();
                let sample = self.slabs.sample_filtered(at, hit.normal, footprint);
                let mut material = sample.material();
                let joint = smoothstep(0.004, 0.016, edge);
                material.albedo *= (0.70 + 0.22 * tone) * (0.35 + 0.65 * joint);
                (material, sample.normal)
            }
            Some(i) => {
                // The texture lives in the frame of the body, so that it turns with the stone.
                let stone = &self.stones[i];
                let back = stone.turn.conjugate();
                let at = back * (p - stone.centre) + Vec3::splat(5.0 * stone.tone);
                let sample = self.rock.sample_filtered(at, back * hit.normal, footprint);
                let mut material = sample.material();
                material.albedo *= 0.75 + 0.6 * stone.tone;
                (material, (stone.turn * sample.normal).normalize())
            }
        };
        material.albedo = material.albedo.min(Vec3::ONE);
        let shadow = self.shadow(p + hit.normal * 0.003);
        let open = self.open(p, hit.normal, own);
        let color = light.shade_beauty(&material, normal, -ray.dir, shadow, open);
        (
            light.apply_aerial_perspective(color, ray.dir, hit.t),
            light.shade_clay(normal, -ray.dir, shadow, open),
        )
    }
}

/// The camera, which is also the listener: a person who stands in front of the ramp.
fn camera() -> Camera {
    Camera::look_at(
        Vec3::new(0.7, 1.7, 5.4),
        Vec3::new(0.05, 0.55, 0.0),
        Vec3::Y,
        40.0,
    )
}

struct View<'a>(&'a Film);

impl View<'_> {
    fn at(&self, time: f32) -> Picture<'_> {
        Picture::of(self.0, video_frame(f64::from(time)))
    }
}

impl Scene for View<'_> {
    fn name(&self) -> &'static str {
        "falling_stones"
    }

    fn description(&self) -> &'static str {
        "Stones fall onto a paved ramp, roll down and hit each other"
    }

    fn camera(&self, _: f32) -> Camera {
        camera()
    }

    fn prepare_frame(&self, cfg: RenderConfig) -> io::Result<Box<dyn SceneFrame + '_>> {
        Ok(Box::new(Picture::of(self.0, cfg.frame)))
    }

    fn trace_primary(&self, ray: &Ray, time: f32) -> Option<Hit> {
        self.at(time).trace_primary(ray)
    }

    fn shade_beauty(&self, ray: &Ray, hit: Option<&Hit>, time: f32) -> Vec3 {
        self.at(time).shade_pair(ray, hit).0
    }

    fn shade_clay(&self, ray: &Ray, hit: Option<&Hit>, time: f32) -> f32 {
        self.at(time).shade_pair(ray, hit).1
    }
}

/// 64-bit FNV-1a.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, byte| {
        (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn picture(dir: &Path, pass: &str, frame: u32) -> PathBuf {
    dir.join(format!("{pass}_{frame:04}.png"))
}

/// The old file at the place of an output, if there is one. Fails if it is a symbolic link, no
/// file or not writable, and leaves it as it is.
fn old_output(path: &Path) -> io::Result<Option<Metadata>> {
    let name = |e: io::Error| {
        let message = format!("cannot write {}: {e}", path.display());
        io::Error::new(e.kind(), message)
    };
    match fs::symlink_metadata(path) {
        Ok(old) if old.is_file() => {
            // Permission bits do not tell what this user may do.
            OpenOptions::new().write(true).open(path).map_err(name)?;
            Ok(Some(old))
        }
        Ok(_) => Err(name(io::Error::new(
            ErrorKind::AlreadyExists,
            "it is a link or no file",
        ))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(name(e)),
    }
}

/// Lets `write` fill a new file beside `path`, which takes the name only when it is complete.
/// So a failure keeps the old file, and a hard link to it keeps its contents.
fn replace<T>(path: &Path, write: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if old_output(path)?.is_some() {
        // The old file may be private.
        #[cfg(unix)]
        options.mode(0o600);
    }
    let mut id = 0;
    let temp = loop {
        let temp = path.with_file_name(format!(".falling-stones-{id}.tmp"));
        match options.open(&temp) {
            Ok(_) => break temp,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => id += 1,
            Err(e) => return Err(e),
        }
    };
    write(&temp)
        .and_then(|value| {
            if let Some(old) = old_output(path)? {
                copy_access(&old, &temp)?;
            }
            rename(&temp, path)?;
            Ok(value)
        })
        .inspect_err(|_| drop(fs::remove_file(&temp)))
}

/// Gives `new` the owner, the group and the lower nine permission bits of `old`, or fails. Access
/// control lists and the other bits are not copied.
#[cfg(unix)]
fn copy_access(old: &Metadata, new: &Path) -> io::Result<()> {
    let found = fs::metadata(new)?;
    if (found.uid(), found.gid()) != (old.uid(), old.gid()) {
        chown(new, Some(old.uid()), Some(old.gid()))?;
    }
    fs::set_permissions(new, Permissions::from_mode(old.mode() & 0o777))
}

/// Copies nothing. The old file is writable, and the standard library knows no other permission here.
#[cfg(not(unix))]
fn copy_access(_: &Metadata, _: &Path) -> io::Result<()> {
    Ok(())
}

/// On Windows, another process such as a virus scanner can hold a file for a moment.
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let mut wait = 1;
    loop {
        match fs::rename(from, to) {
            // Access denied and sharing violation.
            Err(e) if cfg!(windows) && wait < 512 && matches!(e.raw_os_error(), Some(5 | 32)) => {
                std::thread::sleep(Duration::from_millis(wait));
                wait *= 2;
            }
            renamed => return renamed,
        }
    }
}

fn main() -> io::Result<()> {
    run(&std::env::args().skip(1).collect::<Vec<_>>())
}

fn run(args: &[String]) -> io::Result<()> {
    let number = |i: usize, default: u32| match args.get(i) {
        Some(a) => a.parse().map_err(io::Error::other),
        None => Ok(default),
    };
    let dir = PathBuf::from(args.first().map_or("falling_stones", String::as_str));
    let (width, height) = (number(1, 640)?, number(2, 360)?);
    let samples = number(3, 4)?;
    let every = number(4, 1)?;
    let frames: Vec<u32> = match every {
        0 => Vec::new(),
        _ => (0..FRAMES).step_by(every as usize).collect(),
    };
    let config = |frame| RenderConfig {
        width,
        height,
        frame,
        fps: FPS,
        samples,
    };
    // Before the work, and before anything is written.
    for &frame in &frames {
        config(frame).validate()?;
    }
    fs::create_dir_all(&dir)?;
    let (wav_path, json_path) = (dir.join("mix.wav"), dir.join("events.json"));
    old_output(&wav_path)?;
    old_output(&json_path)?;
    for &frame in &frames {
        old_output(&picture(&dir, "beauty", frame))?;
        old_output(&picture(&dir, "clay", frame))?;
    }

    let start = Instant::now();
    let film = Film::simulate()?;
    let simulated = start.elapsed().as_secs_f64();
    let start = Instant::now();
    let collisions = film.collisions()?;
    let timeline = soundtrack(&collisions);
    let ears = Listener::from(&camera());
    let mix = timeline.mix(|_| ears)?;
    let target = LoudnessTarget {
        measure: LoudnessMeasure::Integrated,
        lufs: -28.0,
        max_true_peak_dbtp: -1.0,
    };
    let wav = replace(&wav_path, |temp| {
        save_wav_at_loudness(&mix.samples, target, temp)
    })?;
    let json = events_json(&collisions, &timeline, &mix, wav.gain_db, &wav.loudness);
    replace(&json_path, |temp| fs::write(temp, &json))?;
    println!(
        "{} collisions, state {:016x}, simulated in {simulated:.2} s",
        collisions.len(),
        film.state_hash,
    );
    println!(
        "mix.wav {:016x}, events.json {:016x}, gain {:.2} dB, {:.2} LUFS, {:.2} dBTP, peak \
         limited {}, mixed in {:.2} s",
        fnv(fs::read(&wav_path)?),
        fnv(json.bytes()),
        wav.gain_db,
        wav.loudness.integrated_lufs.unwrap_or(f64::NEG_INFINITY),
        wav.loudness.true_peak_dbtp.unwrap_or(f64::NEG_INFINITY),
        wav.peak_limited,
        start.elapsed().as_secs_f64(),
    );
    if every == 0 {
        return Ok(());
    }

    let (start, mut geometry, mut failed) = (Instant::now(), Vec::new(), 0);
    let mut drawn = 0;
    for frame in frames {
        let out = try_render_dual(&View(&film), &CpuRayonBackend, config(frame))?;
        for (pass, image) in [("beauty", &out.beauty), ("clay", &out.clay)] {
            replace(&picture(&dir, pass, frame), |temp| image.save_png(temp))?;
        }
        geometry.extend(out.geometry_hash.to_le_bytes());
        let report = QaReport::evaluate("falling_stones", frame, &out);
        if !report.pass {
            println!("frame {frame}: QA failed");
            failed += 1;
        }
        drawn += 1;
    }
    println!(
        "{drawn} frames in {:.1} s, geometry {:016x}, QA failed in {failed}",
        start.elapsed().as_secs_f64(),
        fnv(geometry),
    );
    if failed > 0 {
        return Err(io::Error::other("QA failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;
    use std::sync::OnceLock;

    use symplect3d::audio::measure_loudness;

    use super::*;

    fn film() -> &'static Film {
        static FILM: OnceLock<Film> = OnceLock::new();
        FILM.get_or_init(|| Film::simulate().unwrap())
    }

    fn mixed(timeline: &SoundTimeline) -> SoundMix {
        let ears = Listener::from(&camera());
        timeline.mix(|_| ears).unwrap()
    }

    fn json() -> String {
        let collisions = film().collisions().unwrap();
        let timeline = soundtrack(&collisions);
        let mix = mixed(&timeline);
        let loudness = measure_loudness(&mix.samples).unwrap();
        events_json(&collisions, &timeline, &mix, 0.0, &loudness)
    }

    #[test]
    fn stones_touch_what_they_hit_in_the_picture_at_the_time_of_the_sound() {
        let film = film();
        let lowest = |frame: usize, body: usize| {
            let (centre, turn) = film.poses[frame][body];
            let corners = film.shapes[body].vertices().map(|v| centre + turn * v);
            corners
                .map(|p| p.y - film.ground.height(Vec2::new(p.x, p.z)))
                .fold(f32::MAX, f32::min)
        };
        let mut landed = [false; CAST.len()];
        for impact in film.collisions().unwrap() {
            let (body, None) = impact.bodies else {
                continue;
            };
            let body = body as usize;
            if std::mem::replace(&mut landed[body], true) {
                continue;
            }
            // Two frames earlier the stone is still in the air, by about the way that it falls
            // in that time. In the frame of the sound it is at the ground.
            let frame = video_frame(impact.blow.time) as usize;
            let way = impact.speed / FPS as f32;
            let before = lowest(frame - 2, body);
            assert!(before > 1.2 * way, "stone {body}: {before} m above");
            let gap = lowest(frame, body);
            assert!(gap.abs() < 0.6 * way, "stone {body}: {gap} m away");
        }
        assert_eq!(landed, [true; CAST.len()]);
    }

    #[test]
    fn every_sound_starts_at_the_sample_of_its_event() {
        let collisions = film().collisions().unwrap();
        let mut all = soundtrack(&collisions);
        all.beds.clear();
        let mix = mixed(&all);
        assert_eq!(mix.events.len(), collisions.len());
        for (impact, placed) in collisions.iter().zip(&mix.events) {
            let exact = impact.blow.time * f64::from(SAMPLE_RATE);
            assert!((placed.frame as f64 - exact).abs() <= 0.5);
            assert_eq!(placed.status, EventStatus::Whole);
        }
        for i in (0..collisions.len()).step_by(9) {
            let mut others = all.clone();
            others.events.remove(i);
            let others = mixed(&others);
            let mut pairs = mix.samples.iter().zip(&others.samples);
            let first = pairs.position(|(a, b)| a != b).unwrap() as i64;
            // The first sample of a sound is zero.
            let late = first - mix.events[i].frame;
            assert!(
                (1..=2).contains(&late),
                "event {i} starts {late} samples late"
            );
        }
    }

    #[test]
    fn strength_size_and_side_follow_from_the_collision() {
        let collisions = film().collisions().unwrap();
        assert!(collisions.iter().any(|c| c.bodies.1.is_some()));
        let timeline = soundtrack(&collisions);
        for (impact, event) in collisions.iter().zip(&timeline.events) {
            let Sound::Effect(_, params) = event.sound else {
                panic!("only effects are events");
            };
            assert_eq!(params.strength, (impact.speed / FULL_SPEED).min(1.0));
            let (a, b) = impact.bodies;
            let sizes = [Some(a), b].map(|i| i.map_or(f32::MAX, |i| CAST[i as usize].2));
            assert_eq!(params.size, sizes[0].min(sizes[1]) / USUAL_LENGTH);
        }
        // The stones land on the left and come to rest on the right.
        let mix = mixed(&timeline);
        let side = |i: usize| mix.events[i].gains[1] - mix.events[i].gains[0];
        assert!(side(0) < 0.0 && side(mix.events.len() - 1) > 0.0);
    }

    #[test]
    fn the_list_of_events_holds_the_values_of_the_mix() {
        let collisions = film().collisions().unwrap();
        let timeline = soundtrack(&collisions);
        let mix = mixed(&timeline);
        let json = json();
        let rows: Vec<&str> = json.lines().filter(|l| l.contains("\"time_s\"")).collect();
        assert_eq!(rows.len(), collisions.len());
        for (i, row) in rows.iter().enumerate() {
            let fields: HashMap<&str, &str> = row
                .trim()
                .trim_end_matches(',')
                .trim_matches(['{', '}'])
                .split(", \"")
                .map(|field| field.split_once("\": ").unwrap())
                .map(|(name, value)| (name.trim_start_matches('"'), value))
                .collect();
            let number = |name: &str| fields[name].parse::<f64>().unwrap();
            let (impact, placed) = (&collisions[i], &mix.events[i]);
            assert_eq!(number("time_s"), impact.blow.time);
            assert_eq!(number("audio_frame"), placed.frame as f64);
            let off = number("video_frame") / f64::from(FPS) - impact.blow.time;
            assert!(off.abs() <= 0.5 / f64::from(FPS) + 1e-9);
            assert_eq!(number("speed_m_s") as f32, impact.speed);
            let gains = format!("[{}, {}]", placed.gains[0], placed.gains[1]);
            assert_eq!(fields["gains"], gains);
            assert_eq!(fields["sound"], "\"impact_stone\"");
            assert_eq!(fields["status"], "\"whole\"");
            assert_eq!(fields.len(), 12);
        }
    }

    /// An empty directory for the test `name`.
    fn scratch(name: &str) -> PathBuf {
        let name = format!("symplect3d-stones-{}-{name}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).unwrap();
        dir
    }

    /// Writes the sound, the list and with a step of [FRAMES] the first two pictures.
    fn write_to(dir: &Path, every: u32) -> io::Result<()> {
        let every = every.to_string();
        run(&[dir.to_str().unwrap(), "8", "8", "1", &every].map(String::from))
    }

    const OUTPUTS: [&str; 4] = ["mix.wav", "events.json", "beauty_0000.png", "clay_0000.png"];

    /// All outputs and a file elsewhere are one file before the run, on every platform.
    #[test]
    fn hard_links_to_old_outputs_keep_their_contents() {
        let root = scratch("hard");
        let (dir, kept) = (root.join("out"), root.join("kept.wav"));
        fs::create_dir(&dir).unwrap();
        fs::write(&kept, "kept").unwrap();
        for name in OUTPUTS {
            fs::hard_link(&kept, dir.join(name)).unwrap();
        }
        write_to(&dir, FRAMES).unwrap();
        assert_eq!(fs::read(&kept).unwrap(), b"kept");
        let starts: [&[u8]; 4] = [b"RIFF", b"{", b"\x89PNG", b"\x89PNG"];
        for (name, start) in OUTPUTS.into_iter().zip(starts) {
            assert!(
                fs::read(dir.join(name)).unwrap().starts_with(start),
                "{name}"
            );
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), OUTPUTS.len());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn outputs_without_write_access_are_refused_before_anything_is_written() {
        let dir = scratch("protected");
        let cases: &[fn(&mut fs::Permissions)] = &[
            |old| old.set_readonly(true),
            // The group may write, but not the owner.
            #[cfg(unix)]
            |old| old.set_mode(0o464),
        ];
        for (name, protect) in OUTPUTS
            .iter()
            .flat_map(|n| cases.iter().map(move |c| (n, c)))
        {
            let path = dir.join(name);
            fs::write(&path, "kept").unwrap();
            let usual = fs::metadata(&path).unwrap().permissions();
            let mut protected = usual.clone();
            protect(&mut protected);
            fs::set_permissions(&path, protected).unwrap();
            let protected = fs::metadata(&path).unwrap().permissions();
            // The system lets root write anyway.
            if OpenOptions::new().write(true).open(&path).is_err() {
                let error = write_to(&dir, FRAMES).unwrap_err();
                assert_eq!(error.kind(), ErrorKind::PermissionDenied);
                assert!(error.to_string().contains(name), "{error}");
                assert_eq!(fs::read(&path).unwrap(), b"kept");
                assert_eq!(fs::metadata(&path).unwrap().permissions(), protected);
                assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
            }
            fs::set_permissions(&path, usual).unwrap();
            fs::remove_file(&path).unwrap();
        }
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn an_image_that_cannot_be_rendered_is_refused_before_anything_is_written() {
        let root = scratch("size");
        let dir = root.join("out");
        let bad = [
            ["0", "8", "1"],
            ["8", "0", "1"],
            ["32769", "1", "1"],
            ["8", "8", "0"],
        ];
        let refused = || {
            for size in bad {
                let [width, height, samples] = size;
                let every = FRAMES.to_string();
                let args = [dir.to_str().unwrap(), width, height, samples, &every];
                let error = run(&args.map(String::from)).unwrap_err();
                assert_eq!(error.kind(), ErrorKind::InvalidInput, "{size:?}: {error}");
                for name in OUTPUTS.iter().filter(|_| dir.exists()) {
                    assert_eq!(fs::read(dir.join(name)).unwrap(), b"old", "{size:?} {name}");
                }
            }
        };
        refused();
        assert!(!dir.exists());
        fs::create_dir(&dir).unwrap();
        for name in OUTPUTS {
            fs::write(dir.join(name), "old").unwrap();
        }
        refused();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), OUTPUTS.len());
        fs::remove_dir_all(&root).unwrap();
    }

    /// 0600 is narrower and 0666 wider than what a new file gets with the usual umask.
    #[cfg(unix)]
    #[test]
    fn new_outputs_have_the_permissions_of_the_old_ones() {
        let dir = scratch("modes");
        for name in OUTPUTS {
            fs::write(dir.join(name), "old").unwrap();
        }
        for mode in [0o600, 0o666] {
            for name in OUTPUTS {
                fs::set_permissions(dir.join(name), Permissions::from_mode(mode)).unwrap();
            }
            write_to(&dir, FRAMES).unwrap();
            for name in OUTPUTS {
                let found = fs::metadata(dir.join(name)).unwrap();
                assert!(found.len() > 3, "{name}");
                assert_eq!(found.mode() & 0o777, mode, "{name}");
            }
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_write_keeps_the_old_file_and_leaves_no_other() {
        let dir = scratch("failed");
        let path = dir.join("mix.wav");
        fs::write(&path, "old").unwrap();
        #[cfg(unix)]
        fs::set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        let error = replace(&path, |temp| -> io::Result<()> {
            fs::write(temp, "half")?;
            #[cfg(unix)]
            assert_eq!(fs::metadata(temp)?.mode() & 0o777, 0o600);
            assert_eq!(fs::read(&path)?, b"old");
            Err(io::Error::other("no space"))
        });
        assert_eq!(error.unwrap_err().to_string(), "no space");
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Runs itself again with a limit for the size of files, which the sound exceeds.
    #[cfg(unix)]
    #[test]
    fn a_full_disk_keeps_the_old_sound() {
        const DIR: &str = "FALLING_STONES_TEST_DIR";
        if let Some(dir) = std::env::var_os(DIR) {
            let error = write_to(Path::new(&dir), 0).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::FileTooLarge, "{error}");
            return;
        }
        let dir = scratch("full");
        for name in ["mix.wav", "events.json"] {
            fs::write(dir.join(name), "old").unwrap();
        }
        // Without the trap, the limit would end the process.
        let run = std::process::Command::new("sh")
            .args(["-c", r#"trap "" XFSZ; ulimit -f 64; exec "$0" "$@""#])
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "tests::a_full_disk_keeps_the_old_sound"])
            .env(DIR, &dir)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && text.contains("1 passed"), "{text}");
        for name in ["mix.wav", "events.json"] {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"old");
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_are_refused_before_anything_is_written() {
        let root = scratch("symbolic");
        let dir = root.join("out");
        fs::create_dir(&dir).unwrap();
        for target in ["mix.wav", "events.json", "../kept.wav", "missing"] {
            for name in OUTPUTS.into_iter().filter(|name| *name != target) {
                let (link, file) = (dir.join(name), dir.join(target));
                if target != "missing" {
                    fs::write(&file, "kept").unwrap();
                }
                symlink(target, &link).unwrap();
                let entries = || fs::read_dir(&dir).unwrap().count();
                let before = entries();
                let error = write_to(&dir, FRAMES).unwrap_err();
                assert!(error.to_string().contains(name), "{error}");
                assert_eq!(
                    fs::read(&file).ok(),
                    (target != "missing").then(|| b"kept".to_vec())
                );
                assert_eq!(entries(), before);
                fs::remove_file(&link).unwrap();
                let _ = fs::remove_file(&file);
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }

    /// The bits of the motion, the mix and the list are the same on every platform and at any
    /// number of threads.
    #[test]
    fn output_has_the_same_bits_everywhere() {
        let film = film();
        let mix = mixed(&soundtrack(&film.collisions().unwrap()));
        let samples = mix.samples.iter().flatten().flat_map(|s| s.to_le_bytes());
        let found = [film.state_hash, fnv(samples), fnv(json().bytes())];
        let known = [0x98887c2915f4fdbe, 0x2d70e8658781e944, 0x1ea2fb760789df85];
        assert_eq!(found, known, "{found:#018x?}");
    }
}
