# Template: Shoreline close-up

[日本語](shoreline.ja.md) | [All prompts](../README.md)

This template was written afterwards, based on what we learned while making the samples. It is not the request that was actually used (see [originals](../originals/)). The same request will not give the same picture. Copy everything below the line to your agent and edit it as you like.

---

## Goal

A close-up of a wave running up a sand beach and draining back: a thin sheet of water, a lace of foam at its leading edge, wet sand that darkens and reflects after the water leaves, and individual sand grains. At least 10 seconds, 30 fps, 3840×2160. No people.

## Set up

The first `cargo` command checks that the engine builds and runs on your machine. The last three create your own crate next to the repository and run it.

```bash
git clone --branch v0.1.3 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../shoreline-work
cargo add --manifest-path ../shoreline-work/Cargo.toml --path .
cargo run --release --manifest-path ../shoreline-work/Cargo.toml
```

Write your code in `../shoreline-work/`. Do not edit the engine's tracked files. In your crate's `Cargo.toml`, set `codegen-units = 1` and `lto = "fat"` under `[profile.release]`.

Read `README.md` and the source of the modules below before you write code.

## What the engine gives you

- `field::WaveField { amplitude, wavelength, speed, direction }`: `at_time(t)` returns a `WaveFrame` with `height(xz)` and `foam(xz)`.
- `material::wet_sand_material(p, wetness)` and `material::LightingRig` (`shade_beauty`, `shade_clay`, `sample_sky`, `apply_aerial_perspective`).
- `film::Film` with `film::Liquid::WATER` can solve a thin layer on a flat patch. It wets everything and does not bead.
- `sdf::sphere_trace`, `sdf::soft_shadow`, `math::fbm2`, `math::Fbm2Memo`.

## What you must build yourself

Check this against the current source first. Comment every approximation and list it in the report.

- Run-up and backwash of the sheet. `WaveField` is a wave shape, not a flow over a beach.
- Foam lace that is carried by the water and thins out.
- Refraction through the water, and a wetness memory for the sand.

## Look and motion

- Fix the real size first (for example, the frame is 2 m wide). Choose grain size, wave height and speed from it.
- Watch the leading edge: it must not look like a straight flat band.
- Wet sand is darker than dry sand and dries gradually. Check that the change has no stripes.

## How to work

1. Check the motion at 640×360 and the material quality with 4K stills.
2. Open the images. Write down what each one looks like and what is missing for realism, then fix it.
3. **Stop after at most 8 such rounds per shot, or earlier when you no longer see improvement, and report.**
4. Look at several frames at full resolution (1:1), including the moments where the main effect happens, and compare consecutive frames.
5. If the same failure remains after 3 attempts, record it as a failure and move on. Do not relax a check to make it pass.

## Acceptance criteria

- Clay and Beauty share the primary hit: `QaReport::evaluate` reports `geometry_parity_mismatch_px == 0` and `clay_max_chroma_diff == 0`. This does not prove that the shape is right, so also look at the images.
- One frame rendered with `RAYON_NUM_THREADS=1` and with more threads gives identical PNG bytes.
- No flicker, jumps, objects passing through each other or floating objects in consecutive frames.
- No large clipped areas. Count pixels at 250 or above yourself; the engine's tone mapping can keep the QA count of pure white at zero.
- A report lists what was built, what was approximated, render time per frame, samples, and everything that is unfinished or unverified.
