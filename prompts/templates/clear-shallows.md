# Template: Clear tropical shallows

[日本語](clear-shallows.ja.md) | [All prompts](../README.md)

This template was written afterwards, based on what we learned while making the samples. It is not the request that was actually used (see [originals](../originals/)). The same request will not give the same picture. Copy everything below the line to your agent and edit it as you like.

---

## Goal

A shallow lagoon with white sand. The water is the subject: refraction, color that deepens with depth, caustics moving on the seabed, and reflection of the sky. At least 10 seconds, 30 fps, 3840×2160.

## Set up

The first `cargo` command checks that the engine builds and runs on your machine. The last three create your own crate next to the repository and run it.

```bash
git clone --branch v0.1.3 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../shallows-work
cargo add --manifest-path ../shallows-work/Cargo.toml --path .
cargo run --release --manifest-path ../shallows-work/Cargo.toml
```

Write your code in `../shallows-work/`. Do not edit the engine's tracked files. In your crate's `Cargo.toml`, set `codegen-units = 1` and `lto = "fat"` under `[profile.release]`.

Read `README.md` and the source of the modules below before you write code.

## What the engine gives you

- `field::WaveField` for the surface height, `field::CloudField` and `field::WindField` for the sky.
- `material::LightingRig::sample_sky` for what the water reflects.
- `math::fbm2`, `math::Fbm2Memo` for seabed ripples.
- `render::Scene` to draw your own geometry.

## What you must build yourself

Check this against the current source first. Comment every approximation and list it in the report.

- Refraction, absorption per color along the path under water, and the Fresnel mix with the reflection. The engine has none of these.
- Caustics computed from the same surface as the one you draw.
- Decide what Clay shows: if the water surface is the primary hit, Clay is opaque and the QA checks do not verify the seabed. State your choice in the report.

## Look and motion

- Use real depths in meters and derive the color from absorption, not from a painted gradient.
- Slow the clip down if the caustic pattern changes too fast to follow, and state the factor.
- Check the horizon and distant water for repetition and jagged edges at 1:1.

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
