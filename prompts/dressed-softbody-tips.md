# Dressed soft-body 4K production tips & prompt guide

English | [日本語](dressed-softbody-tips.ja.md) | [简体中文](dressed-softbody-tips.zh-CN.md) | [All prompts](README.md)

Practical lessons and copy-paste prompt templates distilled from two 4K dressed torso-costume production studies built on `symplect3d` (`v0.4.0`, commit `d6926b8c758e1ee9fa47b8cc2127227f3465ac3b`). Tip 5 and Prompt C cover a later step: adding sound effects to a finished silent film.

## Scope & disclaimer

- **Clothed adult fictional avatar / dress-form study only.** Every tip and prompt below targets a neck-to-hip adult fictional dress form wearing layered clothing (an off-shoulder gathered blouse, puffed sleeves, underbust corset, and shoulder straps).
- **Artistic CGI simulation only.** Nothing in this guide or in `symplect3d` represents real human measurements, anatomical or medical accuracy, or garment support/performance evaluation.
- **Opt-in `adult-motion` feature (default OFF).** `symplect3d` keeps its built-in pure-Rust `NatuPy` port (`400_bra` only) behind the optional Cargo feature `adult-motion` and requires explicit `adult: true` confirmation at runtime.
- **No external reference images bundled.** Turnaround reference images used during silhouette fitting are never embedded, rendered, or committed to this repository. All geometry, fabric weaves, shading, and motion in the studies below were generated 100% procedurally in pure Rust inside separate scene crates whose source is not bundled in `symplect3d`.

---

## Tip 1: Split into two stages (Sculpture/Lighting/Cloth first → Secondary Motion second)

Trying to solve silhouette sculpting, studio lighting, multi-layer cloth draping, and secondary soft-body dynamics in one prompt usually causes regressions: a cloth fix alters the silhouette, or a motion tweak breaks lighting and contact geometry. Splitting the work into two clean stages kept both sides verifiable:

1. **Stage 1 — Full-torso sculpture, studio lighting, and layered cloth:**
   - Build the neck-to-hip dress-form silhouette, angled sunlit window light with plaster-wall bounce, `subsurface::Skin` subsurface scattering, layered garment patterns (off-shoulder gathered white blouse, puffed sleeves, charcoal underbust corset, shoulder straps), and `cloth::LayeredClothWorld` (3 moving cloth sheets—bodice plus left and right sleeves—with the corset and straps included as body-attached contact layers).
   - Keep 100% pure-Rust procedural geometry and scale-preserving procedural weaves (no external meshes, photos, or textures).
   - Measured Stage 1 baseline:
     - **0 body penetrations** and **0 inter-layer intersections** across all 360 frames on both simulation cloth and refined render meshes.
     - Turnaround silhouette overlap (GrabCut foreground IoU at front-facing frame 32; approximate due to segmentation error): **0.904** front, **0.940** side, **0.940** back (neck-to-hip), and **0.913 / 0.948 / 0.949** on the corset torso (`0.90–0.95` across views).
     - 48/48 UHD Beauty/Clay diagonal-wipe frames passing `QaReport`.
2. **Stage 2 — Layer pure-Rust `NatuPy` secondary motion on top:**
   - Leave the Stage 1 crate and master untouched and create a separate Stage 2 crate that adds pure-Rust `NatuPy` (MIT, `Copyright (c) 2026 るー (@ru__ru__ru__ru)`) secondary motion on top of the verified rig, driving `LayeredClothWorld` via per-frame deforming body collider meshes and pin targets (one-way body-to-cloth coupling).

### Practical multi-model note

Different AI models enforce different content policies: in practice, some models decline video briefs involving bust secondary motion even when the subject is explicitly clothed, adult, and fictional. Separating Stage 1 and Stage 2 addresses this cleanly and transparently without changing the creative brief:

- Run **Stage 1** (full-torso costume sculpture, studio lighting, `subsurface::Skin`, and `LayeredClothWorld` drape) with your preferred geometry and look-development model.
- Run **Stage 2** (`NatuPy` physics integration, amplitude calibration, and close-up framing) with a model whose usage policy permits clothed adult artistic physics simulation.
- For Stage 2, splitting responsibilities into three roles worked well in practice: an **implementation lead** (motion preset selection, Rust solver adaptation, cloth coupling), a **verification & camera engineer** (independent numerical parity against pinned Python `NatuPy`, close-up camera, encoding/QA pipeline), and an **independent visual reviewer** who inspects rendered contact sheets and 4K stills blind.

