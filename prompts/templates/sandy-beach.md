# Template: Waves on a sandy beach

[日本語](sandy-beach.ja.md) | [All prompts](../README.md) | [The works this is based on](../owner-works/README.md#surf-edge) | [Setup on macOS](../setup-macos.md)

This template was written afterwards, from the requests, reports and corrections behind the owner's films "Snowy coast", "Snow and sand" and "Surf edge". It is not the request that was actually used (see [the excerpts](../originals/winter-shore.md)). Those films were made with a dedicated renderer, not with symplect3d, so the same request will not give the same picture. For a smaller first project, use the [shoreline close-up](shoreline.md). Copy everything below the line to your agent and edit it as you like.

---

## Goal

A low close-up of the edge of the surf on a sandy beach. A small wave curls and breaks, a clear sheet of water runs up over sand and pebbles, stops, and drains back through lacy foam. The sand it leaves is dark and mirrors a warm sky. 15 seconds, 450 frames, 30 fps, 3840×2160, with sound. No people, text or logos.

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
cargo new ../sandy-beach-work
cp Cargo.lock ../sandy-beach-work/
cargo add --manifest-path ../sandy-beach-work/Cargo.toml --path .
cd ../sandy-beach-work
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore
```

Write your code in this new crate. Do not edit the engine's tracked files. Read `../symplect3d/docs/guide.md` and the source of the modules below before you write code.

## Scale and camera

- The camera is 0.50 m above the sand with a 67 mm equivalent lens. It looks obliquely along the edge of the water and slides about 0.4 m in 15 seconds, without shaking.
- The frame is about 0.6 m wide at the bottom and 1.7 m wide at the breaking wave. The horizon is outside the picture. If sky and several lines of waves fill the frame, the camera is too far away.
- Waves are small: significant height 0.36 m offshore, period about 2.7 s. Gravity is 9.81 m/s² and playback is real speed.
- Sand grains are about 0.2 mm, coarser ones 1 mm, pebbles 5–40 mm, drops 0.6–4.6 mm, foam bubbles 0.6–6.6 mm in radius.
- The sun is 5° above the horizon behind the waves, to one side. Most light comes from a cool sky. The direct sun is only about a quarter of it.

## What the engine gives you

- `render::Scene` and `render::SceneFrame` for your scene, and `render::try_render_with` to draw Beauty and Clay from the same primary hits. Build `render::TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150, 255)] }` yourself. The end of a window is exclusive. The command line only has a fixed 30-second schedule.
- `sea::Sea` for waves offshore, which can drive the edge of your own solver. It neither breaks nor runs up a beach.
- `heightmap::HeightMap` for the beach, and `material::wet_sand_material(p, wetness)` as a first sand.
- `refraction::ClearMedium::WATER` for refraction and absorption, and `caustics::caustics` for light on a floor that is smooth at the size of a cell.
- `sampling::fbm2_filtered` and `sampling::RayCone::footprint` for grain that does not shimmer. `medium::DensityGrid` for mist.
- `camera::Lens::from_f_stop(focal_mm, f_number).focused_at(depth)`, `RenderOptions::lens`, `shutter`, `denoise` and `adaptive`.
- `audio::save_wav` for your own stereo samples at 48 kHz.

## What you must build yourself

symplect3d has no breaking waves, run-up, spray or sea foam. Check this against the current source first. Comment every approximation and list it in the report.

- **Run-up and backwash.** A 2D shallow-water solver with cells of about 2 cm that handles dry ground and keeps the depth positive. Drive it with the waves offshore and run it for about 14 s before F000, so that the first frame already has wet sand and old foam.
- **The curl.** A height field cannot lean over. Add a separate sheet of water that leaves the crest on ballistic paths and closes onto the water in front.
- **Drops.** Launch them from the breaking crest and the front of the water, with gravity and drag.
- **Foam.** Carry it with the flow, and give the dense white roller, the thick foam and the thin lace their own lifetimes. The snowy coast used 0.4 s, 1 s and 2.3 s.
- **Wet sand.** Keep the water level inside the sand as well as on top. Sand mirrors the sky only while water stands above the grains. It then turns matte but stays dark, and brightens slowly.

## How to rebuild it

The film was made with its own renderer. These are its methods and starting values. Write them in your crate, comment every approximation and tune by eye.

- **Run-up.** Nonlinear shallow-water equations on 1040×512 cells of 2 cm. MUSCL reconstruction, hydrostatic reconstruction at the bed, HLL fluxes, SSP-RK2, 14 sub-steps per frame. Treat depths under 1.5 mm as dry. Beach slope about 0.118, with a steeper step 0.45–1.55 m seaward of the waterline and a shallow runnel behind a low bar. The shore runs 40° to the view axis.
- **Offshore sea.** JONSWAP spectrum with γ 3.3, significant height 0.36 m, peak period 2.65 s. Blend the solver into this sea in a relaxation zone that starts 8.3 m offshore. Run 14 s before F000 and save checkpoints.
- **Breaking.** Breaking strength = smoothstep(2.6, 8 /s, convergence) × smoothstep(0.16, 0.85, slope) × smoothstep(8, 30 mm, depth), sampled three times per frame. It feeds fields with their own lifetimes: roller 0.38 s, dense foam 0.95 s, lace 2.3 s (×0.65 in a thin film), trapped air 1.25 s, stranded foam 0.9 s, wet gloss 3.2 s.
- **Curl.** In every column of the grid find steps higher than 4.5 cm and steeper than 0.7. Link neighbors that differ by less than 7.5 cm into crest lines of at least 14 columns and smooth them along the crest. Throw a sheet from each at 0.9 m/s relative to the wave: it falls by 9.81/(2·0.9²)·x². Tear its edge with noise, give it a 5.5 mm rounded rim and drop every piece that is not joined to the crest. Fade it out before the edge of the search area.
- **Drops.** Diameters d = 0.6 mm · u^(−1/2.3) for a random u, at most 4.6 mm, launched from the lip, its landing line and the front of the bore. Gravity, Schiller–Naumann drag and a logarithmic wind profile. Exposure 1/2000 s.
- **Foam pattern.** Carry two generations of pattern coordinates with a current averaged over about 18 cm. Each lasts 1.6 s, half a period apart, with zero weight when it restarts. Make the holes by thresholding a Voronoi edge distance (F2−F1) mixed with noise, normalized to a unit normal distribution, at probit(1−coverage). Cells are about 13 cm.
- **Bubbles.** Four crowds with spacings of 16, 7.4, 3.7 and 2.0 mm and radii of 3.2–6.6, 1.7–3.4, 1.0–1.9 and 0.6–1.1 mm. Each is a dome 0.88 of its radius high. List bubbles larger than 4 pixels once per frame as whole objects in 16-pixel tiles, so that a cell border never cuts one. Fade white foam and its bubbles by the same factor, and stop drawing them where the pattern is stretched.
- **Water and sand.** Absorption (1.01, 1.31, 3.64) per meter. Foam (0.93, 0.865, 0.775), wet sand (0.186, 0.126, 0.088). Remove 62% of the polarized reflection. Sand grains come from a 160 mm tile of 1,024² texels, read with mipmaps. Widen the filter of the bed sideways where refraction magnifies it.
- **Finding the surface.** Keep the film plane vertical, so that each image column lies in one vertical plane. Walk that plane from front to back in steps of about 0.6 pixels and accumulate exact coverage. Start before the nearest water. Any other exact method is fine, such as a triangle mesh with a BVH.
- **Fixes learned from checks.** Distant water showed gold rings and dots like stitches: tilt ripples by an angle on steep faces, average their slope over the footprint and move the rest into roughness. The water's edge showed stripes: let the surface dip smoothly into the sand. Drained sand showed gray patches: fade white and bubbles together.
- **Sound.** Take the level of the break, the wash and the fizz from the breaking strength, front speed and popping bubbles. A bubble of radius R meters rings at 3.26/R Hz.
- **Cost of the original.** 4.15 s per 4K frame in its own renderer on 8 Linux cores.

## Look and motion

- **Sand.** Show grains of different color, low ripples, and a few pebbles placed by hand in uneven groups, half buried, with contact shadows. Grains and pebbles stay put while water passes over them.
- **Water's edge.** Let it advance in uneven lobes with a thin rounded rim. It must meet the sand smoothly, without a straight line, steps or a dark outline.
- **Clear water.** Sand and pebbles bend and shimmer below the surface. Keep caustics subtle.
- **Foam.** White where the wave has just broken. Then holes open and the lace drifts, stretches a little and disappears. Draw single bubbles near the camera.
- **Mirror.** The wet sand reflects a warm, low sky. Warm clouds outside the frame are a good source. Keep the shade side cool.
- **Highlights.** Hold the glitter just below clipping. Combine the slopes smaller than a pixel into roughness.
- **Clay.** Opaque neutral gray, equal in R, G and B, for sand, pebbles, water, foam and every drop. Use slightly different grays so that the foam and drops remain visible.
- **Sound.** Derive the break, the wash and the hiss of bubbles from the simulation data. Small bubbles ring higher: about 3.26 / radius in meters gives the frequency in Hz. Check the peak level.

## Variations

- **Winter:** put a bank of snow on the upper side with a melting, undercut edge and a band of slush. Give snow, drifts and foam holes a similar size, about 13 cm in the wide view, so that they look like one place.
- **Summer:** raise the sun to 35–50°, use pale sand and stronger caustics, and drop the warm sky. This was not tried in the original films.
- **Wide:** raise the camera to 1.7 m, use about 62° of horizontal view, and add layered mountains that fade into haze.

## Problems the original ran into

Look for these on purpose.

1. **The first pictures were too wide.** The subject was small and looked like a landscape. Fix the width of the frame in meters first.
2. **Bubbles looked like icicles or sugar cubes.** The texture had been stretched too far, or a bubble was cut by a cell. Restart the texture in two alternating generations, and decide for each whole bubble whether it exists.
3. **Drained sand showed gray patches like paper**, and foam left a milky smear. Let the white fade together with its bubbles.
4. **The curl vanished in one frame.** Give the sheet a life from start to finish and let it thin out.
5. **The water sheet tore into islands or showed hair-like vertical lines.** Do not stretch the texture of the bed along steep water, and drop fragments that are not joined to the crest.
6. **The edge of the water had stripes like a bar code.** Let the surface dip smoothly into the sand instead of switching between wet and dry cells.
7. **Gold rings and stitch-like dots appeared on distant water** from added ripples. Average the slopes over the footprint and raise the roughness.
8. **Strongly curled foam switched to another pattern within about five frames.** This remained in the snowy coast film. The suspected cause is that the blend moved to the new generation of the texture too fast. Limit how fast the weights may change.

## How to work

1. Draw one frame at maximum run-up and one with the wave breaking, in Beauty and Clay. Fix sand, water and foam there first.
2. Check the motion at 640×360 and the material quality with 4K stills.
3. Open the images. Write down what each one looks like and what is missing for realism, then fix it.
4. **Stop after at most 8 such rounds, or earlier when you no longer see improvement, and report.**
5. Look at 1:1 at both sides of each cut, at the curl, at the edge of the water, on drained sand, along every edge of the frame, and at runs of consecutive frames.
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

## Acceptance criteria

- Clay and Beauty share the primary hit: `QaReport::evaluate` reports `geometry_parity_mismatch_px == 0` and `clay_max_chroma_diff == 0`. The bed is seen only through refraction, so also confirm that both passes read the same cached sand, water, foam and drops.
- The cuts fall exactly between F149 and F150 and between F254 and F255. No blend, wipe or pause.
- One frame rendered with `RAYON_NUM_THREADS=1` and with more threads gives identical PNG bytes. A second run of the simulation with the same seed gives the same cache.
- No edge of the solver's grid is visible in any frame.
- No flicker, jumps, sliding grains or floating pebbles in consecutive frames.
- No large clipped areas. `beauty_clipped_white_pct` counts pixels with all channels at 250 or more.
- Deliver the film with cuts, a Beauty-only version, matching Beauty and Clay stills, and a report. The report lists what was built, what was approximated, render time per frame, samples, and everything that is unfinished or unverified.
