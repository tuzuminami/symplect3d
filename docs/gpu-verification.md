# GPU Verification Setup (macOS Metal & Google Colab Headless Vulkan)

**English** · [日本語](gpu-verification.ja.md) · [简体中文](gpu-verification.zh-CN.md)

This guide explains how to prepare and run vendor-neutral GPU verification for `symplect3d` (`--features wgpu`, zero CUDA) on local macOS (Metal) machines and on NVIDIA GPUs in Google Colab (headless Vulkan). To move your own scene to the GPU, see [Tips for moving a scene from CPU to GPU](cpu-to-gpu-tips.md).

## CPU Ground Truth vs. GPU Accelerator QA

`symplect3d` separates bit-exact CPU ground truth from optional GPU acceleration:

| Role | Build / Backend | Guarantees & Scope |
| --- | --- | --- |
| **CPU Ground Truth** | Default build (`CpuRayonBackend`, `math::portable`, `--proof` / `symplect3d verify`) | Zero CUDA and no graphics driver required. Bit-exact across thread counts and platforms. Authoritative for final renders (`Beauty`/`Clay` parity: `pass: true`, `geometry_parity_mismatch_px == 0`, `clay_max_chroma_diff == 0`), audio, proofs, and release gates. |
| **GPU Bit-Exact Compute** | `--features wgpu` (`src/gpu.rs`, `tests/gpu.rs`, `examples/gpu_particles.rs`) | Reproduces CPU bits identically across Metal / Vulkan / DX12 / GLES via `gpu::NATIVE` (hardware `f32` with doubt tracking and exact retry) or `gpu::EXACT` (integer-emulated IEEE 754). |
| **GPU Preview Renderer** | `--features wgpu` (`render --gpu`, `parity`, `tests/gpu_render.rs`) | Headless GPU preview for both built-in scenes (`sunset_pole_clouds`, `snow_shore_macro`), up to 4,096 spp. Verified against the CPU reference by `symplect3d parity` (`PSNR >= 50 dB`, `SSIM >= 0.99`, `<= 0.1%` pixels differing by >2 code values, `<= 0.1%` surface/depth mismatch). GPU bytes may differ from CPU bytes; `--gpu` cannot be combined with `--proof`. |

## 1. Quick Environment Check (`scripts/check_gpu_env.py`)

Before building, inspect your local OS, GPU hardware, and graphics APIs using the standard-library diagnostic script (Python 3.10+, no third-party packages):

```bash
python3 scripts/check_gpu_env.py
python3 scripts/check_gpu_env.py --json --require-hardware
```

What it checks:

- **macOS**: `system_profiler SPDisplaysDataType` (JSON with text fallback) for Apple Silicon / Metal support, plus optional `vulkaninfo`.
- **Linux**: `nvidia-smi`, `vulkaninfo --summary`, and visible Vulkan ICD manifests (`/usr/share/vulkan/icd.d`, `/etc/vulkan/icd.d`, `VK_DRIVER_FILES`, `VK_ICD_FILENAMES`).
- **Windows**: PowerShell `Get-CimInstance Win32_VideoController` (UTF-8 output, checking locale-independent `PNPDeviceID`, `InfFilename`, and `VideoProcessor` alongside localized adapter names) with graceful `dxdiag` fallback.
- **Software fallback warning**: Explicitly warns (and exits 1 with `--require-hardware`) if only software/virtual adapters (`llvmpipe`, `lavapipe`, `SwiftShader`, basic/virtual display drivers) are found, or if `nvidia-smi` detects hardware NVIDIA GPUs while `vulkaninfo` falls back to CPU emulation.

You can also inspect a compiled binary directly:

```bash
python3 scripts/check_gpu_env.py --binary target/release/symplect3d
```

## 2. Local Development on macOS (Apple Silicon / Metal)

Apple Silicon Macs run `wgpu` natively on Metal without extra drivers.

