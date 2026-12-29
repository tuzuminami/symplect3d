# Prompts for the owner's works

English | [日本語](README.ja.md) | [简体中文](README.zh-CN.md) | [All prompts](../README.md)

Six works by the owner, with a recipe for each. For the two subjects people ask about most, there are also full templates with setup commands and acceptance criteria:

- **Rocky shore**: [template](../templates/rocky-shore.md) · [short recipe](#waves-on-rocks)
- **Sandy beach**: [template](../templates/sandy-beach.md) · [short recipe](#surf-edge)

| Picture | Work and recipe | Original request | Template |
|---|---|---|---|
| <img src="../../docs/images/work-breaker.jpg" width="240" alt="Spray bursting over dark wet rocks"> | [Waves on rocks](#waves-on-rocks) | [rocky shore](../originals/rocky-shore.md) | [template](../templates/rocky-shore.md) |
| <img src="../../docs/images/work-surf-edge.svg" width="240" alt="A small wave curling over clear shallow water and pebbles"> | [Surf edge](#surf-edge) | [winter shore](../originals/winter-shore.md) | [template](../templates/sandy-beach.md) |
| <img src="../../docs/images/work-winter-shore.jpg" width="240" alt="Waves reaching a snowy beach below mountains"> | [Snowy coast](#snowy-coast) | [winter shore](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-snow-edge.jpg" width="240" alt="The melting edge of snow on wet sand"> | [Snow and sand](#snow-and-sand) | [winter shore](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-sunset-waves.svg" width="240" alt="Low sun shining through the crests of waves"> | [Sunset waves](#sunset-waves) | [winter shore](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-evening.jpg" width="240" alt="A power pole and wires in front of sunset clouds"> | [Pole and sunset clouds](#pole-and-sunset-clouds) | [pole and clouds](../originals/pole-clouds.md) | — |

## What is original and what is new

- **The recipes and templates are new.** They were written afterwards from the requests, reports and corrections.
- **The original requests are real excerpts.** GrokBot wrote them, mostly in English, for the coding agents that built the films. Words of the owner appear in them as Japanese quotations. Omissions are marked `[…]`.
- **The films were not made with symplect3d.** Each family of works had its own Rust renderer, which is not in this repository. The same prompt will not give the same picture. The breaking waves, splashes and sea foam have to be written in your own scene code.

Copy one text block, all of it, into a coding agent on your Mac. Each block is complete: the picture, the methods the engine lacks with starting values, the setup for macOS, and the commands for the preview, the full render, the sound and the MP4. The agent needs no other page. The [setup guide for macOS](../setup-macos.md) explains the same steps for people and has a small scene to try first. The numbers come from the code and reports of the films. Your result will still differ. All recipes switch between Beauty and Clay in a single frame. For such a cut, build a `render::TimelineSchedule` with your own `clay_windows`. The command line only has a fixed 30-second schedule.

## Waves on rocks

```text
Film “Waves on rocks” as one continuous macro shot of a volcanic shore.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/clear_water.rs for refraction. Write the splash solver yourself: 3D particles
and a grid of about 1 mm that collide with the rock.
Frame 23 cm of a jagged, porous basalt ledge from 24 cm away, looking 25° down. Bring
the sea in from the right. Play at about 1/9 of real speed. Let three surges of
different strength tear into sheets and drops of 0.3 to 5 mm, then drain.
Make wet rock dark and glossy and dry rock matte. Lay about 30 pale stones of 7 to
36 mm under the water, in uneven groups. Compute water color from the refracted path
length. Gather foam in rafts with clear water between them.
Extend the water past the simulation box, so that its walls never show. Filter
highlights by pixel footprint so that wet rock does not flicker. Inspect both at 1:1.
Cut in one frame to matte gray Clay at F270–449 and F690–779, with identical geometry.
Synthesize the sound from the simulated impacts.
Check a 640×360 preview first. Deliver a 900-frame MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.

== REBUILD WHAT THE ENGINE LACKS ==
The film was made with its own renderer. These are its methods and starting values.
Write them in your crate, comment every approximation and tune by eye.
- Units: Let 1 SU = 144.4 mm and 1 TU = 0.38 s, so that gravity stays 9.81 in solver
  units. One film frame is 3.62 ms of real time, or 0.0095 TU. Values marked SU or TU
  below are in solver units, all others are real sizes.
- Water solver: Box of 292×246×118 mm, 282×234×114 cells of 1.07 mm. Staggered MAC
  grid, 8 jittered particles per cell. Each particle stores position, velocity, three
  rows of the velocity gradient, turbulence and the number of sub-steps since it left
  the water. Transfer with APIC plus a FLIP delta. Sort particles by column with a
  parallel counting sort. 2 to 3 sub-steps per frame, 90 warm-up frames.
- Pressure: Conjugate gradient with a multigrid preconditioner, relative residual
  0.002 or less (about 12 iterations). Use the distance to the free surface, clamped
  to 0.12–1, and the signed distance of the rock at the cell corners. Extrapolate
  velocity into air and rock. Build the surface as a level set at half the cell size
  (0.53 mm).
- Surges: Drive the open side with pulses, each with a crest time, height, half width
  and drawdown. Shape: a(1−k·s²)·exp(−s²), k about 2.3 before the crest and 1.5 after
  it. Take the speed from the shallow-water relation, and add or remove particles in
  the outer strip. At the main impacts add an uneven fan of speed (0.9 to 1.0 SU/TU,
  decay 0.022 TU) and short divergence bursts (about 0.03 TU) for trapped air.
- Rock: Draw the plan of ledge, inlet, promontory and back wall by hand. Warp its
  signed distance with noise and turn it into height with shelves, grooves and one
  deep slot. Then displace: strata, blocks shifted and tilted per cell with open
  joints, pores scooped as bowls with sharp rims in patches, chips and crumbs. Store
  it as a height field on a plane tilted 40° toward the lens, so that undercuts
  survive. Use the same surface for collision and rendering.
- Drops: Three sources. Torn sheets shed drops (log-normal radius, median 0.00062 SU,
  σ 0.55). Head-on impacts above 0.5 SU/TU throw fine ejecta (median 0.0005 SU). Short
  jets, or fingers, leave the torn rim, live 0.014–0.084 TU, keep 0.0024–0.007 SU
  apart, number at most 1,800 new ones per frame, and pay out beads with a few
  satellite drops. Without the spacing they comb out in parallel. Apply gravity and
  drag, v ← v/(1 + 0.00024/r·|v|·dt). Drops that hit rock at more than 1.1 SU/TU split
  in two. Expect 25,000 to 75,000 drops at the peaks.
- Foam: One particle list with four states: spray, foam, bubble, clinging to rock.
  Create foam and bubbles where turbulence is high near the surface. Bubbles rise at
  0.07 + 90r, at most 0.24 SU/TU. Foam lives 0.5–5.9 TU, less when alone. Push crowded
  rafts outward along the density gradient, or they collapse onto lines.
- Foam lace: Splat foam load on a 0.7 mm grid (0.005 SU). Carry two sets of pattern
  coordinates with the flow and restart each every 54 frames, at a moment when its
  weight is zero. Threshold a tile of bubbles by the load, so that thinning foam turns
  from raft to lace, to strands, to single bubbles. To open clear windows, compare the
  coverage 1−exp(−load) at near and wide blur, keep the breaking front, reduce loose
  particles on calm water to 4% and move 55% of them into the lace.
- Ripples: Add a 1,024² height field of 0.29 mm cells (0.002 SU). Drops leave craters
  in it. Advance the waves exactly in Fourier space and use the slopes as fine
  normals.
- Water color: Index 1.333. Trace one refracted ray per pixel, store its hit and use
  it in Beauty, Clay and the geometry checksum. Absorption (44.7, 17.7, 20.2) per
  meter, and (14.1, 11.1, 12.9) on paths to the pale stones, both exaggerated on
  purpose. Remove 80% of the s-polarized reflection. Fade these effects in over the
  first 1–5 mm of path, so that thin films stay clean. Caustics: area ratio from the
  second derivatives of the surface over 5 cells, exaggerated 3×, at most 3.6.
  Together this raised the share of light from the bed from about 10% to 39–53%.
- Pale stones: 30 slightly squared ellipsoids with an analytic ray hit, in 6 groups
  placed by hand. Most are 7–20 mm, one is 36 mm. Bury 24–42% of each, keep centers at
  least 0.96 × the sum of the radii apart and at least 4.3 mm of water above them at
  the lowest level. Albedo white (0.66, 0.68, 0.67), light gray (0.47, 0.49, 0.50),
  gray (0.29, 0.32, 0.32). No warm tint, which turns olive under water.
- Camera: 240 mm from the impact, 26.5° down, vertical field of view 18.8°, f/20 with
  depth-aware blur.
- Fixes learned from checks: Continue or mirror the water surface beyond the front
  edge of the box. Frames that showed its wall fell from 560 of 900 to 0. Flatten foam
  that piles up where no water lies below it. Sum floating-point values in a fixed
  order in parallel code, or the checksum changes between runs. Write new bakes to a
  new folder and never over the simulation cache.
- Cost of the original: 1,568 s of simulation, 11 GB of cache and up to 11.3 million
  particles for 900 frames. 2.8 s per 4K Beauty frame and 1.6 s per Clay frame. This
  was its own renderer on 8 Linux cores. Start with 2 mm cells on a Mac with little
  memory.

== SET UP (macOS, zsh) ==
Check xcode-select -p, cargo --version (1.85 or newer) and ffmpeg -version first. If
something is missing, show me the matching line below and wait. Do not install it
without asking. After installing, follow the steps the Homebrew installer prints and
open a new Terminal window.

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Then run this in an empty folder. The first cargo command must write beauty_0000.png
and clay_0000.png with "pass": true in qa.json. The rest creates your crate next to
the engine. Work in that crate from then on and do not edit the engine. Example files
are in ../symplect3d/examples.

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../waves-on-rocks
cp Cargo.lock ../waves-on-rocks/
cargo add --manifest-path ../waves-on-rocks/Cargo.toml --path .
cd ../waves-on-rocks
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== PROGRAM ==
- simulate --end N --cache DIR writes one file per frame. The same seed gives the same
  files.
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache DIR]
  --out DIR. B is not included.
- For each frame it writes beauty_NNNN.png, clay_NNNN.png and qa_NNNN.json, and last
  cut_NNNN.png, a hard link to the pass shown in the cut version. --resume 1 skips
  frames that already have a cut file.
- Implement render::Scene. Draw with try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default()).
  Beauty and Clay then share the primary hit. A lens for depth of field goes into
  RenderOptions.
- Stop with an error if QaReport::evaluate(name, frame, &pair).pass is false. Take
  vectors from symplect3d::glam.
- Schedule: TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(270,
  450), (690, 780)] }. The end of a window is not included.
- audio [--cache DIR] --out FILE.wav writes 30 s of 48 kHz stereo with
  audio::save_wav, made from the same simulation data as the picture.
- One frame rendered with RAYON_NUM_THREADS=1 and with all threads must give identical
  PNG files (compare with cmp).

== RENDER AND DELIVER ==
Run these in your crate, one at a time. Look at the pictures before you go on.
Estimate the time and disk space of the full render from a few 4K frames and ask me
before starting it. If it stops, run the same line again. After changing the code,
write to a new folder, because --resume 1 keeps old frames.

cargo run --release -- simulate --end 900 --cache out/cache
cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 270 --end 271 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 9,15,23,26 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**Why it works** A size in centimeters fixes the drops, the grid and the playback speed. Pale stones make clear water visible: the owner asked for them after seeing the first pictures.

**Versions** There were three. The first (15 seconds) looked down on a tidal channel and changed to Clay gradually. The second (15 seconds) moved close to the rock and used hard cuts. The third (30 seconds) moved in about 5.7 times closer. The published pictures are frame F270 of the corrected third version.

**What was corrected** The third version first failed its final check. A wall of the simulation box was visible at the lower left, and the pale stones looked green. The water surface was continued past the box, and absorption was weakened for the stones, which is an artistic choice and not physical.

[Template](../templates/rocky-shore.md) · [clear_water.rs](../../examples/clear_water.rs)

**Try this** Widen the frame to 2 m, use a 6 mm grid and real speed, and look into a channel between two ledges.

## Surf edge

```text
Film “Surf edge” as one continuous close-up on a sandy beach.
Build a Rust scene with symplect3d in a separate crate. Refer to examples/open_sea.rs
and examples/clear_water.rs. Write the run-up yourself: a 2D shallow-water solver with
2 cm cells, driven by small waves offshore and run for 14 s before the first frame.
Slide 0.4 m along the edge of the water, 0.5 m above the sand, with a 67 mm lens. Keep
the horizon out of the frame. Show 0.6 m of sand at the bottom of the picture.
Let a small wave curl over as a separate thin sheet and break into drops. Send clear
water over sand and half-buried pebbles, then drain it through lacy foam. Draw single
bubbles near the camera. Sand mirrors the warm sky only while water stands above the
grains, then stays dark and turns matte.
Put the sun 5° high behind the waves, with cool light from the sky.
Inspect the curl, the edge of the water and the drained sand at 1:1. Fix stretched
bubbles, stripes at the edge, gray patches and a curl that vanishes in one frame.
Cut in one frame to matte gray Clay at F150–254, with identical geometry.
Synthesize the sound from the simulated waves.
Check a 640×360 preview first. Deliver a 450-frame MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.

== REBUILD WHAT THE ENGINE LACKS ==
The film was made with its own renderer. These are its methods and starting values.
Write them in your crate, comment every approximation and tune by eye.
- Run-up: Nonlinear shallow-water equations on 1040×512 cells of 2 cm. MUSCL
  reconstruction, hydrostatic reconstruction at the bed, HLL fluxes, SSP-RK2, 14
  sub-steps per frame. Treat depths under 1.5 mm as dry. Beach slope about 0.118, with
  a steeper step 0.45–1.55 m seaward of the waterline and a shallow runnel behind a
  low bar. The shore runs 40° to the view axis.
- Offshore sea: JONSWAP spectrum with γ 3.3, significant height 0.36 m, peak period
  2.65 s. Blend the solver into this sea in a relaxation zone that starts 8.3 m
  offshore. Run 14 s before F000 and save checkpoints.
- Breaking: Breaking strength = smoothstep(2.6, 8 /s, convergence) × smoothstep(0.16,
  0.85, slope) × smoothstep(8, 30 mm, depth), sampled three times per frame. It feeds
  fields with their own lifetimes: roller 0.38 s, dense foam 0.95 s, lace 2.3 s (×0.65
  in a thin film), trapped air 1.25 s, stranded foam 0.9 s, wet gloss 3.2 s.
- Curl: In every column of the grid find steps higher than 4.5 cm and steeper than
  0.7. Link neighbors that differ by less than 7.5 cm into crest lines of at least 14
  columns and smooth them along the crest. Throw a sheet from each at 0.9 m/s relative
  to the wave: it falls by 9.81/(2·0.9²)·x². Tear its edge with noise, give it a 5.5
  mm rounded rim and drop every piece that is not joined to the crest. Fade it out
  before the edge of the search area.
- Drops: Diameters d = 0.6 mm · u^(−1/2.3) for a random u, at most 4.6 mm, launched
  from the lip, its landing line and the front of the bore. Gravity, Schiller–Naumann
  drag and a logarithmic wind profile. Exposure 1/2000 s.
- Foam pattern: Carry two generations of pattern coordinates with a current averaged
  over about 18 cm. Each lasts 1.6 s, half a period apart, with zero weight when it
  restarts. Make the holes by thresholding a Voronoi edge distance (F2−F1) mixed with
  noise, normalized to a unit normal distribution, at probit(1−coverage). Cells are
  about 13 cm.
- Bubbles: Four crowds with spacings of 16, 7.4, 3.7 and 2.0 mm and radii of 3.2–6.6,
  1.7–3.4, 1.0–1.9 and 0.6–1.1 mm. Each is a dome 0.88 of its radius high. List
  bubbles larger than 4 pixels once per frame as whole objects in 16-pixel tiles, so
  that a cell border never cuts one. Fade white foam and its bubbles by the same
  factor, and stop drawing them where the pattern is stretched.
- Water and sand: Absorption (1.01, 1.31, 3.64) per meter. Foam (0.93, 0.865, 0.775),
  wet sand (0.186, 0.126, 0.088). Remove 62% of the polarized reflection. Sand grains
  come from a 160 mm tile of 1,024² texels, read with mipmaps. Widen the filter of the
  bed sideways where refraction magnifies it.
- Finding the surface: Keep the film plane vertical, so that each image column lies in
  one vertical plane. Walk that plane from front to back in steps of about 0.6 pixels
  and accumulate exact coverage. Start before the nearest water. Any other exact
  method is fine, such as a triangle mesh with a BVH.
- Fixes learned from checks: Distant water showed gold rings and dots like stitches:
  tilt ripples by an angle on steep faces, average their slope over the footprint and
  move the rest into roughness. The water's edge showed stripes: let the surface dip
  smoothly into the sand. Drained sand showed gray patches: fade white and bubbles
  together.
- Sound: Take the level of the break, the wash and the fizz from the breaking
  strength, front speed and popping bubbles. A bubble of radius R meters rings at
  3.26/R Hz.
- Cost of the original: 4.15 s per 4K frame in its own renderer on 8 Linux cores.

== SET UP (macOS, zsh) ==
Check xcode-select -p, cargo --version (1.85 or newer) and ffmpeg -version first. If
something is missing, show me the matching line below and wait. Do not install it
without asking. After installing, follow the steps the Homebrew installer prints and
open a new Terminal window.

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Then run this in an empty folder. The first cargo command must write beauty_0000.png
and clay_0000.png with "pass": true in qa.json. The rest creates your crate next to
the engine. Work in that crate from then on and do not edit the engine. Example files
are in ../symplect3d/examples.

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../surf-edge
cp Cargo.lock ../surf-edge/
cargo add --manifest-path ../surf-edge/Cargo.toml --path .
cd ../surf-edge
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== PROGRAM ==
- simulate --end N --cache DIR writes one file per frame. The same seed gives the same
  files.
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache DIR]
  --out DIR. B is not included.
- For each frame it writes beauty_NNNN.png, clay_NNNN.png and qa_NNNN.json, and last
  cut_NNNN.png, a hard link to the pass shown in the cut version. --resume 1 skips
  frames that already have a cut file.
- Implement render::Scene. Draw with try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default()).
  Beauty and Clay then share the primary hit. A lens for depth of field goes into
  RenderOptions.
- Stop with an error if QaReport::evaluate(name, frame, &pair).pass is false. Take
  vectors from symplect3d::glam.
- Schedule: TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }. The end of a window is not included.
- audio [--cache DIR] --out FILE.wav writes 15 s of 48 kHz stereo with
  audio::save_wav, made from the same simulation data as the picture.
- One frame rendered with RAYON_NUM_THREADS=1 and with all threads must give identical
  PNG files (compare with cmp).

== RENDER AND DELIVER ==
Run these in your crate, one at a time. Look at the pictures before you go on.
Estimate the time and disk space of the full render from a few 4K frames and ask me
before starting it. If it stops, run the same line again. After changing the code,
write to a new folder, because --resume 1 keeps old frames.

cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 180 --end 181 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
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

**Why it works** The width of the frame is given in meters, so the subject cannot shrink into a landscape. The first pictures of this work were too wide and had to be framed again.

**The picture** Frame F180. The original also has a rim of snow at the lower right.

[Template](../templates/sandy-beach.md) · [open_sea.rs](../../examples/open_sea.rs) · [clear_water.rs](../../examples/clear_water.rs)

**Try this** Keep the water and replace the low sun with a high one over pale sand.

## Snowy coast

```text
Film “Snowy coast” as one continuous shot.
Build a Rust scene with symplect3d in a separate crate. Refer to examples/open_sea.rs
and examples/horizon_haze.rs. Write the run-up, breakers and foam yourself.
Glide 0.8 m along the shore at 1.7 m, with a 62° horizontal view. Join drifted snow,
slush, wet brown sand and small waves in one place. Give snow ripples, drifts and
foam holes a common size of about 13 cm.
Put the sun 5° high on the right, so that it rakes over the snow. Let warm clouds
outside the frame color the wet sand. Fade layered mountains into haze, cool on the
left and warm on the right.
Compare the snow with the foam: snow is cooler, foam is warmer and full of holes.
Check for repeating drifts, dark patches in the first frames and foam that jumps.
Cut in one frame to matte gray Clay at F270–449 and F690–779, with identical geometry.
Check a 640×360 preview first. Deliver a 900-frame MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.

== REBUILD WHAT THE ENGINE LACKS ==
The film was made with its own renderer. These are its methods and starting values.
Write them in your crate, comment every approximation and tune by eye.
- Camera: 1.68 m above the beach, 61.8° horizontal field of view. Travel 0.84 m while
  turning from −1.7° to +1.3°. Sun 5° high, 41° to the right.
- Water: Nonlinear shallow-water equations on 832×352 cells of 3 cm (MUSCL,
  hydrostatic reconstruction, HLL, 9 sub-steps per frame). Blend into an FFT sea from
  11.2 m offshore, with four tiles of 43.0, 31.7, 9.1 and 1.61 m so that no repeat
  shows. Run it before F000 until the sand is wet and old foam lies on it.
- Breaking and foam: Breaking strength = smoothstep(3, 9 /s, convergence) ×
  smoothstep(0.35, 1.35, slope) × smoothstep(18, 50 mm, depth). Keep separate fields
  for the roller, dense foam and lace, living about 0.4, 1 and 2.3 s. Carry two
  generations of the pattern, each 1.25 s long. Limit how fast their weights change:
  strongly curled foam still jumped within about five frames in the original.
- Common size: Build drifts, snow ripples and foam holes around one length of 0.130 m.
- Snow relief: Sum bands of noise with these wavelengths and RMS heights in mm:
  200→7.4, 100→4.2, 50→1.3, 25→0.51, 12.5→0.42, 6.25→0.28, 3.1→0.18, 1.56→0.11. Bake
  it as nested grids, finer toward the camera.
- Snow light: Blur the light arriving on the snow with a sum of Gaussians, radius in
  mm and weight: 0: 0.207, 1.6: 0.075, 5: 0.245, 16: 0.293, 50: 0.125, 160: 0.055.
  Keep red/blue at 0.79 or more in the shade, or the snow looks like blue plastic. Put
  5–30 cm of darker slush between snow and sand.
- Mountains and haze: Ridges at 5.2, 8.8, 13.5 and 21 km. L = B·exp(−τ) +
  A(azimuth)·(1 − exp(−τ)). A runs from cool (0.526, 0.624, 0.665) at −12° to warm
  (0.703, 0.610, 0.550) at +18°. In the original τ is larger at the crest than at the
  foot.
- Warm reflections: Place clouds outside the frame that only reflections see, at
  (azimuth, height) (−28°, 19°), (−11.5°, 10.8°), (17°, 17.5°) and (37°, 13°), 1.5 to
  3.8 times as bright as the sky.
- Small things: Drops of 1.4–7 mm, blowing snow grains, about 53,000 small stones. In
  Clay use albedo 0.46 for sand, 0.60 snow, 0.50 water, 0.74 foam, 0.80 drops.
- Sound: Take the envelopes of surf, wash and fizz from seven directions in the
  simulation and place them in stereo.

== SET UP (macOS, zsh) ==
Check xcode-select -p, cargo --version (1.85 or newer) and ffmpeg -version first. If
something is missing, show me the matching line below and wait. Do not install it
without asking. After installing, follow the steps the Homebrew installer prints and
open a new Terminal window.

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Then run this in an empty folder. The first cargo command must write beauty_0000.png
and clay_0000.png with "pass": true in qa.json. The rest creates your crate next to
the engine. Work in that crate from then on and do not edit the engine. Example files
are in ../symplect3d/examples.

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../snowy-coast
cp Cargo.lock ../snowy-coast/
cargo add --manifest-path ../snowy-coast/Cargo.toml --path .
cd ../snowy-coast
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== PROGRAM ==
- simulate --end N --cache DIR writes one file per frame. The same seed gives the same
  files.
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache DIR]
  --out DIR. B is not included.
- For each frame it writes beauty_NNNN.png, clay_NNNN.png and qa_NNNN.json, and last
  cut_NNNN.png, a hard link to the pass shown in the cut version. --resume 1 skips
  frames that already have a cut file.
- Implement render::Scene. Draw with try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default()).
  Beauty and Clay then share the primary hit. A lens for depth of field goes into
  RenderOptions.
- Stop with an error if QaReport::evaluate(name, frame, &pair).pass is false. Take
  vectors from symplect3d::glam.
- Schedule: TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(270,
  450), (690, 780)] }. The end of a window is not included.
- audio [--cache DIR] --out FILE.wav writes 30 s of 48 kHz stereo with
  audio::save_wav, made from the same simulation data as the picture.
- One frame rendered with RAYON_NUM_THREADS=1 and with all threads must give identical
  PNG files (compare with cmp).

== RENDER AND DELIVER ==
Run these in your crate, one at a time. Look at the pictures before you go on.
Estimate the time and disk space of the full render from a few 4K frames and ask me
before starting it. If it stops, run the same line again. After changing the code,
write to a new folder, because --resume 1 keeps old frames.

cargo run --release -- simulate --end 900 --cache out/cache
cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 530 --end 531 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 9,15,23,26 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**Why it works** The common size ties snow and water together, and the haze gives depth without more detail. The published color picture is frame F530.

[open_sea.rs](../../examples/open_sea.rs) · [horizon_haze.rs](../../examples/horizon_haze.rs)

**Try this** Keep everything and let clouds cover the sun halfway through.

## Snow and sand

```text
Film “Snow and sand” as one continuous close-up.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/clear_water.rs and examples/lens_and_light.rs.
Glide 0.7 m along the melting edge of a snow bank, 0.44 m above the sand, with a 41 mm
lens at f/6.3. Keep 0.8 to 1.6 m in focus.
Undercut the snow by 3 to 9 cm. Below it place a band of slush, then dark wet sand,
then a thin film of water that comes and goes. Use ice grains of 0.4 to 1.9 mm, and
place pebbles and dry twigs by hand.
Put the sun 7.5° high, 34° to the right. Keep glints on the snow few and small.
Inspect the thin edges at 1:1. Fix snow that looks like folded paper, stripes at the
water's edge, stair-stepped twigs and drifting snow that flashes for one frame.
Cut in one frame to matte gray Clay at F150–254, with identical geometry.
Check a 640×360 preview first. Deliver a 450-frame MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.

== REBUILD WHAT THE ENGINE LACKS ==
The film was made with its own renderer. These are its methods and starting values.
Write them in your crate, comment every approximation and tune by eye.
- Water: Nonlinear shallow-water equations on 468×322 cells of 15 mm, 10 sub-steps per
  frame, dry below 0.7 mm. Offshore waves 0.036 m high with a period of 1.55 s over
  0.28 m of water, blended in from 2.45 m. Run 9 s before F000. Lifetimes: roller 0.24
  s, dense foam 0.70 s, lace 1.9 s, stranded foam 0.80 s, wet gloss 4.2 s.
- Melting edge: Cut the snow with two series of round bites, 118 mm and 47 mm wide,
  joined by a smooth minimum of 14 mm and roughened by noise of 52, 14 and 6 mm. The
  lip is 32–89 mm high and undercut by 20–95 mm. Keep the slope of any extra
  displacement on the face below 0.3, or it folds like paper.
- Slush: A band 1.8–21 cm wide with lumps of 32, 12.5 and 5.8 mm, darker and glossier
  than snow.
- Grains: Ice grains of 0.4–1.9 mm in a 205 mm tile at 0.2 mm per texel. Sand grains
  of 0.3–1.9 mm in five kinds of color. Place 37 pebbles with radii of 4–27 mm and a
  few dry twigs by hand, partly buried, each with a contact shadow.
- Wet sand: Track water in the pores and as a film above them. Reflectance runs from
  dry (0.225, 0.180, 0.138) to soaked (0.080, 0.063, 0.051). Hide films thinner than
  0.05 mm. Draw the water level dipping 6 mm per 15 mm cell from the second dry cell
  on, so that no stripes show at the edge.
- Light: Sun 7.5° high and 34° to the right, about 1.4 times as strong as the sky
  light. Keep red/blue at 0.60 or more in the shade. Let the snow scatter light over
  several radii from 1 to 160 mm. Put glints in cells of 2–6 mm and keep them few.
- Blowing snow: Up to 7,500 grains. Average the thin veil over the distance it moves
  in one frame (5–8 cm), or it flashes for one frame.
- Lens and Clay: Gather the depth of field in linear light, before tone mapping. In
  Clay use albedo 0.40 for sand, 0.56 snow, 0.44 water, 0.66 foam, 0.50 twigs.

== SET UP (macOS, zsh) ==
Check xcode-select -p, cargo --version (1.85 or newer) and ffmpeg -version first. If
something is missing, show me the matching line below and wait. Do not install it
without asking. After installing, follow the steps the Homebrew installer prints and
open a new Terminal window.

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Then run this in an empty folder. The first cargo command must write beauty_0000.png
and clay_0000.png with "pass": true in qa.json. The rest creates your crate next to
the engine. Work in that crate from then on and do not edit the engine. Example files
are in ../symplect3d/examples.

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../snow-and-sand
cp Cargo.lock ../snow-and-sand/
cargo add --manifest-path ../snow-and-sand/Cargo.toml --path .
cd ../snow-and-sand
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== PROGRAM ==
- simulate --end N --cache DIR writes one file per frame. The same seed gives the same
  files.
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache DIR]
  --out DIR. B is not included.
- For each frame it writes beauty_NNNN.png, clay_NNNN.png and qa_NNNN.json, and last
  cut_NNNN.png, a hard link to the pass shown in the cut version. --resume 1 skips
  frames that already have a cut file.
- Implement render::Scene. Draw with try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default()).
  Beauty and Clay then share the primary hit. A lens for depth of field goes into
  RenderOptions.
