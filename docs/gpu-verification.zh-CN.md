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

## 5. 分享您的 GPU 结果

只需一条命令，即可将 GPU 与同一台计算机的 CPU 进行比较，并写出可以分享的 JSON 文件：

```bash
git clone https://github.com/tuzuminami/symplect3d.git
cd symplect3d
git checkout v0.6.1
cargo run --release --locked --features wgpu -- parity report
```

需要 Git、Rust 1.85 或更高版本，以及较新的显卡驱动，不需要 CUDA。文件默认写入 `out/parity-report.json`，可用 `--json` 更改。结果不一致时同样会写出文件，命令随后以退出码 `1` 结束。请使用未经修改的 Git 检出进行构建：如果报告不含已知的提交（例如由下载的压缩包构建），就无法与其他报告比较。遇到这种情况，命令会在结果之后说明。

v0.6.1 是第一个包含此命令的版本。如果已有更新的版本，请在 `git checkout` 中使用其标签。由同一标签生成的报告，版本和提交都相同，最便于比较。

### 报告的内容

| 部分 | 比较方式 | 通过条件 |
| --- | --- | --- |
| `particles` | **逐位比较。** 20,000 个粒子分别在 CPU 和 GPU（`gpu::NATIVE` 与 `gpu::EXACT`）上推进 20 步。文件记录每一步之后全部位置和速度的哈希 | 所有哈希都与 CPU 相同。否则 `first_different_step` 给出首个不同的步。如果只有一次启动连续推进 20 步的结果（`one_launch_hash`）不同，则为 `null` |
| `images` | **按阈值比较，并非逐位比较。** 两个内置场景以 640×360、1 个采样绘制，测量方法与 `parity` 相同 | PSNR 不低于 50 dB，SSIM 不低于 0.99，相差 2 个色阶以上的像素不超过 0.1%。表面或深度不同的像素也不超过 0.1% |
| 布料、软体、刚体 | **不在比较范围内。** 它们的物理计算只在 CPU 上运行 | — |

画面通过并不表示字节相同，也不能说明粒子状态一致。文件还包含 symplect3d 的版本和提交、操作系统、适配器、驱动与 API。在其他字段中，`null` 主要表示未知的值。各字段的说明见 [`parity-report.schema.json`](parity-report.schema.json)。

报告中没有用于用户名、计算机名或路径的字段。适配器和驱动的名称取自显卡驱动返回的文字。如果用户名、计算机名或主目录作为单词出现在其中，无论大小写，都会替换为 `[removed]`。能替换的只有程序从系统取得的名称，较长单词中包含的名称会保留，因此分享之前请先查看文件内容。与这些名称相同的普通单词也会被替换。

### 各厂商的步骤

目前还没有 AMD、Intel 或 DirectX 12 的结果，因此以下步骤在这些环境中也尚未验证。

| GPU | Linux | Windows |
| --- | --- | --- |
| NVIDIA | 安装发行版提供的 NVIDIA 驱动，包括其 Vulkan 部分 | 安装 NVIDIA 的驱动 |
| AMD | 安装 Mesa 的 Vulkan 驱动（Ubuntu 和 Debian 上为 `mesa-vulkan-drivers`） | 安装 AMD 的驱动 |
| Intel | 安装 Mesa 的 Vulkan 驱动（Ubuntu 和 Debian 上为 `mesa-vulkan-drivers`） | 安装 Intel 的驱动 |

1. 运行 `cargo run --release --locked --features wgpu -- info`，确认您的 GPU 显示为 `hardware`。在 Linux 上可以用 `vulkaninfo --summary` 检查驱动是否正常。在 Google Colab 上使用 NVIDIA GPU 时，请先按第 3 节准备 Vulkan。
2. 运行上述 `parity report`。symplect3d 优先使用独立 GPU，其次才是集成 GPU。如需在 Linux 上测试集成 GPU，请将 `VK_DRIVER_FILES` 指向 `/usr/share/vulkan/icd.d` 中相应驱动的清单文件。
3. 在 Windows 上还请测试 DirectX 12。在 PowerShell 中：

   ```powershell
   $env:WGPU_BACKEND = "vulkan"
   cargo run --release --locked --features wgpu -- parity report --json out/vulkan.json
   $env:WGPU_BACKEND = "dx12"
   cargo run --release --locked --features wgpu -- parity report --json out/dx12.json
   Remove-Item Env:WGPU_BACKEND
   ```