---

## Tip 2: Calibrate physics amplitude & drive (Real measured lessons)

### Why `400_bra` + gentle motion looked almost static

`symplect3d`'s built-in `adult-motion` feature ships the `400_bra` preset (400 mL with bra support). In an earlier gentle-drive trial with `400_bra`, thorax-relative N3 vertical travel measured only **3.34–3.39 mm** peak-to-peak. While numerically active in CSV logs, ~3.4 mm of residual travel under a gathered blouse is barely readable at full-torso 4K framing.

### Switching to `859.93_none` + `52 mm` / `2.000 Hz` vertical drive

In the external Stage 2 scene crate, adapting the pure-Rust `NatuPy` solver to the upstream **`859.93_none`** preset made secondary inertia unmistakable while keeping all cloth contacts clean:

- **Model & coefficients:** Pinned `mino-minomushi/NatuPy` commit `dfc65a6cee27d32ca167632c95808764f6039b1a`, case `859.93_none` (`softness = 1.0`, artistic `damping = 0.6`, `adult = true`; note that `859.93_none` is a dynamical coefficient preset, not a measurement of the sculpted mesh volume). Converted into **13,222 `binary64` (`f64`) coefficients** (5-DOF state, 12 supports, 19 readout points, 196-component history).
- **Numerical parity:** Max absolute difference on thorax-relative N3 vertical displacement versus pinned official Python `NatuPy` was **`< 0.000000950 mm`** (implementation parity check only, not real-body accuracy). All production physics ran in pure Rust; official Python `NatuPy` was used solely for offline numerical verification.
- **Thorax drive:** **`52 mm`** peak-to-peak vertical sine (`y(t) = 26 sin(4πt) mm`) at **`2.000 Hz`**, stepped at 120 Hz (`specific_force = g - a(t)`, `omega = alpha = arm = 0`) after a 9-second warm-up, then coupled one-way into `LayeredClothWorld` (32 rest + 36 warm-up + 360 film frames, 6 substeps/frame).

### Measured 360-frame motion (24 fps)

Lag is the 2 Hz fundamental phase delay relative to the thorax drive; `r` is the simultaneous Pearson correlation with thorax displacement.

| Series | Min (mm) | Max (mm) | Peak-to-peak (mm) | Lag (ms) | Lag (frames) | `r` vs thorax |
|---|---:|---:|---:|---:|---:|---:|
| Thorax vertical drive | −26.00 | +26.00 | **52.00** | 0.00 | 0.00 | 1.000 |
| N3 thorax-relative | −8.67 | +31.27 | **39.94** | **62.14** | **~1.49** | **0.554** |
| N3 including thorax | −34.67 | +46.28 | **80.95** | 21.19 | ~0.51 | 0.924 |
| Render patch (8-vertex mean, relative) | 468.11 | 507.79 | **39.68** | 62.13 | ~1.49 | 0.554 |
| Blouse front weighted (`Z > 140 mm`, relative) | 464.58 | 512.51 | **47.93** | 65.80 | ~1.58 | 0.528 |
| Blouse front weighted (including thorax) | 438.58 | 525.51 | **86.93** | 25.16 | ~0.60 | 0.900 |

- In the first 12 frames (`f0–11`), the thorax peaks at `f3`, thorax-relative N3 peaks at `f5` (+2 frames / 83.33 ms), and all series hit their trough at `f9` (non-sinusoidal asymmetry explains why extrema lag differs slightly from fundamental lag).
- Even at **39.94 mm** N3 relative travel and **47.93 mm** blouse-front relative travel (**86.93 mm** including thorax), `LayeredClothWorld` maintained **0 body penetrations** and **0 inter-layer intersections** across all 360 frames on both simulation and render meshes.

---

## Tip 3: Bake once, shoot multiple framings (`work/bake.bin` reuse)

Layered cloth with a deforming body is by far the longest step: baking 32 rest + 36 warm-up + 360 film frames in Stage 2 took **4,299 s (~71.7 min)** on 7 threads, whereas each 360-frame 4K render took only **~11 minutes**.

Always serialize the baked cloth cache to `work/bake.bin` and record its SHA-256 digest in every render's QA summary (`qa/summary.json`, `qa/closeup-summary.json`). Reusing the exact same `work/bake.bin` lets you render multiple framings, lighting tweaks, and camera angles with **zero re-bake time** and identical underlying physics:

| Master | Vertical FOV | Center height | Camera distance | Measured framing | 4K render time | MP4 size / bitrate |
|---|---:|---:|---:|---|---:|---:|
| Full-torso wide shot | **880 mm** | 366 mm | 3,200 mm | Full neck-to-hip torso | 639 s (~10.7 min) | 33.2 MB (~17.7 Mbps) |
| ~70% bust close-up | **330 mm** | 497 mm | 3,200 mm | **69.6–70.0%** frame height (gather top to corset top across 8 1080p frames) | 687 s (~11.5 min) | 69.1 MB (~36.9 Mbps) |

- Both Stage 2 masters verified the exact same `work/bake.bin` SHA-256 (`9e234b5b9972d1638d3485964d438547f6965c3724eebdbae20de583a9d54ca5`).
- Adjust procedural weave filtering for perspective projection and pixel footprint in the close-up camera so fabric threads stay crisp without aliasing, and run a byte-exact regression test confirming that adding the close-up mode does not alter the wide-shot frames (`f0` and `f5` matched byte-for-byte at 1080p).

---

## Tip 4: Visual QA, Beauty/Clay wipe & BT.709 UHD mastering checklist

Never launch a 360-frame 4K render directly from numeric CSV logs alone. Walk through this checklist in order:

1. **Pre-master motion & 4K still inspection:**
   - Render 1080p motion-phase contact sheets covering peak, mid, trough, and rebound (`f0–11` wide, a thorax-subtracted diagnostic relative sheet to isolate secondary bounce, and close-up frames `f0, 3, 5, 8, 9, 11, 24, 36`).
   - Render and visually inspect 4K UHD stills at key frames (for example `f5` peak bounce, `f132` Beauty→Clay wipe midpoint, `f201` Clay rear/turnaround view, `f252` Clay→Beauty wipe midpoint) in **every** framing before launching the 360-frame pass.
   - Verify wipe-seam silhouette continuity, visible rear straps/pleats in Clay, and check deep dark vertical creases during peak motion (`f4–6`) to confirm no background tear appears.
2. **Standard 15-second Beauty/Clay wipe timeline (24 fps, 360 frames):**
   - `f0–119` (0–5 s): Beauty
   - `f120–143` (5–6 s): diagonal wipe Beauty → Clay
   - `f144–239` (6–10 s): Clay (including side/back turnaround)
   - `f240–263` (10–11 s): diagonal wipe Clay → Beauty
   - `f264–359` (11–15 s): Beauty
3. **Strict 48/48 UHD wipe `QaReport` verification:**
   - Check all 48 wipe frames (`f120–143` and `f240–263`) for every master and require **`pass = true`**, **`geometry_parity_mismatch_px = 0`**, and **`clay_max_chroma_diff = 0`**.
4. **Honest reporting of refined same-sheet self-intersections:**
   - Separate three distinct checks in your report: (a) simulation-cloth penetration / layer / self-intersection counts, (b) refined render-mesh body & inter-layer intersection counts, and (c) refined render-mesh **same-sheet** self-intersection counts after subdivision and procedural gather folds.
   - In both studies, simulation cloth had **0 self-intersections** and refined meshes had **0 body penetrations and 0 inter-layer intersections** on all 360 frames, yet refined meshes still had same-sheet fold overlaps (Stage 1: sleeve cuff folds median 625, max 1,011 pairs/frame; Stage 2: median 99, max 753 pairs/frame, with ~85% of sleeve pairs tucked near cuffs, 0 in the bodice front-center target zone, and 0 doubly-visible pairs in a 1080p wide-shot single-sample check). Always report these numbers candidly rather than collapsing them into "zero intersections."
5. **UHD H.264 / BT.709 encoding, full decode & cleanup:**
   - Encode `3840×2160`, `24 fps`, `360 frames` (`15.000 s`), H.264 `High@5.1`, `yuv420p`, silent single video stream.
   - Tag BT.709 explicitly (`-colorspace bt709 -color_trc bt709 -color_primaries bt709 -color_range tv`) and set `-movflags +faststart` (confirm `moov` precedes `mdat`).
   - Run a full-stream decode check (`ffmpeg -v error -xerror -i <master.mp4> -f null -`), verify `ffprobe` stream metadata and MP4 SHA-256 against the QA JSON, and extract a 12-frame contact sheet directly from the finished MP4 for final visual inspection.
   - Once verified, remove intermediate 4K PNG frames and Rust `target/` build artifacts while keeping `work/bake.bin`, `qa/` logs, and contact sheets.