- Stop with an error if QaReport::evaluate(name, frame, &pair).pass is false. Take
  vectors from symplect3d::glam.
- Schedule: TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }. The end of a window is not included.
- audio [--cache DIR] --out FILE.wav writes 15 s of 48 kHz stereo with
  audio::save_wav, made from the same simulation data as the picture.
- One frame rendered with RAYON_NUM_THREADS=1 and with all threads must give identical
  PNG files (compare with cmp).

== RENDER AND DELIVER ==
Run these in your crate, one at a time. Look at the pictures before you go on.
Estimate the time and disk space of the full render from a few 4K frames and ask me
before starting it. If it stops, run the same line again. After changing the code,
write to a new folder, because --resume 1 keeps old frames.

cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 345 --end 346 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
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

**Why it works** Three wet materials meet in one narrow band, so each makes the others easier to read. The published color picture is frame F345.

[clear_water.rs](../../examples/clear_water.rs) · [lens_and_light.rs](../../examples/lens_and_light.rs)

**Try this** Move the focus slowly from the slush to the water.

## Sunset waves

```text
Film “Sunset waves” as one continuous telephoto shot.
Build a Rust scene with symplect3d in a separate crate. Refer to examples/open_sea.rs
and examples/open_water.rs. Write the breaking crests, foam and spray yourself.
Skim 0.55 to 0.95 m above rolling waves with a 100 mm lens. Put the sun 7° high and
off to one side, so that its path crosses the crests at an angle.
Let sunlight pass through thin crests, from gold through copper to indigo, never green.
Keep the troughs a cold dark blue. Light the spray from behind.
Compute the glitter from the range of slopes inside each pixel, not from random dots.
Inspect bright crests at 1:1. Fix stair-stepped edges, honeycomb foam, cyan bands and a
sun that looks like a sticker. Check that no wave reaches the lens.
Cut in one frame to matte gray Clay at F150–254, with identical geometry.
Check a 640×360 preview first. Deliver a 450-frame MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.

== REBUILD WHAT THE ENGINE LACKS ==
The film was made with its own renderer. These are its methods and starting values.
Write them in your crate, comment every approximation and tune by eye.
- No simulation: Make the whole sea a pure function of time, so that any frame can be
  drawn alone. No cache is needed.
- Sea: An FFT wind sea (peak period 1.9 s, water 1.25 m deep) carries a swell of long
  crests: speed 3.08 m/s, period 2.0 s, height 0.60 m. Every crest has its own size,
  break line, direction of peel and peak position, chosen so that good shapes stand at
  the cuts at 5.0 and 8.5 s. Join these cues along the crest with a quadratic spline.
- Wave profile: Blend a round profile (like sech²) into a cusp as the wave steepens.
  Shorten the front from 1.20 to 0.62 m and the back from 1.30 to 1.10 m, then lean
  the crest forward. Use a parametric surface, not a height field, so that the lip can
  overhang. The lip is 4.5 cm thick, droops and lands in a roll of foam.
- Drawing: Turn the sea into a displaced mesh, finer toward the camera, with 4 depth
  samples per pixel. Average the samples of a crest edge weighted by displayed
  brightness, or bright edges look like stairs.
- Light through crests: Measure the thickness of water from the surface toward the sun
  and apply an extinction of (9.4, 11.3, 15.6) per meter, which gives gold and copper.
  Sky light passing through uses (5.2, 2.7, 2.2) per meter; keep it weak, or the
  crests turn green. Deep water is (0.0085, 0.020, 0.037).
- Glitter: Put the variance of the slopes a pixel cannot resolve into a GGX roughness.
  Vary its strength with two drifting grids offset like bricks and blended smoothly,
  so that no single dots switch on and off.
- Foam and spray: Lace at two scales with bubble radii of 0.9–6.8 mm. Recompute drops
  for each frame from the launches of the last 44 frames, using the closed form of
  their paths: 45 mm cells along the crest, 15 drops per cell and frame, up to
  190,000. Exposure 1/4000 s. Add mist in 8 depth layers up to 2.6 m high, lit from
  behind.
- Background: Sun 7.2° high, 10.5° off to one side. Four rows of mountains in haze and
  Perlin–Worley clouds.
- Cost of the original: 2.2 s per 4K frame in its own renderer on 8 Linux cores.

== SET UP (macOS, zsh) ==
Check xcode-select -p, cargo --version (1.85 or newer) and ffmpeg -version first. If
something is missing, show me the matching line below and wait. Do not install it
without asking. After installing, follow the steps the Homebrew installer prints and
open a new Terminal window.

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Then run this in an empty folder. The first cargo command must write beauty_0000.png
and clay_0000.png with "pass": true in qa.json. The rest creates your crate next to
the engine. Work in that crate from then on and do not edit the engine. Example files
are in ../symplect3d/examples.

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../sunset-waves
cp Cargo.lock ../sunset-waves/
cargo add --manifest-path ../sunset-waves/Cargo.toml --path .
cd ../sunset-waves
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== PROGRAM ==
- render --start A --end B --width W --height H --samples S [--resume 1] --out DIR. B
  is not included.
- For each frame it writes beauty_NNNN.png, clay_NNNN.png and qa_NNNN.json, and last
  cut_NNNN.png, a hard link to the pass shown in the cut version. --resume 1 skips
  frames that already have a cut file.
- Implement render::Scene. Draw with try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default()).
  Beauty and Clay then share the primary hit. A lens for depth of field goes into
  RenderOptions.
- Stop with an error if QaReport::evaluate(name, frame, &pair).pass is false. Take
  vectors from symplect3d::glam.
- Schedule: TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }. The end of a window is not included.
- audio --out FILE.wav writes 15 s of 48 kHz stereo with audio::save_wav, made from
  the same functions of time as the picture.
- One frame rendered with RAYON_NUM_THREADS=1 and with all threads must give identical
  PNG files (compare with cmp).

== RENDER AND DELIVER ==
Run these in your crate, one at a time. Look at the pictures before you go on.
Estimate the time and disk space of the full render from a few 4K frames and ask me
before starting it. If it stops, run the same line again. After changing the code,
write to a new folder, because --resume 1 keeps old frames.

cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 386 --end 387 --width 3840 --height 2160 --samples 8 --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --out out/full
cargo run --release -- audio --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**Why it works** The long lens stacks the crests, and the contrast of warm light and cold shade shows their shape. Motion blur was tried and left out, because it softened the glitter.

[open_sea.rs](../../examples/open_sea.rs) · [open_water.rs](../../examples/open_water.rs)

**Try this** Lower the sun to 3° and compare how far the light reaches into the crests.

## Pole and sunset clouds

```text
Film “Pole and sunset clouds” as one continuous orbit.
Build a Rust scene with symplect3d in a separate crate. Refer to
examples/ground_cloud.rs and examples/twisted_rope.rs.
Look up at a weathered Japanese concrete power pole from 3.7 m above the ground and
about 8 m away. Orbit it slowly, 220° in 30 seconds. Show no buildings and no text.
Model bands, bolts, crossarms, ribbed insulators, a transformer and hanging cables.
Pin every wire to its fitting and let the gusts that sway it also drive the sound.
Move volumetric clouds with the wind and let their shape change.
Put the sun 11.5° high. Light one side warm orange and let the other fall into cool
violet shade. Add rain streaks, rust below the bands and dirt in the grooves.
Inspect thin wires at 1:1 over consecutive frames. Fix broken lines, floating parts,
vertical beams in the clouds and a pole that turns into a flat silhouette.
Cut in one frame to matte gray Clay at F240–389 and F630–749, clouds included.
Check a 640×360 preview first. Deliver a 900-frame MP4 at 3840×2160, 30 fps.
Include matching Beauty and Clay PNGs for key moments, the commands, approximations
and any checks you could not run.

