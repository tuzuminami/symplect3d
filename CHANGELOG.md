# Changelog

This project follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `prompts/`: the requests given to AI agents to make the samples, templates to try them, an abstract version of the request the repository started from (`prompts/origin/`), and the sample pictures in `docs/images/gallery/`. Both are left out of the published crate.

## [0.1.3] - 2026-12-28

### Added

- GitHub Actions checks every pull request and `main`: tests on Linux, macOS and Windows, formatting, Clippy and rustdoc with Rust 1.85.0 and stable, and the Python script tests. GPU code is compiled but not run.
- `SceneFrame::trace_batch` traces consecutive samples of a row together. The default traces them one by one.
- A test pins the rendered bits of both built-in scenes. The values come from v0.1.2, and GitHub Actions checks them on Linux, macOS and Windows.

### Changed

- `snow_shore_macro` marches neighboring rays in vector lanes, two groups of four in turns, and shares their hashed noise cells. Compared with v0.1.2, median CPU time fell about 67% at 640×360 with 1, 2 and 4 Rayon workers on an Apple M3 Pro. Rendered output is unchanged from v0.1.2.
- `sunset_pole_clouds` evaluates the density of its clouds at four steps of a ray together, in vector lanes. Compared with v0.1.2, median CPU time fell 19–25% at 640×360 with 1, 2 and 4 Rayon workers on an Apple M3 Pro. Rendered output is unchanged from v0.1.2.
- `hash_geometry` multiplies once for a byte and the zeros after it. On an Apple M3 Pro, the two hashes of a 3840×2160 frame take 18 ms instead of 116 ms in `sunset_pole_clouds`, and 58 ms instead of 116 ms in `snow_shore_macro`. The hash values do not change.
- The READMEs record the native GPU kernels on the GPU of an Apple M3 Pro through Metal. Operations written with the WGSL operators are fused there, those of `gpu::NATIVE` matched the CPU, and `examples/gpu_particles.rs` returned the bits of the CPU with both kinds of arithmetic.

### Fixed

- `Film::step_with` spent most of its time waiting for other threads on a busy host. It wraps its substeps in one launch to run them on a worker, but Rayon runs a launch with a single item on the calling thread. Every substep then woke a worker three times and waited for it. The substeps now run on a worker. Results are unchanged.
- `scripts/bench.py` measures CPU time in microseconds instead of clock ticks. A tick lasts 10 ms on Linux and macOS, which hid savings of a few milliseconds per frame.
- On macOS and Windows, `cargo test` failed in `special_values_follow_the_standard_library`, which took its expected values from the C library of the system. The fault was in the test, not in the renderer.

## [0.1.2] - 2026-12-28

Syncs the verified local sprint commits 560bfee, 4eb3ca2, a4df976, df98e10, 1f55880, 395f854 and a9afe8b onto v0.1.1, which merged pull requests #6, #7, #9, #10, #11, #12, #15, #17 and #18. At 640×360, frame 0, both built-in scenes still match v0.1.1 byte for byte. In larger images and other frames, a few pixels can differ by one level, because `math::portable` rounds some values differently from the C math library. On an Apple M3 Pro, that is 9 pixels of Beauty and 4 of Clay in `sunset_pole_clouds` at 3840×2160, frame 0, and 3 pixels of Beauty in `snow_shore_macro`.

### Added