4. 查看文件中的 `adapter`：`name` 和 `api` 应为您要测试的 GPU 和 API，`software` 应为 `false`。值为 `true` 的适配器在 CPU 上运行，其报告不能说明 GPU 的情况。
5. 通过 [GPU parity report 表单](https://github.com/tuzuminami/symplect3d/issues/new?template=gpu-parity-report.yml)提交文件内容。结果不一致时也请提交。可以用中文填写。

如果没有 GPU 通过启动时的运算检查，命令会显示 `does not reproduce the CPU results` 并结束，不写出文件。此时请用同一表单提交显示的内容。在另一块 GPU 通过之前无法打开或未通过检查的 GPU 会列在 `failed_adapters` 中。

### 比较两份报告

```bash
cargo run --release --locked -- parity compare a.json b.json
```

该命令在任何构建中都可使用，不需要 GPU。它比较两份文件中 CPU、`gpu::NATIVE` 和 `gpu::EXACT` 的粒子状态，并指出首个不同的步。适配器、驱动和操作系统可以不同，而版本、模拟内容及其初始状态、画面的设置和阈值必须相同。只有当两份报告中 CPU 的状态在全部 20 步以及一次启动的结果中都一致时，提交才可以不同。此时如果 GPU 的状态不同，命令还会说明原因可能在代码，也可能在 GPU。其他条件不同时，命令会说明两份报告无法比较，并且不作一致与否的判断。

| 两份报告 | 能否比较 |
| --- | --- |
| 由同一版本标签或同一提交生成的、两块 GPU 或两种驱动的报告 | 能 |
| 上述步骤中的 `out/vulkan.json` 与 `out/dx12.json` | 能 |
| [v0.6.1 发布页所附的 M3 Pro 报告](https://github.com/tuzuminami/symplect3d/releases/download/v0.6.1/parity-report-v0.6.1-apple-m3-pro-metal.json)，与由标签 `v0.6.1` 生成的报告 | 能 |
| 版本不同，例如[本仓库中的 M3 Pro 报告](parity-reports/apple-m3-pro-metal.json)（版本 0.6.0）与由 v0.6.1 生成的报告 | 不能 |
| 提交不同，且 CPU 的状态也不同 | 不能 |
| 其中一份来自含有未提交修改的构建，或由下载的压缩包构建 | 不能 |

例如，以下命令将您由标签 `v0.6.1` 生成的报告与 M3 Pro 的报告进行比较：

```bash
curl -fL --create-dirs -o out/parity-report-v0.6.1-apple-m3-pro-metal.json https://github.com/tuzuminami/symplect3d/releases/download/v0.6.1/parity-report-v0.6.1-apple-m3-pro-metal.json
cargo run --release --locked -- parity compare out/parity-report-v0.6.1-apple-m3-pro-metal.json out/parity-report.json
```

在 Windows PowerShell 中，请把 `curl` 改为 `curl.exe`。

只有当两块 GPU 都与各自的 CPU 一致时，结果才算相同。如果两块 GPU 以同样的方式偏离 CPU，则判为不同。如果无法确认适配器的舍入方式与 CPU 相同，报告中就没有 `gpu::NATIVE` 的状态。只有一份报告含有该状态时，会将其与另一份报告的 CPU 状态比较。最后一行说明比较的范围。两份报告的画面之间不作比较。该命令检查两份文件是否都包含全部 20 步，以及每份文件自身是否前后一致：判定结果与哈希相符，画面的数值在范围之内，并且 PSNR、最大差值与离群像素比例互不矛盾。这并不证明确实存在具有这些数值的画面。该命令无法判断文件由谁生成，也无法判断是否被人修改过。

| 结果 | 退出码 | `--errors json` 的代码 |
| --- | --- | --- |
| 粒子状态相同 | 0 | — |
| 粒子状态不同 | 1 | `parity_differs` |
| 条件不同或未知 | 1 | `not_comparable` |
| 文件不是有效的报告，或内容自相矛盾 | 1 | `invalid_report` |

三种失败的退出码都是 `1`，无法读取文件时（`io_error`）也是 `1`。脚本如需区分，请使用 `--errors json`。

### 目前的结果

表中只列出有记录的结果。“无记录”并不表示失败。

| GPU | API、系统 | 粒子状态 | 画面（Beauty 的 PSNR，pole / shore） | 记录 |
| --- | --- | --- | --- | --- |
| Apple M3 Pro | Metal，macOS 27.2.1 | `NATIVE` 与 `EXACT` 的全部 20 步都与 CPU 逐位相同 | 在阈值之内，71.08 / 75.61 dB | [报告](parity-reports/apple-m3-pro-metal.json) |
| NVIDIA Tesla T4 | Vulkan，Google Colab 的 Ubuntu 24.04，驱动 580.82.07 | 20 步之后与 CPU 逐位相同。中间各步无记录 | 在阈值之内，92.91 / 93.97 dB | [#184](https://github.com/tuzuminami/symplect3d/issues/184)、[#160](https://github.com/tuzuminami/symplect3d/pull/160)，早于本命令 |
| 无（Mesa 的 lavapipe 和 llvmpipe 在 CPU 上运行） | Vulkan，Linux。画面：CI 中的 Ubuntu 24.04，Mesa 25.2.8 | 20 步之后与 CPU 逐位相同。中间各步无记录 | 在阈值之内，82.07 / 77.92 dB | [#184](https://github.com/tuzuminami/symplect3d/issues/184)、[#185](https://github.com/tuzuminami/symplect3d/pull/185)，早于本命令。不能说明真实 GPU 的情况 |
| AMD | — | **未验证** | **未验证** | — |
| Intel | — | **未验证** | **未验证** | — |
| 所有 GPU | DirectX 12 | **未验证** | **未验证** | — |

## CI 使用 lavapipe 检查的内容

[Checks](../.github/workflows/checks.yml) 中的任务 `GPU on lavapipe / Linux` 在每个 Pull Request 和 `main` 上运行，使用 stable 版 Rust 和 Mesa 的 lavapipe，运行环境没有 GPU。内容如下：

- 逐个运行（`--test-threads=1`）`tests/gpu.rs` 和 `tests/gpu_render.rs`。由于设置了 `SYMPLECT3D_REQUIRE_GPU=1`，找不到适配器时测试会失败，而不是跳过。同时设置了 `SYMPLECT3D_REQUIRE_NATIVE_F32=1`，因此如果某个适配器上 `Gpu::open` 关闭了原生 f32，测试会失败，而不是只用整数运算继续。
- 在启用 `wgpu` feature 的情况下，运行库和可执行文件的单元测试以及命令行测试（`tests/cli.rs` 和 `tests/cli_json.rs`）。
- 在没有适配器的情况下再次运行 GPU 测试。`tests/gpu.rs` 和 `tests/gpu_render.rs` 的每个测试，以及需要适配器的两个单元测试和 `tests/cli.rs` 的两个测试，都必须以 `no GPU adapter found` 失败。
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
