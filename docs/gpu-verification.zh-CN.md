# GPU 验证环境指南（macOS Metal 与 Google Colab 无头 Vulkan）

[English](gpu-verification.md) · [日本語](gpu-verification.ja.md) · **简体中文**

本指南介绍如何为 `symplect3d` 的无 CUDA、厂商中立 GPU 计算与预览渲染功能（`--features wgpu`）配置并运行本地 macOS（Metal）开发环境以及 Google Colab（无头 Vulkan / NVIDIA GPU）验证流程。如需把自己的场景迁移到 GPU，请参阅[从 CPU 迁移到 GPU 的技巧](cpu-to-gpu-tips.zh-CN.md)。

## CPU 基准真值（Ground Truth）与 GPU 加速器的 QA 分离

`symplect3d` 将逐位确定的 CPU 基准真值与可选 GPU 加速明确分开：

| 角色 | 构建 / 后端 | 保证与范围 |
| --- | --- | --- |
| **CPU Ground Truth** | 默认构建（`CpuRayonBackend`, `math::portable`, `--proof` / `symplect3d verify`） | 无需 CUDA，也无需图形驱动。跨线程数与跨平台逐位一致。负责最终渲染（Beauty/Clay 一致性：`pass: true`、`geometry_parity_mismatch_px == 0`、`clay_max_chroma_diff == 0`）、音频、渲染证明与发布门禁的权威基线。 |
| **GPU 逐位一致计算** | `--features wgpu`（`src/gpu.rs`、`tests/gpu.rs`、`examples/gpu_particles.rs`） | 通过 `gpu::NATIVE`（带可疑结果检测与精确重试的原生 `f32`）或 `gpu::EXACT`（纯 `u32` 整数模拟 IEEE 754）在 Metal / Vulkan / DX12 / GLES 上保证输出与 CPU 逐位一致。 |
| **GPU 预览渲染** | `--features wgpu`（`render --gpu`、`parity`、`tests/gpu_render.rs`） | 无需窗口即可在硬件 GPU 上渲染两个内置场景（`sunset_pole_clouds`、`snow_shore_macro`），最高 4,096 spp。由 `symplect3d parity` 对照 CPU 基线检验（`PSNR >= 50 dB`、`SSIM >= 0.99`、差值超过 2 个码值的像素 `<= 0.1%`、表面/深度不一致 `<= 0.1%`）。GPU 输出字节可能与 CPU 不同，因此 `--gpu` 不能与 `--proof` 同时使用。 |

## 1. 跨平台环境诊断（`scripts/check_gpu_env.py`）

构建前可使用仅依赖 Python 3.10+ 标准库的脚本检查本机操作系统、GPU 硬件与图形 API 状态：

```bash
python3 scripts/check_gpu_env.py
python3 scripts/check_gpu_env.py --json --require-hardware
```

脚本检查内容包括：

- **macOS**：调用 `system_profiler SPDisplaysDataType`（优先 JSON，失败时回退文本）检测 Apple Silicon / Metal 支持，并按需检查 `vulkaninfo`。
- **Linux**：检查 `nvidia-smi`、`vulkaninfo --summary` 以及可见的 Vulkan ICD 清单（`/usr/share/vulkan/icd.d`、`/etc/vulkan/icd.d`、`VK_DRIVER_FILES`、`VK_ICD_FILENAMES`）。
- **Windows**：通过 PowerShell `Get-CimInstance Win32_VideoController`（UTF-8 输出，同时检查语言无关的 `PNPDeviceID`、`InfFilename`、`VideoProcessor` 与本地化名称）查询显卡，并在不可用时优雅回退到 `dxdiag`。
- **软件回退告警**：若仅检测到软件/虚拟适配器（`llvmpipe`、`lavapipe`、`SwiftShader`、基本/虚拟显示适配器），或 `nvidia-smi` 检测到 NVIDIA 硬件但 `vulkaninfo` 回退到 CPU 模拟，会给出明确告警（配合 `--require-hardware` 返回退出码 1）。

也可以直接查询已编译好的二进制文件：

```bash
python3 scripts/check_gpu_env.py --binary target/release/symplect3d
```

## 2. macOS（Apple Silicon / Metal）本地开发

Apple Silicon Mac 无需额外驱动即可直接通过 Metal 运行 `wgpu` 计算内核与预览渲染器：