- `gpu::NATIVE` offers the functions of `gpu::EXACT` with the same bits, but adds and multiplies with native `f32`. It keeps drivers from fusing or reordering operations. Items whose results flushing or overflow could change run again with exact arithmetic in the same pass. A device whose rounding differs from the CPU falls back to `gpu::EXACT`. `Gpu::native` and `Gpu::set_native` report and control the choice. `Gpu::step_particles` and `Gpu::fbm3` use it. This cut the median time of a particle step by 67–74% on lavapipe and llvmpipe with 1, 2 and 4 threads.
- `math::portable` provides `sin`, `cos`, `tan`, `exp` and `powf` for `f32` from IEEE 754 additions, multiplications and divisions alone. The bits no longer depend on the C math library, which rounds differently between systems, releases and processors. Checksums in the tests let any machine confirm them. So far they ran on Linux x86-64, with baseline and native code generation.
- `CloudField::at_time` fixes the time for many points along neighbouring rays. It returns the bits of `CloudField::density` and reuses hashed lattice corners. The pole scene keeps the per-step cell memos of #10.
- `clippy.toml` rejects the sine, exponential, power and logarithm methods of the standard library outside tests. It also rejects the methods of glam that call the C math library, such as `Quat::from_rotation_z`, or that sum four products in an order that differs between SSE2 and NEON, such as `Quat::normalize`. No kernel or example used them, only the documentation example of `Leaves`.
- Tests compare the arithmetic, noise and particle steps with the CPU bit for bit on every adapter. They ran on two software drivers, lavapipe (Vulkan) and llvmpipe (OpenGL). They also cover fused and reordered operations, items that run again in several passes and kernels that skip `retry`. Neither driver fuses operations. The native path has not run on a hardware GPU yet; the earlier exact kernels also ran on the GPU of an Apple M3 Pro (Metal).
- `examples/gpu_particles.rs` times particles on the CPU and on the GPU, there with native `f32` and with integers only, and compares every position and velocity bit. `Gpu::check_particle_batch` checks device limits before allocation. In a build with the feature, `symplect3d info` lists the GPU adapters.

### Changed

- The shishi-odoshi skips equilibrium solves while the tail must stay down and the water cannot spill. Its renderer skips distant objects and ground noise. The impact synthesizer stores impulses only near blows and skips silent blocks.
- The SDF primitives, the sphere tracer and both scenes take minima and maxima with one comparison instead of `f32::min` and `f32::max`, which need extra instructions to skip NaN. This also fixes the sign of a zero.
- Release builds use one codegen unit and fat LTO. With four units, an edit anywhere could change which kernels were inlined, which moved the CPU time of an unrelated scene by up to 10%. Together with the entry above, median CPU time fell 19–22% for the pole and 7–9% for the shore compared with `a4df976`, at 640×360 with 1, 2 and 4 Rayon workers on Linux x86-64. The output is unchanged.
- Camera, wind, waves, materials, sRGB encoding, skin, both scenes, ambience and all examples use `math::portable`. On Linux x86-64 with glibc 2.41 every compared image, report, state and sound kept its bytes, and CPU time stayed the same.
- `ShishiOdoshi::state_hash` now includes outflow and the corrected spill total. This changes both reference state hashes. The two reference sound hashes and the example PNGs and WAV are unchanged.

### Fixed

- A substep with more than four impacts could skip time and lose water. The solver now finishes the substep or rejects the entire step if 64 intervals are insufficient. Resetting the tube clears stale outflow, and roundoff can no longer make the spill negative.
- `audio::ring` rejects overflowing samples. WAV normalization now handles very quiet input and uses fixed gain targets to avoid platform-dependent rounding.

## [0.1.1] - 2026-12-28

### Added

