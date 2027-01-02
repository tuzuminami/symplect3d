English | [日本語](guide.ja.md) | [简体中文](guide.zh-CN.md) | [Back to the introduction](../README.md)

# symplect3d guide (v0.6.1)

> **symplect3d** is a CUDA-independent Rust library and CLI for procedural 3D scenes, paired Beauty and Clay renders, and synthesized natural ambience.

The details behind the [introduction](../README.md): measured environments, every command, the math with the lines that compute it, the architecture and its invariants, and the workflow with AI agents.

## Contents

- [1. Overview & Philosophy](#1-overview--philosophy)
- [2. Prerequisites & Verified Environments](#2-prerequisites--verified-environments)
  <br>[Measured on macOS · 2027-01-02 JST](#measured-on-macos--2027-01-02-jst) · [Linux and Windows](#linux-and-windows) · [Smoke renders · 640×360](#smoke-renders--640360)
- [3. Installation & Quick Start](#3-installation--quick-start)
  <br>[Build and inspect the scenes](#build-and-inspect-the-scenes) · [Draw one picture in seven stages](#draw-one-picture-in-seven-stages) · [Render both scenes and export QA JSON](#render-both-scenes-and-export-qa-json) · [Check both pairs with OpenCV](#check-both-pairs-with-opencv) · [Benchmark and check reproducibility](#benchmark-and-check-reproducibility) · [Preview a one-frame cut](#preview-a-one-frame-cut) · [Simulate cloth](#simulate-cloth) · [Bake a collision and draw any step](#bake-a-collision-and-draw-any-step) · [Swing threads in the wind](#swing-threads-in-the-wind) · [Shade skin](#shade-skin) · [Add secondary motion to adult avatars](#add-secondary-motion-to-adult-avatars) · [Pour liquids down skin](#pour-liquids-down-skin) · [Blow leaves through a typhoon](#blow-leaves-through-a-typhoon) · [Simulate a shishi-odoshi and hear the knocks](#simulate-a-shishi-odoshi-and-hear-the-knocks) · [Draw water to the horizon](#draw-water-to-the-horizon) · [Look into clear water](#look-into-clear-water) · [Break a wave into a rock pool](#break-a-wave-into-a-rock-pool) · [Lay a cloud on the ground](#lay-a-cloud-on-the-ground) · [Send a powder cloud down a slope](#send-a-powder-cloud-down-a-slope) · [Roll rocks down a slope](#roll-rocks-down-a-slope) · [Blur what moves](#blur-what-moves) · [Haze the horizon](#haze-the-horizon) · [Place tens of thousands of rocks](#place-tens-of-thousands-of-rocks) · [Draw a draped sheet smoothly](#draw-a-draped-sheet-smoothly) · [Dress a mannequin](#dress-a-mannequin) · [Slide lather down a wall](#slide-lather-down-a-wall) · [Follow the motion between two frames](#follow-the-motion-between-two-frames) · [Simulate water balloons](#simulate-water-balloons) · [Let a slug crawl](#let-a-slug-crawl) · [Let liquid drip and pull threads](#let-liquid-drip-and-pull-threads) · [Twist a rope](#twist-a-rope) · [Let autumn leaves fall](#let-autumn-leaves-fall) · [Look through a lens](#look-through-a-lens) · [Render from saved states](#render-from-saved-states) · [Cut and round the edges of a solid](#cut-and-round-the-edges-of-a-solid) · [Run a kernel on the GPU](#run-a-kernel-on-the-gpu) · [Synthesize natural ambience and encode a preview](#synthesize-natural-ambience-and-encode-a-preview) · [CLI reference](#cli-reference) · [Scene files](#scene-files) · [Rust library usage](#rust-library-usage) · [Regions, layers and saved states](#regions-layers-and-saved-states)
- [4. The Math and Where It Lives in the Code](#4-the-math-and-where-it-lives-in-the-code)
  <br>[4.1 Seven stages of one picture](#41-seven-stages-of-one-picture) · [4.2 Distance fields and sphere tracing](#42-distance-fields-and-sphere-tracing) · [4.3 Smooth union](#43-smooth-union) · [4.4 Soft shadows](#44-soft-shadows) · [4.5 Noise and clouds](#45-noise-and-clouds) · [4.6 Waves](#46-waves) · [4.7 The integrator and the name](#47-the-integrator-and-the-name) · [4.8 Cloth and threads](#48-cloth-and-threads) · [4.9 Light under the skin](#49-light-under-the-skin) · [4.10 Shishi-odoshi](#410-shishi-odoshi) · [4.11 Tone curve](#411-tone-curve) · [4.12 Dither](#412-dither) · [4.13 Light through water](#413-light-through-water) · [4.14 Waves of the sea](#414-waves-of-the-sea) · [4.15 Light in smoke](#415-light-in-smoke) · [4.16 Air that keeps its volume](#416-air-that-keeps-its-volume) · [4.17 Rocks in contact](#417-rocks-in-contact) · [4.18 Motion blur](#418-motion-blur) · [4.19 Finding the first triangle](#419-finding-the-first-triangle) · [4.20 Colors of a soap film](#420-colors-of-a-soap-film) · [4.21 Motion on the screen](#421-motion-on-the-screen)
- [5. Architecture & Core Invariants (AI Agent Contract)](#5-architecture--core-invariants-ai-agent-contract)
  <br>[Coupling water, motion and sound](#coupling-water-motion-and-sound) · [Module Map](#module-map) · [Core invariants](#core-invariants)
- [6. AI Workflow & Orchestration Tips](#6-ai-workflow--orchestration-tips)
  <br>[6.1 Hierarchical multi-agent orchestration](#61-hierarchical-multi-agent-orchestration) · [6.2 Visual review with OpenCV](#62-visual-review-with-opencv) · [6.3 Milestone QA and iteration](#63-milestone-qa-and-iteration) · [6.4 Textures and external assets](#64-textures-and-external-assets)
- [7. Roadmap](#7-roadmap)
- [Credits and acknowledgements](#credits-and-acknowledgements)
- [Contributing](#contributing)
- [License](#license)

## 1. Overview & Philosophy

The design takes inspiration from **NVIDIA Warp**. Combine fields, signed distance functions (SDFs) and particle kernels in Rust. The CPU backend uses Rayon and structure-of-arrays (`Vec3SoA`) storage. It requires no GPU, CUDA, external meshes, photo textures, footage or sound samples.

Each primary ray yields one shared hit or miss per sample. Both passes use that result, so their geometry agrees at **0 px**. Clay is encoded from one luminance value, which guarantees **R == G == B**. The CLI and JSON checks support both human review and automated AI workflows.

The whole path of a frame:

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/pipeline-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/pipeline-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/pipeline-dark.svg">
  <img src="images/plates/pipeline-light.svg" width="100%" alt="Flow from Scene to Fields to One hit, which splits into Beauty and Clay, joins again at QA and ends as Film. Each stop names its source file.">
</picture></p>

## 2. Prerequisites & Verified Environments

Rust and Cargo **1.85+** (Edition 2021) build the library and CLI. Optional tools include Python **3.10+** with OpenCV and NumPy for diagnostics, plus FFmpeg with libx264 and libx265, and FFprobe, for video.

### Measured on macOS · 2027-01-02 JST

All numbers in this chapter come from one Mac. The test counts and tool versions are those of v0.6.1. The audio timings were measured with the code of v0.4.0 and the smoke-render timings for v0.3.0 and v0.2.0, and neither was measured again. The load average was about 4 when the audio was timed.

| Item | Measured on this Mac |
| --- | --- |
| OS / Kernel | macOS 27.2.1 · `Darwin 27.2.0 arm64` |
| CPU / GPU / RAM | Apple M3 Pro · 5 performance + 6 efficiency cores · 14-core GPU · 18 GB RAM |
| Rust / Cargo | `1.101.0` · Clippy, rustdoc and the tests also pass on `1.85.0` |
| Python / OpenCV / NumPy | `Python 3.10.11` / `OpenCV 5.1.0` / `NumPy 2.2.6` |
| `cargo test --locked` | **1251 passed, 0 failed**, 11 ignored · 344 library + 61 command line + 748 integration + 19 examples + 79 documentation · 0 compiler warnings |
| `cargo test --locked --features adult-motion` | **1259 passed, 0 failed**, 11 ignored |
| `SYMPLECT3D_REQUIRE_GPU=1 cargo test --locked --features wgpu` | **1295 passed, 0 failed**, 11 ignored · includes the 13 tests of `tests/gpu.rs` and the 6 of `tests/gpu_render.rs` on the Apple M3 Pro through Metal |
| `cargo fmt` / `cargo clippy` / `cargo doc` | **PASS** · `-D warnings` · Clippy also with `--features wgpu`, `--features adult-motion` and `--all-features`; rustdoc also with `--features wgpu` and `--all-features` |
| `python3 -m unittest scripts/test_qa_diagnostics.py scripts/test_bench.py scripts/test_release_check.py scripts/test_pgo.py scripts/test_farm.py scripts/test_review_sheet.py scripts/test_sound_sheet.py scripts/test_provenance.py scripts/test_compare_artifacts.py scripts/test_check_gpu_env.py scripts/test_check_gpu_ci.py` | **274 passed, 0 failed** |
| `python3 scripts/check_provenance.py --check` | **PASS** · also `--check-deps` |
| Wind audio · `sunset_pole_clouds` · 3.00 s | `9.7 ms` (median of 9 runs) · 48 kHz / 24-bit / stereo PCM WAV · RMS `-17.00 dBFS` · Peak `-4.02 dBFS` |
| Wind audio · `snow_shore_macro` · 3.00 s | `7.9 ms` (median of 9 runs) · RMS `-17.27 dBFS` · Peak `-3.00 dBFS` |

Both WAV files have the same bytes as those of v0.3.0.

### Linux and Windows

The measurements were not repeated on Linux for this version. GitHub Actions runs the checks of [`.github/workflows`](../.github/workflows) on every pull request: formatting, tests, documentation and Clippy on Linux x86-64 with Rust 1.85.0 and stable, the tests on Windows, and the Python tests on Linux. The default tests and the Python tests of the modeling benchmark run on macOS on `main` after merges and once a day. Those runners have no GPU. One Linux job runs the GPU kernels and renders with Mesa's lavapipe, which computes on the processor; [what it shows and what it does not](gpu-verification.md#what-ci-checks-with-lavapipe). Linux ARM64 and Intel Macs remain untested.

On any platform, `cargo test --lib portable` checks that sines, exponentials and powers return the bits of the reference values.

### Smoke renders · 640×360

The settings are `--pass both --frame 0 --frames 1 --fps 30 --samples 1`. The timings were measured for v0.3.0: `scripts/bench.py` alternated that build with v0.2.0, 11 runs for each number of Rayon threads, and the table gives medians as render time / CPU time in ms. Render time covers ray tracing, shading and geometry hashing. CPU time sums work across all threads for the entire process, including QA and PNG output.

| Scene and threads | v0.2.0 | v0.3.0 |
| --- | --- | --- |
| `sunset_pole_clouds` · 1 | 103.6 / 108.6 | 47.6 / 52.6 |
| `sunset_pole_clouds` · 2 | 53.7 / 111.8 | 25.3 / 55.6 |
| `sunset_pole_clouds` · 4 | 29.5 / 121.4 | 13.7 / 59.6 |
| `snow_shore_macro` · 1 | 231.2 / 237.0 | 111.2 / 117.2 |
| `snow_shore_macro` · 2 | 142.4 / 252.8 | 59.8 / 124.4 |
| `snow_shore_macro` · 4 | 66.5 / 265.6 | 34.2 / 139.7 |

v0.4.0 writes the same reference pictures and QA reports as v0.3.0, byte for byte, in the release check of 2026-12-30. In these runs, v0.3.0 takes 47 to 52% less CPU time than v0.2.0. The pictures of the two versions differ on purpose: v0.3.0 draws the highlight of the sun with GGX, gives metals no diffuse light from the sky and the ground, and keeps soft shadows from jumping over thin parts ([#91](https://github.com/tuzuminami/symplect3d/issues/91), [#95](https://github.com/tuzuminami/symplect3d/issues/95)). At 640×360, frame 0, 2.2% of the Beauty pixels of the pole scene and 9.6% of those of the shore differ by more than 2 of 255 levels. The Clay PNG of the shore is byte-identical to that of v0.2.0, that of the pole scene differs in 0.003% of its pixels by 1 level, and both `geometry_hash` values are unchanged.

| Metric at 2 threads | `sunset_pole_clouds` | `snow_shore_macro` |
| --- | --- | --- |
| `total_pixels` | `230,400` | `230,400` |
| `geometry_parity_mismatch_px` | `0 px` | `0 px` |
| `clay_max_chroma_diff` | `0` | `0` |
| `clay_non_neutral_px` | `0` | `0` |
| `clay_pct_neutral` | `100.0%` | `100.0%` |
| `clay_edge_overlap_ratio` | `0.9660` | `0.8249` |
| `sobel_gradient_correlation` | `0.913211` | `0.547504` |
| `beauty_mean_luma` | `202.024` | `173.103` |
| `clay_mean_luma` | `124.997` | `137.001` |
| `beauty_clipped_white_pct` | `0.0000%` | `0.8494%` |
| `geometry_hash` | `d3ae9c45d33a497d` | `a1bea83164558379` |
| `engine_matches_images` | `true` | `true` |
| Rust + OpenCV | **PASS** | **PASS** |

## 3. Installation & Quick Start

To choose between the engine alone, the opt-in `wgpu` and `adult-motion` features and external CC0 assets, and to check the licenses on your machine, see [Engine-Only vs. With Opt-in Models / External CC0 Assets](../README.md#engine-only-vs-with-opt-in-models--external-cc0-assets) in the README.

Several sections below quote timings and load averages from the shared Linux virtual machine that was used for v0.1.2 (Debian 13, Linux 6.12, x86-64, Intel Xeon, 8 vCPUs, 15 GiB RAM, no hardware GPU). They say so where they do, and they were not measured again since. Section 2 and the numbers that name the Apple M3 Pro come from the Mac.

### Build and inspect the scenes

```bash
git clone https://github.com/tuzuminami/symplect3d.git
cd symplect3d
export RAYON_NUM_THREADS=2
CARGO_BUILD_JOBS=2 cargo test
CARGO_BUILD_JOBS=2 cargo build --release
./target/release/symplect3d info
./target/release/symplect3d list-scenes
```

### Draw one picture in seven stages

This draws a ring of stone in water, from its distance field to the finished picture, and prints the QA report. It needs nothing but Rust. The arguments are width, height, samples per pixel and output directory.

```bash
cargo run --release --example render_stages -- 1280 720 4 out/render_stages
```

The values above are the defaults. The files are `1_distance.png` to `7_beauty.png`. [Section 4.1](#41-seven-stages-of-one-picture) explains each one.

### Render both scenes and export QA JSON

```bash
RAYON_NUM_THREADS=2 ./target/release/symplect3d render \
  --scene sunset_pole_clouds --pass both \
  --width 640 --height 360 --frame 0 --frames 1 --fps 30 --samples 1 \
  --out ./out/pole --qa-json ./out/pole/qa.json

RAYON_NUM_THREADS=2 ./target/release/symplect3d render \
  --scene snow_shore_macro --pass both \
  --width 640 --height 360 --frame 0 --frames 1 --fps 30 --samples 1 \
  --out ./out/shore --qa-json ./out/shore/qa.json
```

### Check both pairs with OpenCV

Run in a Python virtual environment. Skip the installation line if both packages are available.

```bash
python3 -m pip install opencv-python-headless numpy
python3 -m unittest scripts/test_qa_diagnostics.py

python3 scripts/qa_diagnostics.py \
  --beauty ./out/pole/beauty_0000.png \
  --clay ./out/pole/clay_0000.png \
  --qa-json ./out/pole/qa.json \
  --diag-out ./out/pole/diag &&
python3 scripts/qa_diagnostics.py \
  --beauty ./out/shore/beauty_0000.png \
  --clay ./out/shore/clay_0000.png \
  --qa-json ./out/shore/qa.json \
  --diag-out ./out/shore/diag
```

The script expects two RGB8 images of the same size. With `--qa-json`, it checks the dimensions and CRC32 of each decoded RGB buffer against the Rust report. A stale pair fails. Without a report, `pass` covers Clay neutrality only and geometry fields are `null`. Exit codes are `0` for pass, `1` for failed QA and `2` for input or I/O errors. Regenerate older reports that lack the two CRC32 fields.

The Canny ratio counts Clay edges within one pixel of a Beauty edge. The Sobel value is the Pearson correlation of gradient magnitudes. Both depend on shading. Undefined values are `null`. Mean luma uses Rec.709 weights on the encoded bytes, and clipped white counts pixels with all channels at 250 or more. The tone curve never reaches 255 in all channels, and highlight detail is gone from 250 up.

A scene that shows what lies behind a clear surface can also save that view in Clay. Pass it as `--clay-behind`: the report then adds `clay_behind_max_chroma_diff`, `clay_behind_non_neutral_px` and `clay_behind_edge_overlap_ratio`, and fails if the image is not neutral grey.

| `--diag-out` | How to read the map |
| --- | --- |
| `diag_edge_overlay.png` | Green for Clay, red for Beauty, yellow for exact edge overlap |
| `diag_clay_chroma_heatmap.png` | Channel spread ×32, black where neutral |
| `diag_split_beauty_clay.png` | Beauty on the left, Clay on the right at original scale |

To look for flicker, render two frames with their motion. `--next-beauty` and `--motion` bring the next frame back along the motion and report the mean difference of each surface under `temporal`, with a map in `diag_temporal_diff.png`. A pixel counts only if it and its eight neighbors are visible and show the same surface. `--overlay-out` draws the edges of Clay over Beauty, with `--surface-ids` or the IDs of the motion to mark outlines. `--grid LABEL=PATH`, given once per picture, builds a labelled comparison grid, also without a pair. These checks do not change `pass`.

```bash
cargo run --release -- render --scene pole --frame 30 --frames 2 --samples 16 \
  --motion ./out/flow/motion.flo --out ./out/flow

python3 scripts/qa_diagnostics.py \
  --beauty ./out/flow/beauty_0030.png \
  --clay ./out/flow/clay_0030.png \
  --next-beauty ./out/flow/beauty_0031.png \
  --motion ./out/flow/motion_0030.flo \
  --diag-out ./out/flow/diag \
  --overlay-out ./out/flow/overlay.png

python3 scripts/qa_diagnostics.py \
  --grid "Frame 30=./out/flow/beauty_0030.png" \
  --grid "Frame 31=./out/flow/beauty_0031.png" \
  --grid-out ./out/flow/grid.png
```

### Benchmark and check reproducibility

```bash
python3 scripts/bench.py --threads 1 2 4 --runs 5
python3 scripts/bench.py --baseline ../older/target/release/symplect3d --json ./out/bench.json
```

The script renders both scenes and compares the SHA-256 of both PNGs and the QA JSON across every run and thread count. With `--baseline` it alternates two builds, which must also match each other. It prints median and minimum render times plus CPU time, which varies least on a shared host. Pass a filename to `--json`. Exit codes are `0` for identical output, `1` for a mismatch, failed render or report write failure and `2` for invalid arguments.

The program can also measure this computer on its own. `symplect3d benchmark` times small frames of both scenes and estimates the time of a planned one (`--estimate W,H,SPP`), and `symplect3d autotune` recommends a number of threads without changing any setting. `--json <path>` writes the results of either. [`scripts/pgo.py`](../scripts/pgo.py) builds with profile-guided optimization and checks that the output keeps the same bytes.

On the v0.1.2 Linux VM `RUSTFLAGS="-C target-cpu=native"` produced the same files as the portable build. In five alternating runs per build with two workers at 640×360, median CPU time fell 10.5% for the shore and 8.2% for the pole. Keep the portable default when distributing binaries.

### Preview a one-frame cut

```bash
RAYON_NUM_THREADS=2 ./target/release/symplect3d render \
  --scene pole --pass timeline --width 160 --height 90 \
  --frame 239 --frames 2 --fps 30 --samples 7 \
  --out ./out/cut --qa-json ./out/cut/qa.json
```

`--pass timeline` writes one PNG per frame. At 30 fps, `timeline_0239.png` is Beauty and `timeline_0240.png` is Clay. The 30-second preset uses Clay during `[8, 13)` and `[21, 25)` seconds, scaled by `--fps`. At 30 fps that means frames 240–389 and 630–749. All other frames in 0–899 are Beauty. Requests outside the preset are rejected.

With several frames, each report name gains its frame number. Here `--qa-json ./out/cut/qa.json` creates `qa_0239.json` and `qa_0240.json`. Each report describes the underlying pair. Use `--pass both` to save both PNGs for OpenCV.

### Simulate cloth

```bash
RAYON_NUM_THREADS=2 cargo run --release --example cloth_drape -- 64 60 ./out/cloth
```

The example drops squares of silk, linen, wool and wet cotton onto a ball in gusty wind for 60 frames. It prints the median and fastest time per frame and a hash of the raw state, then writes one OBJ mesh per fabric. The hash must not depend on the thread count. The arguments are vertices per side, frames and an optional output directory. The built-in scenes do not render cloth yet.

On the v0.1.2 Linux VM the median time per frame of a 64×64 sheet was 3.3–3.5 ms with 16 substeps, wind noise included. Sheets of 65,536 vertices or more use the Rayon workers. At 256×256 the medians were 54–79 ms on one thread and 33–148 ms on four, with a load average near 20 on 8 vCPUs. The fastest frames took 46 ms and 26 ms. Three short phases per substep wait for the slowest worker, so run large sheets with one thread on a busy machine.

### Bake a collision and draw any step

```bash
cargo run --release --example impact_take
cargo run --release --example impact_take -- bake out/impact
cargo run --release --example impact_take -- render out/impact 60 48 56
```

Two blocks collide in the air. The collision is computed once, and every step of 1/240 s gets a file with its poses and contacts. Any step is then drawn from its own file, in any order. Without arguments, the frames around the first contact are drawn backwards into `out/impact_take`. The files are for drawing only; to continue the simulation, bake again from the start. The idea of baking and replaying comes from [Physika](https://github.com/voyager-so/physika). No Physika code is included.

### Swing threads in the wind

```bash
RAYON_NUM_THREADS=2 cargo run --release --example thread_curtain -- 200 45 ./out/threads 960 540 4
```

The example hangs wool, silk, cotton, nylon and hair from a rail and blows them against a ball. In the same wind hair leans much further than wool. It prints the median and fastest time per frame for each fiber and a hash of the raw state, which must not depend on the thread count. With a directory it also renders the last frame as Beauty and Clay, writes the QA JSON and fails if any kind of fiber is invisible. Fibers finer than a pixel are drawn one pixel wide. The arguments are the total number of strands, frames, an optional output directory, width, height and samples per pixel. The built-in scenes do not use threads yet.

On the v0.1.2 Linux VM, one frame for 2,000 strands of 49 vertices took a median of 43–49 ms on one thread, 26–43 ms on two and 12–34 ms on four, with 16 substeps and wind noise included (three runs per fiber and thread count). The fastest frames took 42, 21 and 11 ms. State hashes, PNGs and QA JSON matched at 1, 2 and 4 threads.

### Shade skin

```bash
RAYON_NUM_THREADS=2 cargo run --release --example skin_fingers -- 960 540 4 ./out/skin
```

The example lights four fingers from the side and renders Beauty and Clay. The colors of the light, blushing, medium and dark skin follow from melanin and blood alone. Red light leaks past the terminator and glows through the thin webs between the fingers. The arguments are width, height, samples per pixel and an optional directory for both PNGs and the QA JSON. The program prints the QA report and fails if no skin is visible, because two empty images also agree at 0 px. The built-in scenes do not use skin yet.

On the v0.1.2 Linux VM, solving the tables took about 5 ms per skin. A 640×360 frame at one sample took a median of 442 ms on one thread, 206 ms on two and 126 ms on four under load (5 runs each). The fastest runs took 225, 114 and 71 ms. The PNGs matched byte for byte.

### Add secondary motion to adult avatars

```bash
cargo test --locked --features adult-motion --lib soft_tissue
```

The cargo feature `adult-motion`, off by default, adds `soft_tissue::SwayModel`, a Rust translation of one case, `400_bra`, of [NatuPy](https://github.com/mino-minomushi/NatuPy). It is for **adult avatars only**, and the caller has to confirm adulthood. It claims no medical accuracy and no garment performance. The command runs the tests of the model. To use it from your own crate, run `cargo add symplect3d --git https://github.com/tuzuminami/symplect3d --tag v0.6.1 --features adult-motion`.

### Pour liquids down skin

```bash
RAYON_NUM_THREADS=2 cargo run --release --example shower_film -- 30 960 540 4 ./out/film
```

The example pours the same amount of water, mucus and shampoo from two jets onto three strips of bumpy skin that lean back by 20 degrees. After a second the water has run off as a thin sheet, while mucus and shampoo still creep down as thick blobs. The program prints the median and fastest time per frame, the remaining volume and a hash of the raw state, which must not depend on the thread count. It renders the last frame as Beauty and Clay, prints the QA report and fails if a strip is missing. The arguments are frames, width, height, samples per pixel and an optional directory for both PNGs and the QA JSON. The built-in scenes do not use films yet.

On the v0.1.2 Linux VM, with a load average near 15 on 8 vCPUs, one frame of 72×144 cells took a median of 38 ms for water and 159–169 ms for the two thick liquids on one thread, 28 ms and 100–116 ms on two, and 24 ms and 91–93 ms on four (24 frames each). The fastest frames took 30 and 87 ms on one thread and 16 and 48 ms on four. With cells of 0.5 mm, water took about 230 substeps per frame and the thick blobs about 700. State hashes, PNGs and QA JSON matched at 1, 2 and 4 threads.

### Blow leaves through a typhoon

```bash
RAYON_NUM_THREADS=2 cargo run --release --example typhoon_leaves -- 600 30 ./out/leaves 960 540 4
```

The example blows maple, camphor and bamboo leaves past a post in an 18 m/s wind with strong gusts. It prints the median and fastest time per frame for each kind and a hash of the raw state, which must not depend on the thread count. With a directory it also renders the last frame as Beauty and Clay, writes the QA JSON and fails if no leaf is visible. The arguments are the total number of leaves, frames, an optional output directory, width, height and samples per pixel. The built-in scenes do not use leaves yet.

On the v0.1.2 Linux VM, one frame for 10,000 leaves took about 27 ms of CPU time at every thread count, with 64 substeps and wind noise included. The default of 16 substeps took about 9 ms. The fastest frames took 12.7 ms on one thread, 12.3 ms on two and 3.5 ms on four. Other jobs kept the load average near 11 on 8 vCPUs, so the medians of nine runs per thread count varied widely, from 21–35 ms on one thread, 24–36 ms on two and 7–25 ms on four. State hashes, PNGs and QA JSON matched at every thread count.

### Simulate a shishi-odoshi and hear the knocks

```bash
RAYON_NUM_THREADS=2 cargo run --release --example shishi_odoshi -- 20 640 360 1 ./out/garden
```

A spout fills a hinged bamboo tube at 0.1 L/s. The tube tips, spills into a basin and swings back against a stone. The arguments are whole seconds, width, height, samples per pixel and an optional directory. Allow at least 7 seconds for the first impact and 8 to hear the return. The example renders the strongest outflow and writes `beauty.png`, `clay.png`, `qa.json` and `knock.wav`. It fails if there is no impact, a material is missing or QA fails.

For this command the state hash was `e96d8358d1f493f5` and the mono sample hash was `b30837ca51bfc773`. All four files matched byte for byte at 1, 2 and 4 threads. On this host the median times over three runs per thread count were 22.4–22.5 ms for 20 seconds of motion, 14.2–14.6 ms for sound including hashing, and 1544.3, 791.9 and 392.1 ms respectively for rendering.

### Draw water to the horizon

```bash
cargo run --release --example open_sea -- 1 1280 720 8 ./out/sea
cargo run --release --example open_water -- 1 1280 720 8 ./out/water
```

`open_sea` draws a `Sea`, waves of many lengths made with an FFT, with a `HeightMap` up to the horizon. `open_water` draws the lighter `WaveField` of three waves the same way. The arguments are frames, width, height, samples per pixel and an optional directory. Both print timings and geometry hashes, which must not depend on the thread count.

### Look into clear water

```bash
cargo run --release --example clear_water -- 1280 720 16 ./out/clear
```

Rocks and two posts stand under wavy clear water that runs out on a sand bank, with the pattern of light on the floor. Clay shows the surface as opaque grey, so that the waves can be inspected, and the directory also receives `clay_behind.png`, the Clay view of what lies below. The arguments are width, height, samples per pixel and an optional directory.

### Break a wave into a rock pool

```bash
cargo run --release --example rock_pool -- --width 960 --height 540 --start 0 --frames 8 --fps 3 --diagnostics --out ./out/rock_pool
```

A wave strikes the rim of a carved rock pool, throws up spray, runs in through a gap and leaves foam, bubbles and wet rock while it drains. One `shore::Whitewater` run drives all of it. The relief of the foam and the drops are geometry that Beauty and Clay share; the white of the foam, bubbles below the surface and wetness only shade Beauty. The command writes `beauty_NNNN.png`, `clay_NNNN.png` and `qa_NNNN.json` for 8 moments a third of a second apart. `--diagnostics` adds `particles_NNNN.png` (bubbles blue, foam yellow, spray red) and `wetness_NNNN.png` (orange dry, blue wet), which are not part of the pair or its QA. Older files are replaced, but the command refuses to replace symbolic links and files that it cannot write. On Unix it also refuses hard links and files of another owner or group. Without options it renders one 640×360 frame. The frame rate must divide 60. The wave follows a formula, not a fluid solver.

### Lay a cloud on the ground

```bash
cargo run --release --example ground_cloud -- 1280 720 8 ./out/cloud
```

A cloud lies around a ring, a pillar and a ball. The objects shade the cloud, the cloud shades itself and the ground. The arguments are width, height, samples per pixel, an optional directory, the step of the march in meters and where the first step ends (`spread`, `same` or `plain`).

### Send a powder cloud down a slope

```bash
cargo run --release --example powder_slope -- ./out/powder
```

A heavy cloud of grains is released on a slope of 30 degrees and carried by `FluidGrid`, a solver for air that keeps its volume. `powder_slope.png` shows four moments, each as a cut along the slope and as the thickness seen from above. The arguments are the output directory, three cell counts and the number of steps. It prints the time per step, the amount and a hash of the state.

### Roll rocks down a slope

```bash
cargo run --release --example rolling_rocks -- 120 120 1 1280 720 ./out/rocks
```

Rocks of different sizes roll down, hit each other and come to rest, solved by `RigidWorld`. The arguments are the first and last frame, the interval, width, height and the directory. It writes a Beauty and Clay PNG for each chosen frame of a 30 fps sequence and prints hashes that must not depend on the thread count.

### Blur what moves

```bash
cargo run --release --example motion_blur -- ./out/blur
```

Discs in the wind and a spinning wheel are seen through a shutter of 180 degrees. Every sample of a pixel takes its own moment, and the program prints how far each method stays from 64 evenly spaced moments. `motion_blur.png` compares no blur, a random time per ray, and one moment per sample at 4 and 16 samples.

### Haze the horizon

```bash
cargo run --release --example horizon_haze -- 1280 720 ./out/haze
```

A grey plane runs to the horizon, once with the default haze and once with `AerialPerspective::horizon`, which lets the ground meet the color of the sky. The program prints the colors of the rows around the horizon and fails if the second leaves a step of one level or more.

### Place tens of thousands of rocks

```bash
cargo run --release --example boulder_field -- 1280 720 16 ./out/boulders
```

A few rock meshes are placed 44,000 times on a slope, and a two level tree of `Bvh` finds the triangle that each ray meets. It writes Beauty, Clay and the QA report, and prints the time to build and to render.

### Draw a draped sheet smoothly

```bash
cargo run --release --example smooth_cloth -- 4 1280 720 ./out/smooth
```

A silk square drops onto a ball. The arguments are the factor of refinement, width, height and the directory. A factor of 0 draws the triangles of the simulation, whose shadow outlines are jagged. Other factors draw the finer mesh of `Cloth::refined_mesh`.

### Dress a mannequin

<p><img src="images/examples/dressed-mannequin.jpg" width="100%" alt="Two rows of three mannequins in a jacket and a skirt, with their arms raised above and their legs apart below. On the left the jacket stretches into webs under the arms and the skirt bends at sharp edges. In the middle both are smooth. On the right the cloth hangs in folds."></p>

```bash
cargo run --release --example dressed_mannequin -- 1280 480 4 ./out/dressed_mannequin
```

The program builds a body with ten bones, a jacket and a skirt from formulas, raises the arms and sets the legs apart. From left to right, the figures use weights copied from the nearest point of the body, weights from `SkinWeights::transfer`, and those same weights leading the cloth of a `cloth::SkinnedClothWorld`. The first two only follow the bones, and nothing would keep the body from showing through them. The last one hangs and folds, and the solver keeps its cloth from crossing the body, the other garment or itself. In these two poses the garments cross nothing in any of the figures.

Copying gives neighboring vertices the weights of different limbs. Where these limbs part, single edges of the mesh stretch far:

| Largest stretch of an edge | Copied | Transferred | Transferred, with cloth |
| --- | --- | --- | --- |
| Jacket, arms raised | 37.5× | 10.3× | 1.8× |
| Skirt, legs apart | 33.0× | 1.9× | 1.4× |

On the sleeves, 31 vertices follow the trunk more than the arm after copying, and 3 after the transfer. The mean weight of the trunk there falls only from 0.046 to 0.043, because next to the shoulder the body itself blends both.

The arguments are width, height, samples per pixel and the directory. For each pose the program writes Beauty, Clay and the QA JSON three times: with the fabrics, with the weights as colors (`_weights`: orange for the left limbs, blue for the right ones, gray for the trunk) and with the vertices that took their weights from the body (`_matched`: gray, all others orange). `report.json` holds the numbers above and a hash of the state of the cloth, which does not depend on the thread count. It also counts for each figure where a garment crosses the body, the other garment or itself, in the meshes that are drawn. The program fails if a picture fails its QA or this count is not 0 for the figure with cloth. Folds of the body into itself are not counted.

Before you use your own meshes, note these limits:

- The body and the garment have to overlap in the same bind pose, in meters. The transfer does not move or fit a garment.
- Weights are taken only from a body surface that is close (by default within 5% of the diagonal of the garment) and faces the same way (within 30°). The rest is filled in smoothly from there. A separate piece without any such place, such as a loose belt or a button, is an error.
- Vertices along a seam have to be merged, or the garment counts as several pieces.
- Good weights alone do not keep a garment out of the body. That takes the cloth solver, which needs a start without crossings and much more time.

### Hear stones fall

<p><img src="images/examples/falling-stones.jpg" width="100%" alt="A paved limestone ramp that levels out. Four gray angular stones roll at its foot, and the two largest touch."></p>

```bash
cargo run --release --example falling_stones -- ./out/falling_stones 960 540 4
python3 scripts/sound_sheet.py ./out/falling_stones/mix.wav ./out/falling_stones/events.json ./out/falling_stones/sheet.png
ffmpeg -n -framerate 30 -i ./out/falling_stones/beauty_%04d.png -i ./out/falling_stones/mix.wav \
  -vf "scale=out_color_matrix=bt709:out_range=tv,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
  -c:v libx264 -crf 18 -pix_fmt yuv420p -c:a aac -b:a 256k -movflags +faststart ./out/falling_stones/falling_stones.mp4
```

Six stones fall onto a ramp of limestone slabs, roll down and hit each other. The contacts of the simulation place every sound: `rigid::impacts` finds 83 collisions in 8 seconds, `Impact::sound` turns each one into a blow on stone, and `audio::SoundTimeline` mixes them over a quiet surf, as heard from the camera. The speed of a collision sets the strength, and the length of the stone sets the size, so the largest stones sound lowest. Only collisions make a sound here, so a stone that rolls without bouncing is silent.

The arguments are the directory, width, height, samples per pixel and the step between frames. With a step of 0 the program writes only the sound and the list, which takes less than a second after the build. Otherwise it also writes Beauty and Clay as PNG sequences at 30 fps, and it refuses an image size or a sample count that cannot be rendered before it writes anything. `mix.wav` has 48 kHz, 24 bits and −28 LUFS. `events.json` has a `schema_version` and lists for each event the time, the audio frame, the video frame, the sound with its strength, size and seed, the bodies, their speed, the place, the gains of both channels and the status. All of these bytes are the same at any number of threads. A second run puts new files in the place of the old ones, each when it is complete. On Unix a new file takes over the owner, the group and the lower nine permission bits of the old one, but no access control list. On other systems nothing of this is copied. An old file survives a failed write, and hard links to it keep their contents. The program refuses an output that is a symbolic link or that you may not write to.

<p><img src="images/examples/falling-stones-sound.webp" width="100%" alt="The sheet of the mix. From top to bottom: the strength of 83 events, the waveforms of the left and right channels, the spectrogram, and four of the loudest events from close by. Each event line stands where the sound begins."></p>

`scripts/sound_sheet.py` draws this sheet from the WAV and the list, so you can see whether the sound agrees with the events. The lower panels show the loudest events from 10 ms before to 40 ms after their time. The tool also accepts the WAV of your own scene with a list in the same form, and it fails if the list does not fit the file or if the output is one of the two inputs. It shows when a sound starts, not how it is heard. The sounds are models that were fitted to no recording, and no person has judged this mix by ear yet.

### Slide lather down a wall

```bash
cargo run --release --example lather -- 1 1280 720 16 ./out/lather
cargo run --release --example lather -- bubble 1280 720 16 ./out/bubble
```

A heap of bubbles slides down a wet tiled wall, solved by `Lather`. The arguments are the number of frames, width, height, samples per pixel and the directory. `bubble` draws one soap bubble instead, and `bench` prints the state hash on 1, 2, 4 and 10 threads.

### Follow the motion between two frames

```bash
cargo run --release --example moving_shapes -- ./out/moving
```

Rigid shapes and a camera move. The program writes two frames, their motion, and a second picture of the next frame whose pattern slides by 3 pixels, a fault for the diagnostics to find. It prints the error of the predicted positions.

The CLI writes motion too. This command renders frames 1 and 2 of the pole scene with their forward and backward motion and validity masks. `--motion-background` also gives motion to the sky, the clouds and the water. The [CLI reference](#cli-reference) explains each option.

```bash
./target/release/symplect3d render --scene sunset_pole_clouds --pass beauty \
  --width 640 --height 360 --frame 1 --frames 2 --fps 30 --samples 1 \
  --out ./out/motion --motion ./out/motion/m.flo \
  --motion-background --motion-backward --motion-masks
```

### Simulate water balloons

```bash
cargo run --release --example water_balloon -- --scene burst 960 540 4 out/balloon
cargo run --release --example water_balloon -- --bench
```

`balloon::Balloon` is a closed rubber membrane around water that keeps its volume. `--scene` selects `squash` (default), `rebound` or `burst`, and `--frames N` writes numbered pictures 1/240 s apart. Pictures are written only when a directory is given. `--bench` prints the milliseconds that the solver alone needs per 1/30 s frame, at 642 and at 2,562 vertices.

### Let a slug crawl

```bash
cargo run --release --example garden_slug -- 1 960 540 4 out/slug
```

`slug::Slug` crawls on its mucus with waves of muscular contraction along the foot, and leaves a glossy trail of `film::Film`. The arguments are `[FRAMES] [WIDTH] [HEIGHT] [SAMPLES] [PNG_DIR]`. It prints the speed and a state hash, which does not depend on `RAYON_NUM_THREADS`.

### Let liquid drip and pull threads

```bash
cargo run --release --example liquid_threads -- 960 540 4 out/threads
```

Water drips from the flat end of a glass rod, and a sticky, elastic thread stretches between two rods that move apart (`drip::Drip`). A fifth argument of `8` renders a short slow-motion sequence instead of one moment. A fallen drop is removed where it reaches the stone, and no splash is simulated.

### Twist a rope

```bash
cargo run --release --example twisted_rope -- out/rope
cargo run --release --example twisted_rope -- bench
```

Hangs a laid rope of 19 fibers over a round rod and renders it close up. `rope` and `Strands::step_with_contacts` keep the strands apart with friction. `bench` instead prints the median time of one step of a bundle of hanging strands, without and with contacts.

### Let autumn leaves fall

```bash
cargo run --release --example autumn_leaves -- 420 60 out/leaves
```

Leaves pile up in contact with each other while more fall against a low sun, with outlines, veins and translucency from `foliage`. The arguments are `[LEAVES] [FRAMES] [PNG_DIR] [WIDTH] [HEIGHT] [SAMPLES]`. It prints the time per frame and a hash of the raw state.

### Look through a lens

```bash
cargo run --release --example lens_and_light
```

Glass marbles and lamps at night, traced once without and once with a thin lens. Tone curves, bloom (`post`) and the files with more than 8 bits (`hdr`) all come from the linear radiance of these two renders. The default is 1280×720 with 64 samples, written to `out/lens_and_light`.

### Render from saved states

```bash
cargo run --release --example saved_states -- simulate 60
cargo run --release --example saved_states -- render --frame 45 --out out/from_state
```

Simulates a falling sheet of silk once and keeps its state at every frame in a file, in `out/states` or the folder that `SAVED_STATES` names. Each frame is then drawn from its own file, in any order and on any machine. [Render one sequence on several machines](distributed-rendering.md) does this with `scripts/farm.py`.

### Cut and round the edges of a solid

`solid::Parts` builds solids from named shapes in meters. A boolean may put an `Edge` where its two parts meet, and `cuboid_with_edge` puts one on all edges of a box.

```rust
use symplect3d::glam::Vec3;
use symplect3d::solid::{Edge, Parts, SolidError};

fn main() -> Result<(), SolidError> {
    let mut parts = Parts::new();
    let plate = parts.cuboid_with_edge("plate", Vec3::new(4.0, 4.0, 1.0), Edge::Bevel(0.1))?;
    let boss = parts.cylinder("boss", 1.0, 2.0)?;
    let body = parts.union_with_edge("body", plate, boss, Edge::Bevel(0.25))?;
    let drill = parts.cylinder("drill", 0.5, 3.0)?;
    let bushing = parts.difference_with_edge("bushing", body, drill, Edge::Chamfer(0.125))?;
    let solid = parts.solid(bushing)?;
    println!("{:?}", solid.bounds());
    Ok(())
}
```

- `Edge::Chamfer(w)` is a slanted face that starts `w` away from the edge on both sides, so it is √2 `w` wide. `Edge::Bevel(r)` is a quarter of a circle with the radius `r`. These lengths hold between faces at a right angle. At another angle, or next to a part whose value is not its distance, the size differs.
- A difference and an intersection lose material at the edge. A union gains some in the corner. Where two faces of a union lie in one plane side by side, the edge stands out of it as a low ridge, so let one part reach into the other.
- The face of an edge has a `surface_id` of its own. `Solid::provenance` names the boolean that made it and, in `between`, the two parts. Everything outside of the edge keeps the places and the sources of the hard boolean.
- Cylinders and tori are around the Z axis, as in scene files. Lengths are in meters here and in millimeters there.
- `Solid::trace` finds these surfaces without stepping over thin pieces. A ray that runs along a curved shape or an edge, closer to it than about 0.014 pm per meter of the coordinates, counts as on the face for that whole piece. It is inside where the solid fills everything next to it, whatever the number of faces that meet there. Cylinders that touch in a line leave a gap beside that line, so a ray along it is outside. The time of a ray with these shapes has not been measured on a quiet machine.
- No built-in scene, no scene file and no renderer uses these solids yet.

### Run a kernel on the GPU

```bash
cargo run --release --features wgpu -- info
RAYON_NUM_THREADS=2 cargo run --release --features wgpu --example gpu_particles -- 100000 30
```

The cargo feature `wgpu` adds GPU compute through Vulkan, Metal, DirectX 12 or OpenGL ES. It is off by default, so a normal build stays small and needs no graphics driver. The example advances snow in a gusty wind on the CPU and then twice on the GPU, with native `f32` and with integer arithmetic only. It prints the time per step and a hash of the raw state for each run, and fails if a single bit differs. The arguments are particles and steps. The next section draws pictures on the GPU.

To test the kernels without a GPU, install a software driver such as `mesa-vulkan-drivers` on Debian or Ubuntu and add `any` as the third argument. This command reproduces the single-thread Vulkan check.

```bash
WGPU_BACKEND=vulkan LP_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
  cargo run --release --features wgpu --example gpu_particles -- 20000 20 any
```

With 20,000 particles and 20 steps, the CPU and both Mesa 25.0.7 software drivers returned state hash `bc81b0a03c94d436` with 1, 2 and 4 threads and with both kinds of arithmetic. The example compares every position and velocity bit, including the sign of zero. On one thread, the median elapsed time per step was 3.43 ms in Rust (10 runs). The drivers needed this long, including transfers (5 runs each):

| Driver | Native `f32` | Integers only |
| --- | --- | --- |
| lavapipe (Vulkan) | 3.79 ms | 13.43 ms |
| llvmpipe (OpenGL) | 3.51 ms | 13.53 ms |

Both drivers use the CPU, and neither fuses or reorders operations on its own. The GPU of an Apple M3 Pro does both through Metal. There, `a * b + c` written with the WGSL operators differed from the CPU for 8,703 of 50,000 inputs, each time with the result of a fused multiply-add. With the operations of `gpu::NATIVE`, none differed. The example returned the bits of the CPU with both kinds of arithmetic. It took this long per step, including transfers (median / minimum of 10 runs, with other jobs running):

| Particles × steps | CPU | Native `f32` | Integers only |
| --- | --- | --- | --- |
| 20,000 × 20 | 2.37 / 1.41 ms (1 thread) | 0.27 / 0.26 ms | 0.42 / 0.41 ms |
| 100,000 × 30 | 4.90 / 3.55 ms (2 threads) | 0.47 / 0.45 ms | 1.25 / 1.25 ms |
| 1,000,000 × 30 | 21.42 / 17.07 ms (11 threads) | 3.76 / 3.71 ms | 11.40 / 11.37 ms |

GPUs from other vendors remain untested.

`ParticleField::step` computes the time-dependent gust once per step and shares it across particles. For 20,000 particles over 40 steps, median CPU time fell 7.5–8.9% at 1, 2 and 4 threads compared with computing the gust per particle (7 alternating runs per build and thread count). Elapsed times varied with host load.

### Preview the built-in scenes on the GPU

```bash
cargo build --release --features wgpu
./target/release/symplect3d render --gpu --scene shore --width 1920 --height 1080 --samples 4 --out ./out/preview
./target/release/symplect3d parity --json ./out/parity.json
```

`render --gpu` draws both built-in scenes on a hardware GPU, without a window. The CPU stays the reference: a picture of the GPU is close to it but does not have its bytes, and it can differ between GPUs and drivers. Use it to try out light, camera and time, and render the final frames without `--gpu`. If no hardware GPU is found, the command fails and does not switch to the CPU. `--gpu-allow-software` also accepts drivers that run on the CPU, such as lavapipe. They are for tests and not for speed. The GPU takes at most 4096 samples per pixel. More are refused before anything is rendered or written. Setup on macOS and on Google Colab is described in the [GPU verification guide](gpu-verification.md). To move your own scene with a renderer that you write yourself, see [Tips for moving a scene from CPU to GPU](cpu-to-gpu-tips.md).

`parity` renders the same frame on both, prints the times and compares the pictures, surface IDs and depths. It compares the picture of every run, also of the timed ones, and exits with `1` if one has less than 50 dB PSNR or 0.99 SSIM, if more than 0.1% of its pixels differ by over 2 code values, or if more than 0.1% show another surface or are over 1% nearer or farther. Pixels of these last two kinds share one limit. The printed values are those of the first run that fails, or else of the first run. The largest difference of a channel is printed without a limit, because a ray that grazes an edge can hit on one side and miss on the other, which changes single pixels a lot.

On an Apple M3 Pro through Metal, frame 0 took this long (CPU with 11 threads / GPU, median in ms; 10 runs, 5 at 4K; Beauty and Clay together, without writing files):

| Size, samples | `sunset_pole_clouds` | `snow_shore_macro` |
| --- | --- | --- |
| 640×360, 1 | 8.1 / 9.7 | 21.4 / 11.4 |
| 1920×1080, 1 | 62.3 / 39.4 | 168.4 / 61.0 |
| 1920×1080, 4 | 214.2 / 98.6 | 656.8 / 165.3 |
| 3840×2160, 4 | 841.0 / 385.3 | 2651.8 / 638.3 |

At 640×360 with 1 sample, the GPU is slower for the sunset scene. Other programs were running during the measurement. The first frame of a process also compiles the shader. In these eight comparisons, PSNR was at least 70.6 dB, SSIM at least 0.99998, at most 0.0005% of the pixels differed by over 2 code values and at most 2 pixels showed another surface. The largest difference of a channel was 165. On real GPUs, Vulkan, DirectX 12, OpenGL ES and other vendors remain untested for renders.

### Synthesize natural ambience and encode a preview

The audio command reproduces the wind sample above. The optional video example renders 90 frames for a three-second HEVC preview. For 4K, render at `--width 3840 --height 2160`. The `-vf` line converts to BT.709 and tags the stream. Without it, HD and 4K players shift the colors.

```bash
./target/release/symplect3d audio --scene sunset_pole_clouds \
  --duration 3.0 --out ./out/pole_wind.wav
```

`--profile balanced` renders the same scene with less energy below 200 Hz, for small speakers. The default profile, `legacy`, sounds as in v0.3.0.

```bash
./target/release/symplect3d audio --scene sunset_pole_clouds \
  --profile balanced --duration 3.0 --out ./out/pole_wind_balanced.wav
```

Two profiles are places of their own, heard from close by and without a scene: wet snow that lands on leaves, and gentle waves on a rocky shore.

```bash
./target/release/symplect3d audio --profile asmr-snow --duration 30 --out ./out/snow.wav
./target/release/symplect3d audio --profile asmr-surf --duration 30 --out ./out/surf.wav
```

```bash
RAYON_NUM_THREADS=2 ./target/release/symplect3d render \
  --scene pole --pass beauty --width 320 --height 180 \
  --frame 0 --frames 90 --fps 30 --samples 1 --out ./out/clip

ffmpeg -n -threads 2 -filter_threads 2 -framerate 30 -i ./out/clip/beauty_%04d.png -i ./out/pole_wind.wav \
  -vf "scale=out_color_matrix=bt709:out_range=tv,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
  -c:v libx265 -x265-params pools=2:frame-threads=1 \
  -crf 18 -pix_fmt yuv420p10le -tag:v hvc1 \
  -c:a aac -b:a 192k -movflags +faststart ./out/preview.mp4
```

### CLI reference

| Command | Options | Output |
| --- | --- | --- |
| `info` | `--json` | Version, backend, worker count, CUDA status and, with the feature `wgpu`, GPU adapters. The JSON adds the build, CPU and memory |
| `list-scenes` | — | Scene names and descriptions |
| `render` | `--scene`, `--pass`, `--width`, `--height`, `--region`, `--frame`, `--frames`, `--fps`, `--samples`, `--shutter`, `--out`, `--qa-json`, `--motion`, `--motion-background`, `--motion-backward`, `--motion-masks`, `--threads`, `--progress`, `--proof`, `--gpu`, `--gpu-allow-software` | PNG frames, optional reports, motion and proof |
| `verify` | `<proof.json>`, `--threads`, `--max-work` | One line per file and whether it matches its proof bit for bit |
| `audio` | `--scene`, `--duration`, `--profile`, `--out` | 48 kHz / 24-bit / stereo WAV |
| `sfx` | `list`, `inspect <id>` or `render <id>`, with `--json`, `--out` and the settings of the sound, such as `--strength`, `--size` and `--seed` | Measured values of the sound effects and ambiences, as text or JSON, and a WAV |
| `benchmark` | `--width`, `--height`, `--runs`, `--threads`, `--estimate`, `--json` | Render times on this computer and an estimate for a planned frame |
| `autotune` | `--width`, `--height`, `--runs`, `--json` | A recommended number of threads; no setting is changed |
| `parity` | `--scene`, `--width`, `--height`, `--frame`, `--samples`, `--runs`, `--threads`, `--json`, `--gpu-allow-software` | Times of the CPU and the GPU for the same frame, and the distance between their pictures. Needs the feature `wgpu` |
| `parity report` | `--json`, `--threads`, `--gpu-allow-software` | A JSON file to share: whether a GPU gives the particle states of the CPU, bit for bit at every step, and the distance of its pictures. Needs the feature `wgpu` |
| `parity compare` | `<a.json>`, `<b.json>` | The first step at which the particle states of two such files differ. Works in every build |
| `scene check` | `<file>` | Whether a [scene file](#scene-files) is valid. It cannot be rendered yet |
| `scene fmt` | `<file>`, `--check` | The [canonical form](#canonical-form-and-differences) of a scene file |
| `scene diff` | `<old>`, `<new>` | The objects that two scene files define differently |

- `--scene` accepts `sunset_pole_clouds` (`pole`, default) and `snow_shore_macro` (`shore`). `--pass` accepts `beauty`, `clay`, `both` (default), `split` and `timeline`.
- Dimensions, frame count, fps and samples must be positive integers. Limits are 32,768 per side, 67,108,864 pixels per frame and 16,777,216 samples per pixel. Frame indices start at 0 and must fit `u32`.
- `--region X,Y,W,H` renders only that part of the frame. Its pixels have the bits that they have in the whole frame, and the report and `geometry_hash` describe the region.
- `--shutter` takes degrees that divide 360, such as 180 for half a frame. Every sample of a pixel then sees its own moment. With 1 sample there is no blur. A moving shape appears as up to as many sharp copies as there are samples, the camera stands still, and all moments are prepared at once.
- `--gpu` draws on the GPU and needs the feature `wgpu`. It works with every `--pass`, `--region`, `--shutter` and `--qa-json`, with up to 4,096 samples. Motion files still come from the CPU. Without the feature, `--gpu` and `parity` exit with `2` and name the build command. It cannot be combined with `--proof`, which also exits with `2`: a proof records the bytes of the CPU.
- `parity report` always does the same small piece of work, so that files from different GPUs are comparable. The particle states have to be equal bit for bit, while the pictures only have to be within the limits of `parity`. Cloth, soft bodies and rigid bodies run only on the CPU and are not part of it. `parity compare` exits with `1` if the states differ between the files or from the CPU, and also if the files are not comparable: with other versions or settings, with unknown sources, or with other commits whose states on the CPU differ. See [Share the result of your GPU](gpu-verification.md#5-share-the-result-of-your-gpu).
- `--motion <path.flo>` writes the motion of each pixel to the next frame as a Middlebury `.flo` file, with `_mask.png` (0 unknown, 64 outside, 128 hidden, 255 visible) and `_ids.png` (surface IDs). With several frames, each name gains its frame number. Water and sky have no motion unless `--motion-background` is given.
- Three options add to `--motion` and leave its files as they are, except that `--motion-background` fills in pixels that were unknown. `--motion-background` gives motion to the sky, the clouds and the water. It is an approximation: a cloud moves as one point at its mean depth, and water drifts with its ripples while the waves lift it. `--motion-backward` adds `_back.flo` and `_back_mask.png`, the motion to the previous frame, all unknown for frame 0. `--motion-masks` adds `_validity.png`, and with the backward motion `_back_validity.png`: 255 safe to warp, 192 at an edge of an object in either frame, 128 occluded, 64 outside, 0 unknown. To compare a warped picture, keep only the pixels with 255.
- `--profile` is `legacy` (default), the sound of v0.3.0, or `balanced`. The legacy sound has most of its energy below 200 Hz, which small speakers cannot play. `balanced` rolls the rumble off and adds a rush and a hiss that follow the gusts and the waves. In 30 s clips, the share of the energy below 200 Hz falls from 81% to 31% for the wind and from 88% to 16% for the surf. `asmr-snow` and `asmr-surf` are close, quiet places that take no `--scene`. They keep the share below 200 Hz under 0.3%. They are models and not recordings.
- `--duration` must be positive and finite, round to at least one stereo sample frame and fit a 32-bit RIFF file. Use `--help` for defaults or `--version` for the release number.
- `--threads` sets the worker threads of `render`; the files do not depend on it. `--progress` prints one line of JSON on stderr after each frame. Every command accepts `--errors json` after its name, which prints an error as one line of JSON on stderr with a stable code.
- `render --proof` (or `--proof <path.json>`) writes a proof after the last frame, by default `<out>/proof.json`: a schema version, the version and git commit of the build, the settings, the number of threads, the QA of each frame and the size and SHA-256 of every output. All outputs must be in the directory of the proof or below it, with at most 10,000 frames, or the run stops with exit code `2` before writing. Paths in the proof are relative, so the directory can be moved or shared. The names of the directories between the proof and the outputs are part of those paths, so keep the proof beside the outputs, or check these names before you share it. The renderer takes no seed, so `rng.user_seed` is null. `data_origin` of a file is `computed`, or `computed_approximate` for the motion files that `--motion-background` fills in. The `data_origin` of the whole proof is `computed_approximate` if that of any file is.
- `verify <proof.json>` renders the recorded settings again in a temporary directory, with the recorded number of threads unless `--threads` is given, so it takes about as long as the render. It prints `ok` or `FAIL` for each file and exits with `0` only if the files beside the proof, the new render and the proof agree bit for bit. A path that leaves the directory of the proof or passes through a symbolic link fails before anything is rendered, and so does a file that differs from its entry in the proof. `verify` also renders nothing for a proof that asks for more than 2^34 pixel samples (pixels of the region, times samples, times frames), which is about 500 frames of 1920×1080 at 16 samples, unless `--max-work` allows that many, and exits with `2`. With `--shutter`, every sample also prepares a frame of the scene and holds it in memory until the picture is done. So each sample counts 256 pixels more, and the total is at least 2^18 times the samples per pixel, which limits them to 65,536 by default. The temporary directory holds one frame at a time. If the run is interrupted, a `symplect3d-verify-*` directory stays behind in the temporary directory of the system. `--errors json` reports `verify_failed` or `invalid_proof`.
- A proof is not signed: it shows that these settings give these files with the build that verifies them, not who made them. A setting that changes no output, such as `--shutter` with one sample, can be altered and the files still match. Of the build, only the version and git commit are compared, and a difference only prints a note. PNG bytes depend on the versions in `Cargo.lock`, so another release may not verify an old proof. Audio and library renders have no proof. Changing the line endings of `proof.json` breaks its seal.
- Exit codes are `0` for success, `1` for a rendering, QA, verification or I/O failure or a failed `scene fmt --check` and `2` for invalid arguments or an invalid scene file. Closing stdout early, for example with `| head`, does not stop a render.
- PNGs, reports and WAVs appear under their names only when they are complete. A failed or interrupted run leaves no partial file and keeps any previous one. If a finished file cannot be renamed into place, the run fails and the error names the hidden `.symplect3d-*.tmp` file with the new contents. A killed process can also leave such a file. Delete it once no run is using the directory, and do not use such a name for an output. `render` stops if two of its outputs are the same file through symbolic links or, on Linux and macOS, hard links, or if it cannot check an output.
- A replaced file keeps its permission bits, but not its access control list (ACL) or extended attributes. On Linux, a private file that an ACL shares with one user then becomes readable for its whole group. Set such limits as the default ACL of the directory instead, which new files inherit. Links, devices, files with several hard links, files whose owner or group differs from that of a new file, and files beside which no new file can be created, such as those in a read-only directory, are written in place without this protection.

### Scene files

`symplect3d scene check <file>` checks a scene file, a text format that names every object. This release builds no geometry and renders nothing from it: the meanings below are those that the format defines, and a file that passes the check can still hold shapes that cannot be built.

```text
schema_version 1
steel mat rgb=0.4,0.42,0.45 rough=0.35 metal=0.8
ground box size=600,600,10 pos=0,0,-5
block box size=120,80,40 pos=0,0,20 bevel=2 mat=steel show=1
front camera eye=0,-400,150 target=0,0,20 fov=30
top camera eye=0,0,500 target=0,0,0 fov=30 up=0,1,0
sun light dir=-1,-2,3
```

- The first line that is not blank is `schema_version 1`. Every other line is blank or `name op key=value ...`, with spaces or tabs between words, none inside a value, and `,` between the elements of a list. A carriage return is accepted only right before a line feed. There are no comments, expressions or includes. A name can be used before its line.
- Coordinates are right-handed and **Z is up**. The front of a scene is seen from -Y, looking towards +Y.
- Lengths are in **millimetres**, angles in degrees and colors linear RGB. The file stays in millimetres. Conversion to metres belongs to the output side of the planned `scene evidence` command. Sizes are compared after the conversion to metres or radians, so values that differ only before it count as equal.
- A name is `[a-z][a-z0-9_]{0,63}` and is unique in the file. `schema_version` is a reserved name.
- `ground` is reserved for the ground of the scene and has to be a shape. The benchmark of #192 leaves it out of its geometry checks and requires it to stay below z = 5 mm. That height limit is **not implemented yet**.
- A scene needs at least one shape with `show=1`, at least one camera and exactly one light.
- Every shape also takes `pos`, `rot`, `scale`, `mat` and `show=0|1`: it is scaled, turned about its own X, Y and Z in this order, then moved to `pos`. Every guide also takes `rot`, which turns an arc, patch or band about its `center`, and a line or path about the origin. Angles are counterclockwise seen from the positive end of the axis.

| Operation | Keys (`?` is optional) | Meaning |
| --- | --- | --- |
| `mat` | `rgb(3)` `rough` `metal?` `spec?` | Material. `rgb`, `metal`, `spec` from 0 to 1, `rough` from 0.05 to 1 |
| `sphere` | `r` | Sphere of radius `r` |
| `box` | `size(3)` `chamfer?` `bevel?` | Box of full widths along X, Y and Z |
| `cylinder` | `r` `h` | Cylinder along Z of full height `h` |
| `capsule` | `a(3)` `b(3)` `r` | Capsule between two points |
| `torus` | `major` `minor` | Torus around the Z axis, `minor` < `major` |
| `union`, `difference`, `intersection` | `a` `b` `chamfer?` `bevel?` | Booleans of two shapes |
| `smooth_union` | `a` `b` `k` | Union with a smooth joint of size `k` |
| `loft` | `sections(n)` `heights(n)` `twist?` `end_scale?` | Surface through profiles at heights along +Z |
| `sweep` | `profile` `path` `twist?` `end_scale?` | Profile moved along a line, path or arc |
| `place` | `part` `on` `count` `spacing` `seam` | Copies of a shape on a guide. Give `count` or `spacing`, and `seam`. One value each on a curve, two on a patch or band |
| `profile` | `xy(2n)` | Polygon in the XY plane |
| `line` | `a(3)` `b(3)` `normal?(3)` | Straight guide. The default `normal` is +Z |
| `path` | `xyz(3n)` `normal(3)` | Guide through points |
| `arc` | `center(3)` `r` `start` `angle` | Arc in the XY plane, from +X counterclockwise about +Z |
| `patch` | `center(3)` `size(2)` | Rectangle in the XY plane facing +Z |
| `band` | `center(3)` `r` `start` `angle` `h` | Arc extruded along Z by the height `h` |
| `camera` | `eye(3)` `target(3)` `fov` `up?(3)` | Camera with vertical field of view `fov`. The default `up` is `0,0,1`, so a view straight down needs `up`, such as `0,1,0` |
| `light` | `dir(3)` `rgb?(3)` | Sun. `dir` points towards it |

Limits: 1 MiB per file, 16 KiB per line, 4,096 definitions, 64 definitions in a chain of references, 256 corners per profile, and after expansion 65,535 surfaces and 262,144 loft triangles. A reference to a material does not count towards the chain. The surface and triangle counts are lower bounds: for example, the copies of a `spacing` count as one. The command exits with `0` for a valid file, `2` for an invalid one, with the file, line, column and reason (`invalid_scene` with `--errors json`), and `1` if the file cannot be read.

Two points that give a direction have a further limit: the squared distance between them in metres has to be a normal `f32`, so the distance has to be between about 1.1e-16 mm and 1.8e22 mm. This applies to neighbouring corners of a profile, the ends of a line, neighbouring points of a path, and `eye` and `target` of a camera. The reason says whether the points are the same, too close or too far apart.

#### Canonical form and differences

`symplect3d scene fmt <file>` checks a file and prints its canonical form. It does not change the file. `symplect3d scene fmt <file> --check` prints nothing and exits with `0` if the file already has exactly these bytes, and with `1` if not (`not_canonical` with `--errors json`).

- The first line is `schema_version 1`. Then each object has one line, in the order of the bytes of the names.
- The keys of a line are in the same kind of order, words are separated by one space and every line ends with one line feed. Blank lines, tabs, extra spaces and carriage returns are removed. The format has no comments.
- A key with its default value is left out: `pos=0,0,0`, `rot=0,0,0`, `scale=1`, `show=0`, `twist=0`, `end_scale=1`, `metal=0`, `spec=0.04`, `up=0,0,1`, `normal=0,0,1` of a line and `rgb=1,1,1` of a light. Required keys stay.
- A number is the shortest decimal that reads back as the same `f32`, with an exponent below 1e-6 and from 1e9. `-0` is `0`. The order of the elements of a list is kept.

Formatting a formatted file gives the same bytes, and the result passes `scene check`. Writing numbers in full can make a file near the limits longer than a line or a file can be. `scene fmt` then exits with `2` and names the line.

`symplect3d scene diff <old> <new>` checks both files and compares their canonical lines by name, so that layout, the order of lines and keys, and another spelling of a number are no difference. It prints one line for each object, in the order of names, or `No object differs.`:

```text
added lid (new line 9)
changed block (old line 4, new line 4)
removed top (old line 6)
```

An object is changed if its operation or a value is different. Objects that refer to it are not listed with it. A renamed object is one removed and one added, and the objects that refer to it are changed. Differences are a result and not a failure: the exit code is `0` with and without them, `2` if a file is invalid and `1` if one cannot be read. The library functions are `scene_text::format` and `scene_text::diff`.

### Rust library usage

```bash
cargo add symplect3d --git https://github.com/tuzuminami/symplect3d --tag v0.6.1
```

Cargo ignores the release profile of a dependency. For the timings above, set `codegen-units = 1` and `lto = "fat"` under `[profile.release]` in your own workspace. The output does not depend on them.

```rust,no_run
use symplect3d::backend::CpuRayonBackend;
use symplect3d::qa::QaReport;
use symplect3d::render::{try_render_dual, RenderConfig};
use symplect3d::scenes::SunsetPoleCloudsScene;

fn main() -> std::io::Result<()> {
    let scene = SunsetPoleCloudsScene::new();
    let cfg = RenderConfig { width: 640, height: 360, frame: 0, fps: 30, samples: 1 };
    let pair = try_render_dual(&scene, &CpuRayonBackend::new(), cfg)?;
    let qa = QaReport::evaluate("sunset_pole_clouds", cfg.frame, &pair);
    assert!(qa.pass && qa.geometry_parity_mismatch_px == 0 && qa.clay_max_chroma_diff == 0);

    std::fs::create_dir_all("out/example")?;
    pair.beauty.save_png("out/example/beauty.png")?;
    pair.clay.save_png("out/example/clay.png")?;
    qa.save_json("out/example/qa.json")
}
```

Implement `render::Scene` to draw your own geometry, or pass a closure to `ParticleField::step_with` to run a custom force kernel. The crate re-exports `glam` for vector types.

### Regions, layers and saved states

`try_render_with` takes `RenderOptions` for a region or a shutter. `try_render_layers` also returns the Clay view behind clear surfaces:

```rust,no_run
use symplect3d::backend::CpuRayonBackend;
use symplect3d::render::{try_render_layers, RenderConfig, RenderOptions};
use symplect3d::scenes::SunsetPoleCloudsScene;

fn main() -> std::io::Result<()> {
    let scene = SunsetPoleCloudsScene::new();
    let cfg = RenderConfig { width: 640, height: 360, frame: 0, fps: 30, samples: 1 };
    let options = RenderOptions::default().clay_behind();
    let layers = try_render_layers(&scene, &CpuRayonBackend::new(), cfg, options)?;
    layers.pair.beauty.save_png("beauty.png")?;
    if let Some(behind) = layers.clay_behind {
        behind.save_png("clay_behind.png")?;
    }
    Ok(())
}
```

A `SceneFrame` receives the number of every sample. Override `trace_samples` and `shade_sample` when a scene needs it, for instance to pick a moment or a random offset from the sample and not from the order of the calls, and `shade_clay_behind` to fill the extra view. The defaults call `trace_batch` and `shade_pair` as before.

To resume a long simulation, create the solver with the same settings and restore its state: `positions` and `velocities` for `Cloth` and `Strands` (pin first), for `Leaves` also the spins and orientations (`set_orientation`), `Film::state` and `set_state`, and `ShishiOdoshi::state` and `set_state` with its `strikes()`. The crate defines no file format.

## 4. The Math and Where It Lives in the Code

Each part goes from the picture to one plain sentence, then to the formula and the lines that compute it. Skip the formulas and the text still holds together. Links to lines point to v0.2.0, the links beside them to the current file.

The curves, contours and meshes in these figures are the output of the public API, not drawings of the idea. `python3 docs/figures/build.py` runs [`examples/figure_data.rs`](../examples/figure_data.rs) and draws them again. How they are drawn is written down in [`docs/figures/STYLE.md`](figures/STYLE.md).

### 4.1 Seven stages of one picture

One command draws all seven: `cargo run --release --example render_stages`. The scene is [`examples/render_stages.rs`](../examples/render_stages.rs), a ring of stone standing in water.

| &nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;Stage&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; | What it shows | Computed by |
|---|---|---|
| <img src="images/stage-distance.jpg" width="260" alt="Contour lines of equal distance around the cut ring"> | **1 Distance.** A slice through the ring. Every point knows how far the nearest surface is. | `op_smooth_union`, `fbm3` |
| <img src="images/stage-steps.jpg" width="260" alt="Bright outline around the ring where rays take many steps"> | **2 Steps.** How often each ray had to ask for the distance. Rays that graze an edge ask most. | `sphere_trace` |
| <img src="images/stage-depth.jpg" width="260" alt="Near parts of the scene bright, far parts dark"> | **3 Depth.** How far the ray went before it hit. | `Hit::t` |
| <img src="images/stage-normal.jpg" width="260" alt="Surface directions shown as colors"> | **4 Normal.** Which way the surface faces, as a color. | `estimate_normal` |
| <img src="images/stage-clay.jpg" width="260" alt="The ring as a gray clay model"> | **5 Clay.** One gray light on the same hits. | `Scene::shade_clay`, `clay_to_u8` |
| <img src="images/stage-light.jpg" width="260" alt="The ring in color, with the brightest parts burnt out"> | **6 Light.** Material, sun, sky and shadow, cut off at white. | `Scene::shade_beauty`, `soft_shadow` |
| <img src="images/stage-beauty.jpg" width="260" alt="The finished picture with soft highlights"> | **7 Beauty.** The same light through the tone curve and the dither. | `tonemap_agx`, `triangular_dither` |

Stages 5 and 7 come out of one call. It traces each sample once and hands the same hit to both shaders.

[`try_render_layers`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/render.rs#L595-L743), [`save_png`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/render.rs#L119-L123) · [`src/render.rs`](../src/render.rs)

### 4.2 Distance fields and sphere tracing

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/march-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/march-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/march-dark.svg">
  <img src="images/plates/march-light.svg" width="100%" alt="Side view of two rays leaving one eye. Circles along each ray show how far it may safely go. One ray shrinks its steps down to a rock and hits it, the other passes under a bar and misses.">
</picture></p>

A ray asks how far away the nearest surface is, and may safely walk that far. It repeats this until the distance is almost zero.

```math
\begin{aligned}
t_{i+1} &= t_i + \max\left(d_i,\ \tfrac{1}{2}\tau_i\right) \\
\tau_i &= \varepsilon\,(1 + 0.015\,t_i) \\
\text{hit when}\quad d_i &\lt \tau_i
\end{aligned}
```

$`d_i`$: distance at step $`i`$. $`t_i`$: length walked so far. $`\varepsilon`$: tolerance, which grows with $`t_i`$ because a pixel covers more of a distant surface.

The normal is the direction in which the distance grows fastest. Four samples at the corners of a tetrahedron are enough.

```math
\mathbf n = \frac{\mathbf g}{\lVert \mathbf g \rVert}, \qquad \mathbf g = \sum_{j=1}^{4} \mathbf k_j\, d(\mathbf p + \eta\,\mathbf k_j)
```

$`\mathbf k_j`$: the corners $`(1,-1,-1)`$, $`(-1,-1,1)`$, $`(-1,1,-1)`$ and $`(1,1,1)`$. $`\eta`$: offset, at least the tolerance $`\tau_i`$.

[`sphere_trace`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/sdf.rs#L363-L403), [`estimate_normal`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/sdf.rs#L506-L511) · [`src/sdf.rs`](../src/sdf.rs)

### 4.3 Smooth union

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/union-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/union-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/union-dark.svg">
  <img src="images/plates/union-light.svg" width="100%" alt="Two discs joined with three values of k. At 0 they stay apart, at 0.5 a thin neck appears, at 1.0 they melt into one body. Dashed lines mark the original discs.">
</picture></p>

Two shapes flow into each other like drops of water. $`k`$ sets how far apart they begin to notice each other.

```math
\begin{aligned}
h &= \frac{1}{2} + \frac{d_2 - d_1}{2k} \qquad (|d_2 - d_1| \lt k) \\
d &= (1-h)\,d_2 + h\,d_1 - k\,h\,(1-h)
\end{aligned}
```

$`d_1, d_2`$: the two distances. Outside the band $`|d_2-d_1| \lt k`$ the result is the smaller of the two. Where they are equal, the surface swells by $`k/4`$.

[`op_smooth_union`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/sdf.rs#L337-L353) · [`src/sdf.rs`](../src/sdf.rs)

### 4.4 Soft shadows

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/shadow-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/shadow-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/shadow-dark.svg">
  <img src="images/plates/shadow-light.svg" width="100%" alt="A ball above a floor lit at an angle. With k = 4 the shadow has a wide soft edge that grows with distance, with k = 12 a narrower one, and with k = 64 it is almost sharp. Curves below show the light on the floor.">
</picture></p>

On its way to the sun, a ray remembers how narrowly it slipped past an obstacle. A narrow miss gives half-shadow.

```math
\begin{aligned}
s &= \min\left(1,\ \min_i \frac{k\,h_i}{t_i}\right) \\
t_{i+1} &= t_i + \mathrm{clamp}(h_i,\ \Delta_{\min},\ 0.3\,t_{\max})
\end{aligned}
```

$`h_i`$: distance to the scene at length $`t_i`$. $`k`$: sharpness. $`\Delta_{\min}=\min(t_{\max}/250,\,0.02)`$. A ray closer than $`\min(t_{\max}/50000,\,10^{-4})`$ counts as blocked and returns 0.

[`soft_shadow`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/sdf.rs#L615-L651) · [`src/sdf.rs`](../src/sdf.rs)

### 4.5 Noise and clouds

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/clouds-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/clouds-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/clouds-dark.svg">
  <img src="images/plates/clouds-light.svg" width="100%" alt="Four steps from noise to a cloud: plain noise, noise faded out at the top and bottom of the layer, the part above a threshold, and the same part with its edges eaten away by finer noise.">
</picture></p>

A cloud is noise with everything thin removed. Coarse noise gives the body, a height profile gives the flat base and the round top, and finer noise eats into the edges.

```math
\begin{aligned}
F_n(\mathbf p) &= \frac{\sum_{i=0}^{n-1} 2^{-i}\, N(\mathbf p_i)}{\sum_{i=0}^{n-1} 2^{-i}} \\
\mathbf p_{i+1} &= 2.03\,\mathbf p_i + (13.7,\,-7.3,\,5.1)
\end{aligned}
```

$`N`$: smooth random values between 0 and 1 on a lattice, `value_noise3`. Each octave is about twice as fine and half as strong.

```math
\begin{aligned}
P(h) &= S(0,\,0.18,\,h) \\
&\times \bigl(1 - S(0.62,\,1,\,h)\bigr) \\
\mathbf q &= 0.018\,(\mathbf p - 0.65\,t\,\mathbf w) \\
b &= F_4(\mathbf q)\,P(h) - (1 - c) \\
r &= b - 0.18\,\bigl(1 - {} \\
&F_2(2.7\,\mathbf q + (0,\,0.03\,t,\,0))\bigr) \\
\rho &= \mathrm{clamp}(\sigma r,\ 0,\ 1.5)
\end{aligned}
```

$`h`$: height within the layer from 0 to 1. $`S`$: `smoothstep`. $`c`$: coverage. $`\mathbf w`$: wind. $`\sigma`$: `density_scale`. $`\rho`$: density. The noise is not warped by other noise.

[`value_noise3`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/math.rs#L249-L264), [`fbm`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/math.rs#L269-L291), [`shift_octave3`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/math.rs#L314-L319) · [`src/math.rs`](../src/math.rs)<br>[`CloudField::density_from`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L332-L365) · [`src/field.rs`](../src/field.rs)

### 4.6 Waves

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/waves-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/waves-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/waves-dark.svg">
  <img src="images/plates/waves-light.svg" width="100%" alt="A long swell, a shorter crossing swell and small ripples add up to one water surface. Foam appears near the crests.">
</picture></p>

The water is a sum: one long swell, one shorter swell that crosses it, and noise for the ripples. It is not a fluid simulation, so it cannot break.

```math
\begin{aligned}
\frac{y}{A} = {} & 0.65 \sin(k\,\mathbf d\cdot\mathbf x + \varphi) \\
& + 0.25 \sin(1.65\,k\,\mathbf d'\cdot\mathbf x + 1.25\,\varphi) \\
& + 0.35\left(F_3(1.4\,\mathbf x - 0.6\,t\,\mathbf d) - \tfrac{1}{2}\right)
\end{aligned}
```

$`A`$: amplitude. $`k=2\pi/\lambda`$: wave number. $`\varphi = k\,s\,t`$: phase at speed $`s`$. $`\mathbf d`$: direction. $`\mathbf d'`$: the same direction turned by about 31°. $`F_3`$: the 2D noise `fbm2` with three octaves. Foam is the product of a threshold on the main swell and a threshold on another noise.

[`WaveField::at_time`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L131-L155), [`WaveFrame::swell`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L195-L197), [`WaveFrame::ripple`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L219-L224), [`WaveFrame::foam`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L228-L232) · [`src/field.rs`](../src/field.rs)

### 4.7 The integrator and the name

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/phase-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/phase-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/phase-dark.svg">
  <img src="images/plates/phase-light.svg" width="100%" alt="A swinging weight drawn as position against speed. The explicit Euler method spirals outward and its energy grows about tenfold in 60 steps. The semi-implicit method of the engine stays on a closed loop and its energy only wobbles.">
</picture></p>

A simulation walks through time in small steps. If it updates the speed first and moves with the new speed, a swinging weight keeps swinging. With the old speed, it gains energy at every step.

```math
\begin{aligned}
\mathbf v_{n+1} &= \mathbf v_n + \mathbf a(\mathbf p_n, \mathbf v_n)\,\Delta t \\
\mathbf p_{n+1} &= \mathbf p_n + \mathbf v_{n+1}\,\Delta t
\end{aligned}
```

$`\mathbf p, \mathbf v`$: position and velocity. $`\mathbf a`$: acceleration. $`\Delta t`$: time step.

If the force depends on the position alone, this map preserves area in the plane of position and momentum. Such maps are called *symplectic*, which the name symplect3d echoes. For the unit spring in the figure, with $`\Delta t = 0.2`$, the quantity $`p^2 + v^2 - \Delta t\,p\,v`$ stays constant and the energy stays between 0.91 and 1.11 of its start. The explicit method is drawn only for comparison. The crate does not use it.

This holds for `step_with` and a force without drag. `ParticleField::step` adds the drag of the wind, which depends on the velocity, so energy is lost there on purpose. Cloth and threads use another method, described next.

[`ParticleField::step_with`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L438-L480), [`ParticleField::step`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/field.rs#L415-L421) · [`src/field.rs`](../src/field.rs)

### 4.8 Cloth and threads

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/cloth-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/cloth-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/cloth-dark.svg">
  <img src="images/plates/cloth-light.svg" width="100%" alt="Three moments of a linen sheet falling on a ball: flat, folding over it, and hanging in folds.">
</picture></p>

Cloth is a net of yarns that refuse to change their length. Every small step first lets the net fall, then pulls each whole yarn back into shape at once.

```math
\begin{aligned}
& \bigl((1+\gamma)\,J W J^{\mathsf T} + \tilde\alpha\bigr)\,\lambda \\
& \qquad = -\bigl(C + \gamma\,J\,(\mathbf x - \mathbf x_{\text{old}})\bigr) \\
& \Delta\mathbf x = W J^{\mathsf T} \lambda, \qquad \tilde\alpha = \frac{\alpha}{\Delta t^2}
\end{aligned}
```

$`C`$: how much too long each segment is. $`J`$: its derivative with respect to the positions. $`W`$: inverse masses. $`\alpha`$: compliance, the inverse of stiffness. $`\gamma`$: damping. $`\lambda`$: tension.

This is XPBD, extended position-based dynamics. Along a yarn the matrix is tridiagonal, so two sweeps solve it exactly. Afterwards the velocity is $`(\mathbf x - \mathbf x_{\text{old}})/\Delta t`$. The figure shows `Fabric::LINEN` with 41 × 41 vertices at frames 5, 13 and 45.

[`newton`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/yarn.rs#L224-L318), [`finish`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/yarn.rs#L393-L449) · [`src/yarn.rs`](../src/yarn.rs)<br>[`Cloth::step_with`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/cloth.rs#L418-L541), [`springs`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/cloth.rs#L737-L771) · [`src/cloth.rs`](../src/cloth.rs)

### 4.9 Light under the skin

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/skin-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/skin-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/skin-dark.svg">
  <img src="images/plates/skin-light.svg" width="100%" alt="Three skin tones lit from one side, each on a flat surface and on a finger. On the finger a reddish light leaks past the edge of the shadow. Curves show that red travels farthest.">
</picture></p>

Light enters skin, wanders and leaves somewhere else. Red travels farthest, so the edge of a shadow on a finger glows red.

```math
\begin{aligned}
E(\cos\theta,\,\kappa) &= \sum_{l} c_l\, P_l(\cos\theta) \\
&\qquad \times R\!\left(\kappa\sqrt{l(l+1)}\right) \\
\max(0, x) &= \sum_{l} c_l\, P_l(x)
\end{aligned}
```

$`\theta`$: angle between the normal and the light. $`\kappa`$: mean curvature. $`P_l`$: Legendre polynomials. $`R(k)`$: share of light that a flat stack of layers returns when the light varies with the spatial frequency $`k`$. The sum is computed up to $`l=128`$, and the rest is damped equally.

In each layer the light fades at the rate

```math
q = \sqrt{3\,\mu_a\,(\mu_a + \mu_s') + k^2}
```

$`\mu_a`$: absorption. $`\mu_s'`$: reduced scattering. The figure compares a flat surface with a finger of 8 mm radius for the presets `Skin::LIGHT`, `MEDIUM` and `DARK`.

[`Subsurface::new`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/subsurface.rs#L178-L262), [`Subsurface::diffuse`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/subsurface.rs#L274-L284), [`exitance`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/subsurface.rs#L57-L90) · [`src/subsurface.rs`](../src/subsurface.rs)

### 4.10 Shishi-odoshi

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/shishi-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/shishi-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/shishi-dark.svg">
  <img src="images/plates/shishi-light.svg" width="100%" alt="A bamboo tube fills, tips and knocks on a stone. Below, its tilt over 28 seconds and the sound of each knock, computed by the same simulation.">
</picture></p>

Water collects near the mouth until its weight wins. The tube tips, empties and falls back on the stone. The speed of that fall decides how loud and how bright the knock is.

```math
\begin{aligned}
I\,\dot\omega = {} & g\,\bigl(M\cos\theta \\
& \quad - \rho\,(X\cos\theta - Y\sin\theta)\bigr) \\
& - \text{losses} \\
\dot V = {} & Q_{\text{in}} - \tfrac{1}{2} A \sqrt{g h}
\end{aligned}
```

$`\theta, \omega`$: tilt and its speed. $`I`$: inertia of the tube and the water. $`M`$: mass moment of the tube about the hinge. $`X, Y`$: first moments of the water volume $`V`$. $`\rho`$: density of water. $`A`$: open cross-section above the lip. $`h`$: height of the water above the lip. The losses are the momentum carried by the water and dry friction in the hinge. A midpoint step advances the equations.

```math
\begin{aligned}
\delta &= \left(\frac{5\,m v^2}{4K}\right)^{2/5} \\
T &= 2.943\,\frac{\delta}{v} \\
s(t) &= m v\,(1+e) \\
&\times \sum_i g_i\, e^{-6.908\,t/T_i} \sin(2\pi f_i t)
\end{aligned}
```

$`m, v`$: effective mass and speed at the contact. $`K`$: stiffness of a Hertz contact. $`\delta`$: depth of the dent. $`T`$: duration of the contact. $`e`$: restitution. $`f_i, T_i, g_i`$: frequency, 60 dB decay time and gain of each resonance. The formula for $`s`$ is for a very short blow. A longer contact is spread over $`T`$ and mutes the high resonances.

In the figure 0.1 L/s flow into `Tube::BAMBOO` while it is raised. It tips at about 0.54 L and knocks about every 7.2 s.

[`rates`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/shishi_odoshi.rs#L823-L853), [`midpoint`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/shishi_odoshi.rs#L856-L872), [`spill`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/shishi_odoshi.rs#L809-L818), [`Strike::blow`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/shishi_odoshi.rs#L227-L237), [`Tube::modes`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/shishi_odoshi.rs#L126-L155) · [`src/shishi_odoshi.rs`](../src/shishi_odoshi.rs)<br>[`ring`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/audio.rs#L276-L358) · [`src/audio.rs`](../src/audio.rs)

### 4.11 Tone curve

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/tone-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/tone-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/tone-dark.svg">
  <img src="images/plates/tone-light.svg" width="100%" alt="Pixel value against brightness. Plain clipping reaches white abruptly, the tone curve bends into it. Below, an orange light grows brighter: clipped it turns to a flat yellow, with the tone curve it fades to white.">
</picture></p>

A screen has a brightest white, a sunset does not. The curve bends bright light gently toward white instead of cutting it off, and color fades on the way.

```math
\begin{aligned}
y &= \frac{x\,(2.51\,x + 0.03)}{x\,(2.43\,x + 0.59) + 0.14} \\
e &= \max(u - 0.94,\ 0) \\
z &= \min(u,\,0.94) + \frac{0.06\,e}{e + 0.06}
\end{aligned}
```

$`x`$: linear color after a matrix that mixes the channels slightly. $`u`$: $`y`$ after a second matrix that undoes most of the mixing. $`z`$: value for the sRGB encoding. The mixing is what lets a saturated light turn white. The curve is inspired by AgX and is not the AgX transform of other software. However bright the light, a pixel ends at about 252 of 255 before dither.

Clay uses a simpler curve on its single luminance $`L`$:

```math
\text{Clay} = \frac{L}{1 + L}
```

[`tonemap_agx`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/color.rs#L11-L33), [`clay_to_u8`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/color.rs#L79-L86) · [`src/color.rs`](../src/color.rs)

### 4.12 Dither

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/dither-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/dither-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/dither-dark.svg">
  <img src="images/plates/dither-light.svg" width="100%" alt="A smooth gradient rounded to three grays shows hard steps. With noise added before rounding, the average of each column follows the gradient. The noise has a triangular distribution from -1 to 1 level.">
</picture></p>

A screen knows 256 levels per channel, and a smooth sky shows the steps between them. A little noise before rounding trades the steps for fine grain.

```math
\begin{aligned}
v &= \mathrm{round}\bigl(255\,s + u_1 - u_2\bigr) \\
p(x) &= 1 - |x| \quad (|x| \le 1)
\end{aligned}
```

$`s`$: encoded value from 0 to 1. $`u_1, u_2`$: two independent hashes of the pixel and the frame, uniform from 0 to 1. $`p`$: density of their difference, a triangle. All three channels get the same noise, so gray stays gray and Clay keeps `R == G == B`.

[`triangular_dither`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/color.rs#L58-L64), [`clay_to_u8`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/color.rs#L79-L86) · [`src/color.rs`](../src/color.rs)

### 4.13 Light through water

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/refraction-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/refraction-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/refraction-dark.svg">
  <img src="images/plates/refraction-light.svg" width="100%" alt="Side view of parallel sun rays bending at a wavy water surface and gathering into bright stripes on the floor. Below, the light on the floor as a curve with sharp peaks above the level of flat water.">
</picture></p>

A ray that meets water partly bounces off and partly bends. Where bent rays crowd together, the floor is bright.

```math
\begin{aligned}
\mathbf t &= \eta\,\mathbf d + (\eta\,c_i - c_t)\,\mathbf m \\
c_t &= \sqrt{1 - \eta^2 (1 - c_i^2)}
\end{aligned}
```

```math
\begin{aligned}
s &= \frac{\eta\,c_i - c_t}{\eta\,c_i + c_t}, \quad p = \frac{c_i - \eta\,c_t}{c_i + \eta\,c_t} \\
R &= \tfrac{1}{2}\,(s^2 + p^2)
\end{aligned}
```

```math
T(\ell) = e^{-a\,\ell}
```

$`\mathbf d`$: direction of the ray. $`\mathbf m`$: normal of the surface, facing the ray. $`\eta`$: ratio of the refractive indices, $`1/1.333`$ into water. $`c_i, c_t`$: cosines to the normal before and after. $`R`$: share that is mirrored. When the root has no value, all light is mirrored. $`T`$: share left after $`\ell`$ meters, with the absorption $`a`$ per color. The pattern on the floor is the light that arrives under waves divided by the light under flat water.

[`ClearMedium::split`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/refraction.rs#L75-L117), [`transmittance`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/refraction.rs#L121-L137), [`caustics`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/caustics.rs#L414-L430) · [`src/refraction.rs`](../src/refraction.rs), [`src/caustics.rs`](../src/caustics.rs)

Not modeled: the second refraction on the way back, shadows of waves, absorption and scattering on the way to the floor, and objects standing on the floor.

### 4.14 Waves of the sea

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/sea-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/sea-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/sea-dark.svg">
  <img src="images/plates/sea-light.svg" width="100%" alt="Speed of water waves over their length, on logarithmic scales. The slowest waves are 1.8 cm long. Longer waves run faster, without limit in deep water and up to about 3 m per second in water 1 m deep.">
</picture></p>

Long waves outrun short ones. That is why a sea made of many lengths keeps changing its shape.

```math
\omega^2 = (g\,k + \sigma\,k^3)\tanh(k\,h)
```

```math
\hat z(\mathbf k, t) = \hat z_0(\mathbf k)\,e^{-i\omega t} + \overline{\hat z_0(-\mathbf k)}\,e^{+i\omega t}
```

$`k`$: wave number, $`2\pi`$ over the length. $`\omega`$: angular frequency, so a crest runs at $`\omega/k`$. $`g = 9.81`$ m/s², $`\sigma = 7.2\cdot10^{-5}`$ m³/s² for surface tension, $`h`$: depth. $`\hat z`$: amplitude of one wave, turned to the time $`t`$. An FFT adds all of them into a tile that repeats (Tessendorf, 2001), so any time can be computed directly.

[`angular_frequency`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/sea.rs#L111-L122), [`Waves::at_time`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/sea.rs#L381-L420) · [`src/sea.rs`](../src/sea.rs)

Not modeled: waves acting on each other, breaking, and sideways motion that sharpens crests.

### 4.15 Light in smoke

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/smoke-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/smoke-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/smoke-dark.svg">
  <img src="images/plates/smoke-light.svg" width="100%" alt="Left, a cut through a ball of smoke lit from the upper left, brightest where the sun enters. Right, along one ray, the light gathered rises while the share of light from behind falls.">
</picture></p>

A ray walks through the smoke step by step. Each step adds the light it scatters and hides a part of what lies behind.

```math
\begin{aligned}
T_i &= \exp\Bigl(-\sum_{j \le i} \kappa_j\,\Delta_j\Bigr) \\
L &= \sum_i S_i\,\bigl(T_{i-1} - T_i\bigr)
\end{aligned}
```

```math
p(\cos\theta) = \frac{1 - a^2}{4\pi\,(1 + a^2 - 2a\cos\theta)^{3/2}}
```

$`\kappa_j`$: how strongly the smoke in step $`j`$ takes light away, per meter. $`\Delta_j`$: length of the step. $`T_i`$: share of light from behind that passes the first $`i`$ steps. $`S_i`$: light that the smoke there sends toward the eye, from the sun after its own shadow and from the sky and the ground. $`p`$: how much of the sunlight turns by the angle $`\theta`$, where $`a`$ favors forward or backward. Light is scattered once.

[`Medium::march`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/medium.rs#L278-L370), [`henyey_greenstein`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/medium.rs#L374-L379) · [`src/medium.rs`](../src/medium.rs)

### 4.16 Air that keeps its volume

Air that flows into a cell must flow out again. After moving and pushing it, the solver finds a pressure that restores this.

```math
\begin{aligned}
\sum_{n} (q_n - q_c) &= \sum_{f} u^{*}_f \\
u_f &= u^{*}_f - (q_{\text{high}} - q_{\text{low}})
\end{aligned}
```

$`u^{*}_f`$: velocity through face $`f`$ before the correction, counted outward in the first line. $`q`$: pressure, scaled to the units of the velocity, in cell $`c`$ and its neighbors $`n`$. Walls let nothing through, and beyond an open side $`q`$ is zero. A multigrid solver runs four V-cycles, so a small rest remains.

[`FluidGrid::project`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/fluid.rs#L473-L517), [`solve`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/fluid.rs#L1004-L1022) · [`src/fluid.rs`](../src/fluid.rs)

Not modeled: settling of grains, viscosity and obstacles inside the box.

### 4.17 Rocks in contact

At every point of contact the solver gives a small push, just enough to stop the bodies from moving into each other, and repeats until the pushes agree.

```math
\begin{aligned}
j &\leftarrow \max\Bigl(j + \frac{v^{+} - v_n}{m_n},\ 0\Bigr) \\
\lVert \mathbf j_t \rVert &\le \mu\,j
\end{aligned}
```

$`j`$: push along the contact normal, never a pull. $`v_n`$: speed at which the two points separate. $`m_n`$: how much $`v_n`$ changes per unit of push, from the masses and the rotational inertia. $`v^{+}`$: speed to reach, the approach speed times the restitution if the hit is faster than 0.5 m/s, otherwise zero. $`\mathbf j_t`$: friction, at most $`\mu`$ times the push. There are 16 rounds.

[`solve`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/rigid.rs#L867-L935) · [`src/rigid.rs`](../src/rigid.rs)

### 4.18 Motion blur

A camera sees a short stretch of time, not an instant. Each sample of a pixel takes its own moment in it.

```math
\begin{aligned}
t_s &= \frac{f\,k + s}{r\,k}, \quad k = N\,d \\
C &= \frac{1}{N} \sum_{s=0}^{N-1} C_s(t_s)
\end{aligned}
```

$`f`$: frame number. $`r`$: frames per second. $`N`$: samples per pixel. $`d`$: 360 degrees over the shutter angle, 2 for half a frame. $`s`$: sample number. $`C`$: color of the pixel. The moment follows from the sample number alone, so the picture does not depend on threads.

[`Exposure::prepare`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/render.rs#L412-L429), [`RenderOptions::shutter`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/render.rs#L215-L235) · [`src/render.rs`](../src/render.rs)

### 4.19 Finding the first triangle

A tree of boxes rules out almost every triangle. For the few that remain, the ray is turned into the z axis, and the signs of three areas tell whether it passes inside.

```math
\begin{aligned}
x' &= x - \frac{d_x}{d_z}\,z, \quad y' = y - \frac{d_y}{d_z}\,z \\
U &= c'_x\,b'_y - c'_y\,b'_x \\
V &= a'_x\,c'_y - a'_y\,c'_x \\
W &= b'_x\,a'_y - b'_y\,a'_x \\
t &= \frac{U a_z + V b_z + W c_z}{(U + V + W)\,d_z}
\end{aligned}
```

$`d`$: direction of the ray, with $`z`$ the axis where it is largest. $`a, b, c`$: corners of the triangle as seen from the origin of the ray. $`a', b', c'`$: the same corners after the shear. $`U, V, W`$: signed areas facing $`a, b, c`$. The ray hits if no two have opposite signs and their sum is not zero. $`t`$: distance along the ray. Two triangles compute the same bits for a shared edge, so no ray slips between them (Woop, Benthin and Wald, 2013). The tree skips a box that the ray misses or enters beyond the nearest hit so far.

[`ray_triangle`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/bvh.rs#L403-L450), [`Bvh::closest`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/bvh.rs#L91-L110), [`Bvh::walk`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/bvh.rs#L126-L185) · [`src/bvh.rs`](../src/bvh.rs)

Not modeled: moving a finished tree, and building it on several threads.

### 4.20 Colors of a soap film

Light bounces off both faces of a film. The two reflections add up or cancel, depending on the wavelength, so a thickness has a color.

```math
\begin{aligned}
\cos\theta_t &= \sqrt{1 - \sin^2\theta / n^2} \\
\delta &= \frac{4\pi\,n\,h \cos\theta_t}{\lambda} \\
R &= \frac{4r \sin^2(\delta/2)}{(1 - r)^2 + 4r \sin^2(\delta/2)}
\end{aligned}
```

$`\theta`$: angle of view from the normal, in the gas. $`\theta_t`$: the same angle inside the film. $`n`$: refractive index. $`h`$: thickness. $`\lambda`$: wavelength. $`\delta`$: phase between the two reflections. $`r`$: share that one face mirrors, by Fresnel's law, for each of the two polarizations. $`R`$: share that the film mirrors. The engine averages the two polarizations, weighs $`R`$ over the visible wavelengths with the CIE 1931 color matching functions and tabulates the result once.

[`FilmReflectance::at`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/foam.rs#L219-L231), [`airy`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/foam.rs#L111-L119), [`polarized`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/foam.rs#L234-L256) · [`src/foam.rs`](../src/foam.rs)

Not accurate for cosines below 0.05. Not modeled: absorption in the film.

### 4.21 Motion on the screen

The scene knows where each surface point will be. That gives the motion of every pixel exactly, without estimating it from two pictures.

```math
\begin{aligned}
\mathbf f &= \Pi_{t'}(\mathbf X_{t'}) - \mathbf p \\
E &= \bigl|\, I_{t'}(\mathbf p + \mathbf f) - I_t(\mathbf p) \,\bigr|
\end{aligned}
```

$`\mathbf p`$: center of a pixel. $`\mathbf X_{t'}`$: position at the next frame of the point that the pixel shows now. $`\Pi_{t'}`$: projection by the camera of that frame. $`\mathbf f`$: motion in pixels. The point counts as visible if a second ray finds the same surface ID within 5 mm plus 0.2% of the distance. $`I`$: color of a picture, and $`E`$: what remains after undoing the motion. `qa_diagnostics.py` reports the mean of $`E`$ for each surface, a measure of flicker.

[`Pass::trace`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/motion.rs#L244-L316), [`Scene::position_at`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/src/render.rs#L517-L520), [`temporal_difference`](https://github.com/tuzuminami/symplect3d/blob/v0.2.0/scripts/qa_diagnostics.py#L166-L186) · [`src/motion.rs`](../src/motion.rs), [`scripts/qa_diagnostics.py`](../scripts/qa_diagnostics.py)

`--motion-background` adds approximate motion for water, sky and clouds. `--motion-backward` gives the same to the previous frame. `--motion-masks` marks the pixels where $`E`$ is meaningful: a pixel at an edge mixes foreground and background, and a hidden one has nothing to compare with. These options follow findings that @kininarunote34 (きになるノート LAB) reported from a verification on Linux.

Not modeled: motion of shadows, reflections, foam and dither.

## 5. Architecture & Core Invariants (AI Agent Contract)

`ComputeBackend::try_for_each_mut` dispatches host kernels over disjoint image rows or blocks of particle data. If several items fail, it returns the error with the lowest index at any thread count. `ParticleField::step_with` accepts a custom acceleration function, updates velocity before position and preserves the previous state if any update is non-finite. These closures run only on the CPU. GPU kernels are written in WGSL and start through `gpu::Gpu`.

Override `Scene::prepare_frame` to build a `render::SceneFrame` once per validated render. Carry state for `cfg.time_sec()` in the frame so concurrent renders can use different times. The default calls the existing scene methods. The pole scene uses `sdf::CapsuleBatch` to test four wire segments of equal radius together. The shore uses `WaveField::at_time` to share swell directions and phase offsets across height and foam queries. Override `SceneFrame::trace_batch` to trace neighboring rays together. The shore uses it to march four rays at a time in vector lanes.

Use `sdf::SdfSample::union_bounded` to skip an expensive field when its lower bound is at least the current distance. Include motion and procedural displacement in the bound. If the bound can overestimate the distance, use `union`.

For low-frequency 2D noise along a ray, create one `math::Fbm2Memo` per ray inside `trace_primary`. It returns the bits of `fbm2`, evaluates up to four octaves together and reuses the hashed lattice corners until a step leaves the cell. If most steps change cell, plain `fbm2` is faster.

`cloth::Cloth` simulates a rectangular sheet of a `cloth::Fabric`. The presets `SILK`, `LINEN`, `COTTON` and `WOOL` hold representative SI values that do not depend on the grid, and `Fabric::wet` soaks any fabric. `Cloth::step_with` takes the air velocity and the collider as closures, so `WindField::sample` and any scene SDF fit directly. Each substep solves stretch and bending along whole yarns with direct solvers and shear with one Gauss–Seidel sweep. The solver works on fixed blocks of eight yarns and uses only exactly rounded operations, so the thread count cannot change a bit. A failed step leaves the state unchanged. The cloth does not collide with itself, and colliders count as static within a step. Raise `substeps` in strong wind, or the yarns stretch too far. In a gusty wind of 5 m/s a 1 m sheet of 41×41 vertices stretched by up to 32% with the default 16 substeps and 14% with 64.

`cloth::LayeredClothWorld` dresses a moving body in several sheets. Each `ClothLayer` has its own `Fabric`, such as a thin blouse under stiff `DENIM`; the tests use stiffnesses 22 to 35 times apart. A `BodyCollider` is a triangle mesh whose vertices get new positions in every step; it moves the cloth, but the cloth does not move it. Sheets touch and rub against the body, each other and, unless switched off, themselves. Vertices can be pinned, given targets or attached to the body. Every iteration of the solver shortens its moves before two surfaces meet, so nothing crosses, however large the step. `count_body_penetrations` and `count_layer_intersections` prove this for the `f32` positions of a finished frame, and `layer_mesh` and `body_mesh` give the meshes to draw. If the cloth leaves no room for the body within `max_iterations`, or pinned vertices are still on their way by then, the step fails and changes nothing. It also fails if a pinned vertex would pass through the body or through pinned parts of the cloth when all of them move straight and evenly during the step; use shorter steps for such motions. The thread count cannot change a bit. All sheets have to start apart, and every triangle of the cloth and the body needs an area. Raise `iterations` for stiff fabrics, which otherwise stretch more than their properties say. The solver costs far more than `Cloth`, which remains the choice for a single sheet over an SDF.

`cloth::SkinnedClothWorld` joins this with `skinning`. It takes a `Skeleton`, the body with its `SkinWeights` and garments with weights of their own, for example from `SkinWeights::transfer`, all in the bind pose. Every `step` takes a pose. The body follows its bones, and each garment vertex has a `SkinFollow` mode: `Fixed` pins it to its skinned position, `Pulled(rate)` lets it move as cloth but draws it there like a damped spring, and `Free` leaves it to the solver. Fix a waistband or a shoulder seam and lower the rate over the next few rows, for example from 150/s to 20/s; without this, the cloth folds sharply along the border. A pulled vertex that nothing else holds sags by gravity / rate², which is 25 mm at 20/s. `LayeredClothWorld::pull` offers the same pull without a skeleton. If a change of pose is too large for one step, the step is halved, up to 64 parts, at places that depend only on the state and the input; `SkinnedClothReport::parts` counts them. If that fails too, nothing changes. Within a part the vertices move in straight lines, so give poses at the frame rate or more often. The poses in between divide the vector `axis * radians` of each bone evenly. If your poses come from quaternions, keep the axis and the angle continuous from frame to frame: a quaternion and its negative are the same turn, but one may read as 10° and the other as 350° about the opposite axis, and then the bone goes the long way round. Some poses leave no room at all, and then the step fails however short its parts are: when fixed vertices would end up in the body, as may happen beside a bent elbow, or when the body closes on the cloth between two of its parts. Keep fixed vertices away from such joints, and check that `pin_error` is 0.

`strand::Strands` simulates threads, hair and wires made of one `strand::Fiber`. The presets `HAIR`, `SILK`, `COTTON`, `WOOL` and `NYLON` hold representative SI values, and `Fiber::solid` derives a round filament from its diameter, density and Young's modulus. Strands may differ in length but have the same number of vertices. `Strands::step_with` takes the air velocity and the collider as closures and solves stretch and bending with the direct solvers of the cloth. Segments can turn far within a substep, so the stretch solve repeats until every length or tension is within 1%. A geometric pass bounds what is left in a storm. With 49 vertices and 16 substeps, threads 0.7 m long stretched by at most 2.1% in gusty winds of 5 and 30 m/s. Hitting a ball at 5 m/s stretched single segments by up to 12% for a moment, or 3% with 64 substeps. The air acts on a round cylinder whose drag coefficient depends on the Reynolds number. The solver works on fixed groups of eight strands and uses only exactly rounded operations, so the thread count cannot change a bit. A failed step leaves the state unchanged. Only vertices touch colliders, so keep the segments shorter than the curves they wrap around. `Strands::step_with` models no contact between strands and no twist. `Strands::step_with_contacts` adds contact with friction, `Strands::step_twisted` adds twist, and `rope` lays a rope. The rest shape is always straight.

To draw strands, pass `Strands::segments` to `sdf::CapsuleTree`. It finds the nearest of thousands of capsules with a common radius and returns the bits of a search through all of them. `CapsuleTree::distance_below` skips most of the tree when another surface is closer.

`subsurface::Subsurface` replaces the diffuse term of `LightingRig::shade_beauty` for translucent bodies. Build it once per material, not per pixel. `subsurface::Skin` derives its layers from melanin, blood, oxygenation and epidermis thickness, with the presets `LIGHT`, `MEDIUM` and `DARK`. `Subsurface::new` accepts any other stack of `Layer`s in SI units, such as wax. It solves the diffusion equation per spatial frequency and stores two tables, so `Subsurface::shade` needs only lookups. Scene lengths must be in meters. Take the normal and mean curvature from `sdf::normal_and_curvature`, and the thickness from `sdf::path_inside` along the inward normal. Leave the body's own shadow out of `shadow`, because it would cut off the light behind the terminator. Compared with a random walk through the same layers, flat light skin came out 4–9% too bright. The lit side of a ball agreed within 5% at a radius of 10 mm. At 4 mm red was 9–22% too dark.

`refraction::ClearMedium` splits a ray at the surface of water or another clear medium, and `caustics::caustics` computes the pattern of light on the floor. `sea::Sea` builds waves of many lengths, and `heightmap::HeightMap` lets rays find such a surface up to the horizon. `medium::DensityGrid` and `medium::Medium` hold smoke, dust or cloud and march rays through it. `fluid::FluidGrid` moves air and the grains it carries in a box, and `rigid::RigidWorld` moves convex rigid bodies with contact, friction and bounce. Each of these states its limits in its own documentation.

`snow::Snowfall` places the clustered flakes of wet snow at any time, without the frames before it, in `SnowLayer` boxes from near to far. `Snowfall::frame` returns a `SnowFrame` whose `hit` belongs in `Scene::trace_primary`. `Snowfall::cover` derives a `SnowCover` from the same flakes: `mask` blends snow over surfaces that face up, and `depth` belongs in the geometry that both passes share. `SnowSurface` shades a `Snowpack` with light from below its surface and with `Sparkle` glints, which keep the mean light at any distance. Flakes do not collide or notice obstacles, and lying snow does not melt or slide.

For a clear cove, `ClearMedium::mediterranean_turquoise` and `mediterranean_emerald` add dissolved matter to pure water. The amounts are plausible and were not measured at a place. `material::limestone_material` is dry pale stone, and `Material::wetted` darkens and smooths any material for a wetness such as that of `shore::Whitewater::wetness`.

`bvh::Bvh` finds the nearest box, triangle or placed copy along a ray, and `bvh::ray_triangle` leaves no gaps between neighboring triangles. `Cloth::refined_mesh` gives a finer mesh of a sheet for such drawing. `foam::FilmReflectance` gives the color of a soap film, and `foam::Lather` moves the bubbles of a lather on a wall. `motion::try_render_motion` computes the motion of each pixel to the next frame from `Scene::position_at`.

`film::Film` covers a flat patch with a thin layer of one `film::Liquid` on a grid of square cells. The presets `WATER`, `SALIVA`, `MUCUS` and `SHAMPOO` hold representative SI values, and `Liquid::simple` builds a liquid whose viscosity does not depend on shear. The patch has its own frame with X to the right, Y up along the surface and Z out of it, so the direction of gravity makes it a wall, a floor or a ceiling. `Film::set_relief` adds gentle bumps, `Film::pour` adds liquid at once, and the closure of `Film::step_with` returns the thickness that lands per second. Edges are walls unless `Drains` opens them. The solver averages velocity over the depth and includes gravity, surface tension, inertia and the drag of the wall. Tests match the falling film of Nusselt and Ellis within 0.1%, the draining wall of Jeffreys within 1%, the front of a sheet on a dry wall after Huppert within 3% and the levelling of ripples within 1%. It chooses its own substeps and conserves volume up to rounding. With surface tension their number grows with the square of the cells per meter and with the root of the greatest thickness, so use cells of 1 mm or more for thick liquids. Only exactly rounded operations are used, so the thread count cannot change a bit. A failed step leaves the state unchanged. In `film` the liquid wets everything, so it does not bead. Drops that fall and threads between two surfaces are modeled separately by `drip::Drip`.

To draw a film, add `Film::sample` to the height of the surface below it. It returns a smooth thickness and its slope at any position of the patch.

`leaf::Leaves` simulates a swarm of one `leaf::Leaf` species, each leaf a rigid elliptical plate with six degrees of freedom. The presets `MAPLE`, `GINKGO`, `CAMPHOR` and `BAMBOO` hold representative SI values. `Leaves::step_with` takes the air velocity and the collider as closures, like the cloth. Leaves are scattered, so pass `WindField::sample` rather than `at_time`. The air follows the quasi-steady model of Andersen, Pesavento and Wang (2005), extended to three dimensions with the added mass of an elliptical disc. Light discs flutter and heavy ones tumble. Against three aluminium plates measured in water, the mean speed across agreed within 20%, and the sinking speed and spin within a factor of two. The default of 16 substeps per frame suits winds up to about 10 m/s. Use 64 in a storm, or light leaves tumble too slowly. The solver works on fixed groups of eight leaves and uses only exactly rounded operations, so the thread count cannot change a bit. A failed step leaves the state unchanged. `Leaves::step_with` has no contact between leaves; `Leaves::step_with_contacts` adds it, and `foliage` gives their outlines, veins and translucency. Leaves do not bend or shed vortices. `Leaves::to_blade` maps a world position into the frame of a leaf, where `sdf::sd_leaf_y` or any other SDF can give it a shape.

`gpu::Gpu` runs WGSL kernels and needs the cargo feature `wgpu`. `Gpu::open` picks a hardware GPU and compares its noise with the CPU at 1,024 points before any use. If there is no such GPU it returns an error, and the caller can use the CPU for the same bits. `Gpu::step_particles` matches `ParticleField::step` bit for bit and keeps the particles on the GPU between steps, so pass many time values at once. `Gpu::fbm3` evaluates noise at many points.

`Gpu::render` draws a built-in scene, with any values in its public fields, and returns the same `DualRenderOutput` as the CPU. It uses plain `f32` and is only close to the CPU. `RenderOptions` other than the region, the shutter, the moving camera, the exposure and the tone mapper return an error. `qa::ParityReport::compare` measures how far two renders of one frame are apart.

For large batches, call `Gpu::check_particle_batch(particles, steps)` before allocating the field and time array. It checks device size limits. If a step is rejected, check the input before retrying. The CPU wrapper `ParticleField::step` panics on invalid updates.

Compile custom WGSL modules with `Gpu::kernel` and call `Gpu::launch` on the **same `Gpu` instance**. Supply at least one data word when both the item count and pass count are positive. Keep every access in bounds. An item may write only words that no other item reads or writes. If a kernel rejects items, the error names the lowest item of the first failing pass, and the input stays unchanged.

Do not write bare `f32` operations in a kernel whose bits matter. WGSL lets each driver flush subnormals, fuse a product with a sum and choose the rounding direction. Add one of these two modules to the kernel instead. Both offer the same functions and return the bits of the CPU:

- `gpu::EXACT` computes IEEE 754 addition, subtraction, multiplication, division and square roots from `u32` operations, which have exactly one result on every GPU. This costs tens of integer operations per `f32` operation.
- `gpu::NATIVE` adds, subtracts and multiplies with native `f32`, which is faster. It hides every result from the compiler, so that drivers cannot fuse or reorder operations, and it marks items whose results flushing or overflow could change. Those items run again with `gpu::EXACT` in the same pass.

A kernel on `gpu::NATIVE` must contain `if retry(item) { return; }` after its last arithmetic and before its first write or call of `fail`. A kernel without this line is rejected as soon as a result is doubtful. `Gpu::open` compares the rounding of the device with the CPU on 12,688 operand pairs. If one differs, `Gpu::native` returns false and `gpu::EXACT` replaces the module. To compare speeds, `Gpu::set_native(false)` does the same.

`gpu::NOISE` works with either module. `Gpu::fbm3` and `Gpu::step_particles` use `gpu::NATIVE`. The WGSL files repeat the operations of `math::fbm3`, `WindField` and `ParticleField::step` in the same order, so change both sides together.

### Coupling water, motion and sound

Start with `shishi_odoshi::ShishiOdoshi::new(Tube::BAMBOO)`. The closure passed to `step_with` receives time in seconds and tilt in radians once per substep. Return the flow reaching the mouth in m³/s, including zero when the stream misses. `TubeStep::default()` advances 1/30 s in 32 substeps. The solver assumes a level water surface and ignores the incoming jet's momentum. `Tube::tipping_volume` assumes a frictionless hinge. Friction delays the actual tip. A failed step preserves the previous state.

Use `angle()`, `water_level()` and `outflow()` for drawing. `poured()` counts the total volume spilled. Convert `strikes()` with `Strike::blow`, pass the blows and `Tube::modes()` to `audio::ring`, then pan its 48 kHz mono samples to stereo for `audio::save_wav`. The resonances model the wall and the air in the empty chamber. Damping is estimated. The solver and audio run on one CPU thread each.

`audio::save_wav` brings every sound to the same level. To keep the levels of several sounds relative to each other, write them with `audio::save_wav_unscaled`, which applies no gain and counts the samples that it had to clip. `audio::save_wav_at_loudness` applies one gain that reaches a `LoudnessTarget` in LUFS without exceeding a true peak in dBTP. The limit takes priority, and nothing is compressed. The true peak comes from the short filter of the recommendation, which reads low for sound that is strong above 20 kHz, so set a lower limit there. The difference from a longer filter depends on the sound and has no general bound. The loudness is checked after rounding to 24 bits, because rounding can move a quiet part across a gate of the recommendation. `audio::measure_loudness` returns the integrated loudness of ITU-R BS.1770-4, the greatest loudness over 3 s and 400 ms and the true peak. Knocks and clicks shorter than 400 ms have no integrated loudness. For them use `LoudnessMeasure::Brief`, the loudest 100 ms, which is a measure of this library and not of the recommendation. All of this runs on one thread and gives the same bits on every platform.

`audio::synthesize_sfx` makes the sound of a single event without a simulation: a blow on stone, wood, metal or glass, a step on concrete, limestone, basalt or snow, a drop or a splash of water, or cloth that rustles. `SfxParams` holds the strength, the size and the seed. Harder events are louder, larger ones are lower, and each seed gives a slightly different sound. `FootstepGround::from_surface` finds the ground for a `surface::SurfaceKind` and returns `None` for plaster and fabric. The event is at the first sample, so put that sample at the time of the contact in the picture. The level is part of the result, so save it with `save_wav_unscaled`. `cargo run --release --example sfx_audition` writes every effect into one WAV and prints when each one starts. The effects are models that were fitted to no recording. The project owner listened to audition audio of them and judged it favorably as a whole. Neither the single sounds nor a mix has been judged.

`symplect3d sfx` offers these effects and the ambiences of the `audio` command as a catalog. `sfx list` shows all of them, `sfx inspect` shows one with its uses, its settings and its values, and `sfx render` also writes the WAV.

```bash
./target/release/symplect3d sfx list
./target/release/symplect3d sfx inspect footstep_snow --strength 0.4 --wetness 0.5
./target/release/symplect3d sfx render impact_stone --size 2 --seed 7 --out ./out/stone.wav
./target/release/symplect3d sfx list --json > ./out/sounds.json
```

With `--json` the output is one JSON document with a `schema_version`. [`sound-catalog.schema.json`](sound-catalog.schema.json) describes its fields. `sfx render` also gives the `path` of the WAV file. Later releases may add new values where the schema lists the known ones, such as `category`, so accept unknown values there. The words, such as `good_for`, `avoid`, `tags` and `layers`, are fixed, and no person has checked them by ear. Everything under `measured` comes from the samples of the file that `sfx render` writes with the same settings: the length, the onset, the peak, the end of the decay, the loudness, the true peak and the spectrum. The exception is `sync_s`, the time of the event, which is known from the synthesis. It is 0 for every effect and `null` for the ambiences. `start_s` is where the sound itself begins, which for water is some milliseconds later. In a library use `audio::SoundEntry::all`, `Sound::measure`, `Sound::save_wav` and `audio::measure_catalog`. The numbers do not show how a sound is heard: listen before you choose.

`audio::SoundTimeline` puts effects at the times of events over ambiences and mixes them in stereo. A `SoundEvent` has a time, a `Sound`, a gain and, if it has one, a place in the world. A `SoundBed` is an ambience for the whole length. `mix` asks for a `Listener` at the time of each event, which `Listener::from(&camera)` makes from a camera. The level falls by 6 dB for each doubling of the distance beyond `reference_distance`, and the direction sets the levels of both channels at constant power. Echoes, the delay of sound in air and a difference between front and back are left out. Each sound starts at the frame closest to its event. `SoundMix::events` lists the frame, the gains and the status of each one: whole, cut by an end of the mix, outside of it, or left out because more than `max_voices` would sound at once. The mix can exceed full scale, so write it with `save_wav_at_loudness`, which limits the true peak.

`rigid::impacts` finds the collisions in the contacts of a `RigidWorld`. The corners of a box that lands flat make one `Impact`, and `Impact::sound` turns it into a `SoundEvent` whose strength follows the speed. `Gait::strikes` lists the times and the feet of the steps in an interval. For drops, splashes and cloth, pass the times yourself. The order of the events does not matter, and the samples have the same bits at any number of threads. Nobody has judged a mix by ear yet.

To choose a sound, start from what touches what:

1. Take the material of the struck object from the `impact_*` sounds and the ground from the `footstep_*` sounds. Read `good_for` and `avoid` in `sfx inspect` before you decide. Stone that lands on snow, for example, is not `impact_stone`.
2. Take the strength from the speed or the height of the fall, relative to the hardest event of the scene, and the size from the length of the object, relative to an ordinary one. Then the sounds of a scene differ for the same reasons as its events. The strength has to be above 0 and at most 1, and the size from 0.25 to 4. Bring a value outside these ranges to the nearest value inside them, or the call fails.
3. Give every repeated event its own seed. `Impact::sound` does this for you.

To place it, use the time of the contact in the simulation and not the time of the video frame, which can be up to 33 ms off at 30 fps. Give the event its place in the world, so that the camera sets the level and the side. Lay one ambience below it, about 20 to 30 dB quieter than its own level, and write the mix with `save_wav_at_loudness`. Draw it with `scripts/sound_sheet.py`, and then listen to it. [`examples/falling_stones.rs`](../examples/falling_stones.rs) shows all of these steps.

### Module Map

<p><picture>
  <source media="(max-width: 600px) and (prefers-color-scheme: dark)" srcset="images/plates/modules-narrow-dark.svg">
  <source media="(max-width: 600px)" srcset="images/plates/modules-narrow-light.svg">
  <source media="(prefers-color-scheme: dark)" srcset="images/plates/modules-dark.svg">
  <img src="images/plates/modules-light.svg" width="100%" alt="Matrix of the modules. Rows use columns. The groups are Base, Shape, Motion, Sound and Picture, and almost every dot lies to the left of its own group.">
</picture></p>

Rows use columns. Read a row to see what a module depends on. The figure shows the modules of v0.2.0; the table below also lists those added since.

| Module | Responsibility |
|---|---|
| `src/main.rs` | CLI commands, input validation and output naming |
| `src/backend.rs` | `ComputeBackend` trait & `CpuRayonBackend` (CPU) |
| `src/math.rs` | `Ray`, `Aabb`, deterministic PCG hash, 2D/3D noise/fBM, `Vec3SoA` |
| `src/math/portable.rs` | `sin`, `cos`, `tan`, `exp` and `powf` with the same bits on every platform |
| `src/camera.rs` | Physically based `Camera` and smooth `OrbitTrajectory` |
| `src/sdf.rs` | Composable SDF primitives, capsule trees, smooth booleans, sphere tracing, tetrahedral normals, curvature, thickness, soft shadows |
| `src/solid.rs` | Solids from named boxes, balls, cylinders, capsules and tori with sharp, chamfered or beveled booleans, error bounds, the source of each surface and a ray tracer. It computes the crossings of plain boxes and balls from formulas and searches the others with interval arithmetic |
| `src/field.rs` | Warp-inspired physical fields including `WindField`, `WaveField`, `CloudField`, SoA `ParticleField` |
| `src/cloth.rs` | `Fabric` presets and the XPBD `Cloth` solver with pins, wind drag, SDF contact and friction |
| `src/cloth/layered.rs`, `src/cloth/contact.rs` | `LayeredClothWorld`, which keeps several sheets and a moving body from crossing, and the checks of finished meshes |
| `src/cloth/skinned.rs` | `SkinnedClothWorld`, which moves a body and its garments with a skeleton |
| `src/strand.rs` | `Fiber` presets and the solver `Strands` for threads and hair with pins, wind drag, SDF contact and friction |
| `src/yarn.rs` | Private solver for stretch and bending along eight yarns, shared by cloth and strands |
| `src/leaf.rs` | `Leaf` presets and the rigid-body solver `Leaves` for thin plates in wind, with SDF contact and friction |
| `src/shishi_odoshi.rs` | `Tube` shapes and the solver `ShishiOdoshi` for a bamboo tube that fills, tips, empties and knocks on a stone, with water balance, hinge dynamics, impacts and resonances |
| `src/film.rs` | `Liquid` presets and the solver `Film` for thin layers that run, drain and level on walls, floors and ceilings |
| `src/subsurface.rs` | `Skin` pigments, the layered diffusion solver `Subsurface` and shading of translucent bodies |
| `src/snow.rs` | `Snowfall` of clustered wet flakes, `SnowCover` on surfaces that face up, and `SnowSurface` with light inside the snow and glints |
| `src/gpu.rs` | Feature `wgpu`: `Gpu` device selection with a bit check, `Kernel` launches, batched noise and particle steps |
| `src/gpu/render.rs` | Feature `wgpu`: `Gpu::render`, which draws the built-in scenes for previews |
| `src/gpu/*.wgsl` | Exact arithmetic on `u32` or native `f32`, noise, the particle step, the frame around every kernel, and the shaders of the built-in scenes |
| `src/heightmap.rs` | `HeightMap`, ray intersection with a surface given as a height over the ground |
| `src/refraction.rs` | `ClearMedium`: refraction, Fresnel reflection and absorption in water and other clear media, with presets for clear sea water |
| `src/caustics.rs` | Light gathered on a floor below a wavy surface |
| `src/sea.rs` | `Sea` waves of many lengths, built with an FFT |
| `src/shore.rs` | `Whitewater`, bounded tracers of bubbles, foam and spray where water hits rock, and the wetness of the rock |
| `src/soft_tissue.rs`, `src/soft_tissue/` | Feature `adult-motion`: `SwayModel`, secondary motion for adult avatars only |
| `src/gait.rs` | `Gait`, synthetic motion of a walking or jogging thorax and pelvis with foot strikes, also as a list of times (`Gait::strikes`) |
| `src/medium.rs` | `DensityGrid` and `Medium`: smoke, dust and cloud, with single scattering and shadows |
| `src/fluid.rs` | `FluidGrid`, air that keeps its volume and carries grains in a box |
| `src/rigid.rs` | `RigidWorld`, convex rigid bodies with contact, friction and bounce, and `impacts`, the collisions among its contacts |
| `src/bvh.rs` | `Bvh` over boxes and the watertight `ray_triangle` |
| `src/foam.rs` | `FilmReflectance` for liquid films and `Lather`, bubbles on a wall |
| `src/motion.rs` | Exact motion of each pixel to the next frame, with visibility and surface IDs |
| `src/material.rs` | PBR shading, procedural weathering (concrete, steel/rust, snow, wet sand, limestone), wetting of any material, `LightingRig`, aerial perspective |
| `src/color.rs` | Linear Rec.709 → sRGB pipeline, AgX-inspired filmic tonemap, 0-chroma Clay quantizer, triangular dither |
| `src/render.rs` | Lockstep `try_render_dual` / `render_dual`, `TimelineSchedule` (1-frame Beauty⇔Clay hard cuts), PNG & split output |
| `src/audio.rs` | 48 kHz 24-bit stereo procedural natural ASMR synthesizer, impact sounds (`ring`) & WAV writer |
| `src/audio/asmr.rs` | `synthesize_asmr`: close ambiences of falling snow and of a rocky shore |
| `src/audio/catalog.rs` | `SoundEntry` and `Sound`: the catalog of all effects and ambiences with measured values, also as JSON |
| `src/audio/loudness.rs` | Loudness and true peak after ITU-R BS.1770-4 (`measure_loudness`), WAV files at their own level (`save_wav_unscaled`) or at a target (`save_wav_at_loudness`) |
| `src/audio/mix.rs` | `SoundTimeline`: effects at the times and places of events over ambiences, mixed for a `Listener` |
| `src/audio/sfx.rs` | `synthesize_sfx`: sound effects of single events (impacts, footsteps, water and cloth) |
| `src/qa.rs` | Rust-native parity/chroma/luminance verifier & JSON report exporter |
| `src/qa/parity.rs` | `ParityReport`: PSNR, SSIM, largest difference, surfaces and depths of two renders of one frame |
| `src/balloon.rs` | `Balloon`, a rubber membrane around water that keeps its volume, and bursting |
| `src/drip.rs` | `Drip`: drops that neck and fall, and threads of liquid between two surfaces |
| `src/slug.rs` | `Slug` crawling on its mucus and `TrailPatch` for the trail |
| `src/rope.rs` | Contact and friction between strands, twist and laid ropes |
| `src/foliage.rs` | Outlines, veins and translucency of leaves |
| `src/mesh.rs` | `TriangleMesh` with smooth normals, thin shells and choppy water surfaces |
| `src/material/bsdf.rs` | `Bsdf`, layered clearcoat, sheen, conductor, dielectric and glass |
| `src/surface.rs` | Ready-made procedural surfaces: colour, relief, normal and BSDF from a point in space, with JSON export |
| `src/path.rs` | Deterministic path tracer with next-event estimation and multiple importance sampling |
| `src/envmap.rs` | `EnvMap`: equirectangular HDRI light from `.hdr` and part of OpenEXR |
| `src/sampling.rs` | Sample points within a pixel and when to stop sampling it |
| `src/denoise.rs` | Edge-stopping À-Trous filter for renders with few samples |
| `src/hdr.rs` | Linear images, buffers for compositing, 16-bit PNG, Radiance HDR and OpenEXR |
| `src/post.rs` | Exposure and bloom before the tone curve, for Beauty only |
| `src/machine.rs` | Private to the command line: `info`, `benchmark`, `autotune` and `parity` |
| `src/parity_report.rs`, `src/parity_report/` | Private to the command line: `parity report` and `parity compare` |
| `src/output.rs` | Private writer that renames each PNG, report and WAV into place when it is complete |
| `src/scenes/` | Runnable example scenes (`sunset_pole_clouds`, `snow_shore_macro`) |
| `examples/cloth_drape.rs` | Drops four fabrics onto a ball, prints timings and state hashes, and writes OBJ meshes |
| `examples/thread_curtain.rs` | Blows five kinds of fiber against a ball, prints timings and state hashes, and renders Beauty and Clay |
| `examples/typhoon_leaves.rs` | Blows three kinds of leaves past a post, prints timings and state hashes, and renders Beauty and Clay |
| `examples/shishi_odoshi.rs` | Fills a bamboo tube until it tips and knocks, prints the blows, timings and hashes, and from the same simulation synthesizes the knocks as a WAV and renders the pouring tube as Beauty and Clay |
| `examples/skin_fingers.rs` | Renders four fingers of different skin in side light as Beauty and Clay |
| `examples/shower_film.rs` | Pours water, mucus and shampoo down skin, prints timings and state hashes, and renders Beauty and Clay |
| `examples/gpu_particles.rs` | Advances particles on the CPU and the GPU, prints timings and state hashes, and fails if they differ |
| `examples/render_stages.rs` | Draws one scene in seven stages, from its distance field to Beauty |
| `examples/open_water.rs` | Draws a `WaveField` up to the horizon with a `HeightMap` |
| `examples/open_sea.rs` | Draws a `Sea` up to the horizon with a `HeightMap` |
| `examples/clear_water.rs` | Draws rocks and posts under wavy clear water, with the light pattern on the floor |
| `examples/rock_pool.rs` | Draws a wave that breaks into a rock pool with spray, foam, bubbles and wet rock, and diagnostic views |
| `examples/ground_cloud.rs` | Draws a cloud on the ground around solid objects |
| `examples/powder_slope.rs` | Sends a cloud of grains down a slope and draws it |
| `examples/rolling_rocks.rs` | Rolls rocks down a slope and renders Beauty and Clay |
| `examples/motion_blur.rs` | Compares ways to blur motion |
| `examples/horizon_haze.rs` | Compares two kinds of haze at the horizon |
| `examples/boulder_field.rs` | Renders 44,000 instanced rocks through a two level tree |
| `examples/smooth_cloth.rs` | Renders a draped sheet with and without refinement |
| `examples/dressed_mannequin.rs` | Dresses a procedural mannequin and compares copied weights, transferred weights and cloth in two poses |
| `examples/lather.rs` | Draws lather sliding down a tiled wall, or one soap bubble |
| `examples/moving_shapes.rs` | Writes two frames and their exact motion, with a sliding pattern to detect |
| `examples/figure_data.rs` | Writes the curves, contours and meshes of the figures as JSON, computed with the public API |
| `examples/water_balloon.rs` | Two water balloons hit a tiled floor, as Beauty and Clay |
| `examples/garden_slug.rs` | A slug crawls over a wet stone and leaves a trail |
| `examples/liquid_threads.rs` | Water drips from a glass rod and a sticky thread stretches |
| `examples/twisted_rope.rs` | A laid rope of 19 fibers over a rod, or the cost of contacts |
| `examples/autumn_leaves.rs` | Leaves pile up and fall against a low sun |
| `examples/lens_and_light.rs` | A thin lens, tone curves, bloom and files with more than 8 bits |
| `examples/surface_gallery.rs` | The procedural surface presets of `surface` as balls and swatches |
| `examples/saved_states.rs` | Saves a simulation per frame and renders from the files |
| `examples/impact_take.rs` | Bakes the collision of two blocks into one file per step and draws the steps in any order |
| `examples/sfx_audition.rs` | Writes every sound effect into one WAV to listen to |
| `examples/falling_stones.rs` | Stones fall and roll, and their collisions place the sounds. Writes pictures, the mix and the list of events |
| `examples/kernel_bench.rs` | Times one step of each simulation and hashes the result |
| `scripts/farm.py` | Splits a sequence into jobs for several machines |
| `scripts/pgo.py` | Profile-guided build that checks the output bytes |
| `scripts/review_sheet.py` | Contact sheets and crops for reviewing renders offline |
| `scripts/sound_sheet.py` | Draws the waveforms and the spectrogram of a mix with the times of its events |
| `scripts/release_check.py` | Automated release checks |
| `scripts/qa_diagnostics.py` | OpenCV (`cv2`) quantitative QA & diagnostic map generator |
| `scripts/bench.py` | Render benchmark and byte-for-byte reproducibility check across runs, thread counts and builds |
| `docs/figures/build.py` | Redraws the plates and the seven stages of the README and this guide |
| `tests/`, `scripts/test_*.py` | Rust integration tests, OpenCV and benchmark regression tests |

### Core invariants

1. **C1 · Geometry.** Trace every sample once. `SceneFrame::trace_samples` takes consecutive samples of a row, or with a shutter one sample of each of neighboring pixels, and by default calls `SceneFrame::trace_batch`, which calls `SceneFrame::trace_primary` for each. `SceneFrame::shade_sample`, by default `SceneFrame::shade_pair`, shares the hit or miss. One sample uses the pixel center, four use a 2×2 grid, and all other counts use deterministic Halton offsets in bases 2 and 3.
2. **C2 · Clay.** `clay_to_u8` writes `[v, v, v]` after quantization and dithering. Every pixel must satisfy `R == G == B`.
3. **C3 · Timeline.** `TimelineSchedule::is_clay_frame` selects one complete pass on each frame with no blending.
4. **C4 · Highlights.** `tonemap_agx` applies a soft shoulder before sRGB encoding. `triangular_dither` reduces banding in gradients.
5. **C5 · Audio.** Two deterministic passes normalize 48 kHz 24-bit stereo PCM. The CLI streams ambience in constant memory. `audio::ring` returns the full mono buffer. Target RMS is `-17.0 dBFS` with a peak ceiling of `-3.0 dBFS`. The ceiling takes priority, so the built-in 30-second clips measure about `-20 dBFS` RMS.
6. **C6 · Portable bits.** Take sines, exponentials and powers from `math::portable`, never from the methods of `f32` and `f64`. Those call the C math library, which rounds differently between systems and processors. glibc 2.41 alone returns other bits for 36 inputs of `sinf`, `cosf` and `expf` once a processor has FMA. `cargo clippy` rejects the methods outside tests, along with those of glam that call the same library or round differently on ARM64, such as `Quat::from_rotation_z` and `Quat::normalize`. `f32::min` and `f32::max` may return either zero for `0.0` and `-0.0`. Two test builds that forced one or the other passed every test and gave the same images and sounds.
7. **C7 · Moments.** With a shutter, the moment of a sample follows from its number, never from the thread or the order of calls.

## 6. AI Workflow & Orchestration Tips

Agents that change this repository start from [AGENTS.md](../AGENTS.md) and the [agent workflow](agent-workflow.md). Try one of the [14 prompt recipes](../prompts/recipes.md). Each pairs a shot with Rust examples and a moment to inspect, such as the frame when a drop breaks free.

Agents that only *use* symplect3d can install the skill in [`skills/symplect3d/SKILL.md`](../skills/symplect3d/SKILL.md). It covers rendering a pair, checking QA failures and building a shot with the scene API.

```bash
npx skills add tuzuminami/symplect3d
```

### 6.1 Hierarchical multi-agent orchestration

Give the orchestrator (for example, Grok Bot, Muse, Dot, Antigravity or MuseWonder) the creative brief, output paths, CPU budget and review criteria. Assign bounded implementation and cross-review tasks to coding agents such as Codex and Claude Code. Have each return the command, frame number, report and images so another reviewer can reproduce the result.

### 6.2 Visual review with OpenCV

Give a multimodal reviewer such as Claude Opus 5.6 the original pair, all three maps and full-resolution crops of the wire anchors and shoreline. A shared miss can leave a sky gap in both passes while geometry parity still reads 0 px. Inspect the hit buffer when both images show the same defect. For moving scenes, additional depth maps or optical flow can help isolate a flicker. [`scripts/review_sheet.py`](../scripts/review_sheet.py) builds the contact sheets and crops for such a review from the PNGs alone.

### 6.3 Milestone QA and iteration

- Inspect frames 0, 270, 450 and 780 at 640×360 or 960×540, plus both sides of each cut, before committing to 900 frames at 4K.
- On shared hosts use `CARGO_BUILD_JOBS=2` and `RAYON_NUM_THREADS=2`. Give jobs separate output directories and serialize heavy renders with `flock` on Linux.
- Compare `geometry_hash` under identical settings. It tracks only the first sample’s surface ID and depth rounded to 0.1 mm in these scenes. A match is a regression check with limited coverage.
- Run `cargo test --test render serial_and_rayon` to compare renders and particle steps using 1, 2 and 4 Rayon workers against a serial reference. The tests check both RGB buffers, surface IDs and the raw bits of depth, particle position and velocity. `cargo test --test cloth`, `cargo test --test layered_cloth`, `cargo test --test strand`, `cargo test --test subsurface`, `cargo test --test leaf`, `cargo test --test film` and `cargo test --test shishi_odoshi` do the same for cloth, layered cloth, threads, skin, leaves, films and the shishi-odoshi.
- Run `cargo test --test skinning` for eight tests of bone hierarchies and linear blend skinning. They include a byte comparison of positions, normals and triangle indices at 1, 2, 4 and 8 Rayon threads.
- Run `cargo test --test skin_transfer` for 15 tests of the transfer of skin weights from a body to a garment. They cover errors, a comparison with values from the reference implementation, and fixed CRC32 hashes of the weights and the deformed vertices at 1, 2, 4 and 8 Rayon threads.
- Run `cargo test --test skinned_cloth` for eight tests of garments on a skeleton. Two sleeves follow a bending arm and are checked for crossings after every step. Other tests cover divided and refused steps and fixed CRC32 hashes at 1, 2, 4 and 8 Rayon threads.
- Run `cargo test --test dressed_mannequin_example` to check that the transferred weights of the mannequin example serve the garments better than copied ones. It takes only the first step of each motion; the example itself runs all of them.
- Run `cargo test --test solid` for 43 tests of hard booleans. They compare volumes, field values and ray hits with formulas in `f64`, including tangents, small angles, thin plates, shared faces and large coordinates. Rays along faces and through edges are compared with a table of cells. Other tests cover the ends of the range and new rays from a hit. The tests also check a fixed CRC32 hash at 1, 2, 4 and 8 Rayon threads. `cargo test --test solid_exact` compares 61,440 rays with a reference in whole numbers, including far origins, rays almost along a face, tangents, parts that touch and ranges that start at a surface. `cargo test --lib solid::` adds the rounding, the ties, the number of steps of a ray and a bit comparison with and without pruning, and with and without parts that change nothing. It also rewrites random trees of shapes a few pm to µm apart by the laws of sets, splits their ranges and compares them with a reference in whole numbers. Another test lets boxes and balls meet at the very places where a ray is looked at, or next to them, and compares each of these places with whole numbers.
- Run `cargo test --test solid_edges` for 30 tests of cylinders, capsules, tori, chamfers and bevels. They measure widths, radii and volumes on the traced surfaces and compare them with formulas. A second description of the shapes in `f64`, which is walked in small steps, checks that rays stop at the first crossing, and that steps by the clearance neither pass a surface nor stop before it. Rays along shared faces, also slanted ones, and along lines where round parts touch are compared with what is around them. Other tests cover the bounds of error and slope, the order of parts and of the ends of a capsule, the hard parts next to an edge, ranges side by side, the source of each surface, parts nested 64 deep on a small stack, a solid with 65,535 surfaces and a fixed CRC32 hash at 1, 2, 4 and 8 Rayon threads. `cargo test --lib solid::` also compares the search for crossings with the formulas of boxes and balls, place by place, and limits its steps for rays that touch a surface, run along it or pass through the wall of a tube whose hole is slightly off the center.
- Run `cargo test --features wgpu --test gpu` to compare the GPU kernels with the CPU bit for bit on every adapter of the machine. Without an adapter these tests are skipped, or fail if `SYMPLECT3D_REQUIRE_GPU=1` is set. `--test gpu_render` compares the GPU renders with the CPU within the limits of `ParityReport` in the same way.
- When a review returns `NEEDS_FIX`, isolate the affected frame, add a regression test and rerender. Check the report and a 1:1 crop before marking `PASS`.

### 6.4 Textures and external assets

[Craft tips: shape first, then surface](craft-tips.md) covers procedural and image-generated textures, where to find external assets and how to check them before use. Shape, color, shading and light come first, and the Clay pass shows whether the form holds up without texture.

Where that page says "public-domain dedication", it means [CC0 1.0 Universal](https://creativecommons.org/publicdomain/zero/1.0/). The dedication waives copyright and related rights as far as the law allows. It does not waive trademark or patent rights and does not clear the rights of other people. Check the license of each asset, keep external files outside the repository and record where they came from.

The idea of a small set of sound effects, each with a clear use, a moment to align with the picture and a level that fits the others, was inspired by the [SFX Kit by Wyzowl](https://github.com/wyzowl/sfx-kit), which its authors dedicate to the public domain under CC0 1.0. symplect3d contains none of its sounds, data or text. The effects of `audio::synthesize_sfx` are computed in Rust.

## 7. Roadmap

- **v0.1.0** shipped the CPU renderer, physical fields, two scenes, audio, timeline CLI, OpenCV diagnostics and documentation in three languages.
- **v0.2.0** adds curved light in clear water, seas, smoke and clouds, air flow, rigid bodies, motion blur, meshes of triangles and many placed copies, lather and the motion on the screen to the library, with examples for each.
- **v0.3.0** adds water balloons, a slug, drops and threads, ropes, leaves in contact, a path tracer with environment maps, layered materials, adaptive sampling, denoising, HDR output, a command line that machines can read and rendering on several machines. It also changes how Beauty is lit ([CHANGELOG](../CHANGELOG.md)).
- **v0.4.0** adds whitewater at rocks (spray, foam, bubbles and wet rock), layered cloth that a moving body does not cross, motion to the previous frame and of the background with validity masks, a balanced audio profile, saved collisions, an agent skill and, behind `adult-motion`, secondary motion for adult avatars. The default pictures and sounds have the bytes of v0.3.0.
- **v0.5.0** adds GPU previews of the built-in scenes with a parity check behind `wgpu`, render proofs with `verify`, falling and lying snow, clear sea water, wet stone, two close ambiences, procedural gait and surfaces, and craft tips. The default output of the CPU has the bytes of v0.4.0.
- **v0.6.0** adds skeletons with linear blend skinning and transfer of skin weights, layered garments moved by a skeleton, BS.1770 loudness, procedural sound effects with a measured catalog and the `sfx` command, and mixing at the times of events. The images of the built-in scenes and the sound of `audio` have the bytes of v0.5.0.
- **v0.6.1** adds `parity report` and `parity compare`, which make the agreement of a GPU with the CPU a file to share, GPU checks on a software adapter in CI and tips for moving a scene from CPU to GPU. The images of the built-in scenes and the sound of `audio` have the bytes of v0.6.0.
- **Under way:** speedups that change no bit ([#1](https://github.com/tuzuminami/symplect3d/issues/1)).
- **Next, highest priority:** AI-native text-driven modeling ([#188](https://github.com/tuzuminami/symplect3d/issues/188)). symplect3d does not aim to copy Blender. It aims to win where Blender is weak for AI-driven creation: the loop in which an AI writes the scene as text, the engine measures the result, and a person decides. The order below is the shortest path to a win that can be measured.
  - **Phase A (v0.7.0):** the smallest set that can show that win. A scene written as text, only as far as the loop needs ([#189](https://github.com/tuzuminami/symplect3d/issues/189)); modeling vocabulary v1 with chamfers and bevels, booleans, loft and sweep, and placement along a surface ([#190](https://github.com/tuzuminami/symplect3d/issues/190)); a preview in seconds that evaluates again only what changed, with contact sheets, numeric checks and visual diffs ([#191](https://github.com/tuzuminami/symplect3d/issues/191)); and fixed benchmark tasks, none of them human, compared with an AI agent that drives Blender through Python ([#192](https://github.com/tuzuminami/symplect3d/issues/192)). The CPU stays the final output, with the same bytes everywhere.
  - **Phase B (v0.8.0):** a view in which clicking a spot on the picture is recorded as a text edit, and a library that turns the owner's critiques into checks or examples. More vocabulary, such as sculpt-like adding and carving, only if the benchmark shows the need.
  - **Phase C (v0.9.0):** glTF export, so that Blender becomes an exit and a comparison. Import comes later.
  - **Deferred until after that win:** the inside-out living-form work ([#162](https://github.com/tuzuminami/symplect3d/issues/162), [#163](https://github.com/tuzuminami/symplect3d/issues/163), [#164](https://github.com/tuzuminami/symplect3d/issues/164), [#165](https://github.com/tuzuminami/symplect3d/issues/165), [#166](https://github.com/tuzuminami/symplect3d/issues/166)), all 36 NatuPy coefficient sets ([#179](https://github.com/tuzuminami/symplect3d/issues/179)), lower-body secondary motion ([#180](https://github.com/tuzuminami/symplect3d/issues/180)) and the long-term goal of chest detail covered by different fabrics.
  - **Considered later:** breaking waves solved as a fluid. These are intentions, without a date.

## Credits and acknowledgements

- **Ported code and data.** `soft_tissue` (feature `adult-motion`) is a Rust translation of [NatuPy](https://github.com/mino-minomushi/NatuPy) by mino-minomushi (るー, `@ru__ru__ru__ru`, MIT). Sines, cosines, exponentials and powers follow [Arm Optimized Routines](https://github.com/ARM-software/optimized-routines) (MIT).
- **Design inspiration only, with no code or assets included.** [Intertidal](https://github.com/jeantimex/Intertidal) by Yong Su (MIT), [Physika](https://github.com/voyager-so/physika) by Nullframe, Inc. (MIT OR Apache-2.0) and [NeDO](https://github.com/zhojyu/nedo) by Jingyu Zhou, Chenyang Zhou, Junjie Cao, Miles Macklin and Anka He Chen (Apache-2.0). The set of sound effects was also inspired by the [SFX Kit](https://github.com/wyzowl/sfx-kit) by Wyzowl (CC0 1.0). The transfer of skin weights follows the method of [Robust Skin Weights Transfer](https://github.com/rin-23/RobustSkinWeightsTransferCode) by Rinat Abdrashitov (MIT), without its code; one test compares with values that it computed.
- **Community verification.** `@kininarunote34` (きになるノート LAB) verified on Linux with a Ryzen 9 5950X (32 threads) and gave feedback on `--motion` and `audio`. `@proxyhikaru` verified CPU-only rendering on Windows 11 with a Core i7-13620H, with a custom scene. JukaStudio verified v0.3.0 with Rust 1.85.1 on the CPU, on Linux with 4 threads and on Windows with a Ryzen 7 9700X (16 threads), and compared it with Blender 4.5.9 LTS Cycles on the CPU ([#132](https://github.com/tuzuminami/symplect3d/issues/132)).
- **AI workflow.** Codex Astra, Codex Sol, Claude Opus 5.6, Claude Sonnet 5.6, Claude Mythos and Gemini 4 Neon took part in the development of this project.

[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) lists the pinned commits and licenses.

## Contributing

Issues and pull requests are welcome from everyone, including AI-assisted ones. See [CONTRIBUTING.md](../CONTRIBUTING.md) for the checks to run first.

## License

MIT License — see [LICENSE](../LICENSE).
