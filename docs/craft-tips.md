English | [日本語](craft-tips.ja.md) | [简体中文](craft-tips.zh-CN.md) | [Back to the guide](guide.md#64-textures-and-external-assets)

# Craft tips: shape first, then surface

Practical advice for making a picture with symplect3d, by hand or with a coding agent. It applies to any editor or model, and no tool named here is required.

- [1. Shape first](#1-shape-first)
- [2. Procedural surfaces](#2-procedural-surfaces)
- [3. Image-generated textures](#3-image-generated-textures)
- [4. Working with a coding agent](#4-working-with-a-coding-agent)
- [5. Finding external assets](#5-finding-external-assets)
- [6. Using external assets safely](#6-using-external-assets-safely)
- [7. Check geometry before physics](#7-check-geometry-before-physics)
- [8. Adding sound effects to a finished film](#8-adding-sound-effects-to-a-finished-film)
- [9. What was checked](#9-what-was-checked)

## 1. Shape first

Shape, color, shading and light carry a picture. A texture is seasoning. If a subject does not read in Clay, more texture will not repair it.

Work in this order, and go on only when the current step holds up:

1. **Shape.** Silhouette, proportions, thickness, how parts meet and how the object rests on the ground.
2. **Light.** One main direction, fill from the sky and contact shadows.
3. **Flat color.** One color per part.
4. **Roughness.** Which parts are dull, which are polished.
5. **Traces of time.** Wear, dirt and water.
6. **Fine detail.** Grain and small bumps, at the lowest strength that still shows.

Open `clay_0000.png` at 1:1 and ask:

- Is the subject recognizable from the silhouette alone?
- Do edges have a bevel or thickness, or do they look like folded paper?
- Does each object touch the ground, without floating or sinking?
- Is there a large, a medium and a small level of form?

QA cannot answer these. `pass: true` says that both passes share their geometry and that Clay is gray. It says nothing about whether the shape is good.

**A test for later steps:** when you change only the surface, the Clay PNG must not change by a single byte. Keep a copy before you start and compare the files with `cmp`.

## 2. Procedural surfaces

Try a procedural surface first. It is computed from code, it repeats bit for bit, it can be reviewed as a diff and it needs no image from anyone else.

- **Evaluate noise in 3D, in object space.** `math::fbm3` at the hit position needs no UV map and has no seams. For a moving object, convert the hit position back into the frame of the object, or the pattern slides over the surface.
- **Work in meters.** A frequency of 18 then means features a few centimeters wide, and the same code fits the next scene.
- **Keep one mask per cause.** Color, roughness, bump, wear and wetness should each be adjustable and viewable alone. One noise value that drives everything looks like noise, not like history.
- **Add time in the order it happens.** Use wears the paint off, dust settles on top, water arrives last. Wear gathers where things are touched, dust on faces that look up, wetness low down and in hollows.

```rust
use symplect3d::glam::Vec3;
use symplect3d::material::Material;
use symplect3d::math::{fbm3, lerp, smoothstep};

/// Painted metal that has been outside. `p` (meters) and `n` are in object space, Y up.
fn aged_paint(p: Vec3, n: Vec3) -> Material {
    let wear = smoothstep(0.62, 0.70, fbm3(p * 18.0, 4));
    let dust = smoothstep(0.3, 0.9, n.y) * fbm3(p * 5.0, 3);
    let wet = smoothstep(0.12, 0.02, p.y + (fbm3(p * 7.0, 3) - 0.5) * 0.08);

    let paint = Vec3::new(0.35, 0.09, 0.06);
    let primer = Vec3::new(0.42, 0.40, 0.37);
    let mut m = Material::matte(paint.lerp(primer, wear), lerp(0.45, 0.75, wear));
    m.albedo = m.albedo.lerp(Vec3::new(0.30, 0.27, 0.22), 0.5 * dust);
    m.roughness = lerp(m.roughness, 0.9, dust);
    m.albedo *= lerp(1.0, 0.55, wet);
    m.roughness = lerp(m.roughness, 0.15, wet);
    m
}

/// A normal tilted by small bumps. Use it in Beauty only.
fn bumped(p: Vec3, n: Vec3, per_meter: f32, strength: f32) -> Vec3 {
    let height = |q: Vec3| fbm3(q * per_meter, 3);
    let e = 0.25 / per_meter;
    let slope = Vec3::new(
        height(p + Vec3::X * e) - height(p - Vec3::X * e),
        height(p + Vec3::Y * e) - height(p - Vec3::Y * e),
        height(p + Vec3::Z * e) - height(p - Vec3::Z * e),
    );
    (n - (slope - n * slope.dot(n)) * strength).normalize_or(n)
}
```

Call `aged_paint` and `bumped` from `shade_beauty`, and keep `shade_clay` on `hit.normal`. Clay then shows the real form. Relief that should appear in Clay, or cast a shadow, belongs in the geometry: displace the SDF in `trace_primary` (and widen its bounds) or move the mesh vertices.

Fine detail far from the camera flickers in motion. Fade its strength with `hit.t`, and check 6–8 neighboring frames, not one still.

## 3. Image-generated textures

**What the engine does.** symplect3d does not load photo or image textures. It reads HDRI environment light through `envmap::EnvMap` (Radiance `.hdr` and part of OpenEXR). Using an image as a texture means that your own crate decodes it and samples it inside `shade_beauty`. No example in this repository does that, so treat this route as experimental.

**Ask for a delighted albedo.** The image should hold only the color of the material. Shadows and highlights painted into it conflict with the light of the scene. A starting prompt:

```text
Top-down orthographic photo of <material>, filling the frame.
Flat, even, shadowless lighting. No highlights, no reflections, no vignette.
Uniform scale, no focal subject, no text, no logo, no border.
Tileable on all four edges. The square covers about <size> meters.
```

A prompt is a request, not a guarantee. Check every result:

- Tile it 3×3 and look for seams, and for a stain or stone that repeats as a landmark.
- Look for a brightness gradient from one side to the other, and for shaded crevices.
- Avoid pure black and pure white, which leave the light nothing to do.

**Convert color, not data.** symplect3d shades in linear RGB. Decode the albedo from sRGB to linear with `math::portable::powf`. Read roughness, bump, wear and wetness masks as plain numbers without conversion. Make or edit these masks separately instead of deriving all of them from the color image.

**Triplanar mapping** places a tiling image on a shape that has no UV map:

```rust
use symplect3d::glam::Vec3;

/// `sample(u, v)` reads a tiling image in linear RGB and wraps `u` and `v` at 1.
fn triplanar(p: Vec3, n: Vec3, tiles_per_meter: f32, sample: impl Fn(f32, f32) -> Vec3) -> Vec3 {
    let a = n.abs();
    let w = a * a * a * a;
    let w = w / (w.x + w.y + w.z).max(1e-6);
    let q = p * tiles_per_meter;
    sample(q.z, q.y) * w.x + sample(q.x, q.z) * w.y + sample(q.x, q.y) * w.z
}
```

Opposite faces see the image mirrored. That is fine for concrete or soil and wrong for lettering. Wood grain needs UVs that follow the part.

**Keep images outside this repository.** Its source check rejects unregistered image files. Next to each image, record the tool, the model, the date, the full prompt and your edits, and read the current terms of the service for how you may use its output. Do not ask for brands, real people or characters that belong to someone else.

## 4. Working with a coding agent

The loop is the same for every agent:

1. Render Clay and agree on the shape before any surface work.
2. Ask for a short material brief: what it is made of, how old it is, where hands, wind and water reach it.
3. Implement procedurally first. Change one mask per take, at the same frame and seed.
4. If an image would help, generate it, run the checks above and save it with its record.
5. Compare Beauty before and after, confirm that Clay is unchanged, and keep the change only if the difference can be seen.
6. Report what was measured, what was only looked at and what was not tried.

Some agents can generate images themselves. These are examples, as described by their vendors on 2026-12-30:

| Example | Image generation | Source |
| --- | --- | --- |
| Google Antigravity | Built into the agent, with Nano Banana Pro (the original Nano Banana for users without access to it) | [Antigravity blog](https://antigravity.google/blog/nano-banana-pro) |
| OpenAI Codex CLI | Built in, through an interactive session or the `$imagegen` skill, with `gpt-image-2` | [Codex documentation](https://learn.chatgpt.com/codex/image-generation) |

Products change quickly, so check their current pages. An agent without image generation can still do everything in sections 1 and 2.

To hand reference images to an agent together with a prompt, see
[combining image generation with a coding agent](../prompts/ai-image-prompt-workflow.md).
The page on the [two v0.5.0 ASMR films](../prompts/v050-snow-crab-asmr-tips.md) records how they were
made. Its starter prompts are reconstructed from the build notes and have not been run verbatim end to
end with an agent.

## 5. Finding external assets

First decide whether you need one. A wall, a pipe or a pebble is often quicker to build from SDFs. For a subject you have never modeled, a good base mesh teaches proportion.

Before you search, write down one real dimension you can check (a bicycle wheel is about 0.7 m across), reference views from the front, side and top, and which parts move. Search in English with the name of the subject plus `base mesh`, `scan` or `low poly`. Shortlist a few candidates and read the license of each **before** downloading.

This page says "public-domain dedication" for the waiver that [section 6.4 of the guide](guide.md#64-textures-and-external-assets) names. The source check of this repository keeps that short name to the README and the guide.

License statements below were read on 2026-12-30. Read them again on the day you download.

| Source | Useful for | License | Watch for |
| --- | --- | --- | --- |
| [Blender demo files](https://www.blender.org/download/demo-files/) (Blender Studio base meshes) | Human bodies, heads, hands and feet with clean topology | Each entry states its own. The Human Base Meshes bundle is listed as a public-domain dedication | Other entries differ. See the rig note in section 6 |
| [Poly Haven](https://polyhaven.com/license) | HDRIs, materials, models | All assets are public-domain dedicated | Site text and logos are not assets |
| [ambientCG](https://docs.ambientcg.com/license) | Surface materials with separate maps, HDRIs | All assets are public-domain dedicated | Large downloads; take the resolution you need |
| [Kenney](https://kenney.nl/support) | Simple game-style props and kits | The game assets on its asset pages are public-domain dedicated | Stylized scale; check the dimensions |
| [Quaternius](https://quaternius.com/faq.html) | Low-poly characters, animals, nature | **Per kit:** public-domain dedication or the [Quaternius Asset License](https://quaternius.com/license.html), which forbids redistributing the assets on their own | Read the kit page and the `.txt` file in the download |
| [Sketchfab](https://sketchfab.com/) | Almost any subject, including scans | **Per model**, from very open to NonCommercial, NoDerivatives or editorial only | Set the license filter, then read the license line on the model page |

A search filter helps you find candidates. It does not prove that the uploader owns the work.

## 6. Using external assets safely

**Traps that happen in practice:**

- **Mixed bundles.** One archive can hold parts under different licenses, such as a CC BY rig inside a download offered as public domain. The `.blend` file of the Human Base Meshes bundle v1.4.1 places the provided assets under the public-domain dedication, and a second text block in the same file names a "Rain Rig" under CC BY 4.0. Read every license file, readme and embedded text.
- **No real grant.** A repository without a `LICENSE` file, a license marked "Pending" or a note that says only "free to use" does not tell you that you may redistribute or modify the work. Leave it, or ask the author in writing.
- **Re-uploads.** A stock-site watermark in a texture or preview, a studio name that does not match the uploader, or a famous game character means that the uploader may have had no right to grant anything.
- **Other rights.** A public-domain dedication does not clear trademarks, product designs or the likeness of a real person.
- **A whole site is not one license.** Check each asset, each time.

**Keep assets apart from engine code.** Put them in a folder outside the clone, and do not commit them to it. Next to each one, keep a `credits.txt`:

```text
asset:        <name as published>
page_url:     <page you downloaded from>
file_url:     <direct file link>
creator:      <as stated on the page>
license:      <name as the creator states it>
license_url:  <text of that license>
sha256:       <hash of the file as downloaded>
retrieved:    <YYYY-MM-DD>
also_inside:  <other licenses found in the archive, or "none found">
changes:      <scale, axes, removed parts, edits>
```

Get the hash with `shasum -a 256 <file>` (Linux: `sha256sum <file>`), and save a copy of the license statement, since pages change.

Treat a download as untrusted. Unpack it into a new, empty folder. If you open a `.blend` file, leave automatic script execution off. Credit the creator with your work, also where the license does not ask for it. That is the practice of this project.

## 7. Check geometry before physics

symplect3d has no reader for glTF, OBJ, USD or `.blend`. Your code passes vertex and triangle arrays to `mesh::TriangleMesh`. Check them before a simulation, where errors are harder to trace.

- **Units.** Lengths are in meters. A character 170 units tall is probably in centimeters.
- **Axes.** Y is up in the built-in lighting. From a Z-up file use `(x, z, -y)`. Some exporters already convert, so do not convert twice.
- **Normals and winding.** A mirrored or negatively scaled part turns inside out. A closed solid with outward faces has a positive `signed_volume`.
- **Zero-area triangles.** `TriangleMesh::new` rejects the whole mesh. Remove them in your modeling tool, then check again that no hole opened.

```rust
use std::io;
use std::ops::RangeInclusive;
use symplect3d::glam::Vec3;
use symplect3d::mesh::TriangleMesh;

/// Checks a closed solid. Positions are in meters, Y up.
fn check_solid(
    positions: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    height_m: RangeInclusive<f32>,
) -> io::Result<TriangleMesh> {
    // Rejects bad indices, non-finite coordinates and triangles without area.
    let mesh = TriangleMesh::new(positions, triangles, 1)?;
    let (low, high) = mesh
        .positions()
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), p| {
            (low.min(p.y), high.max(p.y))
        });
    if !height_m.contains(&(high - low)) {
        return Err(io::Error::other("unexpected height: check units and up axis"));
    }
    mesh.check_closed()?;
    if mesh.signed_volume() <= 0.0 {
        return Err(io::Error::other("the triangles face inward"));
    }
    Ok(mesh)
}
```

Open sheets such as cloth are not closed; skip the last two checks for them. These checks do not find self-intersections, so look at Clay from several sides. Cloth solvers have limits of their own, described in the [guide](guide.md#5-architecture--core-invariants-ai-agent-contract).

## 8. Adding sound effects to a finished film

A film that was finished without sound can get its sound later, with no new rendering. You need the film and a record of the motion that made it. To place sounds while a simulation runs, see [Coupling water, motion and sound](guide.md#coupling-water-motion-and-sound) in the guide.

The sound effects (`audio::synthesize_sfx`, `audio::SoundTimeline` and the `sfx` command) arrive with v0.6.0. As of 2027-01-01 that version is not released, so build `main` to use them. Every sound is synthesized by a model; no recording is used.

1. **Extract the events into a CSV.** From the records of the simulation or the render, write one row per event with its time, speed, place and size. For a contact, take the time of the contact. For a continuing motion, take the peak of the speed and the valleys around it. If there is no record, make one again before you place anything by eye. Leave the motion of the camera out: only things that touch each other in the picture make a sound.
2. **Choose the kind, strength, size and seed of each event.** The kind follows from what touches what, the strength from the ratio to the hardest event of the film, and the size from the dimensions of the object. Give every event its own seed. Read the uses and the ranges in `sfx inspect <id>` first.
3. **Put the peak of the sound on the peak of the motion.** The first sample of an impact is the event. A continuing sound such as a rustle is strongest partway through, so it sounds late if its first sample sits on the peak of the motion.
4. **Mix in layers.** Write the lead, the support and the background to separate WAV files, set the level of each layer, then add them. You can tell at once which layer a problem comes from.
5. **Measure the loudness and the true peak.** Once the layers are balanced, apply only one gain to the whole. `save_wav_at_loudness` brings the mix to the target loudness, or to less if the true peak would exceed its limit. It does not compress.
6. **Copy the picture when you join them.** Do not encode the video again.
7. **Check the joined file.** Confirm that the video hash matches the original, that the sound is not late, and that the peak stays below the limit after encoding.
8. **Let a person listen and decide.** Measurements show times, levels and defects. They do not show whether a sound is pleasant or fits its material.

This function puts one rustle on each peak of a cloth motion and writes a WAV at -21 LUFS.

```rust
use std::io;
use symplect3d::audio::{
    save_wav_at_loudness, Listener, LoudnessMeasure, LoudnessTarget, Sfx, SfxParams, Sound,
    SoundEvent, SoundTimeline,
};

/// One stroke of cloth: time of its peak (s), gap between the valleys around it (s), peak speed (m/s).
struct Stroke {
    peak: f64,
    valley_to_valley: f32,
    speed: f32,
}

/// `fastest` is the speed of the fastest peak in the whole film.
fn dub(strokes: &[Stroke], fastest: f32, seconds: f32, out: &str) -> io::Result<()> {
    let mut timeline = SoundTimeline::new(seconds);
    for (i, s) in strokes.iter().enumerate() {
        let ratio = s.speed / fastest;
        let length = (s.valley_to_valley * (2.0 - 0.6 * ratio)).clamp(0.14, 0.9);
        let sfx = Sfx::ClothRustle {
            seconds: length,
            speed: (2.6 * s.speed).clamp(0.3, 2.0),
        };
        let params = SfxParams {
            strength: 0.35 + 0.65 * ratio,
            size: 1.0,
            seed: i as u32,
        };
        // A rustle slides fastest from 35 to 50 % of its length. Put 42 % on the peak of the motion.
        let start = s.peak - 0.42 * f64::from(length);
        let gain = 20.0 * ratio.powf(1.6).log10();
        timeline
            .events
            .push(SoundEvent::new(start, Sound::Effect(sfx, params)).with_gain(gain));
    }
    let mix = timeline.mix(|_| Listener::default())?;
    let target = LoudnessTarget {
        measure: LoudnessMeasure::Integrated,
        lufs: -21.0,
        max_true_peak_dbtp: -3.0,
    };
    save_wav_at_loudness(&mix.samples, target, out)?;
    Ok(())
}
```

FFmpeg can join and check the files. If both `streamhash` values are equal, not one bit of the video has changed.

```bash
ffmpeg -i film.mp4 -i mix.wav -map 0:v:0 -map 1:a:0 -c:v copy -c:a aac -b:a 320k -movflags +faststart dubbed.mp4
ffmpeg -v error -i film.mp4 -map 0:v -c copy -f streamhash -
ffmpeg -v error -i dubbed.mp4 -map 0:v -c copy -f streamhash -
ffmpeg -hide_banner -nostats -i dubbed.mp4 -map 0:a -af ebur128=peak=true -f null -
```

**Measure sync between quantities of the same kind.** Compare two curves over time, such as the speed of the cloth and the envelope of the sound: the offset between their peaks and the lag of their cross-correlation over the whole section. If you compare different things, such as the onset of a sound with the peak of a speed, a sound in sync can look late, and a late one can look right. If you also write the events as JSON in the format of [`examples/falling_stones.rs`](../examples/falling_stones.rs), `scripts/sound_sheet.py` draws their times over the waveform.

For a worked example with water and cloth, its settings, its failures and fixes, and the export of spatial audio versions, see Tip 5 of the [dressed soft-body tips](../prompts/dressed-softbody-tips.md).

## 9. What was checked

On 2026-12-30, against symplect3d 0.4.0:

| Item | Status |
| --- | --- |
| The Rust snippets above | Compiled and run in a separate crate |
| Changing only Beauty-side surfaces, including bump, leaves Clay unchanged | Checked on a small test scene |
| `check_solid` rejects a zero-area triangle, inward faces and an open mesh | Checked on a test cube |
| Image generation in the agents above | Read from vendor pages; **not tried** |
| Image-generated textures in a symplect3d picture, including seams and delighting | **Experimental, not tried** |
| License statements of the listed sites | Read from their pages or search excerpts of them; no asset was downloaded for this page |

Section 8 was checked on 2027-01-01, against commit `b0fdd8b` of `main`:

| Item | Status |
| --- | --- |
| The `dub` function | Compiled and run in a separate crate; the WAV measured -21.0 LUFS |
| The FFmpeg commands | Run on a film of 34 seconds; the video hash did not change and the sound had no delay |
| How the finished sound is heard | **Not judged by ear**; only measured |
