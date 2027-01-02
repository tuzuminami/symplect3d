# Changelog

This project follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `solid::Parts` builds solids from named boxes, balls, moved copies and their hard union, difference and intersection. A moved copy shares its part, and a `PartId` holds only for the `Parts` that made it and their clones. `Solid::field` keeps the value that defines the shape apart from `Field::clearance`, the rounded-down distance that holds no surface, and gives bounds of the slope and of the rounding error. `Solid::trace` finds the first surface on a ray to within 1 pm, before the rounding of the distance to `f32`. A ray is looked at in exact places 2^-40 m (0.9 pm) apart, so pieces and gaps of at least 1 pm along the ray always count, and shorter ones only if they hold such a place. Where two parts share a face and fill both sides, the ray stays inside. Surfaces met at once belong to the left part, as in the field. Neither the order and nesting of equal booleans nor parts that do not change the solid on the ray change whether and where there is a hit. Both ends of the range count, and the documentation gives the least offset for a new ray from a hit. The work grows with the number of shapes on the ray times their nesting. Coordinates beyond 2^20 m from the origin are refused. `Solid::provenance` names the shape and the cut behind each surface. Unions skip parts that are too far away, with the same bits. No built-in scene uses it, and it does not connect to `render` yet. (#190, #194)
- `solid::Parts` gains `cylinder`, `capsule`, `torus` and `cuboid_with_edge`, and `union_with_edge`, `difference_with_edge` and `intersection_with_edge` put a `solid::Edge` where two parts meet: `Chamfer` with a width or `Bevel` with a radius. Between faces at a right angle these are lengths on the solid. The face of an edge has an identifier of its own, and `Provenance::between` names its two parts. Everything outside of the edge stays where the hard boolean has it. `Solid::trace` finds the crossings of these shapes with interval arithmetic, so it does not step over thin pieces, at the same places as for boxes and balls. Only a ray along such a face, closer than about 2^-46 of the coordinates, counts as on it for a whole piece. Rays in a face that two parts share, also in the slanted one of a chamfer, are inside where the solid fills both sides. More generally, a ray along any surface is inside if the solid fills everything next to it, so one along the line where two cylinders touch is outside. A smooth union is not part of this, and neither scene files nor the renderer use solids yet. (#190, #194)
- `scene_text::check` and `symplect3d scene check <file>` read a scene file, a text format that names every object, and check its syntax, names, keys, numbers, value ranges, references, cycles and limits. A fault is reported with its line, column and reason, and the command exits with 2 (`invalid_scene` with `--errors json`). This is the first part of #189: nothing is built or rendered from a scene file yet. Coordinates are right-handed with Z up and lengths are in millimetres. Object names are `[a-z][a-z0-9_]{0,63}`, and `ground` is reserved for the ground shape. The guides describe the format. (#189)
- `scene_text::format` and `symplect3d scene fmt <file>` write a scene file in one canonical form: objects and keys in the order of their names, defaults left out, one spelling for each number. Formatting the result again gives the same bytes. `--check` exits with 1 (`not_canonical` with `--errors json`) if a file does not have these bytes. (#189)
- `scene_text::diff` and `symplect3d scene diff <old> <new>` list the added, removed and changed objects of two scene files by name, with their lines. Differences of layout, order and number spelling are ignored. (#189)
- `scene check` reports two points whose squared distance is no normal `f32` in metres as too close or too far apart, no longer as the same point, and the guides give the range. (#189)
- `scripts/model_bench.py` and `scripts/model_judge.py` are the base of a benchmark that compares an AI agent writing scene text for symplect3d with the same agent driving Blender through Python. They hold four public tasks, checks that see only meshes and pictures, limits, a record of time, tokens, revisions, preview times and memory of every run, a blind rating page, rules of judgement that were written before the first run, and a place for the hashes of hidden tasks. `docs/modeling-benchmark.md`, in English, Japanese and Simplified Chinese, explains the rules and the contract of both engines. The symplect3d arm is not measured, because there is no scene text yet, and there is no result. The renderer does not change. (#192)

## [0.6.1] - 2027-01-02

This release makes the agreement of a GPU with the CPU a file to share and to compare, and CI now runs the GPU code. The images of the built-in scenes and the WAV files of `audio` have the same bytes as in v0.6.0. The default build gains no dependency. No breaking changes.

### Added

- CI runs the GPU tests, a bit comparison of the particle step and a small `parity` of both scenes on Mesa's lavapipe for every pull request. The GPU tests fail without an adapter, and the log names the driver and shows the particle, render and parity comparisons. This finds regressions of the shaders and of the comparisons, not differences of real GPUs. The job also checks what ran: it fails when one of the GPU tests that `scripts/check_gpu_ci.py` names does not run and pass, when a test that is not on its list of long tests is ignored, when a particle or `parity` comparison is missing or runs with other conditions, or when native f32 is not used.
- `docs/cpu-to-gpu-tips.md`, in English, Japanese and Simplified Chinese, helps to decide whether to move a CPU scene to a GPU renderer of its own, to port it with an AI agent and to check the result. It reports measured times and picture differences of one film, failures and fixes, and the results of two local language models. The renderer of that film is not part of symplect3d, and `render --gpu` does not change.
- `symplect3d parity report` writes a JSON file that tells whether a GPU agrees with the CPU, to share from any hardware. It holds a hash of the particle states after each of 20 steps on the CPU and with `gpu::NATIVE` and `gpu::EXACT`, which have to be equal bit for bit, and the distance of the pictures of both built-in scenes, which only have to be within the limits of `parity`. Cloth, soft bodies and rigid bodies run only on the CPU and are not compared. The file names the commit, system, adapter, driver and API, but has no field for a user, computer or path, and `docs/parity-report.schema.json` describes it. In the texts of the driver, the names that the system tells become `[removed]`. `symplect3d parity compare <a.json> <b.json>` finds the first step at which two files differ, or at which both differ from the CPU. It refuses to judge files of different versions or settings, and of different commits unless the CPU gives the same states with both. Both files need all 20 steps. It also refuses files whose results do not fit their hashes, and picture metrics that are out of range or whose PSNR, largest difference and share of outliers contradict each other. It works without the feature `wgpu`. The new error codes are `parity_differs`, `not_comparable` and `invalid_report`. The output of `parity` does not change. `Gpu::driver` and `Gpu::driver_info` are new. (#184)
- An issue form for these files, instructions for NVIDIA, AMD and Intel GPUs and a table of the results so far, in English, Japanese and Simplified Chinese. AMD, Intel and DirectX 12 remain unverified. (#184)

## [0.6.0] - 2027-01-01

This release adds skeletons and garments that follow a body, and sound: loudness measures, effects of single events, a catalog and a mix at the times of events. Everything new comes from new commands and library APIs. The images of the built-in scenes and the WAV files of `audio` have the same bytes as in v0.5.0. The default build gains no dependency. No built-in scene uses the new blocks. No breaking change to the public API of v0.5.0 is known. The project owner listened to audition audio of the new sounds and judged it favorably as a whole. Neither the single sounds nor a mix has been judged.

### Added: skeletons and garments that follow a body

- `skinning::Skeleton` poses a tree of bones, and `Skeleton::deform` moves vertices and normals with them by linear blend skinning. `SkinWeights::normalize` checks the weights and limits the bones per vertex. The bits are the same on every platform and at any thread count. (#168)
- `SkinWeights::transfer` gives a garment the weights of the body beneath it. It copies them where the body is close and faces the same way, and fills in the rest smoothly. `TransferredWeights::matched` tells which vertices were copied. `bvh::TriangleBvh::closest_point` finds the nearest point of a mesh. Both meshes have to overlap in the same bind pose, and the vertices of seams have to be merged. The smoothing can leave out vertices within the largest distance, and which ones depends on the order of the vertices. A vertex with `n` unmatched neighbors takes memory for about `n² / 2` values and time that grows with about `n³`, without a limit. (#169, #177)
- `cloth::SkinnedClothWorld` moves a body and its garments as layered cloth from one pose to the next. `SkinFollow` fixes a vertex to the skeleton, pulls it there or leaves it free, and `LayeredClothWorld::pull` offers the same pull without a skeleton. A `PinTarget` may now also name a pulled vertex. A step that is refused changes nothing, also for a `dt` next to zero, and a step with `dt` 0 checks its input and moves nothing. (#170, #177)
- The new error, report and result types `SkinningError`, `TransferError`, `SkinnedClothError`, `SkinnedClothReport` and `TransferredWeights` are `#[non_exhaustive]`. (#177)
- `examples/dressed_mannequin.rs` dresses a procedural mannequin and compares copied weights, transferred weights and cloth with raised arms and with the legs apart. (#172)

### Added: loudness of sounds

- `audio::measure_loudness` measures stereo samples at 48 kHz after Recommendation ITU-R BS.1770-4: the gated integrated loudness, the greatest loudness over 3 s and 400 ms and the true peak between the samples. For effects shorter than 400 ms it also gives the greatest loudness over 100 ms (`BRIEF_WINDOW_MS`), which is not part of the recommendation. The bits are the same on every platform. (#167)
- `audio::save_wav_unscaled` writes samples without normalization, so that several sounds keep their levels relative to each other, and counts the samples that it clips. `audio::save_wav_at_loudness` applies one gain that reaches a `LoudnessTarget` in LUFS without exceeding a true peak in dBTP. Both return a `WavReport` with the levels of the file. The bytes of `save_wav` and of the built-in sounds do not change. (#167)

### Added: sound effects of single events

- `audio::synthesize_sfx` makes short mono sounds at 48 kHz from an `Sfx` and its strength, size and seed: blows on stone, wood, metal and glass (`ImpactMaterial`), steps on concrete, limestone, basalt and snow, dry or wet (`FootstepGround`, also from a `surface::SurfaceKind`), a drop and a splash of water, and cloth that rustles for a chosen time at a chosen speed. Harder events are louder and larger ones are lower. The event is at the first sample, and the samples have the same bits on every platform. The effects are models that were fitted to no recording. The project owner listened to audition audio of them and judged it favorably as a whole, but the single sounds have not been judged. No built-in scene uses them. `Sfx::PRESETS` is a slice with one of each kind. `examples/sfx_audition.rs` writes all of them into one WAV to listen to. (#171, #178, #181)

### Added: catalog of sounds

- `symplect3d sfx list`, `sfx inspect <id>` and `sfx render <id>` offer the 11 sound effects and the four ambiences of `audio` with their uses, tags, settings and measured values: length, onset, peak, end of the decay, loudness, true peak and spectrum. `sfx render` writes a WAV. The values are measured from the samples of that file each time and are not stored. With `--json` each command prints one document with a `schema_version`, described by `docs/sound-catalog.schema.json`. `sfx render --json` also gives the `path` of the file. Later releases may add values where the schema lists the known ones, such as `category`, so readers should accept unknown values there. Wrong arguments exit with status 2. The `audio` command does not change. (#173, #178)
- Library: `audio::SoundEntry` for the catalog, `audio::Sound` with `with_setting`, `measure` and `save_wav`, and `audio::measure_catalog`, `audio::SoundReport` and `audio::sound_catalog_json` for the JSON. The bytes are the same on every platform and at any number of threads. (#173)

### Added: sounds at the times of events

- `audio::SoundTimeline` places sound effects at the times and positions of events, over ambiences for the whole length, and mixes them in stereo for a `Listener`, for example a moving camera. Each sound starts at the frame closest to its event. Distance and direction set the gains of both channels. A 5 ms ramp ends sounds that the start or the end of the mix cuts, and beyond `max_voices` the quietest sounds are left out whole. The result tells the frame, the gains and the status of each event. The order of the events does not matter, and the bits are the same on every platform and at any number of threads. Write the mix with `audio::save_wav_at_loudness`. No mix has been judged by ear, and no built-in scene uses one. (#174)
- `rigid::impacts` sums up the contacts of each collision in a `RigidWorld`, and `Impact::sound` makes a sound event from it. `gait::Gait::strikes` lists the times and the feet of the steps in an interval. (#174)
- `examples/falling_stones.rs` shows the whole path: six stones fall onto a paved ramp, roll and hit each other, and their 83 collisions place the sounds over a quiet surf. It writes Beauty, Clay, `mix.wav` and `events.json`, a list with the time, the audio and video frame, the sound, the place and the gains of each event. Its tests check fixed hashes of the motion, the samples and the list on every platform of the checks. A new output takes the place of an old one only when it is complete. On Unix it takes over the owner, the group and the lower nine permission bits of the old one, but no access control list, and on other systems nothing of this. Hard links to the old files keep their contents, and symbolic links and files without write access are refused. An image size or sample count that cannot be rendered is refused before anything is written, unless no picture is asked for. (#175, #178, #181)
- `scripts/sound_sheet.py` draws the waveforms and the spectrogram of a mix with the times of its events, and the loudest events from close by. It fails if the list does not fit the WAV file or if the output is one of its inputs. It also refuses names that are not valid Unicode or have more than 255 characters, JSON files over 64 MiB, and WAV files whose samples do not have exactly 16 or 24 valid bits or whose data ends within a frame. The sheet shows whether the times agree, not how the sound is heard. (#175, #181)
- The guide explains in three languages how to choose and place sounds. (#175)
- The bytes of the `audio` command do not change. (#173, #174)

### Added: guides and prompts

- Workflows for two ASMR films made with v0.5.0 (`prompts/v050-snow-crab-asmr-tips*.md`) and tips for combining image generation with a coding agent (`prompts/ai-image-prompt-workflow*.md`), in three languages. (#161)

### Verification, provenance and release process

- The provenance list gains the method of the skin weight transfer (`RSW`, inspiration), the sound catalog schema and the pictures of the new examples. (#169, #172, #173, #175)
- `scripts/test_sound_sheet.py` is part of the Python tests of the Checks workflow. (#175)
- Before this release, Claude models audited the skinning code, the sound code and the documentation. The fixes are in #177, #178 and the release preparation.

## [0.5.0] - 2026-12-31

The default output of the CPU has the same bytes as in v0.4.0. New behavior comes from new commands, options and library APIs. The GPU preview needs the cargo feature `wgpu`, which is off by default. The default build gains no dependency. No built-in scene uses the new snow, sea water, wet stone, gait or surface blocks.

### Added: GPU preview and verification

- `render --gpu` draws the built-in scenes on a hardware GPU, for previews, in builds with the cargo feature `wgpu`. The CPU stays the reference. The pictures are close to it but do not have its bytes. On an Apple M3 Pro through Metal, 1920×1080 with 4 samples took 99 ms instead of 214 ms for the sunset scene and 165 ms instead of 657 ms for the shore. At 640×360 with 1 sample, the sunset scene is slower than on the CPU. These times were measured before the review fixes of the pull request and were not measured again. Renders on other GPUs and APIs are untested. Without a hardware GPU the command fails, and `--gpu-allow-software` accepts software drivers for tests. (#152)
- `parity` renders one frame on the CPU and the GPU, prints both times and compares the pictures of every run (PSNR, SSIM, largest difference), surfaces and depths. It fails beyond fixed limits. (#152)
- Library: `gpu::Gpu::render` with `gpu::GpuScene`, `gpu::Gpu::check`, which refuses the same input without a GPU, and `scenes::BuiltinScene::build_gpu`. `qa::ParityReport` with `qa::ImageDiff` works in every build. (#152)
- `scripts/check_gpu_env.py` reports the operating system, the GPUs and the graphics APIs of a machine with the Python standard library, and with `--require-hardware` fails if it finds only software or virtual adapters. (#151)
- A Google Colab notebook for headless Vulkan on NVIDIA GPUs (`examples/colab/symplect3d_gpu_verify.ipynb`) and a guide to GPU verification on macOS and Colab in three languages (`docs/gpu-verification*.md`). No live Colab run is recorded for this release. (#151, #156)

### Added: render proofs

- `render --proof` writes a schema-versioned `proof.json` with the settings, the build, the QA of each frame and the SHA-256 of every output. The library records the Git commit of its sources at build time for the proof (`build.rs`), and no path of the building machine. (#153)
- `verify <proof.json>` renders those settings again in a temporary directory and succeeds only if the files, the new render and the proof agree bit for bit. It rejects paths that leave the directory of the proof or pass through symbolic links. It renders nothing if the files already differ from the proof, or if the proof asks for more than 2^34 pixel samples and `--max-work` does not allow that. With a shutter, a sample counts for more, which limits it to 65,536 samples by default. A proof is not signed, and `--proof` cannot be used with `--gpu`. (#153)

### Added: snow, sea water, wet stone and sound

- Falling and lying wet snow. `snow::Snowfall` gives the clustered flakes of *botan-yuki* (牡丹雪) at any time without the frames before it. They fall at the speed at which drag carries their weight, drift with the wind and swing in eddies, in `SnowLayer` boxes from near to far. `SnowCover` derives from the same flakes how much of an upward-facing surface they cover, as a share, a mask of clumps and a depth. `SnowSurface` shades a `Snowpack` with light from below its surface and with `Sparkle` glints that keep the mean light at any distance. The bits are the same at any thread count. Flakes do not collide or notice obstacles, and lying snow does not melt or slide. (#154)
- Clear sea water and wet stone. `ClearMedium::mediterranean_turquoise` and `ClearMedium::mediterranean_emerald` add dissolved matter to the absorption of pure water, in plausible amounts that were not measured at a place. `Material::wetted` darkens a porous material by Ångström's formula and gives it a smooth film of water, for example for `shore::Whitewater::wetness`. `material::limestone_material` is dry pale limestone. (#154)
- `audio --profile asmr-snow` and `audio --profile asmr-surf`, in the library `audio::synthesize_asmr` with `AsmrAmbience`: close, quiet ambiences of snow that lands on leaves and of gentle waves on a rocky shore with bubbles and pebbles. Less than 0.3% of their energy lies below 200 Hz. They are models, fitted to no recording, and no person has judged them by ear for this release. (#154)

### Added: gait and surfaces

- Procedural gait. `gait::Gait` gives the position, velocity and acceleration of a walking or jogging thorax, its specific force, angular velocity and angular acceleration, the sway of the pelvis, the arm swing and the foot strikes at any time, with presets for a walk, a brisk walk and a jog. With the feature `adult-motion`, a sample converts into the `ThoraxDrive` of `soft_tissue::SwayModel`. The curves are synthetic artistic kinematics, not measurements of people. (#155)
- Procedural surfaces. `surface::Surface` gives colour, relief, normal and BSDF of weathered pole concrete, limestone, wet basalt, powder snow, brushed plaster and plain and twill fabric from a point in metres, with settings for scale, wetness, weathering, relief, tint and seed. `BsdfParameters` holds the numbers of a `Bsdf`, converts back into one and writes them as JSON; it does not read JSON. The recipes are artistic and were not measured from the materials, and the export is not a MaterialX document. `examples/surface_gallery.rs`. (#155)

### Added: guides and prompts

- Craft tips in three languages on shaping before surfacing, procedural surfaces, image-generated textures, work with a coding agent, finding and safely using external assets and checking geometry before physics (`docs/craft-tips*.md`). The guide names sources of assets that are dedicated to the public domain; none of their files is in this repository. (#150)
- Production tips and prompt templates in three languages for dressed soft-body shots, from a study built on v0.4.0 (`prompts/dressed-softbody-tips*.md`). (#149)

### Changed

- `gpu::GpuInfo::software` also recognizes software drivers by their names, such as llvmpipe, lavapipe and SwiftShader, and not only by the device type that they report. (#152)

### Verification, provenance and release process

- The provenance check also reads Jupyter notebooks, requires them to hold no cell outputs and rejects home directory paths in them. (#151)
- CI also runs the tests of `scripts/check_gpu_env.py`. (#151)

## [0.4.0] - 2026-12-30

The default output of `render`, `render --motion` and `audio` has the same bytes as in v0.3.0. New behavior comes from new options, library APIs, examples and a cargo feature. The motion and audio options follow findings that @kininarunote34 (きになるノート LAB) reported from a verification on Linux.

### Added: rendering and audio

- `render --motion-background` gives motion to the sky, the clouds and the water, which `--motion` leaves unknown. This is an approximation. At 640×360 the unknown share falls from about 94% to 0% for the sunset scene and from about 47–52% to 0% for the shore. (#139)
- `render --motion-backward` writes the motion to the previous frame, and `render --motion-masks` writes a validity mask that leaves out occluded pixels and pixels at the edges of objects. (#139)
- `audio --profile balanced` moves energy above 200 Hz. In 30 s clips, the share below 200 Hz falls from 81% to 31% for the wind and from 88% to 16% for the surf. (#139)
- Library: `try_render_motion_with` with `MotionOptions`, `Scene::background_position_at` and `synthesize_wav_with` with `AudioProfile`. (#139)
- `sdf::soft_shadow_with` takes its range, hardness and steps in a `sdf::ShadowConfig`, which can also set a least step. The least step is off by default, and the bits are then those of `soft_shadow`. A least step can jump over thinner parts. `sdf::soft_shadow_occluded` also asks a closure about occluders outside the field, such as a `TriangleBvh` or a `HeightMap`, which cast hard shadows. (refs #95, #137)

### Added: simulation

- Whitewater at rocks. `shore::Whitewater` follows a bounded number of bubbles, foam and spray where water runs against a rock, and how wet the rock is, with the same bits at any thread count. The water comes from the caller, for example from `sea::Sea`. The tracers are for the picture and measure no volume. No built-in scene uses it yet. (#140)
- Layers of cloth over a moving body. `cloth::LayeredClothWorld` steps several `ClothLayer` sheets of different fabrics with contact and Coulomb friction between the sheets, within a sheet and against a `BodyCollider` made of triangles. Every iteration of the solver shortens its moves before two surfaces meet, so nothing crosses however large the step; `count_body_penetrations` and `count_layer_intersections` check finished frames, and `layer_mesh` gives a `mesh::TriangleMesh`. Vertices can be pinned, moved or attached to the body. The body moves the cloth but not the other way round. A step in which the cloth leaves no room for the body, in which a pin runs out of iterations on its way, or in which the straight way of a pin leads through the moving body or other pins, fails and changes nothing. Stiff fabrics need more iterations to reach their stiffness, and `Cloth` is far faster for a single sheet: 41×41 and 25×25 vertices on a bouncing body took 0.5 s per frame on average and up to 4 s, on a busy Apple M3 Pro. No built-in scene uses it yet. Cutting updates short inside the solver is inspired by NeDO (arXiv:2612.31513v2); none of its code is used. (#145)
- Secondary motion for **adult avatars only**, behind the cargo feature `adult-motion`, which is off by default. `soft_tissue::SwayModel` is a Rust translation of one case, `400_bra`, of [NatuPy](https://github.com/mino-minomushi/NatuPy) by るー (`@ru__ru__ru__ru`, MIT), with its coefficient data. The caller must confirm adulthood. Against the pinned upstream commit, the largest difference over 1,577 frames was 1.39e-14 mm when the port was made. It claims no medical accuracy and no garment performance. (#142)

### Added: examples, agent skill and prompts

- An example that computes a collision of two rigid blocks once and then draws any step from its own file, in any order and with the same bits (`examples/impact_take.rs`). Its files have a version, size limits and a CRC32, and a refused step or snapshot leaves the last valid file in place. They hold what a frame shows and not the full state of the solver, so a simulation cannot go on from one. The format is private to the example, and the files of `saved_states` are unchanged. Baking and replay are inspired by Physika by voyager-so, without its code (see `THIRD_PARTY_NOTICES.md`). (#143)
- `examples/rock_pool.rs` draws a wave that breaks into a carved rock pool, with spray, foam, bubbles and wet rock from one `shore::Whitewater` run, as a Beauty and Clay pair with its QA report. `--diagnostics` adds separate views of the tracers and of the wetness. The wave follows a formula and is not a fluid solution. The design is inspired by Intertidal by Yong Su (MIT); no code or asset was taken from it. (#146)
- An agent skill, `skills/symplect3d/SKILL.md`, which guides a coding agent through a verified Beauty and Clay pair and the QA report. (#134)
- A prompt recipe in three languages for a 15-second close-up of a slug on a rainy wooden deck (`prompts/recipes*.md`). (#131)

### Fixed

- `caustics::caustics`: on a steep or bumpy floor, such as a stony bank below wavy water, the search for where a beam lands could jump hundreds of metres. The call then took many times as long or returned "the light moves too far sideways for this grid". The landing now stays between the points above and below the ground that the search has found, and a beam that barely closes on the ground no longer leaps. Smooth floors within the documented limits give the same bits as before, as far as the tests and comparisons show; steeper floors can give different maps. A beam that lands extremely far away also no longer overflows a row number, which panicked in debug builds. (#137)

### Verification, provenance and release process

- `tests/v030_compat.rs` holds the public API, the built-in Beauty, Clay and QA output and the CLI and audio contract of v0.3.0 in place. (#134)
- `compliance/sources.json` records the origin and license of ported code, design references and binary assets, and `scripts/check_provenance.py` generates `THIRD_PARTY_NOTICES.md` from it. The same script checks the licenses of both Cargo feature graphs and the contents of a crate or a release ZIP. CI now runs the offline check on every pull request. (#135, #144)
- `scripts/compare_artifacts.py` records digests of one native CPU run and compares the records of x86-64 and ARM64 hosts. (#136)
- `scripts/release_check.py --release-gate` collects the evidence of a release into one pass or fail result. (#147)
- macOS tests moved from pull requests to a separate workflow that runs on `main` and daily. (#138)
- The READMEs now open with the choice between the engine alone, the opt-in `adult-motion` feature and external assets that are not bundled. The provenance check lets only the three READMEs and the three guides name a public-domain license, for such assets.

## [0.3.0] - 2026-12-29

symplect3d now draws water balloons that burst and a slug on its mucus, simulates drops, threads of liquid and twisted ropes, and gives its library a path tracer, a material model, environment maps, lenses, denoising and adaptive sampling. The command line can describe and time the computer it runs on, and a sequence can be rendered on several machines. Several parts are much faster. The pull request numbers in this section cover every merge since v0.2.0 (#69 to #74 and #104 to #129).

**The Beauty images of both built-in scenes differ from those of v0.2.0** (#118, for #91 and #95). The highlight of the sun now follows GGX with the height-correlated Smith visibility, metals no longer take diffuse light from the sky and the ground, and soft shadows no longer jump over thin parts. These are physical corrections, so the golden image hashes in `tests/scenes.rs` were updated on purpose. At 960×540, compared with the commit before the change, 2.15% of the Beauty pixels of the sunset scene and 9.7% of those of the shore differ by more than 2 of 255 levels; the largest differences are 100 and 73 levels. `geometry_hash` is the same for both scenes. The Clay image of the shore is identical, and that of the sunset scene differs in 0.002% of its pixels, by at most 2 levels, where a shadow changed. Compare new Beauty images and checksums only with each other. The other changes keep the default output, as far as their tests and comparisons show.

Timings below were measured on an Apple M3 Pro in the pull request that made the change, under different loads, and were not all measured again for this release. Unless a line says otherwise, x86-64 and Linux timings were not measured.

For the release as a whole, `scripts/bench.py` alternated v0.2.0 and v0.3.0 on the same Mac at 640×360, 1 sample, with 1, 2 and 4 threads and 11 runs each. Both built-in scenes took 47 to 52% less CPU time. Both versions were built with Rust 1.101.0.

### Added

- Water balloons. `balloon::Balloon` is a rubber membrane (neo-Hookean) around a fixed volume of water, with contact, friction and tearing, after which the water flies as points. `examples/water_balloon.rs` draws one that bounces and one that bursts. No air, self-collision, bending or strain stiffening; the water sits on the skin, so it does not slosh. (#107)
- Drops and liquid threads. The new `drip` module follows a thread of liquid in one dimension, with surface tension, Trouton viscosity and optional Oldroyd-B elasticity, until it breaks into drops that keep its volume. `examples/liquid_threads.rs` shows it. No contact angle, air drag, shear thinning or splashes; only checked on macOS arm64. (#70)
- A slug. `slug::Slug` crawls with waves along its foot and leaves mucus that `Film::pour` lets flow. `examples/garden_slug.rs` draws it on a wet stone. Its parameters are representative and were not compared with measurements. (#105)
- Twist, contact between strands and laid ropes. `Strands::step_with_contacts`, `Strands::step_twisted` with `rope::Twist`, and `rope::Lay`; `examples/twisted_rope.rs`. `step_with` is unchanged. Strands in contact need little or no damping and short substeps, and 100 strands of 64 points took about 175 ms per step on three threads. (#69)
- Leaf shapes, light through leaves and contact between leaves. The `foliage` module has outlines of maple, ginkgo, camphor and bamboo leaves with veins; `Leaves::step_with_contacts` keeps the leaves of one swarm apart; `examples/autumn_leaves.rs`. Leaves may still overlap by up to 40% of their outer spheres, piles twitch, and a step with contacts costs far more. (#71)
- Environment maps. `envmap::EnvMap` reads Radiance `.hdr` and single-part scanline OpenEXR (uncompressed or RLE; PIZ is refused), turns and samples them by importance. No built-in scene and no command line option uses it yet. (#121, refs #88)
- A path tracer. The `path` module has next event estimation with multiple importance sampling, area, sun disk and environment lights, and the same bits at any thread count. Beauty and Clay do not use it. (#127, refs #78)
- A material model. `material::Bsdf` evaluates and samples diffuse, anisotropic GGX with multiple scattering, clearcoat, sheen and transmission. `Material` and `shade_beauty` give the same output as before; thin films, emission and dispersion are not included. (#124, refs #77)
- Sampling and denoising. `sampling` offers Owen-scrambled Sobol points with blue-noise decorrelation, adaptive sampling and ray cones; `denoise` is an edge-stopping À-Trous filter. In a test at 1920×1080, adaptive sampling was 4.5 to 5 times as fast as 16 samples in every pixel, and its picture was 45.1 dB (pole) and 54.1 dB (shore) from that one. `AovBuffers` has a new field, `clay_variance`. There are no command line flags, reconstruction filters or temporal accumulation. (#128, refs #75)
- Lenses and images beyond 8 bits. `camera` has a thin lens with depth of field, `post` exposure and bloom, and `hdr` writes linear images and buffers for compositing as 16-bit PNG, Radiance HDR and OpenEXR, with `HdrQaReport`. `examples/lens_and_light.rs`. The default render writes the same files as before. (#122, refs #76)
- Triangle meshes for water and thin shells. `mesh::TriangleMesh` has a watertight ray test, a shadow terminator offset, checks of closed shells and meshes of choppy seas. Breaking waves and spray are not included, and very choppy seas can cross themselves. (#125, refs #81)
- Command line. `symplect3d info --json`, `benchmark` (with `--estimate W,H,SPP`) and `autotune` describe and time the computer; `render --threads <n>` and `--progress` set the thread count and report progress as JSON lines; `--errors json` writes errors as JSON. The estimate covers rendering only, and `autotune` recommends a thread count without changing anything. (#106, closes #65)
- Distributed rendering. `scripts/farm.py` plans, renders, checks and joins a sequence in a shared folder, and `examples/saved_states.rs` renders a simulation from saved states. `docs/distributed-rendering.md` gives the trust model: whoever can write to the folder can replace results. It has not run on separate machines, on NFS or SMB, or with the real renderer on Linux or Windows. (#111)
- `scripts/pgo.py` builds with profile-guided optimization (3 to 4% fewer cycles on the built-in scenes; code that the profile does not cover can become slower), and `benchmarks/languages/` compares Rust, C++ and ISPC kernels. The project stays in Rust. (#112)
- `scripts/review_sheet.py` builds contact sheets, crops and difference pictures of frames for review. (#113)
- Benchmarks. `examples/kernel_bench.rs` and more options of `scripts/bench.py`, with a workflow for Linux x86-64 and arm64. (#72)
- `SnowShoreMacroScene::contact_shadows` turns on soft shadows of the sun and ambient occlusion on the ground, the boulders and the water, in Beauty and Clay. It is off by default, and the images are then those without it. At 960×540 it made a frame take about four to five times as long. A struct literal of `SnowShoreMacroScene` now needs this field. (#118)
- `Subsurface::shade_with_back_shadow` takes the sun visibility of the far side on its own, so a translucent body whose front is in shadow can still pass the light behind it. `shade` gives the same bits as before. (#116, #92)
- `Cloth::refined_mesh_with_weave` returns the mesh of `refined_mesh` with a `ClothWeave`: the place of every vertex on the flat sheet (`uvs`) and the direction of the warp yarns (`tangents`). It takes about 20 bytes per vertex more. (#116, #94)
- 13 prompt recipes in three languages (`prompts/recipes*.md`). (#114)
- A cover film and still in the README. (#73, #74)

### Changed & Performance

- `sdf::soft_shadow` never steps farther than the distance to the scene, and reads one more distance where a ray passes something between two steps. Penumbras have fewer rings. A ray that skims a surface needs more steps than before, so check `max_steps`; when they run out, the rest of the ray counts as clear. The sunset scene now uses 64 instead of 20. (#118)
- The shore scene takes about 46% less CPU time (2,065 ms to 1,122 ms at 1920×1080 on one thread), with about 4 MiB more memory and the same bytes. (#104)
- The pole scene shares work between neighboring rays: about 40% less CPU time, with the same output. (#109)
- Blocks of pixels are converted and hashed together: about 4 to 15% less total time at 1080p. Very narrow images are slower, and a custom `ComputeBackend` now gets one item per worker thread. (#108)
- Film and leaf kernels: at 11 threads a film step fell from 15.48 ms to 2.71 ms and a leaf step from 2.87 ms to 1.50 ms, with the same bits. Some film sizes became a little slower, and one large film was 24% slower at 8 threads. A collider that panics may now do so before another one reports its error. (#110)
- Motion blur renders faster and gives the same bytes as before: the pole at 1080p took 8% less CPU time with 4 samples and 28% less with 16. With a shutter, each frame now gets full batches of one sample of up to 64 neighboring pixels, and no memory is allocated per batch. A `SceneFrame` still shades the samples of a pixel in order on one thread, but with a shutter it shades other pixels between them. (#117, #93)
- `bvh::Bvh` has four children per node, builds in parallel and refits in linear time; `TriangleBvh` and an exact ray and capsule test are new. A tree of 288,800 cloth triangles builds 3.9 times as fast on 11 threads, and `thread_curtain` renders 5.3 times as fast. A frame of `smooth_cloth` is 1.2 to 1.3 times as fast, short of the goal of 2.5. (#120, refs #83)
- `math::portable::simd` computes sine, cosine, exponential, logarithm and power four at a time with the bits of the scalar functions (the functions of one argument are checked for every `f32` input), and `ParticleField::step` is about 2.5 times as fast. (#123, refs #82)
- Smoke and height fields skip empty space: `Medium::march` is 1.2 to 1.5 times and `optical_depth` 1.1 to 3.4 times as fast. The opt-in `optical_depth_sweep` is 7 to 50 times as fast, with a relative error of usually below 2% and up to 5.5% in small sparse grids. `HeightMap` is 6 to 11 times as fast for tall towers but only 1.03 to 1.06 times for gentle seas, short of the goal. (#126, refs #84)

### Fixed

- `LightingRig::shade_beauty`: the sun's highlight on smooth surfaces was too dim, so that a roughness of 0.05 gave a lower peak than 0.1, and it lacked the Smith shadowing and masking term, so that rough metals returned more light than they received at grazing angles. It now uses GGX with the height-correlated Smith visibility. `Subsurface::shade` draws the highlight of its surface film with it, so that highlight changes too. Smooth dielectrics at grazing angles can still return up to 1.5 times the light in `shade_beauty`; `Bsdf` does not. (#118, #91)
- Metals no longer take diffuse light from the sky and the ground, so rough metal is darker than before. (#118)
- `sdf::soft_shadow` stepped at least 2 cm and could jump over a thinner occluder, such as a plate of 2 mm. (#118, #95)
- Extreme or degenerate inputs no longer hang, overflow or give wrong results: `medium::optical_depth` with an endless range, very small or large fluid sources, a neighbor limit in `foam`, checks of outputs for very long sequences, a thread count above 4096 in `RAYON_RS_NUM_CPUS`, retries in `gpu::NATIVE`, and fast rotation of rigid bodies. `sea::Tile::sample` and `DensityGrid::interpolate` are inlined again, which took 33% off the time of `open_sea` and 18% off that of `ground_cloud`. (#119)
- A ray with a subnormal direction component no longer misses in `bvh`. (#120)
- `HeightMap` rays on the edge of the last column of cells hit again. (#126)
- Before release, a blind review of the new code found ten defects in `mesh`, `medium`, `Bsdf`, `envmap`, `bvh` and `hdr`, among them NaN and infinity from valid extreme inputs. Each is fixed with a regression test. (#129)

### AI Workflow

- `AGENTS.md` and `docs/agent-workflow.md` give one task template, the review and the checklist of a pull request. (#115)
- Most of the changes of this release were written by AI agents under the direction of the owner: Claude Opus 5.6 and Claude Sonnet 5.6 for design and implementation, Codex GPT-6.3-Astra for audits, implementation and blind reviews, and Gemini 4 Neon to coordinate. Each pull request names the roles and what was not checked.

## [0.2.0] - 2026-12-28

symplect3d can now draw clear water with refraction and caustics, a sea that runs to the horizon, smoke and powder that surfaces stand in, moving air that carries grains, rocks that roll and collide, meshes of triangles and tens of thousands of copies of them, lather, and motion blur, and it can report the exact screen motion from one frame to the next. Each of these has an example in this repository. The Beauty images of both built-in scenes differ from those of v0.1.3 because of a fix to the sky reflection. Their Clay images and `geometry_hash` are unchanged.

### Added

- Clear water. `refraction::ClearMedium` splits a ray at the surface, with the unpolarised Fresnel reflectance and total internal reflection, and dims light over a path by the Beer-Lambert law. `caustics::caustics` follows sunlight through a wavy surface to the floor. `examples/clear_water.rs` draws rocks and posts below the water as Beauty and Clay, and a third picture, `clay_behind.png`, with what lies below the surface, which Clay shows as opaque grey.
- A sea. `sea::Sea` sums linear waves that obey the dispersion relation with surface tension and one depth, by an FFT on periodic tiles. `SeaFrame` gives height, slope and a bound. `examples/open_sea.rs` draws it up to the horizon.
- Large height fields. `heightmap::HeightMap` samples a height function on a grid and intersects rays with its bilinear surface without a slope bound, skipping blocks of cells that lie below the ray. `examples/open_water.rs` draws a `WaveField` with it, and `field::WaveFrame::max_height` is public for the same use.
- Smoke, dust and powder snow that surfaces can enter. `medium::DensityGrid` holds extinction, `medium::optical_depth` integrates it toward a light with the shadows of solids, and `medium::Medium::march` returns the scattered light and the transmittance up to a surface. Light is scattered once. `examples/ground_cloud.rs` draws a cloud on the ground around three objects.
- Air that carries grains. `fluid::FluidGrid` is a grid with walls or open sides, sources and a force given by the caller. `examples/powder_slope.rs` lets a heavy cloud run down a slope.
- Rigid bodies. `rigid::RigidWorld` moves bodies that fall, collide and come to rest on a height field, with mass properties from closed triangle meshes, convex hull contacts, restitution, friction and rolling resistance, and a `ContactEvent` for every point that pushed. `ContactEvent::blow` turns an impact into a push for `audio::ring`. `examples/rolling_rocks.rs` draws rocks on a slope.
- Triangle meshes and many objects. `bvh::Bvh` is a bounding volume hierarchy over boxes with nearest and any hit queries. A closure tests the primitive, so one type serves triangles, instances and SDF objects, and equal distances go to the lower index. `bvh::ray_triangle` is a watertight test after Woop, Benthin and Wald (2013). `examples/boulder_field.rs` renders 44,000 instanced rocks through a two level tree.
- `Cloth::refined_mesh` and `ClothMesh` give a finer mesh of a sheet for drawing, from a uniform cubic B-spline. The simulation state is unchanged. `examples/smooth_cloth.rs` renders a draped sheet with and without it.
- Lather and soap films. `foam::FilmReflectance` gives the reflected color of a free liquid film in linear Rec.709 from its thickness and the angle of view. `foam::Lather` simulates a lather on a wall as soft bubbles that slide, coarsen, drain and burst, with the same bits for any number of threads and any order of the bubbles. `examples/lather.rs` draws lather sliding down a wet tiled wall, or one soap bubble.
- Screen motion. `Scene::position_at` tells where a surface point is at another time, and `motion::try_render_motion` turns it into the motion of each pixel to the next frame, with a visibility mask and surface IDs. Both built-in scenes implement it; water and sky have no motion. `render --motion <path.flo>` writes a Middlebury `.flo` file with `_mask.png` and `_ids.png`. `examples/moving_shapes.rs` shows it.
- `scripts/qa_diagnostics.py` can report the difference between two frames for each surface along the motion (`--next-beauty`, `--motion`), draw Clay edges over Beauty (`--overlay-out`) and build a labelled grid of pictures (`--grid`). Without the new options its output and exit codes are unchanged.
- Motion blur. `render --shutter <degrees>` and `RenderOptions::shutter` take each sample at its own moment, with one prepared frame per sample. `examples/motion_blur.rs` compares it with other methods.
- Part of a frame. `render --region X,Y,W,H` and `RenderOptions::region` render a rectangle with the pixels of the whole frame. `try_render_with` takes the options.
- A third image of what lies behind a transparent first surface. `SceneFrame::shade_clay_behind` shades it, and `try_render_layers` returns it in `RenderLayers` when `RenderOptions::clay_behind` asks. The pair, the geometry hash and the number of primary traces do not change. `scripts/qa_diagnostics.py --clay-behind` checks that the image is neutral and reports its edge overlap with Beauty.
- `SampleId`, `SceneFrame::trace_samples` and `SceneFrame::shade_sample` give a frame the pixel and sample of each ray. `sample_offset` is public.
- `material::AerialPerspective` and `LightingRig::apply_aerial_perspective_with` set the density, tint and limit of the haze. `AerialPerspective::horizon` lets surfaces that run to the horizon reach the sky color. `examples/horizon_haze.rs` compares the two.
- `Camera::project` maps a 3D point to its pixel position and depth, the inverse of `Camera::ray`.
- Saved simulations continue with the same bits, through `Leaves::set_orientation`, `Film::state` and `Film::set_state`, and `TubeState` with `ShishiOdoshi::state` and `ShishiOdoshi::set_state`.
- `ImageBuffer::encode_png` and `EncodedPng::save` compress an image and write it in two steps.
- `scripts/release_check.py` runs the acceptance checks of a release build and writes `record.json` and `record.md`. `docs/release-checks.md` lists the requirements, budgets, manual checks and open items.
- `docs/guide.md`, also in Japanese and Chinese: measurements, commands, architecture, workflow, and sections that pair each formula with the lines that compute it. Its Rust examples are compiled as doctests.
- `examples/render_stages.rs` draws one scene in seven stages, from its distance field to Beauty. `examples/figure_data.rs` writes the data of the figures, and `docs/figures/build.py` redraws them from the output of the engine.
- `prompts/`: the requests given to AI agents to make the samples, templates to try them, an abstract version of the request the repository started from, and the sample pictures in `docs/images/gallery/`. These are left out of the published crate.

### Changed

- The Beauty images of `sunset_pole_clouds` and `snow_shore_macro` differ from those of v0.1.3, because the sky reflection now follows the view angle (see Fixed). Clay images and `geometry_hash` are unchanged, so compare new Beauty images and their checksums only with each other. At 640×360, frame 0, 1 sample, the report changes as follows. Both sides of `beauty_clipped_white_pct` use the new definition below; the report of v0.1.3 itself shows 0.0000 for both scenes.

  | Metric | pole, v0.1.3 → 0.2.0 | shore, v0.1.3 → 0.2.0 |
  | --- | --- | --- |
  | `clay_edge_overlap_ratio` | 0.9608 → 0.9671 | 0.7868 → 0.8096 |
  | `sobel_gradient_correlation` | 0.905393 → 0.910735 | 0.490933 → 0.562612 |
  | `beauty_mean_luma` | 202.609 → 202.369 | 172.217 → 173.436 |
  | `beauty_clipped_white_pct` | 0.0000 → 0.0000 | 0.7622 → 0.7535 |
  | `beauty_crc32` | 1566402861 → 209983428 | 2990934479 → 2842711616 |

- `beauty_clipped_white_pct` counts pixels with all channels at 250 or more, in the Rust report and in `scripts/qa_diagnostics.py`. It used to count 255, which the tone curve never produces, so it was always 0 for images from the engine. Do not compare it with reports of v0.1.3 and earlier. The JSON keys, their order and `pass` are unchanged.
- `render` stops with exit code 2 when two of its PNGs and reports are the same file, through symbolic links or, on Linux and macOS, hard links. It checks all outputs before rendering, and each output again before writing it. It fails before rendering if it cannot check an output. Do not use `.symplect3d-<number>.tmp`, the name of a temporary file, as the name of an output.
- When a complete output cannot be renamed over its destination, the write fails instead of copying into the old file. The old file stays, and the error names the `.symplect3d-*.tmp` file that may hold the new contents.
- `render` checks and compresses a finished frame on several cores. Files and their order are unchanged. It holds the compressed images in memory until they are written, 14 to 19 MB more at 3840×2160 in our measurements.
- The READMEs are now a short illustrated introduction in three languages, and the details moved to the guide.

### Fixed

- The sky reflection took its Fresnel term from the sun's half vector, so it changed with the sun direction even when the sun was dark. It now follows the view angle, capped at `max(1 - roughness, f0)`.
- A failed write did not say which frame or file it was about. Errors of `render` now start with the frame number and name the file, and errors of `audio` name the file.
- An output whose attributes could not be read was emptied before the new contents were written. It is now left as it is and an error is returned. A copy into the old file after a failed rename could lose it in the same way.
- Cleaning up after a failed write could empty a file that had already been published, or, on Linux and macOS, remove another file that had taken the temporary name.
- A report that was a link to a PNG replaced the image with JSON, and `render` reported success.
- A file whose permissions were narrowed while it was being written got its old, wider permissions back.
- An output named like a temporary file, such as `.symplect3d-0.tmp`, was visible before it was complete.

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