- `cloth::Cloth` simulates woven sheets with extended position-based dynamics (XPBD). `cloth::Fabric` has presets for silk, linen, cotton and wool in SI units, and `Fabric::wet` soaks any of them. Air velocity and colliders are closures, so wind fields and scene SDFs fit directly. Vertices can be pinned or moved.
- The cloth solver handles stretch and bending along whole yarns with direct solvers. Tests compare hanging stretch, cantilever sag, sliding friction and free fall with theory, and compare the raw bits between a serial backend and 1, 2 and 4 Rayon workers.
- `examples/cloth_drape.rs` drops four fabrics onto a ball, prints timings and state hashes, and writes OBJ meshes.
- `subsurface::Subsurface` shades translucent bodies. It solves light diffusion through any stack of layers once and then needs only table lookups. Curvature softens the terminator, and thin parts let light through. `subsurface::Skin` builds light, medium, dark or blushing skin from melanin and blood.
- Tests compare the solver with closed forms, energy conservation and a random walk through the same skin. They also compare the raw bits of shaded skin between a serial backend and 1, 2 and 4 Rayon workers.
- `sdf::normal_and_curvature` and `sdf::path_inside` measure the mean curvature and the thickness of any SDF.
- `examples/skin_fingers.rs` renders four fingers of different skin as Beauty and Clay.
- `leaf::Leaves` simulates swarms of leaves as rigid plates with six degrees of freedom that flutter, tumble, fly and land. `leaf::Leaf` has presets for maple, ginkgo, camphor and bamboo in SI units. The air follows the quasi-steady model of Andersen, Pesavento and Wang (2005), extended to three dimensions. Air velocity and colliders are closures, as for cloth.
- Tests compare the added mass with closed forms, terminal speed, sliding friction and free flight with theory, and mean speeds with three plates measured in water. They check that light discs flutter and heavy ones tumble, that steady wind never adds energy to the motion relative to it, and that the raw bits match between a serial backend and 1, 2 and 4 Rayon workers.
- `sdf::sd_leaf_y` is the distance to a thin leaf with two pointed ends.
- `examples/typhoon_leaves.rs` blows three kinds of leaves past a post, prints timings and state hashes, and renders Beauty and Clay.
- `strand::Strands` simulates threads, hair and wires with pins, bending, wind, contact and friction. `strand::Fiber` has presets for hair, silk, cotton, wool and nylon in SI units, and `Fiber::solid` derives a round filament from its material. The drag depends on the Reynolds number, so fine fibers follow the wind more closely. Air velocity and colliders are closures, as for cloth.
- Tests compare hanging stretch, cantilever sag, the catenary, the swing period of a heavy chain, terminal speed, the lean in steady wind and the slip of a thread over a rod with theory. They check that a storm does not stretch the threads, that strands do not affect each other, and that the raw bits match between a serial backend and 1, 2 and 4 Rayon workers.
- `sdf::CapsuleTree` finds the nearest of thousands of capsules with a common radius. It returns the bits of a search through all of them. `Strands::segments` supplies the capsules.
- `examples/thread_curtain.rs` blows five kinds of fiber against a ball, prints timings and state hashes, and renders Beauty and Clay.
- `film::Film` simulates thin layers of liquid that run, drain and level on walls, floors and ceilings. `film::Liquid` has presets for water, saliva, mucus and shampoo in SI units, and shear thins the last three after the model of Ellis. The surface can have bumps, edges can drain, and the liquid that lands comes from a closure. `Film::sample` returns a smooth thickness and slope for drawing.
- Tests compare films with the theories of Nusselt, Ellis, Jeffreys and Huppert, the levelling of ripples on floors, their growth under ceilings and the period of shallow waves. They check that violent splashes conserve volume and never go negative, and that the raw bits match between a serial backend and 1, 2 and 4 Rayon workers.
- `examples/shower_film.rs` pours water, mucus and shampoo down skin, prints timings and state hashes, and renders Beauty and Clay.
- `shishi_odoshi::ShishiOdoshi` simulates a hinged bamboo tube that fills with water, tips, empties and knocks on a stone. `shishi_odoshi::Tube` holds its shape and material in SI units. `audio::ring` turns the blows into sound, and `audio::save_wav` writes any stereo samples as a 24-bit WAV.
- `examples/shishi_odoshi.rs` prints the blows, timings and hashes, writes the knocks as a WAV and renders Beauty and Clay.
- `gpu::Gpu` runs WGSL kernels on Vulkan, Metal, DirectX 12 and OpenGL ES. It needs the new cargo feature `wgpu`, which is off by default. `Gpu::step_particles` and `Gpu::fbm3` return the bits of `ParticleField::step` and `math::fbm3`. `Gpu::kernel` and `Gpu::launch` run custom kernels.
- `gpu::EXACT` computes IEEE 754 addition, subtraction, multiplication, division and square roots in WGSL from `u32` operations, because native `f32` results may differ between GPUs. Every device must reproduce CPU noise before `Gpu::open` returns it.
- Tests compare the arithmetic, noise and particle steps with the CPU bit for bit on every adapter. They ran on two software drivers, lavapipe (Vulkan) and llvmpipe (OpenGL), and on the GPU of an Apple M3 Pro (Metal).
- `examples/gpu_particles.rs` times particles on the CPU and the GPU and compares every position and velocity bit. `Gpu::check_particle_batch` checks device limits before allocation. In a build with the feature, `symplect3d info` lists the GPU adapters.
- `SdfSample::union_bounded` accepts a conservative distance bound and a closure for an expensive field. Equal distances keep the first surface.
- `Scene::prepare_frame` builds a `SceneFrame` once per render. All rows share its geometry and shading state. The default delegates to the existing scene methods.
- `sdf::CapsuleBatch` evaluates four equal-radius capsules together. A segment without a finite squared length makes every distance NaN, so it cannot hide its neighbors. `WaveField::at_time` prepares a `WaveFrame` for repeated height and foam queries.
- `math::Fbm2Memo` returns the bits of `fbm2` for nearby points, such as the steps of one ray. It reuses hashed lattice corners and evaluates up to four octaves together.
- `scripts/bench.py` times both scenes and fails if any PNG or QA report differs between runs, thread counts or two builds.
- A fixed noise checksum and references without culling guard the output bits of v0.1.0.
- Regression tests compare serial execution with 1, 2 and 4 Rayon workers. They cover both RGB buffers, surface IDs, unrounded depth bits and the raw state of particles after 40 turbulent steps.

