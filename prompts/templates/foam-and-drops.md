# Template: Shampoo foam and falling drops

[日本語](foam-and-drops.ja.md) | [All prompts](../README.md)

This template was written afterwards, based on what we learned while making the samples. It is not the request that was actually used (see [originals](../originals/)). The same request will not give the same picture. Copy everything below the line to your agent and edit it as you like.

---

## Goal

A mass of foam with large and small bubbles on a tiled wall. Soapy water runs down in streaks, forms drops that neck and fall. Show thin-film colors and transparency. Do not draw any body, hand, hair or head. At least 10 seconds, 30 fps, 3840×2160.

## Set up

The first `cargo` command checks that the engine builds and runs on your machine. The last three create your own crate next to the repository and run it.

```bash
git clone --branch v0.1.3 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked --example shower_film -- 30 640 360 4 ./out/film
cargo new ../foam-work
cargo add --manifest-path ../foam-work/Cargo.toml --path .
cargo run --release --manifest-path ../foam-work/Cargo.toml
```

Write your code in `../foam-work/`. Do not edit the engine's tracked files. In your crate's `Cargo.toml`, set `codegen-units = 1` and `lto = "fat"` under `[profile.release]`.

Read `README.md` and the source of the modules below before you write code.

## What the engine gives you

- `film::Film` with `film::Liquid::SHAMPOO` or `WATER`: `pour`, `set_relief`, `step_with`, and `sample` for height and slope. `examples/shower_film.rs` is a working starting point (its skin strips must be replaced with a wall).
- `render::Scene`, `sdf`, `material::LightingRig`.

## What you must build yourself

Check this against the current source first. Comment every approximation and list it in the report.

- Bubbles, their contact walls and interference colors.
- Drops. The film does not drip, bead or pull strings.

## Look and motion

- Fix sizes in meters. A drop that falls must reach 9.81 m/s²; write a free-fall test.
- State the slow-motion factor (for example 8×) and apply it to every motion.
- Vary bubble size. Check for identical highlights repeated on many bubbles.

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