```bash
# 1. 确认检测到硬件 Metal GPU
python3 scripts/check_gpu_env.py --require-hardware

# 2. 确认 symplect3d 识别到硬件 Metal 适配器
cargo run --release --locked --features wgpu -- info

# 3. 运行 GPU 计算集成测试 (13 项)、GPU 渲染集成测试 (6 项) 与单元测试 (4 项)
SYMPLECT3D_REQUIRE_GPU=1 WGPU_BACKEND=metal cargo test --locked --features wgpu --test gpu --test gpu_render
cargo test --locked --features wgpu --lib gpu::tests

# 4. 运行 CPU 与 GPU 渲染速度、画质及命中一致性（parity）对比
WGPU_BACKEND=metal cargo run --release --locked --features wgpu -- parity --json out/parity.json

# 5. 运行无头 GPU 预览渲染并输出 QA 报告
WGPU_BACKEND=metal cargo run --release --locked --features wgpu -- render --gpu \
  --scene shore --pass both --width 1920 --height 1080 --samples 4 \
  --out out/preview --qa-json out/preview/qa.json

# 6. 运行 CPU 与 GPU 粒子逐位核对及耗时测量
WGPU_BACKEND=metal cargo run --release --locked --features wgpu --example gpu_particles -- 100000 30
```

Apple Silicon 的 Metal 驱动会对普通 WGSL `f32` 表达式执行融合乘加（FMA）与重排；`tests/gpu.rs` 和 `examples/gpu_particles.rs` 验证 `gpu::NATIVE` 与 `gpu::EXACT` 仍能与 CPU 逐位一致（例如 `20000 20` 在 CPU、原生 `f32` 与仅整数运算路径上均产生状态哈希 `bc81b0a03c94d436`）。对于预览渲染，`symplect3d parity` 验证两个场景满足 PSNR / SSIM / 命中阈值，同时保留 CPU 渲染作为逐位参考基线。

## 3. Google Colab（无头 Vulkan）NVIDIA GPU 验证

在 Google Colab 中打开 [`examples/colab/symplect3d_gpu_verify.ipynb`](../examples/colab/symplect3d_gpu_verify.ipynb)，并切换到 GPU 运行时（**代码执行程序 → 更改运行时类型 → GPU**）。

**第一次使用 Colab？** 请参阅[分步操作指南](../examples/colab/README.zh-CN.md)。

该笔记本同时支持 **免费 T4** 与 **付费 GPU 运行时（L4 / A100 / G4）**：

1. **Cell 1 — GPU、系统与驱动检查**：运行 `nvidia-smi`，记录 GPU 型号、驱动版本、显存与系统信息，并提示节省算力单元（CU）的做法（优先用 T4 或 L4 验证，确认通过后再按需切换到 A100/G4）。
2. **Cell 2 — 无头 Vulkan 加载器配置**：安装 `libvulkan1` 与 `vulkan-tools`，妥善处理 Ubuntu 与 NVIDIA 570/580+ 常见的 Vulkan 加载器/ICD 不匹配问题（通过 `VK_DRIVER_FILES` / `VK_ICD_FILENAMES` 锁定 `nvidia_icd.json`，或在无 X11 / `DISPLAY` 的无头 NVIDIA 580+ 运行时优先使用 `libEGL_nvidia.so.0`、其次回退 `libGLX_nvidia.so.0` 生成 ICD 文件），并 **明确断言 `vulkaninfo --summary` 识别到真实 NVIDIA 硬件 Vulkan 设备**（显式拒绝 `llvmpipe`、`lavapipe`、`SwiftShader` 软件回退）。
3. **Cell 3 — 安装 Rust、克隆仓库、构建与验证**：安装 Rust `stable`，按可配置的 `GIT_REF`（默认 `main`）克隆 `tuzuminami/symplect3d`，使用 `--release --locked --features wgpu` 构建，验证 `symplect3d info`，执行 `SYMPLECT3D_REQUIRE_GPU=1 WGPU_BACKEND=vulkan cargo test --locked --features wgpu -- --test-threads=1`（默认运行 `tests/gpu.rs`、`tests/gpu_render.rs` 与 `gpu::tests` 以节省 CU，可切换为全量套件；使用 `--test-threads=1` 串行执行以避免无头 NVIDIA 580+ `libEGL_nvidia.so.0` 在多线程并发创建 Vulkan 实例/设备时发生 `SIGSEGV`），运行 `symplect3d parity --json`、两个内置场景的 `symplect3d render --gpu --qa-json` 冒烟检查以及 `examples/gpu_particles.rs`。
4. **Cell 4 — 生成结构化报告并可选保存到 Google Drive**：生成包含 `parity` 与 `render --gpu` QA 表格的 `/content/symplect3d_gpu_report.json` 与 `/content/symplect3d_gpu_report.md`，提供一键复制到 Google Drive（含 `parity.json`）或下载到本地的选项，防止 `/content` 重置导致结果丢失。
5. **Cell 5 — 断开运行时提醒**：提示用户在保存报告后立即断开运行时（**代码执行程序 → 断开连接并删除运行时**，或勾选 `DISCONNECT_RUNTIME_NOW = True`），避免空闲消耗 CU。