```bash
# 1. Confirm hardware Metal detection
python3 scripts/check_gpu_env.py --require-hardware

# 2. Confirm symplect3d sees the hardware Metal adapter
cargo run --release --locked --features wgpu -- info

# 3. Run GPU compute tests (13), GPU render tests (6), and GPU unit tests (4)
SYMPLECT3D_REQUIRE_GPU=1 WGPU_BACKEND=metal cargo test --locked --features wgpu --test gpu --test gpu_render
cargo test --locked --features wgpu --lib gpu::tests

# 4. Run CPU vs. GPU render speed and picture/hit parity check
WGPU_BACKEND=metal cargo run --release --locked --features wgpu -- parity --json out/parity.json

# 5. Run a headless GPU preview render with QA verification
WGPU_BACKEND=metal cargo run --release --locked --features wgpu -- render --gpu \
  --scene shore --pass both --width 1920 --height 1080 --samples 4 \
  --out out/preview --qa-json out/preview/qa.json

# 6. Run CPU vs. GPU particle bit-exactness and timing check
WGPU_BACKEND=metal cargo run --release --locked --features wgpu --example gpu_particles -- 100000 30
```

Apple Silicon Metal drivers fuse multiply-adds and reorder bare WGSL `f32` expressions; `tests/gpu.rs` and `examples/gpu_particles.rs` verify that `gpu::NATIVE` and `gpu::EXACT` still match the CPU state bit for bit (for example, `20000 20` produces state hash `bc81b0a03c94d436` across CPU, native `f32`, and integer-only GPU paths). For preview renders, `symplect3d parity` verifies both scenes stay within the PSNR/SSIM/hit thresholds while keeping the CPU render as the bit-exact reference.

## 3. NVIDIA Verification on Google Colab (Headless Vulkan)

Open [`examples/colab/symplect3d_gpu_verify.ipynb`](../examples/colab/symplect3d_gpu_verify.ipynb) in Google Colab with a GPU runtime (**Runtime → Change runtime type → GPU**).

**First time using Colab?** Follow the [step-by-step walkthrough](../examples/colab/README.md).

It supports both **free T4** and **paid GPU tiers (L4 / A100 / G4)**:

1. **Cell 1 — GPU, OS & Driver Check**: Runs `nvidia-smi`, logs GPU model/driver/VRAM and OS metadata, and displays Compute Unit (CU) tips (validate on T4 or L4 first before spending CU on A100/G4).
2. **Cell 2 — Headless Vulkan Loader Setup**: Installs `libvulkan1` and `vulkan-tools`, handles Ubuntu vs. NVIDIA 570/580+ Vulkan loader/ICD mismatches cleanly (pinning `VK_DRIVER_FILES` / `VK_ICD_FILENAMES` to `nvidia_icd.json` or generating an ICD preferring `libEGL_nvidia.so.0` on headless NVIDIA 580+ runtimes without X11/`DISPLAY` before falling back to `libGLX_nvidia.so.0`), and **explicitly asserts a real NVIDIA hardware Vulkan device** (rejecting `llvmpipe`, `lavapipe`, and `SwiftShader`).
3. **Cell 3 — Build & Verification**: Installs Rust `stable`, clones `tuzuminami/symplect3d` at a configurable `GIT_REF` (default `main`), builds `--release --locked --features wgpu`, verifies `symplect3d info`, runs `SYMPLECT3D_REQUIRE_GPU=1 WGPU_BACKEND=vulkan cargo test --locked --features wgpu -- --test-threads=1` (`tests/gpu.rs`, `tests/gpu_render.rs`, and `gpu::tests` by default, or the full suite; `--test-threads=1` avoids `SIGSEGV` crashes caused by concurrent multi-thread Vulkan instance/device creation on headless NVIDIA 580+ `libEGL_nvidia.so.0`), runs `symplect3d parity --json`, runs `symplect3d render --gpu --qa-json` smoke checks on both built-in scenes, and runs `examples/gpu_particles.rs`.
4. **Cell 4 — Report Generation & Persistence**: Emits `/content/symplect3d_gpu_report.json` and `/content/symplect3d_gpu_report.md` (including `parity` and `render --gpu` QA tables), with an optional toggle to copy reports and `parity.json` to Google Drive (or download locally) before `/content` resets.
5. **Cell 5 — Runtime Disconnect**: Reminds you to disconnect immediately (**Runtime → Disconnect and delete runtime**, or toggle `DISCONNECT_RUNTIME_NOW = True`) to avoid draining Compute Units while idle.

