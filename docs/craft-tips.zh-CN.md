[English](craft-tips.md) | [日本語](craft-tips.ja.md) | 简体中文 | [返回指南](guide.zh-CN.md#64-纹理与外部素材)

# 画面制作技巧：先形体，后表面

本页是使用 symplect3d 制作画面的实用建议，手工制作和使用编码智能体都适用。内容不依赖特定的编辑器或模型，文中提到的工具都不是必需的。

- [1. 先做形体](#1-先做形体)
- [2. 程序化表面](#2-程序化表面)
- [3. 图像生成纹理](#3-图像生成纹理)
- [4. 与编码智能体协作](#4-与编码智能体协作)
- [5. 查找外部素材](#5-查找外部素材)
- [6. 安全使用外部素材](#6-安全使用外部素材)
- [7. 物理计算前检查几何](#7-物理计算前检查几何)
- [8. 为已完成的影片后期添加音效](#8-为已完成的影片后期添加音效)
- [9. 已检查的范围](#9-已检查的范围)

## 1. 先做形体

支撑画面的是形体、颜色、着色和光照。纹理只是调味。如果在 Clay 中认不出主体，增加纹理也无法补救。

请按以下顺序进行，当前步骤成立后再进入下一步：

1. **形体。** 轮廓、比例、厚度、部件的衔接方式，以及物体如何落在地面上。
2. **光照。** 一个主光方向、来自天空的补光和接触阴影。
3. **单色。** 每个部件一种颜色。
4. **粗糙度。** 哪些部分无光泽，哪些部分被磨亮。
5. **时间痕迹。** 磨损、污垢和水。
6. **细节。** 颗粒和细小起伏，强度取刚好能看出的最低值。

以 1:1 打开 `clay_0000.png`，逐项确认：

- 仅凭轮廓能否认出主体？
- 边缘是否有倒角或厚度，还是像折纸？
- 各物体是否贴着地面，没有悬空或陷入？
- 形体是否有大、中、小三个层次？

QA 无法回答这些问题。`pass: true` 只表示两个通道共享几何且 Clay 为灰色，并不能说明形体好坏。

**后续步骤的检验方法：** 只修改表面时，Clay PNG 不应有任何一个字节的变化。开始前保存副本，完成后用 `cmp` 比较。

## 2. 程序化表面

请优先尝试程序化表面。它由代码计算得到，可逐位复现，可作为差异进行评审，也不需要他人的图像。

- **在物体空间中对噪声进行三维求值。** 在命中位置调用 `math::fbm3`，无需 UV，也没有接缝。对于运动物体，应先将命中位置变换回物体坐标系，否则图案会在表面上滑动。
- **以米为单位。** 频率 18 表示图案宽约几厘米，同样的代码也适用于下一个场景。
- **按成因分开遮罩。** 颜色、粗糙度、凹凸、磨损和湿润应能分别调整和单独查看。用一个噪声值驱动全部属性，看起来只像噪声，而不像经历过时间。
- **按发生顺序叠加时间。** 使用会磨掉油漆，灰尘落在其上，水最后到达。磨损集中在经常接触处，灰尘集中在朝上的面，湿润集中在低处和凹陷处。

```rust
use symplect3d::glam::Vec3;
use symplect3d::material::Material;
use symplect3d::math::{fbm3, lerp, smoothstep};

/// 放置在室外的涂漆金属。`p`（米）和 `n` 位于物体空间，Y 轴向上。
fn aged_paint(p: Vec3, n: Vec3) -> Material {
    let wear = smoothstep(0.62, 0.70, fbm3(p * 18.0, 4));
    let dust = smoothstep(0.3, 0.9, n.y) * fbm3(p * 5.0, 3);
    let wet = smoothstep(0.12, 0.02, p.y + (fbm3(p * 7.0, 3) - 0.5) * 0.08);

    let paint = Vec3::new(0.35, 0.09, 0.06);
    let primer = Vec3::new(0.42, 0.40, 0.37);
    let mut m = Material::matte(paint.lerp(primer, wear), lerp(0.45, 0.75, wear));
    m.albedo = m.albedo.lerp(Vec3::new(0.30, 0.27, 0.22), 0.5 * dust);
    m.roughness = lerp(m.roughness, 0.9, dust);
    m.albedo *= lerp(1.0, 0.55, wet);
    m.roughness = lerp(m.roughness, 0.15, wet);
    m
}

/// 因细小起伏而倾斜的法线。仅用于 Beauty。
fn bumped(p: Vec3, n: Vec3, per_meter: f32, strength: f32) -> Vec3 {
    let height = |q: Vec3| fbm3(q * per_meter, 3);
    let e = 0.25 / per_meter;
    let slope = Vec3::new(
        height(p + Vec3::X * e) - height(p - Vec3::X * e),
        height(p + Vec3::Y * e) - height(p - Vec3::Y * e),
        height(p + Vec3::Z * e) - height(p - Vec3::Z * e),
    );
    (n - (slope - n * slope.dot(n)) * strength).normalize_or(n)
}
```

在 `shade_beauty` 中调用 `aged_paint` 和 `bumped`，`shade_clay` 仍使用 `hit.normal`，这样 Clay 呈现的就是真实形体。需要在 Clay 中出现或需要投射阴影的起伏，应写入几何：在 `trace_primary` 中对 SDF 做位移（并扩大其包围范围），或移动网格顶点。

远离相机的细节在运动中会闪烁。请按 `hit.t` 减弱强度，并检查相邻的 6–8 帧，而不是单张静帧。

## 3. 图像生成纹理

**引擎支持范围。** symplect3d 不加载照片或图像纹理，只通过 `envmap::EnvMap` 读取 HDRI 环境光（Radiance `.hdr` 和部分 OpenEXR）。若要把图像用作纹理，需要在您自己的 crate 中解码，并在 `shade_beauty` 中采样。本仓库没有这样的示例，因此请将此方式视为实验性方案。

**请求去除光影的反照率图。** 图像应只包含材质本身的颜色。画进图像里的阴影和高光会与场景光照冲突。可以从以下提示词开始：

```text
Top-down orthographic photo of <material>, filling the frame.
Flat, even, shadowless lighting. No highlights, no reflections, no vignette.
Uniform scale, no focal subject, no text, no logo, no border.
Tileable on all four edges. The square covers about <size> meters.
```

提示词只是请求，并不能保证结果。每张结果都要检查：

- 按 3×3 平铺，查看有无接缝，以及像地标一样重复出现的污渍或石块。
- 查看有无从一侧到另一侧的亮度渐变，以及带阴影的缝隙。
- 避免纯黑和纯白，否则光照没有发挥余地。

**只转换颜色，不转换数据。** symplect3d 在线性 RGB 中着色。请使用 `math::portable::powf` 将反照率从 sRGB 解码为线性值。粗糙度、凹凸、磨损和湿润遮罩按原始数值读取，不做转换。这些遮罩应单独制作或编辑，不要全部从颜色图推导。

**三平面映射**可将平铺图像贴到没有 UV 的形体上：

```rust
use symplect3d::glam::Vec3;

/// `sample(u, v)` 以线性 RGB 读取平铺图像，`u` 和 `v` 以 1 为周期循环。
fn triplanar(p: Vec3, n: Vec3, tiles_per_meter: f32, sample: impl Fn(f32, f32) -> Vec3) -> Vec3 {
    let a = n.abs();
    let w = a * a * a * a;
    let w = w / (w.x + w.y + w.z).max(1e-6);
    let q = p * tiles_per_meter;
    sample(q.z, q.y) * w.x + sample(q.x, q.z) * w.y + sample(q.x, q.y) * w.z
}
```

相对的两个面上图像呈镜像。对混凝土或泥土没有问题，但不适用于文字。木纹需要沿部件走向的 UV。

**图像应放在本仓库之外。** 仓库的源码检查会拒绝未登记的图像文件。请为每张图像记录工具、模型、日期、完整提示词和所做修改，并查阅服务的现行条款确认输出的使用方式。不要请求生成品牌、真实人物或他人拥有权利的角色。

## 4. 与编码智能体协作

各类智能体的工作循环相同：

1. 渲染 Clay，在处理表面之前确认形体。
2. 要求提供简短的材质说明：由什么制成、有多旧、手、风和水能到达哪里。
3. 先用程序化方式实现。在相同帧和随机种子下，每次只改一个遮罩。
4. 如果图像有帮助，则生成图像，完成上述检查，并与记录一起保存。
5. 比较修改前后的 Beauty，确认 Clay 未变化；只有差别肉眼可见时才保留修改。
6. 分别报告哪些经过测量、哪些只是目视检查、哪些没有尝试。

有些智能体可以自行生成图像。以下示例依据各厂商截至 2026-12-30 的说明：

| 示例 | 图像生成 | 来源 |
| --- | --- | --- |
| Google Antigravity | 智能体内置，使用 Nano Banana Pro（无法使用的用户则使用初代 Nano Banana） | [Antigravity 博客](https://antigravity.google/blog/nano-banana-pro) |
| OpenAI Codex CLI | 内置，可在交互会话中或通过 `$imagegen` 技能使用 `gpt-image-2` | [Codex 文档](https://learn.chatgpt.com/codex/image-generation) |

产品更新很快，请以当前页面为准。没有图像生成功能的智能体同样可以完成第 1 节和第 2 节的全部工作。

将参考图与提示词一起交给智能体的步骤，见
[图像生成与编码智能体结合的技巧](../prompts/ai-image-prompt-workflow.zh-CN.md)。
[两部 v0.5.0 ASMR 影片](../prompts/v050-snow-crab-asmr-tips.zh-CN.md)页面记录了制作过程。
其中的起始提示词模板是根据制作记录整理的，从未原样交给智能体完整运行过。

## 5. 查找外部素材

首先判断是否确实需要。墙壁、管道或鹅卵石用 SDF 制作往往更快。对于从未建过模的主体，好的基础网格可以帮助您掌握比例。

搜索前，请写下一个可核对的实际尺寸（自行车车轮直径约 0.7 m）、正面、侧面和顶面的参考图，以及哪些部件会运动。用英文搜索，在主体名称后加上 `base mesh`、`scan` 或 `low poly`。筛选出几个候选，并在下载**之前**阅读各自的许可证。

本页所说的“公有领域贡献声明”，是指[指南第 6.4 节](guide.zh-CN.md#64-纹理与外部素材)写明名称的权利放弃声明。本仓库的源码检查规定该简称只能出现在 README 和指南中。

以下许可信息于 2026-12-30 查阅。请在下载当天重新确认。

| 来源 | 适用内容 | 许可证 | 注意事项 |
| --- | --- | --- | --- |
| [Blender 演示文件](https://www.blender.org/download/demo-files/)（Blender Studio 基础网格） | 拓扑整洁的人体、头部、手和脚 | 各条目分别注明。Human Base Meshes 资源包标注为公有领域贡献声明 | 其他条目条件不同。另见第 6 节关于绑定的说明 |
| [Poly Haven](https://polyhaven.com/license) | HDRI、材质、模型 | 所有素材均采用公有领域贡献声明 | 网站文字和标志不属于素材 |
| [ambientCG](https://docs.ambientcg.com/license) | 带独立贴图的表面材质、HDRI | 所有素材均采用公有领域贡献声明 | 文件较大，请按需选择分辨率 |
| [Kenney](https://kenney.nl/support) | 简洁的游戏风格道具和套件 | 素材页面上的游戏素材采用公有领域贡献声明 | 尺度经过风格化，请核对尺寸 |
| [Quaternius](https://quaternius.com/faq.html) | 低多边形角色、动物、自然物 | **按套件区分：** 公有领域贡献声明，或 [Quaternius Asset License](https://quaternius.com/license.html)（禁止单独再分发素材） | 阅读套件页面和下载包中的 `.txt` 文件 |
| [Sketchfab](https://sketchfab.com/) | 几乎任何主体，包括扫描模型 | **按模型区分**，从非常宽松到仅限非商业、禁止演绎或仅限编辑用途 | 设置许可证筛选后，仍需阅读模型页面上的许可证说明 |

搜索筛选有助于寻找候选，但不能证明上传者拥有该作品的权利。

## 6. 安全使用外部素材

**实际会遇到的陷阱：**

- **混合许可的打包内容。** 一个压缩包中可能含有不同许可证的部分，例如以公有领域方式提供的下载内容里带有 CC BY 的绑定。Human Base Meshes 资源包 v1.4.1 的 `.blend` 文件将所提供的素材置于公有领域贡献声明之下，而同一文件中的另一段文本标明“Rain Rig”采用 CC BY 4.0。请阅读所有许可证文件、readme 和内嵌文本。
- **没有实际授权。** 没有 `LICENSE` 文件的仓库、标为“Pending”的许可证，或只写着“free to use”的说明，都无法表明您可以再分发或修改。请放弃使用，或向作者索取书面许可。
- **转载上传。** 纹理或预览图上带有图库水印、工作室名称与上传者不符，或是知名游戏角色，都说明上传者可能无权授予任何许可。
- **其他权利。** 公有领域贡献声明并不处理商标、产品设计或真实人物的肖像。
- **整个网站未必只有一种许可证。** 每个素材都要逐次确认。

**素材应与引擎代码分开。** 将素材放在克隆目录之外的文件夹中，不要提交到仓库。为每个素材保留一份 `credits.txt`：

```text
asset:        <发布时使用的名称>
page_url:     <下载所在页面>
file_url:     <文件直接链接>
creator:      <页面标明的作者>
license:      <作者标明的许可证名称>
license_url:  <该许可证正文>
sha256:       <下载原始文件的哈希值>
retrieved:    <YYYY-MM-DD>
also_inside:  <压缩包中发现的其他许可证，没有则写 "none found">
changes:      <缩放、坐标轴、删除的部分和修改内容>
```

使用 `shasum -a 256 <file>`（Linux：`sha256sum <file>`）获取哈希值。页面内容可能变化，请同时保存许可声明的副本。

请将下载内容视为不可信。解压到新建的空文件夹。打开 `.blend` 文件时，请保持脚本自动执行处于关闭状态。即使许可证未要求署名，也请在作品中注明作者，这是本项目的做法。

## 7. 物理计算前检查几何

symplect3d 不提供 glTF、OBJ、USD 或 `.blend` 读取器，由您的代码将顶点和三角形数组传给 `mesh::TriangleMesh`。请在模拟之前检查，进入模拟后错误更难追查。

- **单位。** 长度以米为单位。高度为 170 个单位的角色很可能是以厘米建模的。
- **坐标轴。** 内置光照以 Y 轴向上。Z 轴向上的文件使用 `(x, z, -y)` 转换。部分导出工具已做转换，请勿重复转换。
- **法线与顶点顺序。** 经过镜像或负缩放的部件会里外翻转。面朝外的封闭实体，其 `signed_volume` 为正。
- **零面积三角形。** `TriangleMesh::new` 会拒绝整个网格。请在建模工具中删除它们，然后再次确认没有出现孔洞。

```rust
use std::io;
use std::ops::RangeInclusive;
use symplect3d::glam::Vec3;
use symplect3d::mesh::TriangleMesh;

/// 检查封闭实体。坐标以米为单位，Y 轴向上。
fn check_solid(
    positions: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    height_m: RangeInclusive<f32>,
) -> io::Result<TriangleMesh> {
    // 拒绝越界索引、非有限坐标和没有面积的三角形。
    let mesh = TriangleMesh::new(positions, triangles, 1)?;
    let (low, high) = mesh
        .positions()
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), p| {
            (low.min(p.y), high.max(p.y))
        });
    if !height_m.contains(&(high - low)) {
        return Err(io::Error::other("unexpected height: check units and up axis"));
    }
    mesh.check_closed()?;
    if mesh.signed_volume() <= 0.0 {
        return Err(io::Error::other("the triangles face inward"));
    }
    Ok(mesh)
}
```

布料等开放曲面并不封闭，应跳过最后两项检查。这些检查无法发现自相交，请从多个方向查看 Clay。布料求解器另有自身的限制，详见[指南](guide.zh-CN.md#5-架构与核心不变量ai-智能体契约)。

## 8. 为已完成的影片后期添加音效

无声完成的影片也可以在不重新渲染的情况下添加声音。需要的是影片本身，以及生成它时的运动记录。如果要在模拟运行时放置声音，请参阅指南中的[水流、运动与声音的耦合](guide.zh-CN.md#水流运动与声音的耦合)。

音效功能（`audio::synthesize_sfx`、`audio::SoundTimeline` 和 `sfx` 命令）将随 v0.6.0 提供。截至 2027-01-01，v0.6.0 尚未发布，请构建 `main` 使用。所有声音均由模型合成，没有使用录音。

1. **将事件提取为 CSV。** 从模拟或渲染的记录中逐行写出时刻、速度、位置和大小。接触取接触发生的时刻；持续的运动取速度的峰值及其前后的波谷。如果没有记录，请先重新生成记录，不要凭目测对齐。相机的运动不算事件：只有画面中相互接触的物体才发出声音。
2. **为每个事件确定种类、强度、大小和种子。** 种类取决于什么与什么接触，强度取自与全片最剧烈事件的比值，大小取自物体的尺寸。每个事件使用不同的种子。请先用 `sfx inspect <id>` 确认用途和设置范围。
3. **将声音的峰值对准运动的峰值。** 撞击声的第一个采样就是事件本身。布料摩擦声等持续的声音在中途最强，如果把开头放在运动的峰值上，听起来就会滞后。
4. **分层混音。** 将主角、配角和背景分别写成 WAV，确定每一层的音量后再叠加。这样可以立即看出问题来自哪一层。
5. **测量响度和真峰值。** 各层平衡后，只对整体施加一个增益。`save_wav_at_loudness` 会调整到目标响度；如果真峰值会超过上限，则相应降低音量。它不做压缩。
6. **合并时复制视频流。** 不要重新编码视频。
7. **检查合并后的文件。** 确认视频哈希与原片一致、声音没有滞后，并且编码后的峰值仍在上限以内。
8. **由人试听后决定。** 测量只能说明时刻、音量和有无缺陷，无法说明声音是否悦耳、是否符合材质。

下面的函数在布料运动的每个峰值处放置一个摩擦声，并写出 -21 LUFS 的 WAV。

```rust
use std::io;
use symplect3d::audio::{
    save_wav_at_loudness, Listener, LoudnessMeasure, LoudnessTarget, Sfx, SfxParams, Sound,
    SoundEvent, SoundTimeline,
};

/// 布料的一次运动：峰值时刻（秒）、前后波谷的间隔（秒）、峰值速度（m/s）。
struct Stroke {
    peak: f64,
    valley_to_valley: f32,
    speed: f32,
}

/// `fastest` 是全片最快的峰值速度。
fn dub(strokes: &[Stroke], fastest: f32, seconds: f32, out: &str) -> io::Result<()> {
    let mut timeline = SoundTimeline::new(seconds);
    for (i, s) in strokes.iter().enumerate() {
        let ratio = s.speed / fastest;
        let length = (s.valley_to_valley * (2.0 - 0.6 * ratio)).clamp(0.14, 0.9);
        let sfx = Sfx::ClothRustle {
            seconds: length,
            speed: (2.6 * s.speed).clamp(0.3, 2.0),
        };
        let params = SfxParams {
            strength: 0.35 + 0.65 * ratio,
            size: 1.0,
            seed: i as u32,
        };
        // 布料摩擦声在其长度的 35%～50% 处滑动最快。将 42% 处对准运动的峰值。
        let start = s.peak - 0.42 * f64::from(length);
        let gain = 20.0 * ratio.powf(1.6).log10();
        timeline
            .events
            .push(SoundEvent::new(start, Sound::Effect(sfx, params)).with_gain(gain));
    }
    let mix = timeline.mix(|_| Listener::default())?;
    let target = LoudnessTarget {
        measure: LoudnessMeasure::Integrated,
        lufs: -21.0,
        max_true_peak_dbtp: -3.0,
    };
    save_wav_at_loudness(&mix.samples, target, out)?;
    Ok(())
}
```

合并和检查可以用 FFmpeg 完成。如果两个 `streamhash` 相同，视频就没有改变任何一位。

```bash
ffmpeg -i film.mp4 -i mix.wav -map 0:v:0 -map 1:a:0 -c:v copy -c:a aac -b:a 320k -movflags +faststart dubbed.mp4
ffmpeg -v error -i film.mp4 -map 0:v -c copy -f streamhash -
ffmpeg -v error -i dubbed.mp4 -map 0:v -c copy -f streamhash -
ffmpeg -hide_banner -nostats -i dubbed.mp4 -map 0:a -af ebur128=peak=true -f null -
```

**同步要用同类的量来比较。** 将布料速度和声音包络等随时间变化的曲线放在一起，测量峰值位置的偏差，以及整个区间互相关的滞后。如果比较的是不同的量，例如声音的起始和速度的峰值，就可能把同步的声音判为滞后，或者相反。如果同时按 [`examples/falling_stones.rs`](../examples/falling_stones.rs) 的格式将事件写成 JSON，就可以用 `scripts/sound_sheet.py` 把时刻叠加在波形上绘制出来。

添加水声和布料摩擦声的实例、设定值、失败与修正方法，以及空间音频版的导出，见[着装柔体技巧](../prompts/dressed-softbody-tips.zh-CN.md)的技巧 5。

## 9. 已检查的范围

2026-12-30 针对 symplect3d 0.4.0 的检查情况：

| 项目 | 状态 |
| --- | --- |
| 上述 Rust 代码 | 在独立 crate 中编译并运行 |
| 仅修改 Beauty 侧表面（包括凹凸）时 Clay 保持不变 | 在小型测试场景中确认 |
| `check_solid` 拒绝零面积三角形、朝内的面和开放网格 | 用测试立方体确认 |
| 上述智能体的图像生成功能 | 依据厂商页面，**未实际试用** |
| 在 symplect3d 画面中使用图像生成纹理（包括接缝和去光影） | **实验性，未尝试** |
| 所列网站的许可声明 | 依据网站页面或其搜索摘要；编写本页时未下载任何素材 |

第 8 节于 2027-01-01 针对 `main` 的提交 `b0fdd8b` 进行了检查：

| 项目 | 状态 |
| --- | --- |
| `dub` 函数 | 在独立 crate 中编译并运行；写出的 WAV 为 -21.0 LUFS |
| FFmpeg 命令 | 用 34 秒的影片运行；视频哈希不变，声音没有延迟 |
| 成品声音的听感 | **尚未经人耳评判**，仅做了测量 |
