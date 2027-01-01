[English](cpu-to-gpu-tips.md) | [日本語](cpu-to-gpu-tips.ja.md) | 简体中文 | [返回指南](guide.zh-CN.md#用-gpu-预览内置场景)

# 从 CPU 迁移到 GPU 的技巧

本页帮助您判断手中的 CPU 版场景是否值得迁移到 GPU，与 AI 智能体一起完成移植，并自行确认移植是否正确。内容依据一次真实移植的记录：13.5 秒（324 帧）的影片《镜厅》。

> [!IMPORTANT]
> 本页的 GPU 数据来自**专为《镜厅》编写的渲染程序**，不是 symplect3d 自带的 `render --gpu` 的速度。`render --gpu` 和 `parity` 只支持两个内置场景，您自己的场景由 CPU 绘制。symplect3d 本身的耗时见[指南中的表格](guide.zh-CN.md#用-gpu-预览内置场景)。

- [1. 是否值得迁移](#1-是否值得迁移)
- [2. 实测耗时与画质](#2-实测耗时与画质)
- [3. 移植步骤](#3-移植步骤)
- [4. 确认移植是否正确](#4-确认移植是否正确)
- [5. 给 AI 的请求文](#5-给-ai-的请求文)
- [6. 失败与修正方法](#6-失败与修正方法)
- [7. 让本地 LLM 移植代码的结果](#7-让本地-llm-移植代码的结果)
- [8. 临时使用 Colab](#8-临时使用-colab)
- [9. 已确认的范围](#9-已确认的范围)

## 1. 是否值得迁移

**取决于同一场景今后还要绘制多少帧。** 较长的影片，或需要反复绘制的场景，值得迁移。如果只有几张静帧，继续用 CPU 会更早完成。

```text
回本帧数 = 移植所需时间（秒） ÷（CPU 每帧秒数 − GPU 每帧秒数）
```

结果向上取整。剩余帧数多于这个值，就能收回移植所花的时间。如果括号内的值小于或等于 0，绘制多少帧都不划算。

下面用《镜厅》的单帧耗时举例。CPU 使用 **M3 Pro 的 2 个线程**，不是全部核心的数据。

| 移植所需时间 | 全高清（23.75 秒 → 1.48 秒） | 4K（81.2 秒 → 4.85 秒） |
| --- | ---: | ---: |
| 22 分钟（《镜厅》的实际用时） | 约 60 帧 | 约 18 帧 |
| 3 小时（假设值） | 约 485 帧 | 约 142 帧 |

全高清的耗时是 6 帧的平均值，4K 是第 238 帧和第 320 帧的平均值（[第 2 节](#2-实测耗时与画质)）。

22 分钟是 **AI 的工作时间，而且当时已有 CPU 版源代码，以及把另一部影片移植到 GPU 的先例**。它从开始阅读代码算起，到完成画面与 CPU 版一致为止，不包括后期工具、Colab 和对比测量的准备。第一次移植时，请预留更多时间。

用自己的场景计算时，请注意以下三点。

- 用正式渲染时的线程数测量 CPU。如果增加线程后 CPU 变快，回本所需的帧数也会增加。
- 移植之前无法知道 GPU 的耗时。下文的倍数不能直接套用到其他场景，因此请先移植最耗时的部分，测量几帧后重新估算。
- 如果形状和动作还在修改，请以后再移植。否则需要一直同时修改 CPU 版和 GPU 版。

## 2. 实测耗时与画质

2027-01-01，用相同的 6 帧、相同的采样数（每像素 8〜20）和相同的反射次数（最多 14 次）进行测量。所选的帧性质各不相同，包括特写、贴近地面的视角、快速变焦和场景切换等。

### 单帧耗时

| 绘制环境 | 全高清，6 帧平均 | 4K，6 帧平均 |
| --- | ---: | ---: |
| Mac 的 CPU（M3 Pro，**2 个线程**） | 23.75 秒 | 未测量 |
| Mac 的 GPU（M3 Pro，Metal） | 1.48 秒 | 5.11 秒 |
| Colab 的 GPU（Tesla T4，Vulkan） | 1.44 秒 | 4.63 秒 |

在全高清下，Mac 的 GPU 的速度是 CPU 2 个线程的 16.0 倍。

4K 的 CPU 耗时只测量了第 238 帧和第 320 帧。4K 的倍数来自这两帧的同帧对比，不能与上表的 6 帧平均值混用。

| 4K，相同的 2 帧 | 第 238 帧 | 第 320 帧 | 平均 |
| --- | ---: | ---: | ---: |
| Mac 的 CPU（2 个线程） | 85.37 秒 | 77.10 秒 | 81.2 秒 |
| Mac 的 GPU | 5.35 秒 | 4.35 秒 | 4.85 秒 |

在这两帧上，GPU 的速度是 16.7 倍。GPU 的数值是绘制整部影片时这两帧的耗时。

**测量条件**

- CPU 限制为 2 个线程，并降低了优先级（`nice` 15）。**没有用全部核心测量，因此这不是与 CPU 最快速度的对比。**
- 测量时，Mac 上的浏览器占用约 1 个 CPU 核心，并非安静状态。4K 的 2 帧 CPU 测量还与另一部影片的后期处理重叠。
- GPU 的全高清数据是 2 次测量的平均值，4K 是 1 次测量的值。T4 的驱动版本为 580.82.07。
- 表中的时间不包括程序启动、场景准备和文件传输。Mac 的 GPU 版的准备时间约为 4 秒。

用 Mac 的 GPU 绘制 4K 的全部 324 帧，耗时 27 分 30 秒（其中 2 帧事先已绘制，因此实际为 322 帧，包括启动和保存 PNG）。检查所有帧并编码耗时 2 分 38 秒。没有用 T4 绘制整部影片。

在这个场景中，M3 Pro 与 T4 的耗时相近。迁移到 Colab 的好处主要不是速度，而是可以让 Mac 空出来。

### 与 CPU 版的画质差异

与 CPU 以相同尺寸绘制的画面逐像素对比。颜色值的范围是 0〜255。

| 对比的画面 | 完全一致的像素 | 差值超过 8 的像素（每帧） | 最大差值 | PSNR |
| --- | ---: | ---: | ---: | ---: |
| Mac 的 GPU，全高清，6 帧 | 99.893〜99.954% | 4〜17 个 | 117 | 70.2〜77.7 dB |
| T4，全高清，6 帧 | 99.780〜99.917% | 9〜30 个 | 72 | 70.9 dB 以上 |
| Mac 的 GPU，4K，4 帧 | 99.909〜99.939% | 29〜51 个 | 170 | 71.1〜75.7 dB |
| T4，4K，1 帧 | 99.832% | 96 个 | 103 | 71.9 dB |

在并排查看的几帧中，看不出差异。最大差值较大，可能是因为擦过物体边缘的光线在一个版本中命中，在另一个版本中错过（没有逐像素查明原因）。不要只凭最大值判断是否合格，还要看差值较大的像素有多少、在哪里。

## 3. 移植步骤

《镜厅》按以下顺序进行。

1. **保留 CPU 版作为标准答案。** 复制源代码并记录哈希值，移植期间不做修改。如果对比的基准变了，就无法追查差异的原因。
2. **把形状和动作写成数据表。** 让 CPU 版程序计算形状、动作、镜头和场景切换，并把每一帧的数值保存到文件。GPU 端读取数据表，只计算光线追踪、反射和材质。形状的计算不用重写，出现偏差的余地就更小。
3. **对比求平均之前的值。** 以每像素 1 个采样绘制，逐像素对比最后命中的表面编号和反射次数，可以直接看出差异的位置和种类。在《镜厅》中，640×360 的 6 帧共 1,382,400 个像素，其中表面不同的有 18 个，反射次数不同的有 2 个。
4. **对比小尺寸的完成画面。** 使用 960×540 和正式渲染的采样数。在《镜厅》中，99.916〜99.965% 的像素完全一致。
5. **依次放大到全高清和 4K。** 选几帧性质不同的画面，在每个尺寸下做同样的对比。
6. **让检查程序面对故意加入的错误。** 加入缺帧、重复帧、其他时刻的画面、位置偏移、亮度 +2、高光过曝和只闪烁一帧等错误，确认它们全部不合格，同时确认正确的画面合格。
7. **绘制整部影片并检查每一帧。** 每绘制完一帧就保存，以便中断后继续。如果设置或着色器已改变，不要在原文件夹中继续绘制。最后还要播放影片，确认动作和声音。移植《镜厅》的 AI 用眼睛确认的是全部 324 帧的缩略图一览和完成文件中的 6 帧，没有播放影片，也没有试听声音。完成的影片已由项目所有者确认并批准。

不要一次向 GPU 提交耗时很长的工作。《镜厅》把每帧分成 256×256 像素的图块，每次只提交几个步骤。

同一套 WGSL 计算着色器在 Mac（Metal）和 Colab（Vulkan）上都能运行。《镜厅》使用了 Python 的 [wgpu-py](https://github.com/pygfx/wgpu-py) 0.31.0，没有使用 CUDA。从 Rust 使用计算着色器的方法，见[指南中的“在 GPU 上运行内核”](guide.zh-CN.md#在-gpu-上运行内核)。

## 4. 确认移植是否正确

下面的脚本对比同一帧的两张 PNG，一张由 CPU 绘制，另一张由 GPU 绘制。它先确认正确的画面合格、3 种故意加入的错误不合格，然后才进行正式对比。请在仓库的 `out` 文件夹（没有则新建，git 会忽略它）中保存为 `compare_frames.py`。

```python
import sys

import cv2
import numpy as np

V = np.arange(256) / 255.0
LINEAR = np.where(V <= 0.04045, V / 12.92, ((V + 0.055) / 1.055) ** 2.4)


def shrink(image, size):
    # 对光量求平均，而不是对保存的 sRGB 值求平均。
    light = cv2.resize(LINEAR[image], size, interpolation=cv2.INTER_AREA)
    curve = 1.055 * np.maximum(light, 1e-9) ** (1 / 2.4) - 0.055
    coded = np.where(light <= 0.0031308, light * 12.92, curve)
    return np.rint(coded * 255).astype(np.uint8)


def compare(cpu, gpu):
    same_size = cpu.shape == gpu.shape
    if not same_size:
        gpu = shrink(gpu, (cpu.shape[1], cpu.shape[0]))
    diff = gpu.astype(np.int32) - cpu.astype(np.int32)
    worst = np.abs(diff).max(axis=2)
    mse = float((diff**2).mean())
    result = {
        "identical_percent": float((worst == 0).mean() * 100),
        "pixels_over_8": int((worst > 8).sum()),
        "largest_difference": int(worst.max()),
        "brightness_shift": float(diff.mean()),
        "psnr_db": float("inf") if mse == 0 else 10 * np.log10(255**2 / mse),
    }
    # 示例标准。请在查看结果之前确定自己的标准。
    ok = abs(result["brightness_shift"]) <= 0.5
    if same_size:
        ok = ok and result["psnr_db"] >= 50
        ok = ok and result["pixels_over_8"] <= worst.size * 0.001
    return ok, result


def self_test(cpu):
    hole = cpu.copy()
    h, w = cpu.shape[:2]
    hole[h // 2 : h // 2 + h // 10, w // 2 : w // 2 + w // 10] = 0
    faults = {
        "shifted by 1 px": np.roll(cpu, 1, axis=1),
        "brighter by 2": np.clip(cpu.astype(int) + 2, 0, 255).astype(np.uint8),
        "missing block": hole,
    }
    assert compare(cpu, cpu)[0], "the same picture must pass"
    for name, picture in faults.items():
        assert not compare(cpu, picture)[0], f"not caught: {name}"
    board = np.indices((64, 64)).sum(axis=0) % 2 * 255
    board = np.repeat(board[:, :, None], 3, axis=2).astype(np.uint8)
    assert (shrink(board, (32, 32)) == 188).all(), "shrink must average light"


cpu, gpu = (cv2.imread(path, cv2.IMREAD_COLOR) for path in sys.argv[1:3])
if cpu is None or gpu is None:
    sys.exit("cannot read a picture")
self_test(cpu)
ok, result = compare(cpu, gpu)
for name, value in result.items():
    print(f"{name}: {value:.3f}" if isinstance(value, float) else f"{name}: {value}")
print("PASS" if ok else "FAIL")
sys.exit(not ok)
```

先用内置场景确认脚本能正常工作。请在仓库根目录运行。需要支持 Metal、Vulkan 或 DirectX 12 的 GPU。

```bash
python3 -m venv out/venv
out/venv/bin/python -m pip install opencv-python-headless numpy
cargo build --release --features wgpu
./target/release/symplect3d render --scene shore --pass beauty --width 640 --height 360 --samples 4 --out out/cpu
./target/release/symplect3d render --gpu --scene shore --pass beauty --width 640 --height 360 --samples 4 --out out/gpu
out/venv/bin/python out/compare_frames.py out/cpu/beauty_0000.png out/gpu/beauty_0000.png
```

M3 Pro 上的结果如下。GPU 或驱动不同，数值也会略有变化。

```text
identical_percent: 99.726
pixels_over_8: 0
largest_difference: 1
brightness_shift: 0.000
psnr_db: 78.479
PASS
```

对于自己的场景，请把 CPU 版和 GPU 版的 PNG 传给最后一条命令。

- **合格只说明画面接近。** 差值较大的像素集中在哪里，以及影片播放时的动作，还需要用眼睛确认。
- **请用相同尺寸的画面判断移植是否合格。** 如果两张图尺寸不同（宽高比须相同），脚本会把 GPU 版缩小到 CPU 版的尺寸，并且只检查平均亮度。此时的 `PASS` 不能说明细节一致。使用 3 种故意错误的自检，也只针对相同尺寸的对比。
- 如果自检以 `not caught` 停止，说明这张画面无法分辨该错误。请避开接近单色的帧，选择图案和轮廓较多的帧。
- 对于内置场景，可以使用 [`parity`](guide.zh-CN.md#用-gpu-预览内置场景)，它还会对比表面编号和深度。环境的确认方法见 [GPU 验证指南](gpu-verification.zh-CN.md)。

## 5. 给 AI 的请求文

请根据自己的场景改写 `［ ］` 中的内容。这段文字是根据《镜厅》的步骤为本页编写的，**尚未按原文从头到尾执行过。**

```text
请把［CPU 版源代码的位置］中的场景移植为可以用 wgpu 计算着色器（WGSL）绘制的版本。
不要使用 CUDA，并采用在 Metal 和 Vulkan 上都能运行的写法。

目标：以更短的时间绘制［分辨率］、［帧数］的影片，画质与 CPU 版看不出区别。

规则
- CPU 版是标准答案。不要修改 CPU 版的源代码，并在开始之前记录哈希值。
- 让 CPU 版程序计算形状、动作、镜头和场景切换，并写成每一帧的数据表。
  GPU 端只计算光线追踪、反射和材质。
- 采样数和反射次数与 CPU 版相同。
- 如果只找到软件渲染，请停止，不要绘制。
- 把每次提交给 GPU 的工作分成较短的部分。

步骤（前一步一致后再进入下一步）
1. 选择 6 帧性质不同的画面，并写明选择的理由。
2. 以每像素 1 个采样，逐像素与 CPU 版对比最后命中的表面和反射次数。
3. 对比 960×540 的完成画面，然后对比全高清和［最终分辨率］。
4. 第 2 步和第 3 步的合格标准，请在查看结果之前确定并写下来。
5. 让检查程序面对正确的画面和故意加入的错误（缺帧、重复、其他时刻、位置偏移、亮度 +2、闪烁一帧），
   确认只有正确的画面合格。
6. 测量几帧的耗时，并计算：回本帧数 = 移植的秒数 ÷（CPU 每帧秒数 − GPU 每帧秒数）。
   连同整部影片的预计时间一起报告，等我答复后再绘制整部影片。

检查不合格时
- 放宽标准之前，先在相同尺寸、相同条件下重新对比，弄清原因在移植还是在检查程序。
- 如果针对同一原因的修正连续失败 3 次，请停止并报告情况。

报告：耗时与画质的表格、测量条件（线程数、同时运行的其他程序）、失败与修正方法、未确认的项目。
请把估算值与测量值分开写。
```

与智能体协作的基本方法，见[画面制作技巧的第 4 节](craft-tips.zh-CN.md#4-与编码智能体协作)。

## 6. 失败与修正方法

以下都是实际发生过的问题。“鸟居”是在《镜厅》之前移植到 GPU 的另一部影片。

### 检查

| 症状 | 原因 | 修正方法 |
| --- | --- | --- |
| 4K 的 324 帧中，有 11 帧因“亮度偏差超过 0.5/255”而不合格（最大 −0.56） | **检查程序的缩小计算有误。** 把 4K 缩小到 960×540 时，对已转换为 sRGB 的值求平均，使明暗交界处比实际更暗 | 先还原为光量再求平均，然后重新转换为 sRGB。标准没有改变，324 帧全部合格，最大偏差为 +0.40 |
| 评分工具把正确答案的 4,096 个用例全部判为不合格 | 评分工具传递参数时错开了一个位置 | 修正顺序后，确认正确答案合格，13 个故意改错的版本全部不合格 |
| 等待渲染结束的命令处于无法察觉渲染结束的状态 | 实际文件名是 `f0000.png`，命令却在查找 `f_0000.png` | 查看实际文件名后修正。应先确认等待条件此刻能返回非 0 的数 |

在第一行的情况中，如果放宽标准，就会漏掉真正的原因。当时按以下顺序排查。

1. 用 GPU 也绘制 960×540 的画面，与 CPU 版对比。平均亮度差在 0.0003/255 以内，说明移植没有偏差。
2. 对不合格的帧中的 2 帧，用 CPU 也绘制 4K 画面。平均亮度差为 0.0000，完全一致的像素为 99.927% 和 99.939%。
3. 剩下的差异只有检查程序的缩小方法。

缩小黑白棋盘格时，差别非常明显。对光量求平均得到 188，对转换后的值求平均则得到约 128。第 4 节的脚本会在自检中确认这个 188。修正后仍有 +0.40，推测是因为没有还原用于调整画面亮度的曲线，但尚未确认。

### 移植与渲染

| 症状 | 原因 | 修正方法 |
| --- | --- | --- |
| 写出数据表的程序在构建时因 `E0609` 停止 | 把短变量名 `a` 和 `b` 重复用于其他值 | 改用不同的名称 |
| 间接 dispatch 的参数缓冲区无法按原计划绑定（运行前发现） | 在 wgpu 中，存放间接 dispatch 参数的缓冲区不能同时作为同一次 dispatch 的写入目标 | 把这个缓冲区单独放到另一个 bind group |
| 预计整部影片约需 70 分钟，实际为 27 分 30 秒 | 估算依据的是与其他渲染共用 GPU 时的耗时 | 用正式条件下绘制的几帧来估算 |
| 鸟居：在 Metal 上，已放置的物体在没有警告的情况下消失 | 如果在另一次提交中构建形状的结构，放置信息的结构会失去对它的引用（wgpu 的光线追踪功能） | 每帧重新构建放置信息的结构，并在同一次提交中加入一个访问形状的空操作 |
| 鸟居：日出时，雾气只在一帧中突然变亮 | 计算把太阳当作一个点，穿过晃动树叶缝隙的光因此突然变化 | 把太阳视为圆盘，分 12 个方向计算 |
| 鸟居：在镜头不动的场景中，画面出现晃动的颗粒 | 每一帧的采样位置都不同 | 所有帧使用相同的采样排列 |

在 Colab 上遇到的失败见[第 8 节](#8-临时使用-colab)。

## 7. 让本地 LLM 移植代码的结果

任务是把 3 个较短的函数从 Rust 移植到 WGSL。`oval` 计算头部轮廓，`mouth` 计算嘴部形状，`edge` 计算镜子边缘的光。向两个模型提供相同的请求文，并用与 CPU 版相同的 4,096 组输入对比数值。最多允许修正 3 次，温度为 0。两个模型都在 [Ollama](https://github.com/ollama/ollama) 中运行，使用 4 位量化的版本（Q4_K_M）。表中的时间是首次回答与各次修正的合计。

| 模型 | `oval` | `mouth` | `edge` |
| --- | --- | --- | --- |
| Qwen2.5-Coder-14B-Instruct | **合格**（修正 2 次，85 秒） | 不合格（修正 3 次，104 秒） | 不合格（修正 3 次，186 秒） |
| Qwen3-14B | 不合格（修正 3 次，531 秒） | **合格**（修正 1 次，291 秒） | **无回答** |

- **无回答与不合格是不同的结果。** 第一次因我们自己设定的 900 秒限制而中断。把限制延长到 45 分钟后重试，约 2 分 20 秒时因 Mac 内存不足而停止。如果能运行到最后，是否合格不得而知。
- 测量所用的 Mac（M3 Pro）有 18 GB 内存，当时使用了 10〜12 GB 的 swap。在内存充裕的机器上，耗时可能更短。
- 没有任何首次回答合格。所有不合格都是 WGSL 的语法或类型错误：像 Rust 那样调用 `.max()`、`.sqrt()` 等方法，使用三元运算符 `?:`，漏写 `return`，弄错 `select` 的参数顺序，以及调用 WGSL 中不存在的 `hypot`。
- 合格的 `oval` 也留有一处差异：当 `p.z` 恰好为 0 时，前后半径与原版相反。4,096 组输入没有发现它，是阅读代码时才注意到的。**对于边界上的输入，请由人或另一个模型阅读代码来确认。**

合格的 `oval` 由负责移植的 AI 另行修改 2 处，在影片完成之后才加入着色器。**完成版影片中没有本地 LLM 的代码。第 2 节的耗时和画质，包括 T4 的数据，也都来自加入之前的着色器。** 加入之后，在 Mac 上绘制的 6 个代表帧与之前的所有像素都相同。

3 次修正仍不够的原因之一，是编译器每次只返回一个错误。下次可以尝试一次返回所有错误，并在请求文中附上 Rust 与 WGSL 写法的对照表。效果尚未确认。

## 8. 临时使用 Colab

只发送必要的文件，把结果取回本地，然后归还机器。**既不用连接 Google 云端硬盘，也不用 Google Cloud 项目。** 机器结束后，其中的文件会消失。

在浏览器中使用时，画面操作见 [Colab 指南](../examples/colab/README.zh-CN.md)。请从文件面板把结果保存到本地，而不是保存到 Google 云端硬盘，最后断开连接并删除运行时。

在终端中使用时，可以用 Google 的 [google-colab-cli](https://github.com/googlecolab/google-colab-cli)。它支持 Linux 和 macOS，0.8.1 需要 Python 3.12 或更高版本。`scene.zip` 是要发送的文件，`run.ipynb` 是负责绘制并生成 `/content/results.zip` 的笔记本，两者都需要自行准备。请不要在笔记本中调用下载到浏览器的功能，结果用 `colab download` 取回。

命令分 4 部分运行。首先安装 CLI 并登录。

```bash
python3.13 -m venv colab-venv
colab-venv/bin/python -m pip install google-colab-cli==0.8.1
export PATH="$PWD/colab-venv/bin:$PATH"
colab sessions
```

首次使用时，`colab sessions` 会显示用于登录的 URL 并等待。请在浏览器中打开该 URL 并登录，在授权画面中选择 Colab 的项目，然后把显示的代码粘贴到终端。如果命令没有报错，就绘制并取回结果。

```bash
colab new -s scene-port --gpu T4
colab upload -s scene-port scene.zip /content/scene.zip
colab exec -s scene-port --timeout 900 -f run.ipynb
colab download -s scene-port /content/results.zip results.zip
unzip -t results.zip
```

确认结果能在本地打开，然后停止机器。

```bash
colab stop -s scene-port
colab sessions
```

确认 `colab sessions` 中已没有 `scene-port`，然后退出登录。

```bash
colab logout
```

- **即使中途失败，也一定要运行 `colab stop` 和 `colab sessions`。** 如果机器没有停止，请再次运行 `colab stop`。`colab logout` 只会删除本地的登录信息，不会停止正在运行的机器。
- `--timeout` 是在没有输出时等待的秒数。默认为 30 秒，渲染时间较长时请调大。
- 不要在 zip 中放入个人信息、密钥或用不到的素材。
- 可用的 GPU 和使用上限会随时间和账户而变化。

《镜厅》在全高清下绘制 6 帧各 2 次，在 4K 下绘制 6 帧各 1 次，从开始到退出登录共 2 分 59 秒。其中发送 33 MB 用了 8 秒，准备 Vulkan 用了 15 秒，取回 160 MB 用了 25 秒。

| 症状 | 原因 | 修正方法 |
| --- | --- | --- |
| 在 Python 3.10 环境中安装后，没有 `colab` 命令 | 0.8.1 需要 Python 3.12 或更高版本 | 在 Python 3.13 环境中重新安装 |
| `colab sessions` 因 `401 Unauthorized` 停止 | 登录时只授权了姓名和邮箱地址，没有操作 Colab 的权限（`colaboratory`） | 在授权画面中选择 Colab 的项目，重新登录 |
| Vulkan 找不到 GPU，改用软件渲染（llvmpipe） | Vulkan 的设置指定了 `libGLX_nvidia.so.0` | 指定 `libEGL_nvidia.so.0` 后可以使用 T4 |

登录画面还会请求访问整个 Google Cloud 的权限（`cloud-platform`）。这些步骤不使用 Google Cloud，但尚未确认在不授予该权限时能否运行到最后。

symplect3d 自带的[笔记本](../examples/colab/symplect3d_gpu_verify.ipynb)中，有自动准备 Vulkan 的单元格。详见 [GPU 验证指南](gpu-verification.zh-CN.md)。

## 9. 已确认的范围

确认日期为 2027-01-01。

| 项目 | 状态 |
| --- | --- |
| 第 2 节的耗时与画质 | 已与测量时的记录核对。编写本页时没有重新测量 |
| 第 4 节的命令与脚本 | 在新的 clone 中，用 M3 Pro（Metal）、symplect3d 0.6.0、OpenCV 5.1.0 和 NumPy 2.2.6 运行 |
| 第 5 节的请求文 | **尚未从头到尾执行** |
| 第 8 节的安装与各命令的参数 | 在 Python 3.13 环境中安装，并用 `--help` 确认 |
| 第 8 节的完整流程 | 测量《镜厅》时，由一个连收尾也自动完成的脚本运行了相同的 `colab` 命令（运行笔记本时还指定了 `--env`，用于跳过自动下载）。**尚未按上面的原样运行** |
| 使用 CPU 全部核心的耗时，以及没有其他程序运行时的耗时 | **未测量** |
| 由负责移植的 AI 播放完成的影片并试听声音 | **未进行**。项目所有者已确认并批准影片 |
| 在 T4 上绘制全部 324 帧，以及在 T4 上运行加入本地 LLM 代码的着色器 | **未进行** |
| 在本地的 NVIDIA GPU、AMD 或 Intel GPU，以及 DirectX 12 上绘制《镜厅》 | **未进行** |
