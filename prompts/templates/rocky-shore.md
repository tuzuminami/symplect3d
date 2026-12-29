# Template: Waves on a rocky shore

[日本語](rocky-shore.ja.md) | [All prompts](../README.md) | [The work this is based on](../owner-works/README.md#waves-on-rocks) | [Setup on macOS](../setup-macos.md)

This template was written afterwards, from the requests, reports and corrections behind the owner's film "Waves on rocks". It is not the request that was actually used (see [the excerpts](../originals/rocky-shore.md)). That film was made with a dedicated renderer, not with symplect3d, so the same request will not give the same picture. Copy everything below the line to your agent and edit it as you like.

---

## Goal

A close-up of seawater striking dark volcanic rock. Surges run in from the right, hit a jagged ledge on the left, throw up torn sheets and separate drops, and drain back through lacy foam. Pale stones lie under the clear water. 15 seconds, 450 frames, 30 fps, 3840×2160, with sound. No people, text or logos.

The picture cuts in one frame between Beauty and Clay: Beauty F000–149, Clay F150–254, Beauty F255–449. The water keeps moving through both cuts.

## Set up

Check `xcode-select -p`, `cargo --version` (1.85 or newer) and `ffmpeg -version` first. If something is missing, show me the matching line below and wait. Do not install it without asking. After installing, follow the steps the Homebrew installer prints and open a new Terminal window.

```bash
xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Then run this in an empty folder. The first cargo command must write `beauty_0000.png` and `clay_0000.png` with "pass": true in qa.json. The rest creates your crate next to the engine. Example files are in ../symplect3d/examples.

```bash
git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../rocky-shore-work
cp Cargo.lock ../rocky-shore-work/
cargo add --manifest-path ../rocky-shore-work/Cargo.toml --path .
cd ../rocky-shore-work
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore
```

Write your code in this new crate. Do not edit the engine's tracked files. Read `../symplect3d/docs/guide.md` and the source of the modules below before you write code.

## Scale and camera

Choose one framing and derive every other size from it.

| | Macro (default) | Channel |
|---|---|---|
| Width of the frame at the impact | about 23 cm | about 2 m |
| Camera | 24 cm away, 25° down, 60 mm equivalent | about 0.8 m up, 28–35° down |
| Grid of the water solver | about 1 mm, surface at 0.5 mm | about 6 mm |
| Drops | 0.3–5 mm | up to 8 mm |
| Playback | about 1/9 of real speed | real speed |

- Lock the camera or let it drift by a few millimeters. Never look straight down.
- Place the ledge on the left and in the foreground, open water on the right, and a darker wet wall behind. Focus on the edge where the water hits. Blur the nearest corner and the background only slightly.
- Use gravity of 9.81 m/s² in physical time, and state the playback speed.

## What the engine gives you

- `render::Scene` and `render::SceneFrame` for your scene, and `render::try_render_with` to draw Beauty and Clay from the same primary hits. Build `render::TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150, 255)] }` yourself. The end of a window is exclusive. The command line only has a fixed 30-second schedule.
- `refraction::ClearMedium`: `split` for reflection and refraction, `transmittance` for absorption along a path. `caustics::caustics` for light on a smooth floor.
- `mesh::TriangleMesh` and `bvh` for rock and water surfaces, `heightmap::HeightMap` for rock without overhangs, `bvh::ray_capsule` for stretched drops.
- `sampling::fbm3_filtered` and `sampling::RayCone::footprint` for detail that does not shimmer.
- `camera::Lens::from_f_stop(focal_mm, f_number).focused_at(depth)`, `RenderOptions::lens`, `shutter`, `denoise` and `adaptive`.
- `audio::save_wav` for your own stereo samples at 48 kHz.

## What you must build yourself

symplect3d has no breaking waves, splashes, spray or sea foam. Check this against the current source first. Comment every approximation and list it in the report.

- **Water.** A 3D particle and grid solver (such as APIC/FLIP) that collides with the rock, and a surface built from it. A height field cannot throw water off a ledge. Cache every frame to disk so that shading can be changed without simulating again.
- **Drops.** Launch them from the solver where water hits rock or a sheet tears. Give them gravity, drag and collisions, and use many small and few large ones.
- **Foam.** Create it where water is torn or trapped, carry it with the flow and let it age.
- **Wetness.** Keep a map on the rock that rises when water or drops touch it and falls slowly.
- **Rock.** Layered cracks, ledges, hollows, pores of 1–6 mm and fine grain, as real geometry where the outline or a shadow shows it.

## How to rebuild it

The film was made with its own renderer. These are its methods and starting values. Write them in your crate, comment every approximation and tune by eye.

- **Units.** Let 1 SU = 144.4 mm and 1 TU = 0.38 s, so that gravity stays 9.81 in solver units. One film frame is 3.62 ms of real time, or 0.0095 TU. Values marked SU or TU below are in solver units, all others are real sizes.
- **Water solver.** Box of 292×246×118 mm, 282×234×114 cells of 1.07 mm. Staggered MAC grid, 8 jittered particles per cell. Each particle stores position, velocity, three rows of the velocity gradient, turbulence and the number of sub-steps since it left the water. Transfer with APIC plus a FLIP delta. Sort particles by column with a parallel counting sort. 2 to 3 sub-steps per frame, 90 warm-up frames.
- **Pressure.** Conjugate gradient with a multigrid preconditioner, relative residual 0.002 or less (about 12 iterations). Use the distance to the free surface, clamped to 0.12–1, and the signed distance of the rock at the cell corners. Extrapolate velocity into air and rock. Build the surface as a level set at half the cell size (0.53 mm).
- **Surges.** Drive the open side with pulses, each with a crest time, height, half width and drawdown. Shape: a(1−k·s²)·exp(−s²), k about 2.3 before the crest and 1.5 after it. Take the speed from the shallow-water relation, and add or remove particles in the outer strip. At the main impacts add an uneven fan of speed (0.9 to 1.0 SU/TU, decay 0.022 TU) and short divergence bursts (about 0.03 TU) for trapped air.
- **Rock.** Draw the plan of ledge, inlet, promontory and back wall by hand. Warp its signed distance with noise and turn it into height with shelves, grooves and one deep slot. Then displace: strata, blocks shifted and tilted per cell with open joints, pores scooped as bowls with sharp rims in patches, chips and crumbs. Store it as a height field on a plane tilted 40° toward the lens, so that undercuts survive. Use the same surface for collision and rendering.
- **Drops.** Three sources. Torn sheets shed drops (log-normal radius, median 0.00062 SU, σ 0.55). Head-on impacts above 0.5 SU/TU throw fine ejecta (median 0.0005 SU). Short jets, or fingers, leave the torn rim, live 0.014–0.084 TU, keep 0.0024–0.007 SU apart, number at most 1,800 new ones per frame, and pay out beads with a few satellite drops. Without the spacing they comb out in parallel. Apply gravity and drag, v ← v/(1 + 0.00024/r·|v|·dt). Drops that hit rock at more than 1.1 SU/TU split in two. Expect 25,000 to 75,000 drops at the peaks.
- **Foam.** One particle list with four states: spray, foam, bubble, clinging to rock. Create foam and bubbles where turbulence is high near the surface. Bubbles rise at 0.07 + 90r, at most 0.24 SU/TU. Foam lives 0.5–5.9 TU, less when alone. Push crowded rafts outward along the density gradient, or they collapse onto lines.
- **Foam lace.** Splat foam load on a 0.7 mm grid (0.005 SU). Carry two sets of pattern coordinates with the flow and restart each every 54 frames, at a moment when its weight is zero. Threshold a tile of bubbles by the load, so that thinning foam turns from raft to lace, to strands, to single bubbles. To open clear windows, compare the coverage 1−exp(−load) at near and wide blur, keep the breaking front, reduce loose particles on calm water to 4% and move 55% of them into the lace.
- **Ripples.** Add a 1,024² height field of 0.29 mm cells (0.002 SU). Drops leave craters in it. Advance the waves exactly in Fourier space and use the slopes as fine normals.
- **Water color.** Index 1.333. Trace one refracted ray per pixel, store its hit and use it in Beauty, Clay and the geometry checksum. Absorption (44.7, 17.7, 20.2) per meter, and (14.1, 11.1, 12.9) on paths to the pale stones, both exaggerated on purpose. Remove 80% of the s-polarized reflection. Fade these effects in over the first 1–5 mm of path, so that thin films stay clean. Caustics: area ratio from the second derivatives of the surface over 5 cells, exaggerated 3×, at most 3.6. Together this raised the share of light from the bed from about 10% to 39–53%.
- **Pale stones.** 30 slightly squared ellipsoids with an analytic ray hit, in 6 groups placed by hand. Most are 7–20 mm, one is 36 mm. Bury 24–42% of each, keep centers at least 0.96 × the sum of the radii apart and at least 4.3 mm of water above them at the lowest level. Albedo white (0.66, 0.68, 0.67), light gray (0.47, 0.49, 0.50), gray (0.29, 0.32, 0.32). No warm tint, which turns olive under water.
- **Camera.** 240 mm from the impact, 26.5° down, vertical field of view 18.8°, f/20 with depth-aware blur.
- **Fixes learned from checks.** Continue or mirror the water surface beyond the front edge of the box. Frames that showed its wall fell from 560 of 900 to 0. Flatten foam that piles up where no water lies below it. Sum floating-point values in a fixed order in parallel code, or the checksum changes between runs. Write new bakes to a new folder and never over the simulation cache.
- **Cost of the original.** 1,568 s of simulation, 11 GB of cache and up to 11.3 million particles for 900 frames. 2.8 s per 4K Beauty frame and 1.6 s per Clay frame. This was its own renderer on 8 Linux cores. Start with 2 mm cells on a Mac with little memory.

## Look and motion

- **Rhythm.** Two surges. Let the first splash peak around F140–160, so that the cut at F150 catches drops in the air, and the second around F300–340. End on draining water and dripping rock. Compare the two peaks: the second surge must not be a weak echo.
- **Rock.** Dry rock is matte and gray. Wet rock is much darker and glossy, with an irregular border and small sharp highlights. Fold bumps smaller than a pixel into the roughness.
- **Water.** Compute color from the length of the refracted path, never from height or a depth threshold. Fade evenly from clear to emerald to slate blue, without an olive or painted edge.
- **Absorption at this scale.** Real water is almost colorless over a few centimeters. The original exaggerated absorption to 44.7, 17.7 and 20.2 per meter (red, green, blue) for the macro framing. Do the same only on purpose, and say so.
- **Pale stones.** About 30 rounded quartz-like stones, 7–36 mm, mostly white with some light gray, in uneven groups between dark rock. Bury each by a quarter to 40% and keep it under water. They show how clear the water is. If they turn green, weaken the absorption on the paths that reach them and record this as an artistic choice.
- **Reflection.** If the sky hides the bed, reduce the reflection as a polarizing filter would. Leave enough of it to keep the surface visible.
- **Foam.** Gather it in rafts with clear windows of water between them. Show holes and bubbles of several sizes. No uniform white film, no combed streaks.
- **Light.** Soft light from an overcast sky, brighter on one side. No neon colors and no glow.
- **Clay.** Opaque neutral gray, equal in R, G and B, for rock, water surface, foam and every drop. Start from an albedo of about 0.45 for rock, 0.57 for water, and 0.75 for foam and drops, so that each stays readable.
- **Sound.** Derive impacts, hiss and drips from the simulation data, so that each splash is heard when it is seen. Remove clicks and check the peak level.

## Problems the original ran into

Look for these on purpose.

1. **The wall of the simulation box was in the picture** as a bright straight bar and a flat slice of water. Continue the surface past the edge of the domain and make sure that no ray can hit its side. Count such hits in every frame. Covering it with an extra rock looked false and was removed.
2. **Foam turned into comb-like streaks** because its texture had been carried along for too long. Blend two generations of the texture, restart each in turn, and fade out parts that are stretched.
3. **Wet highlights flickered** in consecutive frames. Filter the normals and roughness by the footprint of the pixel.
4. **Drops became gray discs** when the aperture was too wide. Stop down (the original went from f/6.2 to f/11 for the channel framing) and check drops at 1:1.
5. **Rock under water looked like noise.** Filter its color by the footprint too.
6. **Drops and foam vanished in Clay.** Separate the grays and strengthen contact shadows.

## How to work

1. Draw one frame at the peak of a splash in Beauty and Clay. Fix rock, water and stones there first.
2. Check the motion at 640×360 and the material quality with 4K stills.
3. Open the images. Write down what each one looks like and what is missing for realism, then fix it.
4. **Stop after at most 8 such rounds, or earlier when you no longer see improvement, and report.**
5. Look at 1:1 at both sides of each cut, at both peaks, during the backwash, along every edge of the frame, and at runs of consecutive frames.
6. Estimate the time and disk space for the whole film from a few 4K frames before starting it.
7. If the same failure remains after 3 attempts, record it as a failure and move on. Do not relax a check to make it pass.

## Program and commands

- `simulate --end N --cache DIR` writes one file per frame. The same seed gives the same files.
- `render --start A --end B --width W --height H --samples S [--resume 1] [--cache DIR] --out DIR`. B is not included.
- For each frame it writes `beauty_NNNN.png`, `clay_NNNN.png` and `qa_NNNN.json`, and last `cut_NNNN.png`, a hard link to the pass shown in the cut version. `--resume 1` skips frames that already have a cut file.
- Implement `render::Scene`. Draw with `try_render_with(&scene, &CpuRayonBackend::new(), RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())`. Beauty and Clay then share the primary hit. A lens for depth of field goes into `RenderOptions`.
- Stop with an error if `QaReport::evaluate(name, frame, &pair).pass` is false. Take vectors from `symplect3d::glam`.
- Schedule: `TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150, 255)] }`. The end of a window is not included.
- `audio [--cache DIR] --out FILE.wav` writes 15 s of 48 kHz stereo with `audio::save_wav`, made from the same simulation data as the picture.
- One frame rendered with `RAYON_NUM_THREADS=1` and with all threads must give identical PNG files (compare with `cmp`).

Run these in your crate, one at a time. Look at the pictures before you go on. Estimate the time and disk space of the full render from a few 4K frames and ask me before starting it. If it stops, run the same line again. After changing the code, write to a new folder, because `--resume 1` keeps old frames.

```bash
cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 150 --end 151 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