### 无 GPU Linux 主机上的软件回退测试

在无 GPU 的 Linux 环境下如需验证逻辑，可安装 `mesa-vulkan-drivers`（lavapipe），并在 `parity` / `render --gpu` 中显式传入 `--gpu-allow-software`，或在 `gpu_particles` 中传入 `any`：

```bash
WGPU_BACKEND=vulkan cargo run --release --locked --features wgpu -- parity --gpu-allow-software --width 640 --height 360 --samples 1 --runs 1
WGPU_BACKEND=vulkan LP_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
  cargo run --release --locked --features wgpu --example gpu_particles -- 20000 20 any
```

软件回退结果仅用于逻辑验证，不可作为 NVIDIA 硬件验证或性能证据。

## 4. 记录验证证据

请遵循 [AGENTS.md](../AGENTS.md) 与 [CONTRIBUTING.md](../CONTRIBUTING.md)：

- 明确区分实测数据、估算值与尚未验证的环境。
- 记录精确的提交 SHA、Rust 版本、系统与驱动版本、适配器名称、后端（`metal` / `vulkan` / `dx12`）、运行命令、`parity` 指标及逐位一致的状态哈希。
- 将生成的证据保存在被 Git 忽略的 `out/` 目录中，分享前确认不含本机主目录路径。

## CI 使用 lavapipe 检查的内容

[Checks](../.github/workflows/checks.yml) 中的任务 `GPU on lavapipe / Linux` 在每个 Pull Request 和 `main` 上运行，使用 stable 版 Rust 和 Mesa 的 lavapipe，运行环境没有 GPU。内容如下：

- 逐个运行（`--test-threads=1`）`tests/gpu.rs` 和 `tests/gpu_render.rs`。由于设置了 `SYMPLECT3D_REQUIRE_GPU=1`，找不到适配器时测试会失败，而不是跳过。同时设置了 `SYMPLECT3D_REQUIRE_NATIVE_F32=1`，因此如果某个适配器上 `Gpu::open` 关闭了原生 f32，测试会失败，而不是只用整数运算继续。
- 在启用 `wgpu` feature 的情况下，运行库和可执行文件的单元测试以及命令行测试（`tests/cli.rs` 和 `tests/cli_json.rs`）。
- 在没有适配器的情况下再次运行 GPU 测试。`tests/gpu.rs` 和 `tests/gpu_render.rs` 的每个测试，以及需要适配器的两个单元测试和一个命令行测试，都必须以 `no GPU adapter found` 失败。
- 以 20,000 个粒子、20 步运行 `gpu_particles`，分别用原生运算和整数运算逐位比较 CPU 与 GPU 的状态。
- 以 640×360、1 个采样对两个内置场景运行 `parity`。

日志中会记录驱动的名称和版本。测试中的粒子与渲染比较以及 `gpu_particles` 会输出 `compared` 行，`parity` 会输出表格。其他测试记录测试名称和结果。

测试被 `ignore` 时整体仍会成功，`gpu_particles` 只做了两项比较中的一项时也会成功。因此由 [`scripts/check_gpu_ci.py`](../scripts/check_gpu_ci.py) 读取输出，确认以下内容确实运行过：

- 脚本中按名称列出的 GPU 代码测试全部通过，并且进行比较的测试各自输出了规定数量的比较。只有脚本中列出的、不使用 GPU 的耗时测试可以被忽略。
- 在没有适配器时，列出的测试都因该原因而失败，没有其他失败，其余与 GPU 有关的命令行测试通过。
- 两项粒子比较都存在：按 `Gpu::native` 报告的结果，原生运算和整数运算各一次，每次比较 20 步之后的 120,000 个字。
- `parity` 在 640×360、1 个采样下对两个场景都给出通过结果。

修改测试或命令时，请同时修改脚本。脚本没有列出全部单元测试，因此删除未列出的测试不会被发现。

**通过能说明什么：** 在 lavapipe 上，着色器和比较逻辑没有退化。噪声、运算和粒子内核必须返回与 CPU 相同的位，因此结果哪怕只相差一位也会失败。渲染器只需保持在 `parity` 的阈值之内，因此比阈值更小的着色器改动会通过。

**不能说明什么：** 不能说明包括其他厂商在内的真实 GPU 及其驱动的行为。lavapipe 在 CPU 上运行，本身不会融合或重排运算，因此不会检验 `gpu::NATIVE` 针对这类驱动的防护。布料、软体和刚体没有 GPU 代码，因此没有任何检查在 CPU 与 GPU 之间比较它们的物理结果。速度方面也无法说明。