### Software Fallback Testing (Linux without a GPU)

For driverless tests on a CPU-only Linux host, Mesa's `lavapipe` (`mesa-vulkan-drivers`) can be opted into explicitly via `--gpu-allow-software` (for `parity` and `render --gpu`) or `any` (for `gpu_particles`):

```bash
WGPU_BACKEND=vulkan cargo run --release --locked --features wgpu -- parity --gpu-allow-software --width 640 --height 360 --samples 1 --runs 1
WGPU_BACKEND=vulkan LP_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
  cargo run --release --locked --features wgpu --example gpu_particles -- 20000 20 any
```

Never report software-fallback runs as hardware NVIDIA or speed evidence.

## 4. Recording Evidence

Follow [AGENTS.md](../AGENTS.md) and [CONTRIBUTING.md](../CONTRIBUTING.md):

- Separate measured results, estimates, and unverified platforms.
- Record the exact commit SHA, Rust version, OS/driver version, adapter name, backend (`metal` / `vulkan` / `dx12`), commands, `parity` metrics, and bit-exact state hashes.
- Keep generated evidence under ignored `out/` and omit local home-directory paths before sharing.

## 5. Share the Result of Your GPU

One command compares your GPU with the CPU of the same computer and writes a JSON file that you can share:

```bash
git clone https://github.com/tuzuminami/symplect3d.git
cd symplect3d
git checkout v0.6.1
cargo run --release --locked --features wgpu -- parity report
```

You need Git, Rust 1.85 or newer and a current graphics driver. CUDA is not needed. The file is `out/parity-report.json`, or the path after `--json`. It is also written if the results do not agree, and the command then exits with `1`. Build from a Git checkout without changes: a report without a known commit, such as one from a downloaded archive, cannot be compared with another. The command says so after the results.

v0.6.1 is the first release with this command. If there is a newer release, use its tag in `git checkout`. Reports from the same tag have the same version and commit, and that makes them the easiest to compare.

### What the report says

| Part | Comparison | Passes if |
| --- | --- | --- |
| `particles` | **Bit for bit.** 20,000 particles take 20 steps on the CPU and, with `gpu::NATIVE` and `gpu::EXACT`, on the GPU. The file has a hash of all positions and velocities after every step | Every hash is that of the CPU. Otherwise `first_different_step` names the first step that differs. It is `null` if only the 20 steps in a single launch differ (`one_launch_hash`) |
| `images` | **By thresholds, not bit for bit.** Both built-in scenes at 640×360 with 1 sample, measured as by `parity` | PSNR is at least 50 dB and SSIM at least 0.99, and at most 0.1% of the pixels differ by over 2 code values. Pixels with another surface or depth are also at most 0.1% |
| Cloth, soft bodies and rigid bodies | **Not compared.** Their physics runs only on the CPU | — |

A pass of the images does not mean equal bytes, and it says nothing about the particles. The file also names the version and commit of symplect3d, the operating system, the adapter, the driver and the API. Elsewhere, `null` mostly stands for an unknown value. [`parity-report.schema.json`](parity-report.schema.json) describes every field.

The report has no field for the name of a user or computer, or for a path. The names of the adapter and the driver are the words of your graphics driver. Should they hold the name of your user, computer or home directory as a word, in any case, `[removed]` takes its place. This only finds the names that the system tells the program, and not a name inside a longer word. So read the file before you share it. An ordinary word that is also such a name is removed too.

### Steps for each vendor

Nobody has reported a result for AMD, Intel or DirectX 12 yet, so these steps are untested there.

| GPU | Linux | Windows |
| --- | --- | --- |
| NVIDIA | Install the NVIDIA driver of your distribution, including its Vulkan part | Install the driver from NVIDIA |
| AMD | Install the Vulkan driver of Mesa (`mesa-vulkan-drivers` on Ubuntu and Debian) | Install the driver from AMD |
| Intel | Install the Vulkan driver of Mesa (`mesa-vulkan-drivers` on Ubuntu and Debian) | Install the driver from Intel |

