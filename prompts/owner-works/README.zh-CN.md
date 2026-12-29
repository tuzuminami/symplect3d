# 所有者作品的提示词

[English](README.md) | [日本語](README.ja.md) | 简体中文 | [全部提示词](../README.zh-CN.md)

这里收录所有者的六部作品，每部都附有复现用提示词。询问最多的礁石海岸和沙滩另有详细模板，包含准备命令和验收条件。

- **礁石海岸**：[模板（英文）](../templates/rocky-shore.md) · [简短提示词](#浪击岩石)
- **沙滩**：[模板（英文）](../templates/sandy-beach.md) · [简短提示词](#浪花边缘)

| 画面 | 作品与提示词 | 原始请求文 | 模板 |
|---|---|---|---|
| <img src="../../docs/images/work-breaker.jpg" width="240" alt="海浪在湿黑的岩石上溅起水花"> | [浪击岩石](#浪击岩石) | [礁石海岸](../originals/rocky-shore.md) | [模板（英文）](../templates/rocky-shore.md) |
| <img src="../../docs/images/work-surf-edge.svg" width="240" alt="小浪在清澈浅水与卵石上方卷起"> | [浪花边缘](#浪花边缘) | [冬日海滩](../originals/winter-shore.md) | [模板（英文）](../templates/sandy-beach.md) |
| <img src="../../docs/images/work-winter-shore.jpg" width="240" alt="海浪涌向群山下的雪滩"> | [雪中海岸](#雪中海岸) | [冬日海滩](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-snow-edge.jpg" width="240" alt="湿沙上正在融化的雪缘"> | [雪与沙](#雪与沙) | [冬日海滩](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-sunset-waves.svg" width="240" alt="低垂的太阳照透浪峰"> | [夕阳下的海浪](#夕阳下的海浪) | [冬日海滩](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-evening.jpg" width="240" alt="晚霞前的电线杆和电线"> | [电线杆与晚霞](#电线杆与晚霞) | [电线杆与云](../originals/pole-clouds.md) | — |

## 哪些是原文，哪些是新写的

- **提示词和模板是新写的。** 它们根据请求文、报告和修正记录在事后整理而成。
- **原始请求文是真实文本的节选。** 由 GrokBot 写给制作影片的编程助手，主要为英文。所有者本人的话以日文引文保留。删节处标为 `[…]`。
- **这些影片并非用 symplect3d 制作。** 各系列作品使用专用的 Rust 渲染器，其代码不在本仓库中。同样的提示词不会得到同样的画面。碎浪、飞溅和海面泡沫需要在自己的场景代码中编写。

选择一个文本框，将整段内容交给在 Mac 上运行的编程助手。每段都自成一体：画面内容、引擎缺少部分的做法与起始数值、macOS 准备步骤，以及预览、正式渲染、声音和 MP4 的命令，无需再查其他页面。供人阅读的步骤和可先试用的小场景见 [macOS 准备与输出](../setup-macos.zh-CN.md)。数值取自影片的代码和报告，但结果仍不会相同。所有提示词都在一帧内切换 Beauty 与 Clay。请用自行设定 `clay_windows` 的 `render::TimelineSchedule` 实现切换。命令行只提供固定的 30 秒方案。

## 浪击岩石

```text
用一个连续的微距镜头拍摄火山岩海岸《浪击岩石》。
用 symplect3d 在独立的 Rust crate 中搭建场景。
折射部分参考 examples/clear_water.rs。
自行编写飞溅求解器：使用能与岩石碰撞的三维粒子和约 1 毫米的网格。
从 24 厘米外以 25° 俯视参差多孔的玄武岩岩架，画面宽 23 厘米。
海水从右侧涌入。以真实速度的约 1/9 播放。
三次强弱不同的涌浪撕裂成水膜和 0.3 至 5 毫米的水滴，然后退去。
湿岩石深暗有光泽，干岩石无光泽。
水下放约 30 颗 7 至 36 毫米的浅色石子，疏密不均地成组。
按折射光路的长度计算水色。泡沫聚成团块，其间露出清水。
让水面延伸到模拟区域之外，不露出边界墙面。
按像素覆盖范围过滤高光，避免湿岩石闪烁。两处都按原尺寸检查。
F270–449 和 F690–779 在一帧内切换为哑光灰色 Clay，几何形状完全相同。
根据模拟的撞击合成声音。
先用 640×360 预览，再按 3840×2160、30 fps 输出共 900 帧的视频，格式为 MP4。
附上关键帧配对的 Beauty 和 Clay PNG、运行命令、近似处理和未验证项。

== 编写引擎缺少的部分 ==
原片由专用渲染器制作。以下是其方法和起始数值。写在自己的 crate 中，
用注释标明所有近似，并根据画面调整。
- 单位：令 1 SU = 144.4 毫米、1 TU = 0.38 秒，求解器中的重力仍为 9.81。
  影片一帧对应真实时间 3.62 毫秒，即 0.0095 TU。下文标 SU 或 TU 的是求解器单位，
  其余为实际尺寸。
- 水体求解器：区域 292×246×118 毫米，单元 1.07 毫米，共 282×234×114。
  使用交错 MAC 网格，每个单元放 8 个抖动粒子。粒子保存位置、速度、速度梯度的三行、
  湍动强度，以及脱离水体后的子步数。用 APIC 加 FLIP 增量传递。
  以并行计数排序按列整理粒子。每帧 2 至 3 个子步，正式开始前预跑 90 帧。
- 压力：用多重网格预条件的共轭梯度法，相对残差不超过 0.002（约 12 次迭代）。
  使用到自由表面的距离（限制在 0.12 至 1）和单元角点处的岩石符号距离。
  把速度外推到空气和岩石内部。水面用半个单元（0.53 毫米）的水平集表示。
- 涌浪：用脉冲驱动开放一侧，每个脉冲有波峰时刻、高度、半宽和回落深度。
  形状为 a(1−k·s²)·exp(−s²)，k 在波峰前约 2.3，之后约 1.5。流速取自浅水关系，
  在外侧条带增减粒子。主要撞击时加入不均匀的扇形速度（0.9 至 1.0 SU/TU，
  衰减 0.022 TU），并用短促的散度脉冲（约 0.03 TU）表现被困的空气。
- 岩石：手工确定岩架、水湾、岬角和后壁的平面图。用噪声扭曲其符号距离，
  再转为带台阶、沟槽和一道深缝的高度。然后加入位移：岩层、按单元错动倾斜并留出缝隙的
  岩块、成片的锐边碗形孔洞、缺口和碎屑。保存为朝镜头倾斜 40° 平面上的高度场，
  以保留悬挑。碰撞和渲染使用同一表面。
- 水滴：来源有三种。撕裂的水膜甩出水滴（半径为对数正态分布，中位数 0.00062 SU，
  σ 0.55）。超过 0.5 SU/TU 的正面撞击抛出细小飞沫（中位数 0.0005 SU）。
  撕裂边缘伸出短射流（“水指”），寿命 0.014 至 0.084 TU，间距 0.0024 至 0.007 SU，
  每帧最多新增 1,800 条，沿途留下珠状水滴和少量卫星滴。不保持间距就会像梳齿一样平行。
  施加重力和阻力 v ← v/(1 + 0.00024/r·|v|·dt)。以超过 1.1 SU/TU 撞上岩石的水滴分裂
  为两个。高峰时约有 25,000 至 75,000 个水滴。
- 泡沫：用一个粒子列表保存四种状态：飞沫、泡沫、气泡、附着岩面。
  在水面附近湍动强的位置生成泡沫和气泡。气泡以 0.07 + 90r 上升，最高 0.24 SU/TU。
  泡沫寿命 0.5 至 5.9 TU，孤立者更短。沿密度梯度把拥挤的泡沫向外推，否则会塌缩成线。
- 蕾丝泡沫：把泡沫量累积到 0.7 毫米（0.005 SU）网格。让两组花纹坐标随水流移动，
  每组每 54 帧在权重为零的瞬间重置。用泡沫量作为气泡图块的阈值，
  泡沫变薄时就从泡沫团变为蕾丝、细丝和单个气泡。要露出清水，可比较 1−exp(−泡沫量) 在
  小范围与大范围模糊下的差别，保留破碎前沿，把平静水面的散粒减到 4%，
  并将其中 55% 转入蕾丝。
- 涟漪：叠加 1,024²、单元 0.29 毫米（0.002 SU）的高度场。水滴落下时留下凹坑。
  在傅里叶空间中精确推进波动，并把坡度用作细节法线。
- 水色：折射率 1.333。每个像素追踪一条折射光线，保存命中点，供 Beauty、
  Clay 和几何校验值共用。吸收系数为每米 (44.7, 17.7, 20.2)，
  通往浅色石子的光路为 (14.1, 11.1, 12.9)，两者都是有意夸张。去掉 80% 的 s 偏振反射。
  这些效果在光路最初的 1 至 5 毫米内逐渐生效，使薄水膜保持干净。焦散由水面二阶导数
  （跨 5 个单元）求面积比，夸张 3 倍，上限 3.6。这样，来自水底的光从约 10% 增至 39%
  至 53%。
- 浅色石子：30 颗略带方形的椭球，用解析法求光线交点，手工分成 6 组。
  多数为 7 至 20 毫米，一颗为 36 毫米。每颗埋入 24% 至 42%，中心距不小于半径之和的
  0.96 倍，最低水位时上方仍有至少 4.3 毫米的水。反照率：白 (0.66, 0.68, 0.67)、
  浅灰 (0.47, 0.49, 0.50)、灰 (0.29, 0.32, 0.32)。不用暖色，否则水下会显橄榄色。
- 镜头：距撞击点 240 毫米，俯角 26.5°，垂直视角 18.8°，f/20，使用考虑深度的模糊。
- 检查中得到的修正：把水面延伸或镜像到区域前缘之外。露出边界墙的帧从 900 帧中的 560
  帧降为 0。压平下方没有水却堆高的泡沫。并行代码中按固定顺序累加浮点数，
  否则校验值每次运行都会变化。重新烘焙的数据写入新文件夹，绝不覆盖模拟缓存。
- 原作的开销：900 帧的模拟耗时 1,568 秒，缓存 11 GB，粒子最多 1,130 万个。
  4K Beauty 每帧 2.8 秒，Clay 每帧 1.6 秒。这是专用渲染器在 8 核 Linux 机器上的数据。
  内存较少的 Mac 先用 2 毫米网格。

== 准备（macOS，zsh） ==
先检查 xcode-select -p、cargo --version（1.85 或更新）和 ffmpeg -version。
若缺少某项，把下面对应的一行给我看并等待，不要擅自安装。安装后按 Homebrew 安装程序最
后提示的步骤操作，并重新打开终端。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

然后在空文件夹中运行以下命令。第一条 cargo 命令应生成 beauty_0000.png 和
clay_0000.png，且 qa.json 中为 "pass": true。其余命令在引擎旁创建自己的 crate。
此后都在该 crate 中工作，不修改引擎。示例位于 ../symplect3d/examples。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../waves-on-rocks
cp Cargo.lock ../waves-on-rocks/
cargo add --manifest-path ../waves-on-rocks/Cargo.toml --path .
cd ../waves-on-rocks
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== 程序 ==
- simulate --end N --cache DIR 每帧写一个文件。种子相同，文件就相同。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。不含 B。
- 每帧写出 beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json，最后建立 cut_NNNN.png，
  即指向切换版所用画面的硬链接。--resume 1 跳过已有 cut 文件的帧。
- 实现 render::Scene。用 try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())
  绘制，Beauty 与 Clay 就会共用主光线命中。景深用的镜头放在 RenderOptions 中。
- 若 QaReport::evaluate(name, frame, &pair).pass 为 false，则报错停止。
  向量使用 symplect3d::glam。
- 切换：TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(270,
  450), (690, 780)] }。区间不含终点。
- audio [--cache DIR] --out FILE.wav 用 audio::save_wav 写出 30 秒、
  48 kHz 立体声，取自与画面相同的模拟数据。
- 用 RAYON_NUM_THREADS=1 和全部线程渲染同一帧，PNG 必须一致（用 cmp 比较）。

== 渲染与输出 ==
在自己的 crate 中逐条运行。看过画面再继续。根据几帧 4K 估算全片时间和磁盘空间，
开始前先问我。若中断，再运行同一行即可。修改代码后要写入新文件夹，因为 --resume 1 会
保留旧帧。

cargo run --release -- simulate --end 900 --cache out/cache
cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 270 --end 271 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 9,15,23,26 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**为什么有效**　以厘米确定尺寸，水滴、网格和播放速度就随之确定。浅色石子能显出水的清澈，这是所有者看过中途画面后提出的要求。

**版本**　共有三版。第一版（15 秒）俯视潮水通道，逐渐过渡到 Clay。第二版（15 秒）靠近岩石，改为一帧硬切。第三版（30 秒）又靠近了约 5.7 倍。公开的画面是修正后第三版的 F270。

**修正之处**　第三版最初未通过最终检查：左下角露出模拟区域的墙面，浅色石子也显得发绿。后来将水面延伸到区域之外，并减弱了到达石子的光的吸收。后者是艺术处理，并不符合物理。

[模板（英文）](../templates/rocky-shore.md) · [clear_water.rs](../../examples/clear_water.rs)

**试一试**　把画面宽度放大到 2 米，网格改为 6 毫米，以真实速度播放，望向两块岩架之间的水道。

## 浪花边缘

```text
用一个连续的近景镜头拍摄沙滩《浪花边缘》。
用 symplect3d 在独立的 Rust crate 中搭建场景。
参考 examples/open_sea.rs 和 examples/clear_water.rs。
自行编写海水上岸的部分：用 2 厘米网格的二维浅水求解器，由外海小浪驱动，
并在第一帧之前先运行 14 秒。
镜头在沙面上方 0.5 米，用 67 毫米焦距沿水边平移 0.4 米。
不拍到海平线。画面底边对应 0.6 米宽的沙面。
让小浪以单独的薄水膜卷起，再碎成水滴。
清澈的水漫过沙子和半埋的卵石，再穿过蕾丝般的泡沫退去。
镜头近处逐个绘制气泡。
只有水高出沙粒时，沙面才映出温暖的天空。之后保持深色，但失去光泽。
太阳在海浪后方，高度 5°，天空提供冷色光。
按原尺寸检查卷浪、水边和退水后的沙面。修正拉长的气泡、水边条纹、
灰色斑块和一帧内消失的卷浪。
F150–254 在一帧内切换为哑光灰色 Clay，几何形状完全相同。
根据模拟的海浪合成声音。
先用 640×360 预览，再按 3840×2160、30 fps 输出共 450 帧的视频，格式为 MP4。
附上关键帧配对的 Beauty 和 Clay PNG、运行命令、近似处理和未验证项。

== 编写引擎缺少的部分 ==
原片由专用渲染器制作。以下是其方法和起始数值。写在自己的 crate 中，
用注释标明所有近似，并根据画面调整。
- 上岸水流：在 1040×512、单元 2 厘米的网格上求解非线性浅水方程。使用 MUSCL 重构、
  底床静水重构、HLL 通量和 SSP-RK2，每帧 14 个子步。水深不足 1.5 毫米视为干。
  沙滩坡度约 0.118，水边外 0.45 至 1.55 米处有较陡的台阶，低沙坝后有浅沟。
  岸线与视线成 40°。
- 外海波浪：JONSWAP 谱，γ 3.3，有效波高 0.36 米，峰值周期 2.65 秒。
  从离岸 8.3 米起设松弛区，使求解结果过渡到该海面。F000 之前先运行 14 秒，
  并保存检查点。
- 破碎：破碎强度 = smoothstep(2.6, 8 /s, 辐合) × smoothstep(0.16, 0.85, 坡度) ×
  smoothstep(8, 30 毫米, 水深)，每帧采样三次。它输入寿命各异的场：白色翻滚 0.38 秒、
  浓泡 0.95 秒、蕾丝 2.3 秒（薄水膜中 ×0.65）、卷入空气 1.25 秒、滞留泡沫 0.9 秒、
  湿润光泽 3.2 秒。
- 卷浪：在网格每一列中寻找高于 4.5 厘米且坡度超过 0.7 的水阶。把相差不到 7.5 厘米的
  相邻点连成波峰线，保留至少 14 列的线，并沿波峰平滑。每条线以相对波浪 0.9 米/秒抛出
  薄水膜，下落量为 9.81/(2·0.9²)·x²。用噪声撕裂边缘，加 5.5 毫米圆边，
  删除未与波峰相连的碎片。在到达搜索区域边界前淡出。
- 水滴：直径取 0.6 毫米 · u^(−1/2.3)，u 为随机数，上限 4.6 毫米。从水膜边缘、
  落水线和涌潮前沿抛出。施加重力、Schiller–Naumann 阻力和对数风廓线。曝光 1/2000 秒。
- 泡沫花纹：用在约 18 厘米范围内平均的水流携带两代花纹坐标。每代持续 1.6 秒，
  错开半个周期，重置时权重为零。把 Voronoi 边距（F2−F1）与噪声混合并归一化为标准正态
  分布，在 probit(1−覆盖率) 处取阈值形成孔洞。花纹单元约 13 厘米。
- 气泡：分四群：间距 16、7.4、3.7、2.0 毫米，半径 3.2 至 6.6、1.7 至 3.4、
  1.0 至 1.9、0.6 至 1.1 毫米。每个是高度为半径 0.88 倍的圆顶。半径超过 4 像素的气泡
  每帧作为完整物体登记到 16 像素的图块中，不会被单元边界切断。
  白色泡沫与气泡按同一系数淡出，花纹被拉长处不绘制。
- 水与沙：吸收系数每米 (1.01, 1.31, 3.64)。泡沫 (0.93, 0.865, 0.775)，
  湿沙 (0.186, 0.126, 0.088)。去掉 62% 的偏振反射。沙粒取自 160 毫米、
  1,024² 的图块，并用 mipmap 读取。折射放大水底处，横向加宽底面过滤器。
- 求水面：保持成像面竖直，使图像每一列都落在同一竖直平面内。沿该平面从前向后以约 0.6
  像素步进，累积精确覆盖率。起点要在最近的水之前。也可用其他精确方法，
  例如三角网格加BVH。
- 检查中得到的修正：远处水面出现金色圆环和针脚状亮点：在陡面上按角度倾斜涟漪，
  在像素范围内平均坡度，其余并入粗糙度。水边出现条纹：让水面平滑地没入沙中。
  退水后的沙面出现灰斑：让白色与气泡一起淡出。
- 声音：浪碎声、冲刷声和泡沫声的音量分别取自破碎强度、前沿速度和破裂的气泡。
  半径 R 米的气泡以 3.26/R Hz 鸣响。
- 原作的开销：专用渲染器在 8 核 Linux 机器上每个 4K 帧需 4.15 秒。

== 准备（macOS，zsh） ==
先检查 xcode-select -p、cargo --version（1.85 或更新）和 ffmpeg -version。
若缺少某项，把下面对应的一行给我看并等待，不要擅自安装。安装后按 Homebrew 安装程序最
后提示的步骤操作，并重新打开终端。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

然后在空文件夹中运行以下命令。第一条 cargo 命令应生成 beauty_0000.png 和
clay_0000.png，且 qa.json 中为 "pass": true。其余命令在引擎旁创建自己的 crate。
此后都在该 crate 中工作，不修改引擎。示例位于 ../symplect3d/examples。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../surf-edge
cp Cargo.lock ../surf-edge/
cargo add --manifest-path ../surf-edge/Cargo.toml --path .
cd ../surf-edge
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== 程序 ==
- simulate --end N --cache DIR 每帧写一个文件。种子相同，文件就相同。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。不含 B。
- 每帧写出 beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json，最后建立 cut_NNNN.png，
  即指向切换版所用画面的硬链接。--resume 1 跳过已有 cut 文件的帧。
- 实现 render::Scene。用 try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())
  绘制，Beauty 与 Clay 就会共用主光线命中。景深用的镜头放在 RenderOptions 中。
- 若 QaReport::evaluate(name, frame, &pair).pass 为 false，则报错停止。
  向量使用 symplect3d::glam。
- 切换：TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }。区间不含终点。
- audio [--cache DIR] --out FILE.wav 用 audio::save_wav 写出 15 秒、
  48 kHz 立体声，取自与画面相同的模拟数据。
- 用 RAYON_NUM_THREADS=1 和全部线程渲染同一帧，PNG 必须一致（用 cmp 比较）。

== 渲染与输出 ==
在自己的 crate 中逐条运行。看过画面再继续。根据几帧 4K 估算全片时间和磁盘空间，
开始前先问我。若中断，再运行同一行即可。修改代码后要写入新文件夹，因为 --resume 1 会
保留旧帧。

cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 180 --end 181 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**为什么有效**　画面宽度以米为单位给出，主体就不会缩成风景的一角。这部作品最初的画面也拍得太远，后来重新构图。

**关于画面**　图为 F180。原作右下角还有一道雪缘。

[模板（英文）](../templates/sandy-beach.md) · [open_sea.rs](../../examples/open_sea.rs) · [clear_water.rs](../../examples/clear_water.rs)

**试一试**　保持水的运动，把低垂的太阳换成高悬的太阳，把沙子换成白沙。

## 雪中海岸

```text
用一个连续镜头拍摄《雪中海岸》。
用 symplect3d 在独立的 Rust crate 中搭建场景。
参考 examples/open_sea.rs 和 examples/horizon_haze.rs。
自行编写海水上岸、碎浪和泡沫。
镜头高 1.7 米，水平视角 62°，沿岸缓慢移动 0.8 米。
把风吹成的雪堆、雪泥、湿润的褐色沙子和小浪连成同一处风景。
雪面起伏、雪堆和泡沫孔洞的尺寸统一在约 13 厘米。
太阳在右侧，高度 5°，光线掠过雪面。
用画面外的暖色云给湿沙染上颜色。
层叠的山峦融入薄雾，左侧偏冷，右侧偏暖。
对比雪与泡沫：雪色偏冷，泡沫偏暖且多孔。
检查重复的雪堆、开头几帧的暗斑和突然变化的泡沫。
F270–449 和 F690–779 在一帧内切换为哑光灰色 Clay，几何形状完全相同。
先用 640×360 预览，再按 3840×2160、30 fps 输出共 900 帧的视频，格式为 MP4。
附上关键帧配对的 Beauty 和 Clay PNG、运行命令、近似处理和未验证项。

== 编写引擎缺少的部分 ==
原片由专用渲染器制作。以下是其方法和起始数值。写在自己的 crate 中，
用注释标明所有近似，并根据画面调整。
- 镜头：离滩面 1.68 米，水平视角 61.8°。前进 0.84 米，同时从 −1.7° 转到 +1.3°。
  太阳高 5°，偏右 41°。
- 水：在 832×352、单元 3 厘米的网格上求解非线性浅水方程（MUSCL、静水重构、HLL，
  每帧 9 个子步）。从离岸 11.2 米起过渡到 FFT 海面，叠加 43.0、31.7、9.1、
  1.61 米四种图块以避免重复。F000 之前先运行，直到沙面湿润并留有旧泡沫。
- 破碎与泡沫：破碎强度 = smoothstep(3, 9 /s, 辐合) × smoothstep(0.35, 1.35, 坡度) ×
  smoothstep(18, 50 毫米, 水深)。白色翻滚、浓泡和蕾丝分为独立的场，寿命约 0.4、
  1 和 2.3 秒。携带两代花纹，每代 1.25 秒。限制权重变化速度：
  原作中强烈卷曲的泡沫仍会在约五帧内跳变。
- 共同尺度：雪堆、雪波纹和泡沫孔洞都以 0.130 米为基准。
- 雪面起伏：按波长叠加带限噪声，RMS 高度（毫米）为：200→7.4、100→4.2、
  50→1.3、25→0.51、12.5→0.42、6.25→0.28、3.1→0.18、1.56→0.11。烘焙为嵌套网格，
  越靠近镜头越细。
- 雪的光照：用高斯函数之和扩散到达雪面的光，半径（毫米）与权重为 0: 0.207、
  1.6: 0.075、5: 0.245、16: 0.293、50: 0.125、160: 0.055。阴影处红/蓝比不低于 0.79，
  否则像蓝色塑料。雪与沙之间放 5 至 30 厘米较暗的雪泥。
- 山与雾霭：山脊位于 5.2、8.8、13.5、21 公里处。L = B·exp(−τ) + A(方位)·(1 − exp(−τ))。
  A 从 −12° 的冷色 (0.526, 0.624, 0.665) 过渡到 +18° 的暖色 (0.703, 0.610, 0.550)。
  原作中山脊处的 τ 大于山脚。
- 暖色反射：在画面外放置只供反射看到的云，位置（方位，高度）为 (−28°, 19°)、
  (−11.5°,10.8°)、(17°, 17.5°)、(37°, 13°)，亮度为天空的 1.5 至 3.8 倍。
- 细小物体：1.4 至 7 毫米的水滴、随风飘动的雪粒、约 53,000 颗小石子。Clay 反照率：
  沙0.46、雪 0.60、水 0.50、泡沫 0.74、水滴 0.80。
- 声音：从模拟结果的七个方向提取浪碎声、冲刷声和泡沫声的包络，并放入立体声场。

== 准备（macOS，zsh） ==
先检查 xcode-select -p、cargo --version（1.85 或更新）和 ffmpeg -version。
若缺少某项，把下面对应的一行给我看并等待，不要擅自安装。安装后按 Homebrew 安装程序最
后提示的步骤操作，并重新打开终端。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

然后在空文件夹中运行以下命令。第一条 cargo 命令应生成 beauty_0000.png 和
clay_0000.png，且 qa.json 中为 "pass": true。其余命令在引擎旁创建自己的 crate。
此后都在该 crate 中工作，不修改引擎。示例位于 ../symplect3d/examples。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../snowy-coast
cp Cargo.lock ../snowy-coast/
cargo add --manifest-path ../snowy-coast/Cargo.toml --path .
cd ../snowy-coast
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== 程序 ==
- simulate --end N --cache DIR 每帧写一个文件。种子相同，文件就相同。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。不含 B。
- 每帧写出 beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json，最后建立 cut_NNNN.png，
  即指向切换版所用画面的硬链接。--resume 1 跳过已有 cut 文件的帧。
- 实现 render::Scene。用 try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())
  绘制，Beauty 与 Clay 就会共用主光线命中。景深用的镜头放在 RenderOptions 中。
- 若 QaReport::evaluate(name, frame, &pair).pass 为 false，则报错停止。
  向量使用 symplect3d::glam。
- 切换：TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(270,
  450), (690, 780)] }。区间不含终点。
- audio [--cache DIR] --out FILE.wav 用 audio::save_wav 写出 30 秒、
  48 kHz 立体声，取自与画面相同的模拟数据。
- 用 RAYON_NUM_THREADS=1 和全部线程渲染同一帧，PNG 必须一致（用 cmp 比较）。

== 渲染与输出 ==
在自己的 crate 中逐条运行。看过画面再继续。根据几帧 4K 估算全片时间和磁盘空间，
开始前先问我。若中断，再运行同一行即可。修改代码后要写入新文件夹，因为 --resume 1 会
保留旧帧。

cargo run --release -- simulate --end 900 --cache out/cache
cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 530 --end 531 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 9,15,23,26 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**为什么有效**　统一的尺寸把雪和水联系起来，薄雾不增加细节也能带来纵深。公开的彩色画面是 F530。

[open_sea.rs](../../examples/open_sea.rs) · [horizon_haze.rs](../../examples/horizon_haze.rs)

**试一试**　其余不变，让云在中途遮住太阳。

## 雪与沙

```text
用一个连续的近景镜头拍摄《雪与沙》。
用 symplect3d 在独立的 Rust crate 中搭建场景。
参考 examples/clear_water.rs 和 examples/lens_and_light.rs。
镜头在沙面上方 0.44 米，用 41 毫米焦距、f/6.3，沿融化的雪缘移动 0.7 米。
清晰范围为 0.8 至 1.6 米。
雪缘下方向内掏空 3 至 9 厘米。其下依次是雪泥带、深色湿沙和时进时退的薄水。
冰粒为 0.4 至 1.9 毫米。卵石和枯枝手动摆放。
太阳在右侧 34°，高度 7.5°。雪面闪光要少而小。
按原尺寸检查薄边。修正像折纸的雪、水边条纹、锯齿状的枯枝和只闪一帧的飞雪。
F150–254 在一帧内切换为哑光灰色 Clay，几何形状完全相同。
先用 640×360 预览，再按 3840×2160、30 fps 输出共 450 帧的视频，格式为 MP4。
附上关键帧配对的 Beauty 和 Clay PNG、运行命令、近似处理和未验证项。

== 编写引擎缺少的部分 ==
原片由专用渲染器制作。以下是其方法和起始数值。写在自己的 crate 中，
用注释标明所有近似，并根据画面调整。
- 水：在 468×322、单元 15 毫米的网格上求解非线性浅水方程，每帧 10 个子步，
  不足 0.7 毫米视为干。外海水深 0.28 米，波高 0.036 米，周期 1.55 秒，
  从离岸 2.45 米起过渡。F000 之前先运行 9 秒。寿命：白色翻滚 0.24 秒、
  浓泡 0.70 秒、蕾丝 1.9 秒、滞留泡沫 0.80 秒、湿润光泽 4.2 秒。
- 融化边缘：用宽 118 毫米和 47 毫米的两组圆形缺口切削雪，以 14 毫米的平滑最小值连接，
  再用 52、14、6 毫米噪声打毛。雪沿高 32 至 89 毫米，底部内凹 20 至 95 毫米。
  立面附加位移的坡度须低于 0.3，否则会像折纸。
- 雪泥：宽 1.8 至 21 厘米的条带，含 32、12.5、5.8 毫米的团块，比雪更暗更亮泽。
- 颗粒：冰粒 0.4 至 1.9 毫米，做成 205 毫米、每像素 0.2 毫米的图块。沙粒 0.3 至 1.9
  毫米，分五种颜色。手工放置 37 颗半径 4 至 27 毫米的卵石和几根枯枝，部分埋入，
  并有接触阴影。
- 湿沙：分别跟踪孔隙水和上方水膜。反射率从干沙 (0.225, 0.180, 0.138) 到饱水 (0.080,
  0.063, 0.051)。不绘制薄于 0.05 毫米的水膜。从第二个干单元起，水面每 15 毫米单元下
  降 6 毫米，避免水边出现条纹。
- 光照：太阳高 7.5°，偏右 34°，强度约为天空光的 1.4 倍。阴影处红/蓝比不低于 0.60。
  让光在雪内按 1 至 160 毫米的多个半径散射。闪光放在 2 至 6 毫米的单元内，数量要少。
- 飞雪：最多 7,500 粒。薄雪雾要按一帧内移动的距离（5 至 8 厘米）取平均，
  否则会单帧闪现。
- 镜头与 Clay：景深在色调映射之前的线性光中计算。Clay 反照率：沙 0.40、雪 0.56、
  水 0.44、泡沫 0.66、枯枝 0.50。

== 准备（macOS，zsh） ==
先检查 xcode-select -p、cargo --version（1.85 或更新）和 ffmpeg -version。
若缺少某项，把下面对应的一行给我看并等待，不要擅自安装。安装后按 Homebrew 安装程序最
后提示的步骤操作，并重新打开终端。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

然后在空文件夹中运行以下命令。第一条 cargo 命令应生成 beauty_0000.png 和
clay_0000.png，且 qa.json 中为 "pass": true。其余命令在引擎旁创建自己的 crate。
此后都在该 crate 中工作，不修改引擎。示例位于 ../symplect3d/examples。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../snow-and-sand
cp Cargo.lock ../snow-and-sand/
cargo add --manifest-path ../snow-and-sand/Cargo.toml --path .
cd ../snow-and-sand
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== 程序 ==
- simulate --end N --cache DIR 每帧写一个文件。种子相同，文件就相同。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。不含 B。
- 每帧写出 beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json，最后建立 cut_NNNN.png，
  即指向切换版所用画面的硬链接。--resume 1 跳过已有 cut 文件的帧。
- 实现 render::Scene。用 try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())
  绘制，Beauty 与 Clay 就会共用主光线命中。景深用的镜头放在 RenderOptions 中。
- 若 QaReport::evaluate(name, frame, &pair).pass 为 false，则报错停止。
  向量使用 symplect3d::glam。
- 切换：TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }。区间不含终点。
- audio [--cache DIR] --out FILE.wav 用 audio::save_wav 写出 15 秒、
  48 kHz 立体声，取自与画面相同的模拟数据。
- 用 RAYON_NUM_THREADS=1 和全部线程渲染同一帧，PNG 必须一致（用 cmp 比较）。

== 渲染与输出 ==
在自己的 crate 中逐条运行。看过画面再继续。根据几帧 4K 估算全片时间和磁盘空间，
开始前先问我。若中断，再运行同一行即可。修改代码后要写入新文件夹，因为 --resume 1 会
保留旧帧。

cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 345 --end 346 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**为什么有效**　三种湿润程度不同的材质在窄带中相接，彼此衬托。公开的彩色画面是 F345。

[clear_water.rs](../../examples/clear_water.rs) · [lens_and_light.rs](../../examples/lens_and_light.rs)

**试一试**　让焦点从雪泥缓慢移到水面。

## 夕阳下的海浪

```text
用一个连续的长焦镜头拍摄《夕阳下的海浪》。
用 symplect3d 在独立的 Rust crate 中搭建场景。
参考 examples/open_sea.rs 和 examples/open_water.rs。
自行编写碎浪、泡沫和飞沫。
用 100 毫米焦距，在起伏的海浪上方 0.55 至 0.95 米处掠过。
太阳高度 7°，偏向一侧，让光路斜穿浪峰。
阳光照透薄薄的浪峰，由金色经铜色过渡到靛蓝，不出现绿色。
波谷保持冷峻的深蓝。从背后照亮飞沫。
根据每个像素内的坡度分布计算闪光，不要随机撒点。
按原尺寸检查明亮的浪峰。修正锯齿边缘、蜂窝状泡沫、青色条带和像贴纸的太阳。
确认海浪不会碰到镜头。
F150–254 在一帧内切换为哑光灰色 Clay，几何形状完全相同。
先用 640×360 预览，再按 3840×2160、30 fps 输出共 450 帧的视频，格式为 MP4。
附上关键帧配对的 Beauty 和 Clay PNG、运行命令、近似处理和未验证项。

== 编写引擎缺少的部分 ==
原片由专用渲染器制作。以下是其方法和起始数值。写在自己的 crate 中，
用注释标明所有近似，并根据画面调整。
- 无需模拟：让整个海面成为时间的纯函数，任何一帧都能单独绘制，不需要缓存。
- 海面：在 FFT 风浪（峰值周期 1.9 秒，水深 1.25 米）上叠加长波峰的涌浪：
  速度 3.08 米/秒，周期 2.0 秒，高 0.60 米。每道波峰有各自的大小、破碎线、
  剥落方向和峰顶位置，使 5.0 秒和 8.5 秒切换处出现好形状。沿波峰用二次样条连接。
- 波形：波浪变陡时，从圆润剖面（近似 sech²）过渡到尖峰。前坡从 1.20 缩至 0.62 米，
  后坡从 1.30 缩至 1.10 米，再让波峰前倾。使用参数曲面而非高度场，使唇部能悬挑。
  唇厚4.5 厘米，下垂后落入翻滚的泡沫。
- 绘制：把海面变为位移网格，越靠近镜头越细，每像素取 4 个深度样本。
  波峰边缘的样本按显示亮度加权平均，否则明亮边缘会呈阶梯状。
- 透过波峰的光：从水面朝太阳方向测量水厚，按每米 (9.4, 11.3, 15.6) 衰减，
  得到金色和铜色。透过的天空光按 (5.2, 2.7, 2.2) 衰减，并保持微弱，
  否则波峰会发绿。深水颜色为 (0.0085, 0.020, 0.037)。
- 闪光：把像素无法分辨的坡度方差并入 GGX 粗糙度。强度由两张像砖块一样错开、
  缓慢漂移的网格平滑混合而成，避免单个亮点突然亮灭。
- 泡沫与飞沫：两种尺度的蕾丝，气泡半径 0.9 至 6.8 毫米。每帧用轨迹解析式重新求出此前
  44 帧抛出的水滴：沿波峰每 45 毫米一个单元，每单元每帧 15 滴，最多 190,000 滴。
  曝光1/4000 秒。再加 8 层深度、最高 2.6 米的水雾，从背后照亮。
- 背景：太阳高 7.2°，偏离一侧 10.5°。放置雾中的四排山和 Perlin–Worley 噪声云。
- 原作的开销：专用渲染器在 8 核 Linux 机器上每个 4K 帧需 2.2 秒。

== 准备（macOS，zsh） ==
先检查 xcode-select -p、cargo --version（1.85 或更新）和 ffmpeg -version。
若缺少某项，把下面对应的一行给我看并等待，不要擅自安装。安装后按 Homebrew 安装程序最
后提示的步骤操作，并重新打开终端。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

然后在空文件夹中运行以下命令。第一条 cargo 命令应生成 beauty_0000.png 和
clay_0000.png，且 qa.json 中为 "pass": true。其余命令在引擎旁创建自己的 crate。
此后都在该 crate 中工作，不修改引擎。示例位于 ../symplect3d/examples。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../sunset-waves
cp Cargo.lock ../sunset-waves/
cargo add --manifest-path ../sunset-waves/Cargo.toml --path .
cd ../sunset-waves
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== 程序 ==
- render --start A --end B --width W --height H --samples S [--resume 1] --out DIR。
  不含 B。
- 每帧写出 beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json，最后建立 cut_NNNN.png，
  即指向切换版所用画面的硬链接。--resume 1 跳过已有 cut 文件的帧。
- 实现 render::Scene。用 try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())
  绘制，Beauty 与 Clay 就会共用主光线命中。景深用的镜头放在 RenderOptions 中。
- 若 QaReport::evaluate(name, frame, &pair).pass 为 false，则报错停止。
  向量使用 symplect3d::glam。
- 切换：TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }。区间不含终点。
- audio --out FILE.wav 用 audio::save_wav 写出 15 秒、48 kHz 立体声，
  取自与画面相同的时间函数。
- 用 RAYON_NUM_THREADS=1 和全部线程渲染同一帧，PNG 必须一致（用 cmp 比较）。

== 渲染与输出 ==
在自己的 crate 中逐条运行。看过画面再继续。根据几帧 4K 估算全片时间和磁盘空间，
开始前先问我。若中断，再运行同一行即可。修改代码后要写入新文件夹，因为 --resume 1 会
保留旧帧。

cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 386 --end 387 --width 3840 --height 2160 --samples 8 --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --out out/full
cargo run --release -- audio --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**为什么有效**　长焦让浪峰层层相叠，暖光与冷影的对比显出形状。曾试过运动模糊，因会削弱闪光而没有采用。

[open_sea.rs](../../examples/open_sea.rs) · [open_water.rs](../../examples/open_water.rs)

**试一试**　把太阳降到 3°，比较光线能照进浪峰多深。

## 电线杆与晚霞

```text
用一个连续的环绕镜头拍摄《电线杆与晚霞》。
用 symplect3d 在独立的 Rust crate 中搭建场景。
参考 examples/ground_cloud.rs 和 examples/twisted_rope.rs。
从约 8 米外、离地 3.7 米处仰望一根陈旧的日本混凝土电线杆。
30 秒内缓慢环绕 220°。不出现建筑和文字。
制作抱箍、螺栓、横担、带棱绝缘子、变压器和垂下的电缆。
每根电线的端点固定在金具上。吹动电线的阵风也用来驱动风声。
让体积云随风移动，并不断改变形状。
太阳高度 11.5°。一侧照成暖橙色，另一侧落入冷紫色阴影。
添加雨水痕迹、抱箍下的锈迹和沟槽里的污垢。
在连续帧中按原尺寸检查细电线。修正断线、悬空的部件、
云中的竖直光柱和变成剪影的电线杆。
F240–389 和 F630–749 在一帧内切换为哑光灰色 Clay，云也包括在内。
先用 640×360 预览，再按 3840×2160、30 fps 输出共 900 帧的视频，格式为 MP4。
附上关键帧配对的 Beauty 和 Clay PNG、运行命令、近似处理和未验证项。

== 编写引擎缺少的部分 ==
原片由专用渲染器制作。以下是其方法和起始数值。写在自己的 crate 中，
用注释标明所有近似，并根据画面调整。
- 无需模拟：云、电线、阵风和镜头都是时间的纯函数，任何一帧都能单独绘制，不需要缓存。
- 镜头：以 7.78 ± 0.44 米半径，从方位 −60° 绕到 +159°，叠加 1.7° 的正弦摆动。
  视点高 3.65 ± 0.45 米，垂直视角 45.8°。太阳高 11.5°，方位 −18°。
- 云的形状：与太阳方向对齐的 384×80×384 体素网格，单元 24 米。把椭球云团放在三个环上：
  2.2 公里处 15 个，3.1 公里处 24 个，4.2 公里处 31 个。每个有 6 个瓣，
  每瓣带 8 个小团，用平滑最大值连接。用 36 米和 130 米的旋度噪声扭曲。
  步进时再用振幅41、17、8 米的噪声侵蚀，噪声随风移动并缓慢变化。
- 云的光照：在网格中保存朝太阳方向的光学厚度。相函数为 0.81 的 Henyey–Greenstein g =
  0.69 加 0.19 的 g = −0.32。加入近似多重散射、粉末项和天空遮蔽。
  天空遮蔽要横向模糊 ±12 个体素，否则出现竖直光束。步长 6 至 13 米。
  Clay 使用首个命中面，法线 70% 取自 48 米宽的大形状，30% 取自细节。
- 电线：电杆间距 36 米。用三次牛顿迭代按垂度求悬链线：架空地线 0.53 米、
  高压线 0.65、低压线 0.89、电话线 1.24、接户线 1.59。以两端金具连线为轴摆动，
  角度滞后阵风 0.16 至 0.52 秒，再叠加在两端为零的驻波。固有频率依次为 0.56、
  0.46、0.42、0.32、0.62 Hz。每条线画 112 段；细于一个像素时加宽到一个像素，
  并降低覆盖率。
- 风：稳定风加九次高斯形阵风，中心在 −0.25、2.7、5.4、8.05、12.6、16.9、20.95、
  25.1、28.6 秒。电线、云和声音都读取它。
- 电杆与老化：所有配件都用几何体制作并放入 BVH：抱箍、螺栓、横担、带棱绝缘子，
  以及有24 片散热片和 16 颗盖螺栓的变压器。锈迹和雨痕从紧固件位置开始向下流。
  绝缘子沟槽中加污垢。在背光侧边缘加少量暖色环绕光，避免电杆变成平面剪影。
- 质量与开销：每像素 16 个样本。原作用专用渲染器在 8 核 Linux 机器上每个 4K 帧需 3.3
  至 4.8 秒。

== 准备（macOS，zsh） ==
先检查 xcode-select -p、cargo --version（1.85 或更新）和 ffmpeg -version。
若缺少某项，把下面对应的一行给我看并等待，不要擅自安装。安装后按 Homebrew 安装程序最
后提示的步骤操作，并重新打开终端。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

然后在空文件夹中运行以下命令。第一条 cargo 命令应生成 beauty_0000.png 和
clay_0000.png，且 qa.json 中为 "pass": true。其余命令在引擎旁创建自己的 crate。
此后都在该 crate 中工作，不修改引擎。示例位于 ../symplect3d/examples。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../pole-and-clouds
cp Cargo.lock ../pole-and-clouds/
cargo add --manifest-path ../pole-and-clouds/Cargo.toml --path .
cd ../pole-and-clouds
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== 程序 ==
- render --start A --end B --width W --height H --samples S [--resume 1] --out DIR。
  不含 B。
- 每帧写出 beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json，最后建立 cut_NNNN.png，
  即指向切换版所用画面的硬链接。--resume 1 跳过已有 cut 文件的帧。
- 实现 render::Scene。用 try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())
  绘制，Beauty 与 Clay 就会共用主光线命中。景深用的镜头放在 RenderOptions 中。