### Changed

- `sunset_pole_clouds` prepares wire sway and segments once for primary rays and shadows. `snow_shore_macro` shares wave directions, phase offsets and tighter height bounds across rays. It also evaluates ground noise octaves together and rules out distant boulders by depth alone. Compared with `4c081eb`, median CPU time fell about 15% for the pole and 17–18% for the shore at 640×360 with 1, 2 and 4 Rayon workers on Linux x86-64. Both scenes matched v0.1.0 bit for bit on the tested frames.
- `sunset_pole_clouds` rules out rays that pass every shape before it marches them, which settles most of the sky. Compared with `508a33c`, median CPU time fell 30–32% at 640×360 with 1, 2 and 4 Rayon workers on an Apple M3 Pro. Rendered output is unchanged from v0.1.0.
- Both built-in scenes skip distance evaluations that cannot affect the nearest surface. The shoreline defers rock, wave and ripple evaluations. The pole scene skips distant wires, crossarms and the transformer.
- Cloud density skips noise that cannot raise it above zero, and noise no longer calls the C library for `floor` on x86-64. Rendered output is unchanged from v0.1.0.
- `sunset_pole_clouds` reuses the hashed lattice corners of cloud noise between adjacent rays and evaluates its octaves together. Compared with `508a33c`, median CPU time fell about 27% at 640×360 with 1, 2 and 4 Rayon workers on an Apple M3 Pro. Rendered output is unchanged from v0.1.0.
- The cloth solver shares its yarn solver with the strands through a private module. Its state bits and speed are unchanged.
- `ParticleField::step` computes the gust once per step. This reduced median CPU time by 7.5–8.9% for 20,000 particles over 40 steps with 1, 2 and 4 Rayon workers on Linux x86-64. All state bits match direct wind sampling.
- Multi-pass GPU launches reuse one bind group, write directly to staging memory and skip state readback after rejection.
- `op_smooth_union` skips the blend where the surfaces are too far apart for it, which saves about 5% of the CPU time of `snow_shore_macro`. Finite results are unchanged, and a NaN input now always gives NaN.
- The README roadmap follows the GitHub milestones. v0.2.0 covers CPU speed and reproducibility, and `wgpu` compute moves to a later release.

### Fixed