== REBUILD WHAT THE ENGINE LACKS ==
The film was made with its own renderer. These are its methods and starting values.
Write them in your crate, comment every approximation and tune by eye.
- No simulation: Clouds, wires, gusts and camera are pure functions of time, so any
  frame can be drawn alone. No cache is needed.
- Camera: Orbit at a radius of 7.78 ± 0.44 m from azimuth −60° to +159° with a 1.7°
  sine added. Eye at 3.65 ± 0.45 m, vertical field of view 45.8°. Sun 11.5° high at
  azimuth −18°.
- Cloud shape: A grid of 384×80×384 voxels of 24 m, aligned with the sun. Fill it with
  ellipsoid puffs in three rings: 15 at 2.2 km, 24 at 3.1 km, 31 at 4.2 km. Each has 6
  lobes with 8 smaller puffs, joined by a smooth maximum. Warp them with curl noise of
  36 and 130 m. While marching, erode with noise of 41, 17 and 8 m amplitude that
  moves with the wind and slowly changes.
- Cloud light: Store the optical depth toward the sun in the grid. Phase function:
  0.81 of Henyey–Greenstein g = 0.69 and 0.19 of g = −0.32. Add approximate multiple
  scattering, a powder term and occlusion of the sky. Blur the sky occlusion by ±12
  voxels sideways, or vertical beams appear. March in steps of 6–13 m. In Clay use the
  first hit, with 70% of its normal from a 48 m wide shape and 30% from the detail.