1. Run `cargo run --release --locked --features wgpu -- info`. Your GPU has to be listed as `hardware`. On Linux, `vulkaninfo --summary` shows whether the driver works. For NVIDIA on Google Colab, set up Vulkan as in section 3 first.
2. Run `parity report` as above. symplect3d uses a discrete GPU before an integrated one. To test the integrated GPU under Linux, point `VK_DRIVER_FILES` to the manifest of its driver in `/usr/share/vulkan/icd.d`.
3. On Windows, also test DirectX 12. In PowerShell:

   ```powershell
   $env:WGPU_BACKEND = "vulkan"
   cargo run --release --locked --features wgpu -- parity report --json out/vulkan.json
   $env:WGPU_BACKEND = "dx12"
   cargo run --release --locked --features wgpu -- parity report --json out/dx12.json
   Remove-Item Env:WGPU_BACKEND
   ```

4. Check `adapter` in the file: `name` and `api` have to be those that you wanted to test, and `software` has to be `false`. An adapter with `true` runs on the CPU, and its report says nothing about a GPU.
5. Post the file with the [GPU parity report form](https://github.com/tuzuminami/symplect3d/issues/new?template=gpu-parity-report.yml), also if something differs.

If no GPU passes the check of its arithmetic at the start, the command ends with `does not reproduce the CPU results` and writes no file. Post that message with the same form. GPUs that do not open or fail this check before another one passes are listed in `failed_adapters`.

### Compare two reports

```bash
cargo run --release --locked -- parity compare a.json b.json
```

This works in every build and needs no GPU. It compares the particle states of the CPU, of `gpu::NATIVE` and of `gpu::EXACT` in both files and names the first step that differs. Adapter, driver and operating system may differ. The version, the simulation with its initial state, and the settings and limits of the pictures have to be the same. The commits may differ only if the CPU gives the same states in both reports, in all 20 steps and in the single launch. If the GPU states differ then, the message adds that the cause may be the code or the GPU. Under other conditions the command says that the reports are not comparable, and it does not judge them.

| Two reports | Comparable |
| --- | --- |
| Two GPUs or two drivers, both from the same release tag or commit | Yes |
| `out/vulkan.json` and `out/dx12.json` from the steps above | Yes |
| The [report of the M3 Pro attached to the release v0.6.1](https://github.com/tuzuminami/symplect3d/releases/download/v0.6.1/parity-report-v0.6.1-apple-m3-pro-metal.json) and yours from the tag `v0.6.1` | Yes |
| Two versions, such as the [report of the M3 Pro in this repository](parity-reports/apple-m3-pro-metal.json), which is from version 0.6.0, and yours from v0.6.1 | No |
| Two commits with different states on the CPU | No |
| One of them from a build with uncommitted changes or from a downloaded archive | No |

For example, this compares your report from the tag `v0.6.1` with that of the M3 Pro:

```bash
curl -fL --create-dirs -o out/parity-report-v0.6.1-apple-m3-pro-metal.json https://github.com/tuzuminami/symplect3d/releases/download/v0.6.1/parity-report-v0.6.1-apple-m3-pro-metal.json
cargo run --release --locked -- parity compare out/parity-report-v0.6.1-apple-m3-pro-metal.json out/parity-report.json
```

In Windows PowerShell, write `curl.exe` instead of `curl`.

The result is only the same if every GPU also agrees with its CPU. Two GPUs that differ from the CPU in the same way count as different. An adapter that is not known to round like the CPU has no states of `gpu::NATIVE`. If only one report has them, they are compared with the CPU of the other report. The last line names what was compared. The pictures of two reports are never compared with each other. The command checks that both files hold all 20 steps, and that each agrees with itself: its results fit its hashes, and the numbers of its pictures are in range. PSNR, largest difference and share of outliers also have to fit together. This does not prove that such pictures exist. It cannot tell who made a file or whether someone edited it.

| Result | Exit code | Code with `--errors json` |
| --- | --- | --- |
| The same particle states | 0 | — |
| Different particle states | 1 | `parity_differs` |
| Different or unknown conditions | 1 | `not_comparable` |
| A file that is no valid report or contradicts itself | 1 | `invalid_report` |

The exit code `1` stands for all three failures, and also for a file that cannot be read (`io_error`). Scripts that have to tell them apart need `--errors json`.

### Results so far

Only results with a record are listed. "Not recorded" does not mean that something failed.

| GPU | API, system | Particle states | Pictures (Beauty PSNR, pole / shore) | Record |
| --- | --- | --- | --- | --- |
| Apple M3 Pro | Metal, macOS 27.2.1 | The bits of the CPU in all 20 steps, `NATIVE` and `EXACT` | Within the limits, 71.08 / 75.61 dB | [Report](parity-reports/apple-m3-pro-metal.json) |
| NVIDIA Tesla T4 | Vulkan, Ubuntu 24.04 on Google Colab, driver 580.82.07 | The bits of the CPU after 20 steps. Single steps not recorded | Within the limits, 92.91 / 93.97 dB | [#184](https://github.com/tuzuminami/symplect3d/issues/184), [#160](https://github.com/tuzuminami/symplect3d/pull/160), before this command existed |
| None: Mesa lavapipe and llvmpipe run on the CPU | Vulkan, Linux. Pictures: Ubuntu 24.04 in CI, Mesa 25.2.8 | The bits of the CPU after 20 steps. Single steps not recorded | Within the limits, 82.07 / 77.92 dB | [#184](https://github.com/tuzuminami/symplect3d/issues/184), [#185](https://github.com/tuzuminami/symplect3d/pull/185), before this command existed. Says nothing about a GPU |
| AMD | — | **Unverified** | **Unverified** | — |
| Intel | — | **Unverified** | **Unverified** | — |
| Any GPU | DirectX 12 | **Unverified** | **Unverified** | — |

## What CI checks with lavapipe

The job `GPU on lavapipe / Linux` of [Checks](../.github/workflows/checks.yml) runs on every pull request and on `main`, with stable Rust, Mesa's lavapipe and no GPU. It runs:

- `tests/gpu.rs` and `tests/gpu_render.rs`, one test at a time (`--test-threads=1`). `SYMPLECT3D_REQUIRE_GPU=1` is set, so a missing adapter fails them instead of skipping them. `SYMPLECT3D_REQUIRE_NATIVE_F32=1` is set too, so an adapter on which `Gpu::open` turns native f32 off fails them instead of leaving integer arithmetic only.
- The unit tests of the library and the binary and the tests of the command line (`tests/cli.rs` and `tests/cli_json.rs`), all with the `wgpu` feature.
- The GPU tests again without an adapter. Every test of `tests/gpu.rs` and `tests/gpu_render.rs` has to fail with `no GPU adapter found`, as do the two unit tests and the two tests of `tests/cli.rs` that need an adapter.
- `gpu_particles` with 20,000 particles and 20 steps. It compares every bit of the state on the CPU and on the GPU, with native and with integer arithmetic.
- `parity` of both built-in scenes at 640×360 with 1 sample.

The log shows the name and version of the driver. The particle and render comparisons of the tests and `gpu_particles` print a `compared` line, and `parity` prints its table. The other tests show their name and result.

A test run also succeeds when a test is ignored, and `gpu_particles` when it makes one comparison of two. So [`scripts/check_gpu_ci.py`](../scripts/check_gpu_ci.py) reads the output and looks for what has to have run:

- The tests of the GPU code that the script lists by name, each as passed, and from each test its number of comparisons. Only the long tests without a GPU that the script lists may be ignored.
- Without an adapter, the listed tests as failed, each for that reason, no other failure, and the other command line tests of the GPU as passed.
- Both particle comparisons, one with native and one with integer arithmetic as `Gpu::native` reports them, each of 120,000 words after 20 steps.
- A passing `parity` result for both scenes, at 640×360 with 1 sample.

Change the script together with the tests and commands. It does not list every unit test, so it does not notice the removal of one that it does not name.

**What a green run shows:** the shaders and the comparisons have no regression on lavapipe. The noise, arithmetic and particle kernels must return the bits of the CPU, so a result that differs in one bit fails. The renderer only has to stay within the thresholds of `parity`, so a smaller change of its shaders passes.

**What it does not show:** anything about real GPUs and their drivers, including other vendors. lavapipe runs on the CPU and does not fuse or reorder operations on its own, so it does not exercise the protection of `gpu::NATIVE` against such drivers. Cloth, soft bodies and rigid bodies have no GPU code, so nothing compares their physics between the CPU and a GPU. It also says nothing about speed.