## Acceptance criteria

- Clay and Beauty share the primary hit: `QaReport::evaluate` reports `geometry_parity_mismatch_px == 0` and `clay_max_chroma_diff == 0`. Stones under water are seen only through refraction, so also confirm that both passes read the same cached stones, water, drops and foam.
- The cuts fall exactly between F149 and F150 and between F254 and F255. No blend, wipe or pause.
- One frame rendered with `RAYON_NUM_THREADS=1` and with more threads gives identical PNG bytes. A second run of the simulation with the same seed gives the same cache.
- No ray hits a side of the simulation box in any frame.
- No flicker, jumps, objects passing through each other or floating objects in consecutive frames.
- No large clipped areas. `beauty_clipped_white_pct` counts pixels with all channels at 250 or more.
- Deliver the film with cuts, a Beauty-only version, matching Beauty and Clay stills, and a report. The report lists what was built, what was approximated or exaggerated, render time per frame, samples, and everything that is unfinished or unverified.

## Longer version

For 30 seconds use 900 frames and three surges of different strength, with Clay at F270–449 and F690–779 (`clay_windows: vec![(270, 450), (690, 780)]`). Let the second surge peak just after the cut at F270 and the third around F577. In the commands above, change `--end 450` to `--end 900` and `-force_key_frames 5,8.5` to `-force_key_frames 9,15,23,26`.
