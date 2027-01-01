# Working on symplect3d

Start with [CONTRIBUTING.md](CONTRIBUTING.md) for setup and the
[agent workflow](docs/agent-workflow.md) for the task template, review and PR checklist.
Any contributor or agent can follow these steps with the repository tools.

## Scope and publication

- Write one spec per task. Work on a topic branch from current `main` and propose
  one focused PR. Preserve unrelated edits. Never push directly to `main`.
- Use your public handle and GitHub noreply address for both author and committer.
  Inspect the staged diff and commit metadata before sharing. Keep personal data,
  secrets, machine-local paths, private logs and tool state out of commits and PRs.
- Keep generated evidence under ignored `out/`. Share only sanitized excerpts.
  Push, open a PR, merge or publish only when authorized.

## Invariants

- Keep Rust 1.85 as the minimum supported version (MSRV). No `unsafe` code.
  Keep default dependencies minimal. The CPU build needs no graphics driver.
  Keep GPU work behind the optional `wgpu` feature. Never require CUDA.
- For identical inputs preserve bit-exact default output across thread counts and
  platforms. Use `math::portable` for transcendental functions. Preserve operation
  order and rounding. No fused multiply-add (FMA), `mul_add` or fast math on these paths.
- Mirror shared kernel changes operation by operation in CPU and GPU code.
  Use `gpu::NATIVE` or `gpu::EXACT` as appropriate.
- Trace each primary ray once for Beauty and Clay. Require `pass: true`,
  `geometry_parity_mismatch_px == 0` and `clay_max_chroma_diff == 0`.
  Clay has equal RGB channels. A cut switches passes in one frame.

## Required checks

Run from the repository root. Run the Rust block twice, once with Rust 1.85.0
and once with stable, including matching rustfmt and Clippy. With rustup,
set `RUSTUP_TOOLCHAIN` to `1.85.0` and then `stable` in the shell environment.
Verify the active version for each run. These commands mirror
[Checks](.github/workflows/checks.yml).

```bash
cargo fmt --check
cargo test --locked
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps
cargo clippy --locked --all-targets -- -D warnings
cargo check --locked --all-targets --features wgpu
RUSTDOCFLAGS="-D warnings" cargo doc --locked --features wgpu --no-deps
cargo clippy --locked --all-targets --features wgpu -- -D warnings
```

Use Python 3.10 with the OpenCV and NumPy versions from Checks.

```bash
python scripts/check_provenance.py --check
python -m unittest -v scripts/test_qa_diagnostics.py scripts/test_bench.py scripts/test_model_bench.py scripts/test_release_check.py scripts/test_pgo.py scripts/test_farm.py scripts/test_review_sheet.py scripts/test_sound_sheet.py scripts/test_provenance.py scripts/test_compare_artifacts.py scripts/test_check_gpu_env.py scripts/test_check_gpu_ci.py
```

## Before handoff

- Add a regression test for each fix. Prove new bit-exactness, geometry and physics
  tests catch a targeted fault, then remove the fault and rerun.
- Follow the GPU, smoke render and benchmark checks in the contribution guide
  when applicable. Inspect actual images even when every QA metric passes.
- Have an independent reviewer inspect the diff and evidence blind. For image
  changes, inspect the sheets from `scripts/review_sheet.py` where available.
  Record findings before sharing the rationale.
- Separate measurements, estimates and unverified items. Disclose AI roles and
  human review in the PR. Confirm all five Checks jobs for the latest revision
  before merge. [macOS](.github/workflows/macos.yml) runs only after merges and
  daily. Record any unavailable check as pending.
