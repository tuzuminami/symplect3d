# Contributing to symplect3d

Thank you for your interest. Anyone is welcome to open an [issue](https://github.com/tuzuminami/symplect3d/issues) or a [pull request](https://github.com/tuzuminami/symplect3d/pulls). Bug reports, new scenes, fields and SDFs, portability fixes and documentation improvements all help.

## Opening an issue

For a bug, include the exact command, the output of `symplect3d info`, your operating system and the QA JSON or images if a render looks wrong. For a larger feature, open an issue before writing the code so we can agree on the approach.

## Checks to run before a pull request

You need Rust 1.85+ with `rustfmt` and `clippy`. The OpenCV checks need Python 3.10+ with `opencv-python-headless` and `numpy`. Run everything from the repository root.

```bash
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
python3 scripts/check_provenance.py --check
python3 -m unittest scripts/test_qa_diagnostics.py scripts/test_bench.py scripts/test_model_bench.py scripts/test_release_check.py scripts/test_pgo.py scripts/test_farm.py scripts/test_review_sheet.py scripts/test_sound_sheet.py scripts/test_provenance.py scripts/test_compare_artifacts.py scripts/test_check_gpu_env.py scripts/test_check_gpu_ci.py
```

GPU code is behind the cargo feature `wgpu`, so check it separately. The tests need a graphics driver. Mesa's lavapipe (`mesa-vulkan-drivers` on Debian and Ubuntu) works without a GPU.

```bash
cargo clippy --all-targets --features wgpu -- -D warnings
SYMPLECT3D_REQUIRE_GPU=1 cargo test --features wgpu
RUSTDOCFLAGS="-D warnings" cargo doc --features wgpu --no-deps
```

Without a driver, omit `SYMPLECT3D_REQUIRE_GPU=1`. The dispatch and buffer limit tests still run. Use `WGPU_BACKEND=vulkan`, `gl`, `metal` or `dx12` to isolate one API when investigating a failure.

On a shared machine, limit the load with `CARGO_BUILD_JOBS=2` and `RAYON_NUM_THREADS=2`.

### What runs automatically

GitHub Actions runs `.github/workflows/checks.yml` on every pull request and on `main`. `.github/workflows/macos.yml` runs the macOS tests, with those of the modeling benchmark and its sandbox, on `main`: after a push, once a day and on request. A newer run cancels an older one, so not every commit gets its own macOS result. If a change can behave differently on macOS, run the tests there or start the workflow by hand on your branch.

| Check | Automated on | Still needed locally |
| --- | --- | --- |
| Tests with default features | Linux with Rust 1.85.0 and stable and Windows with stable; macOS with stable on `main` only | |
| Formatting, Clippy and rustdoc, with and without `wgpu` | Linux with Rust 1.85.0 and stable | |
| Python script tests | Linux with Python 3.10; `scripts/test_model_bench.py` also on macOS, on `main` only | |
| GPU kernels and GPU renders | Linux with stable, on Mesa's lavapipe without a GPU | `SYMPLECT3D_REQUIRE_GPU=1 cargo test --features wgpu` on a real GPU if you change GPU code or the CPU code it repeats |
| Smoke renders | No | If a change can affect an image |
| Performance | No | If a change is meant to affect speed |

A green run says nothing about real GPUs, image quality or speed. See [what CI checks with lavapipe](docs/gpu-verification.md#what-ci-checks-with-lavapipe). Report those results in the pull request.

## Smoke renders

Render both scenes and check each pair. Output goes to `out/`, which Git ignores.

```bash
cargo build --release
for scene in sunset_pole_clouds snow_shore_macro; do
  ./target/release/symplect3d render --scene "$scene" --pass both \
    --width 640 --height 360 --out "out/$scene" --qa-json "out/$scene/qa.json" &&
  python3 scripts/qa_diagnostics.py \
    --beauty "out/$scene/beauty_0000.png" --clay "out/$scene/clay_0000.png" \
    --qa-json "out/$scene/qa.json" --diag-out "out/$scene/diag" || break
done
```

Both reports must show `"pass": true`, `"geometry_parity_mismatch_px": 0` and `"clay_max_chroma_diff": 0`. Look at the images too, because a hole shared by both passes still counts as 0 px parity.

## Performance changes

Build the commit you started from into another directory, then compare both builds. The script fails if any image or report differs between builds, runs or thread counts.

```bash
python3 scripts/bench.py --baseline /path/to/older/target/release/symplect3d
```

Keep an optimization only if it lowers the CPU time. If a change alters the output on purpose, say so in the changelog.

## Releasing

1. On a branch, set the new version in `Cargo.toml` and the headings of all three guides (`docs/guide*.md`), run `cargo build` to update `Cargo.lock`, and move the entries under `[Unreleased]` in `CHANGELOG.md` to `## [X.Y.Z] - YYYY-MM-DD`.
2. Merge it into `main`, then put an annotated tag on the merge commit and push it:

   ```bash
   git fetch origin
   git tag -a vX.Y.Z <merge commit> -m "symplect3d vX.Y.Z"
   git push origin vX.Y.Z
   ```

3. Write the notes in a file, including the known issues and the environment you checked (operating system, processor and Rust version). Say what you did not check. Then create the release from the tag:

   ```bash
   gh release create vX.Y.Z --verify-tag --title vX.Y.Z --notes-file path/to/notes.md
   ```

   If the [GPU verification guides](docs/gpu-verification.md) link to a parity report of this release, build it from a clean checkout of the tag and add the file to the end of this command, with the name that the guides use.

Before tagging, run `python3 scripts/release_check.py --binary target/release/symplect3d --out out/release-check --baseline <previous release binary> --full` and put the record in the notes. See [release checks](docs/release-checks.md).

A release is finished only when `gh release view vX.Y.Z` shows it.

## Invariants to preserve

- **Beauty and Clay share geometry.** Trace each primary ray once and give both shaders the same hit or miss.
- **Clay is neutral.** Every Clay pixel satisfies `R == G == B`.
- **Cuts take one frame.** The timeline never blends the two passes.
- **Output is deterministic.** The same settings produce the same image at any thread count.
- **Bits do not depend on the platform.** Take sines, exponentials and powers from `math::portable`. Clippy rejects the methods of `f32` and `f64` outside tests, because they call the C math library. It also rejects methods of glam that do so or that round differently on ARM64.
- **The engine is portable.** Do not add CUDA or other vendor-specific dependencies.
- **GPU kernels match the CPU.** The files in `src/gpu/` repeat CPU code operation by operation. Change both sides together and use the functions of `gpu::NATIVE` or `gpu::EXACT` instead of bare `f32` operators.

Add a regression test with each bug fix. If a change affects a measured value or a test count, update all three guides (`docs/guide*.md`).

## AI-assisted contributions

AI-assisted pull requests are welcome as long as all tests and the Beauty and Clay parity invariants pass. Review the result yourself before you submit it, and include the commands you ran and their results.

## License

Contributions are licensed under the [MIT License](LICENSE).