- Wires: Poles stand 36 m apart. Solve each catenary for its sag with three Newton
  steps: ground wire 0.53 m, high voltage 0.65, low voltage 0.89, telephone 1.24,
  service drop 1.59. Swing it about the line between its anchors by an angle that
  follows the gust with a lag of 0.16–0.52 s, and add standing waves that vanish at
  the anchors. Natural frequencies are 0.56, 0.46, 0.42, 0.32 and 0.62 Hz. Draw 112
  segments per wire and widen those thinner than a pixel while lowering their
  coverage.
- Wind: A steady wind plus nine Gaussian gusts centered at −0.25, 2.7, 5.4, 8.05,
  12.6, 16.9, 20.95, 25.1 and 28.6 s. Wires, clouds and sound all read it.
- Pole and wear: Build every fitting as geometry in a BVH: bands, bolts, crossarms,
  ribbed insulators, a transformer with 24 fins and 16 lid bolts. Start rust and rain
  streaks at the positions of the fasteners and let them run down. Put grime in the
  grooves of the insulators. Add a warm wrap of light at the edge of the shaded side,
  so that the pole does not become a flat silhouette.
- Quality and cost: 16 samples per pixel. The original took 3.3–4.8 s per 4K frame in
  its own renderer on 8 Linux cores.