- 若 QaReport::evaluate(name, frame, &pair).pass 为 false，则报错停止。
  向量使用 symplect3d::glam。
- 切换：TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(240,
  390), (630, 750)] }。区间不含终点。
- audio --out FILE.wav 用 audio::save_wav 写出 30 秒、48 kHz 立体声，
  取自与画面相同的时间函数。
- 用 RAYON_NUM_THREADS=1 和全部线程渲染同一帧，PNG 必须一致（用 cmp 比较）。

== 渲染与输出 ==
在自己的 crate 中逐条运行。看过画面再继续。根据几帧 4K 估算全片时间和磁盘空间，
开始前先问我。若中断，再运行同一行即可。修改代码后要写入新文件夹，因为 --resume 1 会
保留旧帧。

cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 480 --end 481 --width 3840 --height 2160 --samples 16 --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 16 --resume 1 --out out/full
cargo run --release -- audio --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 8,13,21,25 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**为什么有效**　第一版是平淡的日光，材质像全新的，镜头也太快。所有者要求夕阳光、更多使用痕迹和一半的速度。公开的彩色画面是第二版的 F480。

[ground_cloud.rs](../../examples/ground_cloud.rs) · [twisted_rope.rs](../../examples/twisted_rope.rs)

**试一试**　保持环绕不变，比较太阳高度 5° 与 20°。
