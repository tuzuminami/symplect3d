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