---

## Tip 5: Add water and cloth sounds to a finished silent film

This example adds only sound to a silent close-up of 34 seconds, 24 fps and 816 frames. The film shows one turn with dry cloth (`f0–263`), pouring water (`f264–383`) and one turn with wet cloth (`f384–815`). For steps that suit any subject and a Rust example, see [section 8 of the craft tips](../docs/craft-tips.md#8-adding-sound-effects-to-a-finished-film).

- **The sound effects belong to v0.6.0.** As of 2027-01-01 that version is not released, so build `main` to use them. This example was synthesized with commit `a615df2` of `main`.
- **No recordings are used.** The water and the cloth are both computed.
- **Listening tests are incomplete.** The project owner listened to an audition WAV of the sound effects and liked it as a whole. The single sounds have not been rated, and nobody has yet judged the sound made for this film by ear. The numbers below are measurements; they do not show that the sound is pleasant.
- `symplect3d` supplied the `cloth_rustle`, `water_drop` and `water_splash` effects and the WAV writer. The stream, the bubbles, the fiber grains, the air tone, the filters, the stereo and 7.1.4 mixes and the final gain come from a separate crate outside this repository. For stereo alone, `audio::SoundTimeline` and `save_wav_at_loudness` can mix the effects and set the level.

### Sound only what touches in the picture

The mix has four layers: cloth, water, drops and a very quiet air tone (about -55 LUFS). **The motion of the camera gets no sound.** Wind noise, propeller noise or a whoosh that follows the camera suggests a machine that is not in the picture, and it masks small rustles and drops. Where the form turns, only the cloth that the turn rubs is heard. There are no voices, no breathing and no music.

### Dry and wet cloth sound different

The speed of the cloth relative to the body was written to a CSV for every frame, from the saved cloth simulation. Each peak of the speed got two `cloth_rustle` sounds, one on the left and one on the right.

| Setting | Dry cloth | Wet cloth |
|---|---|---|
| `size` | 1.0 | 1.9 |
| Length of one sound | 1.4 (fast) to 2.0 (slow) times the gap between the valleys of the speed | 1.25 times the dry length |
| Final band | 260 Hz–6.0 kHz | 150 Hz–3.6 kHz |
| Fine fiber grains | up to 210 per second, 3.2–7.2 kHz | up to 130 per second, 1.5–3.4 kHz |
| Finished mix at 1–2 kHz / 4–8 kHz | -37.7 / -33.1 dBFS | -29.3 / -36.2 dBFS |

- **Faster motion sounds shorter, stronger and louder.** The length is 0.14–0.9 s. `speed` is 2.6 times the 95th percentile of the cloth speed, limited to 0.3–2.0 m/s. `strength` is 0.35 + 0.65 × the ratio of the speed to the fastest peak, and the level follows that ratio to the power of 1.6.
- **The peak sits at 42 %.** A `cloth_rustle` slides fastest from 35 to 50 % of its length. That part goes on the peak of the cloth speed, and the level follows the actual speed of the cloth.
- During the turns, quiet, slow `cloth_rustle` sounds of 1.5–2.4 s fill the gaps between the small motions.

These two commands let you compare dry and wet cloth. With these settings the spectral centroid falls from 5.6 kHz to 4.0 kHz.

```bash
./target/release/symplect3d sfx render cloth_rustle --seconds 0.35 --speed 0.85 --size 1.0 --seed 1 --out dry.wav
./target/release/symplect3d sfx render cloth_rustle --seconds 0.44 --speed 0.85 --size 1.9 --seed 1 --out wet.wav
```

### Join dense water with a stream

While the water pours, many drops land in a single frame. One `water_drop` for each of them sounds like a rattle of grains and not like a stream.

- **Stream:** noise limited to 420–2,900 Hz at four places, with a level that follows the flow to the power of 0.6. A slow sway and fine bubble sounds lie on top.
- **Accents:** `water_splash` (`size` 0.55–0.95) only at the first landing and at nine peaks of the flow.
- **Drops:** 101 drops, chosen from those with a radius of at least 0.7 mm closer together when the flow is stronger (about 0.05–0.6 s apart), play `water_drop` (`size` 0.6–1.9). The others become small grains. Both stay quiet while the water pours.
- **End:** the stream fades with the flow and hands over to the wet cloth and the drops.

### Levels for an ASMR-like mix, and measurements

Each layer was set in the section where it leads: cloth at -22.5 LUFS, water at -20.5 LUFS and drops at -25.5 LUFS, all before the final gain. The sum got a single gain, with no compressor and no limiter, to keep the difference between quiet and loud sounds.

| Measured after encoding | Stereo (AAC) | Spatial (APAC 7.1.4) |
|---|---:|---:|
| Loudness | -21.06 LUFS | -22.08 LUFS |
| True peak | -4.00 dBTP | -5.92 dBTP |
| Loudness range | 4.8 LU | 5.0 LU |
| Clipping, dropouts, jumps | 0 | 0 |
| Delay against the source mix | 0 samples | 0 samples |

- Sync was checked at 25 cloth motions and at the start and the end of the water. The largest offset was 22 ms; one frame at 24 fps is about 42 ms. Between the peaks of the cloth sound and of the speed, the median offset was 0 ms and the range -28 to +51 ms. By cross-correlation over whole sections, the sound lags by +3 ms for dry cloth, +1 ms for wet cloth and 0 ms for water.
- The hash of the video stream is the same in the original film and in every finished version.

### What went wrong, and the fixes

| What happened | Cause | Fix and result |
|---|---|---|
| The rustles were 129 ms late for dry cloth and 148 ms late for wet cloth | The time at which a sound reached half its level was put on the peak of the speed, so its body came after the peak | 42 % of the length went on the peak, and the level followed the cloth speed: +3 / +1 ms. The check was also changed to compare the envelopes of the sound and the speed |
| The water faded about 60 ms before the pour ended | The final fade began too early | The fade starts 0.3 s later and the sway is narrower: +14 ms |
| Drops stood out during the pour, and the mix clipped | Drops were made louder as the water increased | They now drop to 0.55 times their level during the pour: no clipping |
| About 72,000 landings of drops were counted | Falling drops stretch, and they were matched by their thickness | They were matched by the cube root of half length × thickness², which stretching does not change: 7,659 landings |
| The spatial version peaked at -0.84 dBTP when folded down to stereo | The sounds of twelve channels added up | The spatial version is 1 LU quieter, at -22 LUFS: -2.04 dBTP |

### Export a spatial audio version (macOS)

The sounds were placed in the twelve channels of a 7.1.4 CAF file and encoded with Apple's APAC. Left and right follow the place on the screen, height follows the height of the subject, and the LFE is silent. The channels are in the order L R C LFE Ls Rs Rls Rrs Vhl Vhr Ltr Rtr.

```bash
afconvert -f mp4f -d apac -b 1024000 -l Atmos_7_1_4 mix-7.1.4.caf spatial.mp4
```

The video track of the film and the audio track of `spatial.mp4` then went into an `AVMutableComposition` of AVFoundation, exported as `.mov` with `AVAssetExportPresetPassthrough`. This encodes neither of them again. `Atmos_7_1_4` is only the name `afconvert` gives to this channel layout. **The file is not Dolby Atmos.**

### Export for YouTube (Eclipsa Audio)

[YouTube's upload specifications](https://support.google.com/youtube/answer/1722171?hl=en) list stereo together with Eclipsa Audio. They do not list APAC. This command copies the H.264 video and adds AAC stereo as the first audio track and 7.1.4 Eclipsa Audio (IAMF with Opus) as the second.

```bash
ffmpeg -i film.mp4 -i mix-stereo.wav -i mix-7.1.4.caf -filter_complex "
  [2:a]channelmap=0|1:stereo[front]; [2:a]channelmap=4|5:stereo[side];
  [2:a]channelmap=6|7:stereo[back]; [2:a]channelmap=8|9:stereo[topfront];
  [2:a]channelmap=10|11:stereo[topback];
  [2:a]channelmap=2:mono[center]; [2:a]channelmap=3:mono[lfe]" \
  -map 0:v:0 -map 1:a:0 -map '[front]' -map '[side]' -map '[back]' \
  -map '[topfront]' -map '[topback]' -map '[center]' -map '[lfe]' \
  -stream_group "type=iamf_audio_element:id=1:st=2:st=3:st=4:st=5:st=6:st=7:st=8:audio_element_type=channel,layer=ch_layout=7.1.4" \
  -stream_group "type=iamf_mix_presentation:id=3:stg=0:annotations=en-us=default_mix_presentation,submix=parameter_id=100:parameter_rate=48000:default_mix_gain=-1.3|element=stg=0:headphones_rendering_mode=binaural:annotations=en-us=7.1.4:parameter_id=101:parameter_rate=48000:default_mix_gain=0.0|layout=sound_system=stereo:integrated_loudness=-21.03:digital_peak=-2.30" \
  -streamid 0:1 -streamid 1:2 -streamid 2:10 -streamid 3:11 -streamid 4:12 \
  -streamid 5:13 -streamid 6:14 -streamid 7:15 -streamid 8:16 \
  -c:v copy -c:a libopus -b:a 256k -b:a:6 128k -b:a:7 128k -c:a:0 aac -b:a:0 384k \
  -use_editlist 0 -movflags +faststart+negative_cts_offsets youtube.mp4
```

- **`default_mix_gain`, `integrated_loudness` and `digital_peak` are the values of this example.** Measure them again for your own sound. Here the Eclipsa Audio track was about 1.3 dB louder than the first track when folded down to stereo, and `default_mix_gain=-1.3` made them equal.
- Write `-c:a:0 aac` after `-c:a libopus`. FFmpeg gives priority to the later option, so in the other order the first track becomes Opus as well.
- The specifications ask for no edit list, and without one, players treat the padding at the start of AAC differently. In this example the offset was +21 ms in FFmpeg and -23 ms on macOS, both within one frame.

### What was checked, and what was not

| Item | Status |
|---|---|
| macOS reports the spatial version as playable and decodes 12 channels at 48 kHz | Checked with AVFoundation, without playing it aloud |
| The order of the twelve channels survives in the spatial version and in Eclipsa Audio | Checked with a test tone for each channel |
| libiamf, the official decoder, decodes the Eclipsa Audio track without delay | Checked |
| The sound appears spatial on the built-in speakers of a Mac or on headphones | **Not checked** |
| QuickTime Player spatializes 7.1.4 APAC for the built-in speakers | **Not checked** |
| YouTube accepts the Eclipsa Audio track and plays it as spatial audio | **Not checked; this example was not uploaded** |

---

## Copy-paste prompt templates

Copy any block into an AI coding agent with access to a `symplect3d` checkout. Edit measurements, garment colors, camera framing, or time budgets as needed.

### Prompt A — Stage 1: Full-torso costume sculpture, studio lighting, `subsurface::Skin`, `LayeredClothWorld`, 4K Beauty/Clay wipe

```text
Build a standalone Rust crate (outside the symplect3d repository, depending on symplect3d
by path) that produces a 15-second, silent, 3840x2160, 24 fps (360-frame) 4K CGI study
of a clothed adult fictional neck-to-hip dress form wearing a layered costume.

Scope & rules:
- Artistic CGI costume and cloth simulation only; no human-body measurements, medical
  or anatomical claims, or garment performance claims.
- Do not modify tracked files in symplect3d. Keep [profile.release] with
  codegen-units = 1 and lto = "fat".
- Generate 100% of geometry, costume patterns, and scale-preserving fabric weaves
  procedurally in pure Rust. Do not bundle, embed, or render any external meshes,
  photos, textures, or reference images. (If I provide a local turnaround image for
  silhouette fitting only, never copy or embed it into the output or repository.)

Scene, shading & cloth:
- Sculpt an adult fictional neck-to-hip dress form in real millimetres.
- Dress it in a layered garment: an off-shoulder gathered white blouse with puffed
  sleeves, a dark charcoal underbust corset, and fitted shoulder straps.
- Shade skin with symplect3d::subsurface::Skin. Light the studio with angled window
  daylight and warm plaster-wall bounce so subtle cloth folds and skin translucency read.
- Simulate the blouse bodice and both puffed sleeves in cloth::LayeredClothWorld with
  the corset and straps included as body-attached contact layers.
- Rotate the form 360 degrees over 360 frames with gentle vertical motion.
- Save the deterministic cloth bake to work/bake.bin so appearance and camera changes
  can re-render without re-baking.

Timeline & QA:
- 0-5 s (f0-119): Beauty
- 5-6 s (f120-143): diagonal wipe Beauty -> Clay
- 6-10 s (f144-239): Clay
- 10-11 s (f240-263): diagonal wipe Clay -> Beauty
- 11-15 s (f264-359): Beauty
- Before launching the 360-frame 4K render, inspect 1080p preview frames and 4K Beauty,
  Clay, and wipe stills visually and fix silhouette, lighting, or contact defects.
- Verify across all 360 frames: 0 body penetrations and 0 inter-layer intersections on
  both simulation cloth and refined render meshes. Separately measure and honestly
  report any refined same-sheet self-intersections (for example inside hidden cuff folds).
- Verify 48/48 UHD wipe frames with QaReport: pass=true, geometry_parity_mismatch_px=0,
  and clay_max_chroma_diff=0.
- Encode H.264 High@5.1, yuv420p, 3840x2160, 24 fps, explicit BT.709 color tags
  (color_space/transfer/primaries=bt709, range=tv), +faststart (moov before mdat),
  and verify full decode with `ffmpeg -v error -xerror -i <mp4> -f null -`.
- Extract a 12-frame contact sheet from the finished MP4, inspect it, clean up
  intermediate PNGs and target/ while keeping work/bake.bin and qa/ logs, and write a
  report separating measured results, known limitations, and unverified items.
```

### Prompt B — Stage 2: Pure-Rust `NatuPy` secondary motion + bake-once wide & ~70% close-up 4K masters

```text
Clone/extend the verified Stage 1 torso-costume crate in a new standalone directory
(leave the Stage 1 crate and master untouched) to add pure-Rust NatuPy secondary motion
and render both a full-torso wide 4K master and a ~70% bust close-up 4K master from one
shared physics bake.

Scope & rules:
- Clothed adult fictional dress-form artistic simulation only (adult: true). No human
  measurements, medical claims, or garment performance claims.
- Do not modify tracked files in symplect3d. Keep all production physics 100% pure Rust.
- Include the upstream MIT license notice for mino-minomushi/NatuPy (Copyright (c) 2026
  るー @ru__ru__ru__ru) in credits and LICENSES/.

Secondary motion & cloth coupling:
- Adapt symplect3d's pure-Rust NatuPy implementation inside this external crate to the
  pinned upstream 859.93_none coefficient table (softness=1.0, artistic damping=0.6,
  adult=true; 13,222 binary64 coefficients). Note clearly in the report that 859.93_none
  selects dynamical coefficients and is not a volume measurement of the sculpted mesh.
- Verify offline numerical parity against pinned official Python NatuPy and require max
  absolute difference < 1e-6 mm on thorax-relative N3 vertical displacement. Use Python
  only for verification; production simulation must run purely in Rust.
- Drive the thorax vertically with 52 mm peak-to-peak at 2.000 Hz (y(t) = 26 sin(4*pi*t)
  mm), stepping specific force g - a(t) at 120 Hz after a 9-second warm-up.
- Couple the deforming body collider and pin targets one-way into LayeredClothWorld
  (rest + warm-up + 360 film frames, 6 substeps/frame). Require 0 body penetrations and
  0 inter-layer intersections across all 360 frames on both simulation and render meshes.
- Measure and report min/max/peak-to-peak (mm), 2 Hz fundamental phase lag (ms and
  frames), and Pearson r vs thorax for: thorax drive, N3 relative, N3 with thorax,
  render patch, and blouse front weighted height.

Bake-once multi-framing & QA:
- Save the deterministic 360-frame cloth cache to work/bake.bin, compute its SHA-256,
  and reuse the exact same work/bake.bin (zero re-bake) to render TWO 3840x2160, 24 fps,
  15.000 s masters:
  1. Wide full-torso master (vertical FOV 880 mm, center height 366 mm, distance 3200 mm).
  2. Close-up master (vertical FOV 330 mm, center height 497 mm, distance 3200 mm),
     measuring ~70% frame height from blouse gather top to corset top, with
     perspective-aware weave filtering. Confirm wide-shot frames stay byte-identical
     before and after adding close-up mode.
- Before rendering 360 frames, inspect 1080p motion-phase sheets (f0-11 wide,
  thorax-subtracted relative diagnostic sheet, and close-up phase frames) plus 4K UHD
  stills at key Beauty, wipe, and Clay frames (e.g. f5, f132, f201, f252) in both framings.
- Keep the 5 s Beauty / 1 s wipe / 4 s Clay / 1 s wipe / 4 s Beauty timeline on both
  masters. Require 48/48 UHD wipe frames passing QaReport (pass=true,
  geometry_parity_mismatch_px=0, clay_max_chroma_diff=0) on both masters.
- Separately measure and honestly report refined same-sheet self-intersections (location
  and visibility) without conflating them with inter-layer intersections.
- Encode both masters as H.264 High@5.1, yuv420p, explicit BT.709 tags, +faststart,
  verify full decode (`ffmpeg -v error -xerror -i <mp4> -f null -`), extract 12-frame
  contact sheets from both MP4s, delete intermediate PNGs and target/ while keeping
  work/bake.bin and qa/ logs, and summarize all measurements and limitations in REPORT.md.
```

### Prompt C — Add sound effects to a finished silent film (water and cloth)

```text
Add procedural sound effects from symplect3d to a finished silent film. Do not render
the picture again and do not encode it again.

Inputs (read only; do not change, move or overwrite them):
- Film: <film.mp4>
- Motion records: <CSV files with the cloth speed per frame, the water flow, and the
  places and sizes of the drops, or the simulation cache>
- A symplect3d checkout that includes the sfx command and audio::SoundTimeline

Scope & rules:
- If the motion records cannot be used, stop and report it. Do not place sounds by eye.
- Water and cloth lead. No voices, breathing, body sounds or music.
- Give the motion of the camera no sound: no wind noise, no propeller noise and no whoosh
  that follows the camera.
- Use no recordings. Do not modify tracked files in symplect3d; work in a separate Rust crate.
- Do not play sound aloud; check it by measurement. Do not publish or upload anything.

Sound design:
- Read the uses and ranges in `symplect3d sfx inspect cloth_rustle`, `water_drop` and
  `water_splash`.
- Cloth: put a cloth_rustle on each peak of the speed, with 42 % of its length on the peak,
  and let the level follow the cloth speed. Faster motion is shorter and stronger. Start
  from size 1.0 for dry cloth and 1.9 for wet cloth, and weaken the high band of wet cloth.
- Water: while it pours, join it with a continuous stream that follows the flow. Use
  water_splash only at the first landing and at peaks of the flow. Choose a few large drops
  for water_drop and keep them quiet during the pour.
- Give each event its own seed. Write its time, kind, settings and source values to events.csv.
- Write cloth, water, drops and air to separate WAV files and set their levels before you mix
  them. Apply one gain to the whole, with no compressor and no limiter.

Targets & checks:
- Stereo at about -21 LUFS with a true peak of at most -3 dBTP, and 0 clipped samples,
  dropouts and jumps.
- Join with -c:v copy and confirm that the ffmpeg streamhash of the video matches the original.
- Measure sync at 10 or more events and by cross-correlation over whole sections, and keep it
  within one frame. Compare quantities of the same kind, such as two envelopes.
- Decode the encoded sound and measure the loudness, true peak and delay again.
- Generate everything twice from the same inputs and confirm that all sound and CSV files are identical.
- Make at most 3 rounds of improvements. Report anything that still fails as a failure.

Write REPORT.md with separate parts for the settings, the measurements, the failures and
their fixes, and the unverified items. If no person has listened to the sound, say so, and
do not claim that it was checked by ear.
```

---

## Credits & notices

- **NatuPy (`mino-minomushi/NatuPy`)** — MIT License, `Copyright (c) 2026 るー (@ru__ru__ru__ru)`, pinned commit `dfc65a6cee27d32ca167632c95808764f6039b1a`. See [`LICENSES/NatuPy-MIT.txt`](../LICENSES/NatuPy-MIT.txt) and [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md). `symplect3d` bundles only the `400_bra` Rust port behind the opt-in `adult-motion` feature; `859.93_none` belongs in external scene crates together with the upstream MIT notice.
- **Neural Deformable Optimizer (NeDO)** — Apache-2.0 (`zhojyu/nedo`, `arXiv:2612.31513v2`). Design inspiration only for interleaved penetration truncation in `cloth::LayeredClothWorld`; no code, weights, or data from NeDO are bundled.
- **AI workflow disclosure** — The measured Stage 1 and Stage 2 studies summarized in this guide were produced with AI coding and review agents: Stage 1 sculpture, layered cloth, lighting, and visual checks were performed by Claude Opus, with encoding/QA scripts and notices handled by Claude Sonnet subagents; Stage 2 built on the Stage 1 sculpture using separate AI roles for motion/Rust physics/cloth coupling, independent Python numerical parity and close-up/delivery engineering, and independent visual inspection. Human review of the finished videos was still pending when those study reports were recorded. The water and cloth sounds of Tip 5 were designed, synthesized and measured by Claude Opus 5.6; no person has yet judged them by ear together with the film.