- `scripts/bench.py` now rejects a directory passed to `--json` before rendering and reports write errors without a Python traceback.
- `CpuRayonBackend` could return a different error on each run if several items failed. It now returns the one with the lowest index, like the serial default.
- `sdf::path_inside` never returned if a step was too short to change the distance in `f32`, for example with a `max_length` of 1e4 and a `min_step` of 2e-4. It now returns the distance reached, which is the far side to within rounding.
- `CloudField::density` filled clear air when `density_scale` was infinite.
- `op_smooth_union` returned NaN next to a field at an infinite distance, so rays missed the whole scene.
- `soft_shadow` took steps of 0.02 to 1.5 in any scene. They jumped over the occluders of small scenes and ended before the far end of long ranges. The steps now follow `t_max`. Ranges of 5, as in `sunset_pole_clouds`, keep their bits. Shorter ranges can need more steps than before.
- `sphere_trace` measured normals across at least 0.1 mm, which turned those of a hair by 60 degrees on average. The offset now follows `epsilon` down to 64 rounding units of the coordinates. Renders with other shadow ranges, or with a hit tolerance below 0.1 mm, change slightly, including the examples `thread_curtain`, `typhoon_leaves`, `skin_fingers`, `shower_film` and `shishi_odoshi`.
- `Gpu::launch` rejects kernels from another device, which could silently run a different kernel. It checks aligned buffer sizes and avoids wrapping shader indices at the largest item counts.
- `scripts/qa_diagnostics.py` exits with 2 for a report nested too deeply to parse. It printed a traceback and exited with 1, the code for failed QA.
- WGSL `from_u32` rounds the full unsigned range with a signed binary scale, including subnormal results. `neg` returns the same canonical NaN as the other arithmetic functions.
- `ImageBuffer::save_png`, `QaReport::save_json` and `synthesize_wav` wrote directly to the requested path. An interruption or a full disk left a truncated file there and destroyed the previous one, and two renders into one directory could mix their bytes. They and `save_wav` now write a temporary file beside it and rename it when it is complete. A replaced file loses its access control list and extended attributes, so on Linux a private file that the list shares with one user becomes readable for its group. Files with several hard links or with another owner or group are still written in place.

## [0.1.0] - 2026-12-27

### Added

- Initial Rust library and CLI with a CUDA-independent CPU backend. Rayon dispatches kernels over disjoint image rows and structure-of-arrays particle blocks.
- Pinhole and orbit cameras, bounding boxes, deterministic procedural noise, signed distance functions, sphere tracing, tetrahedral normals and soft shadows.
- Composable wind, wave and cloud fields inspired by NVIDIA Warp. `ParticleField::step_with` accepts a custom acceleration kernel and preserves state if an update fails.
- Two built-in scenes, `sunset_pole_clouds` and `snow_shore_macro`, with procedural materials, atmospheric lighting, AgX-inspired highlight roll-off and triangular dithering.
- Lockstep Beauty and Clay shading with one primary trace per sample, shared geometry, neutral RGB8 Clay, split comparisons and PNG output.
- `info`, `list-scenes`, `render` and `audio` commands. The 30-second `--pass timeline` preset cuts to Clay during seconds `[8, 13)` and `[21, 25)` at the selected frame rate.
- Constant-memory wind and surf synthesis to 48 kHz 24-bit stereo PCM WAV, targeting -17 dBFS RMS with a -3 dBFS peak ceiling.
- Rust QA reports with geometry hashes, RGB checksums, chroma and exposure metrics. OpenCV diagnostics measure Sobel correlation and Canny overlap and generate three comparison maps.
- English, Japanese and Simplified Chinese documentation with reproducible CLI examples, measured results and AI workflow guidance, plus a contribution guide. `cargo test` compiles the library example in every README.

### Fixed during pre-release review

- Repeated subpixel offsets beyond four samples. Non-grid sample counts now use a deterministic Halton sequence.
- Invalid CLI inputs, overflowing frame ranges, non-finite render results, oversized RIFF files and unreported PNG finalization errors.
- Sky gaps behind grazing shoreline rays, unsupported wire ends, parallel ray intersections on box faces and hard clipping of bright reflections.
- JSON escaping, multi-frame QA reports overwriting one another, inconsistent luminance weights and false parity claims for missing or mismatched reports.
- Skewed camera bases when the up vector was parallel to an off-axis view direction.
- `sd_tapered_cylinder_y` overestimating the distance to steep walls, which let rays pass through them.
- One-pixel sky holes on the far pole in `sunset_pole_clouds`, caused by an exhausted step budget.
- Stereo noise that repeated from one channel to the other after 10.4 seconds.
- A panic that stopped multi-frame renders when a reader such as `head` closed stdout. `--help` now also works after other options.
- An OpenCV test file that could not be run by path, and a video recipe that shifted colors in HD and 4K players.