== SET UP (macOS, zsh) ==
Check xcode-select -p, cargo --version (1.85 or newer) and ffmpeg -version first. If
something is missing, show me the matching line below and wait. Do not install it
without asking. After installing, follow the steps the Homebrew installer prints and
open a new Terminal window.

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

Then run this in an empty folder. The first cargo command must write beauty_0000.png
and clay_0000.png with "pass": true in qa.json. The rest creates your crate next to
the engine. Work in that crate from then on and do not edit the engine. Example files
are in ../symplect3d/examples.

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../pole-and-clouds
cp Cargo.lock ../pole-and-clouds/
cargo add --manifest-path ../pole-and-clouds/Cargo.toml --path .
cd ../pole-and-clouds
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== PROGRAM ==
- render --start A --end B --width W --height H --samples S [--resume 1] --out DIR. B
  is not included.
- For each frame it writes beauty_NNNN.png, clay_NNNN.png and qa_NNNN.json, and last
  cut_NNNN.png, a hard link to the pass shown in the cut version. --resume 1 skips
  frames that already have a cut file.
- Implement render::Scene. Draw with try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default()).
  Beauty and Clay then share the primary hit. A lens for depth of field goes into
  RenderOptions.
- Stop with an error if QaReport::evaluate(name, frame, &pair).pass is false. Take
  vectors from symplect3d::glam.
- Schedule: TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(240,
  390), (630, 750)] }. The end of a window is not included.
- audio --out FILE.wav writes 30 s of 48 kHz stereo with audio::save_wav, made from
  the same functions of time as the picture.
- One frame rendered with RAYON_NUM_THREADS=1 and with all threads must give identical
  PNG files (compare with cmp).

== RENDER AND DELIVER ==
Run these in your crate, one at a time. Look at the pictures before you go on.
Estimate the time and disk space of the full render from a few 4K frames and ask me
before starting it. If it stops, run the same line again. After changing the code,
write to a new folder, because --resume 1 keeps old frames.

cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 480 --end 481 --width 3840 --height 2160 --samples 16 --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 16 --resume 1 --out out/full
cargo run --release -- audio --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 8,13,21,25 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**Why it works** The first version had flat daylight, clean materials and a camera that was too fast. The owner asked for evening sun, more wear and half the speed. The published color picture is frame F480 of that second version.

[ground_cloud.rs](../../examples/ground_cloud.rs) · [twisted_rope.rs](../../examples/twisted_rope.rs)

**Try this** Keep the orbit and compare a sun height of 5° with 20°.
