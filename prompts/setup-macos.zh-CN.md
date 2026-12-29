# macOS 准备与输出

[English](setup-macos.md) | [日本語](setup-macos.ja.md) | 简体中文 | [全部提示词](README.zh-CN.md)

从一台空白的 Mac 到完成 MP4，并附一个可先试用的小场景。[所有者作品](owner-works/README.zh-CN.md)的提示词，以及[礁石海岸](templates/rocky-shore.md)和[沙滩](templates/sandy-beach.md)模板（英文）使用相同步骤，所需命令已写在其中，不看本页也能使用。

**验证范围**　以下构建、渲染、声音、MP4 和检查均在 Linux 上用 Rust 1.85.1、FFmpeg 7.1、Python 3.13 运行过。安装步骤和仅 macOS 才有的命令（`open`、`caffeinate`、`pbpaste`）没有为本页在 Mac 上运行。

## 1. 安装工具

需要 Apple 命令行工具（含 Git）、[Homebrew](https://brew.sh)、FFmpeg 和 Rust 1.85 或更新版本。在终端中逐行运行。第一行会打开窗口，请等它完成。已有的可跳过。

```bash
xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Homebrew 最后会显示 “Next steps”。照做之后重新打开终端并检查：

```bash
xcode-select -p
git --version
cargo --version
ffmpeg -version
```

由 rustup 安装的旧版 Rust 可用 `rustup update stable` 更新。

## 2. 构建并测试引擎

进入存放项目的文件夹。渲染结果很大，请避开 iCloud 同步的文件夹。

```bash
git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo build --release --locked
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
open ./out/reference/beauty_0000.png ./out/reference/clay_0000.png
```

最后一条 `cargo` 命令会在 `out/reference` 中写出 `beauty_0000.png`、`clay_0000.png`，以及含有 `"pass": true` 的 `qa.json`。

这里使用发行版 v0.3.0，这些页面提到的函数和命令在该版本中都有。

## 3. 创建自己的场景 crate

仍在 `symplect3d` 文件夹中：

```bash
cargo new ../my-scene
cp Cargo.lock ../my-scene/
cargo add --manifest-path ../my-scene/Cargo.toml --path .
cd ../my-scene
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore
```

`my-scene` 位于 `symplect3d` 旁边，现在已进入其中。复制 `Cargo.lock` 是为了使用引擎测试时的依赖版本。用右上角的按钮复制[入门场景](starter-scene.md)的代码并保存：

```bash
pbpaste > src/main.rs
```

把提示词交给编程助手时，由助手编写这个文件。

## 4. 预览和一张 4K 画面

```bash
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 150 --end 151 --width 3840 --height 2160 --samples 8 --out out/still
```

不含 `--end` 的编号，因此先渲染 F000–449，再单独渲染 F150。每帧产生四个文件：`beauty_NNNN.png`、`clay_NNNN.png`、`qa_NNNN.json` 和 `cut_NNNN.png`。`cut_` 是指向切换版所用画面的硬链接，不额外占用空间。入门场景在 F150–254 切换为 Clay。若某帧未通过检查，程序就会停止。

## 5. 正式渲染

用一张 4K 画面的耗时和两张 PNG 的大小乘以帧数，并与 `df -h .` 显示的剩余空间比较。

```bash
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --out out/full
```

`caffeinate -i` 防止 Mac 在命令运行期间休眠。笔记本电脑请保持打开并接通电源。若中断，再运行同一行即可，已完成的帧会跳过。修改代码后请换新的输出文件夹，因为 `--resume 1` 会保留旧帧。若想在渲染时继续使用 Mac，可在开头加上 `RAYON_NUM_THREADS=6` 之类的设置。`sysctl -n hw.logicalcpu` 显示线程总数。

## 6. 声音与 MP4

```bash
cargo run --release -- audio --out out/sound.wav
```

以下命令生成两部影片：带切换的 `out/cut.mp4` 和只有 Beauty 的 `out/beauty.mp4`。

```bash
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
```

`-force_key_frames` 在切换处（这里是 5 秒和 8.5 秒）放置关键帧。`-tag:v hvc1` 让 QuickTime Player 能打开文件。`-n` 不会覆盖已有影片。

## 7. 检查结果

```bash
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
ffmpeg -hide_banner -nostats -i out/sound.wav -af ebur128=peak=true:framelog=quiet -f null -
RAYON_NUM_THREADS=1 cargo run --release -- render --start 200 --end 201 --width 640 --height 360 --samples 2 --out out/one-thread
cmp out/preview/beauty_0200.png out/one-thread/beauty_0200.png && echo same
open out/cut.mp4
```

应显示 450 帧，`cmp` 一行应显示 `same`。第二行给出响度和峰值。

OpenCV 检查为可选项，请使用独立的 Python 环境。这些版本的软件包需要 macOS 15 或更新版本。

```bash
brew install python@3.13
"$(brew --prefix)/bin/python3.13" -m venv ../qa-env
../qa-env/bin/python -m pip install opencv-python-headless==5.1.0.95 numpy==2.2.6
../qa-env/bin/python ../symplect3d/scripts/qa_diagnostics.py --beauty out/still/beauty_0150.png --clay out/still/clay_0150.png --qa-json out/still/qa_0150.json --diag-out out/diag
```

它会显示含有 `"pass": true` 的报告，并在 `out/diag` 中写出三张图片。

## 8. 把提示词交给编程助手

在空文件夹中打开编程助手，粘贴[所有者作品](owner-works/README.zh-CN.md)中的一整段，或模板分隔线以下的全部内容。助手会在自己的 crate 中完成准备。允许它开始正式渲染之前，请先查看预览和 4K 静帧。

## 出现问题时

| 提示 | 处理方法 |
|---|---|
| `cargo: command not found` | 重新打开终端，或运行 `. "$HOME/.cargo/env"` |
| `brew: command not found` | Apple 芯片运行 `eval "$(/opt/homebrew/bin/brew shellenv)"`，Intel 改用 `/usr/local/bin/brew` |
| `linker 'cc' not found`、`invalid active developer path` | 再次运行 `xcode-select --install` |
| `Unknown encoder 'libx265'` | 先找到了另一个 FFmpeg。用 `which -a ffmpeg` 查看，并使用 Homebrew 的版本 |
| `zsh: command not found: #` | 连注释一起粘贴了。去掉 `#` 及其后的内容 |
