# Setup and rendering on macOS

English | [日本語](setup-macos.ja.md) | [简体中文](setup-macos.zh-CN.md) | [All prompts](README.md)

From an empty Mac to a finished MP4, with a small scene to try. The recipes for the [owner's works](owner-works/README.md) and the [rocky shore](templates/rocky-shore.md) and [sandy beach](templates/sandy-beach.md) templates use the same steps and already contain the commands, so you do not need this page to use them.

**What was checked.** The build, renders, sound, MP4 and checks below were run on Linux with Rust 1.85.1, FFmpeg 7.1 and Python 3.13. The installation steps and the commands that exist only on macOS (`open`, `caffeinate`, `pbpaste`) were not run on a Mac for this page.

## 1. Install the tools

You need Apple's command line tools (they include Git), [Homebrew](https://brew.sh), FFmpeg and Rust 1.85 or newer. Run the lines one at a time in Terminal. The first opens a window; wait until it has finished. Skip what you already have.

```bash
xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Homebrew prints “Next steps” at the end. Follow them, then open a new Terminal window and check:

```bash
xcode-select -p
git --version
cargo --version
ffmpeg -version
```

An older Rust that came from rustup is updated with `rustup update stable`.

## 2. Build the engine and test it

Go to the folder where you keep projects. Avoid folders that iCloud synchronizes, because the renders are large.

```bash
git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo build --release --locked
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
open ./out/reference/beauty_0000.png ./out/reference/clay_0000.png
```

The last `cargo` command writes `beauty_0000.png`, `clay_0000.png` and `qa.json` with `"pass": true` to `out/reference`.

These pages use the release v0.3.0, which contains every function and command they name.

## 3. Create your own scene crate

Still in the `symplect3d` folder:

```bash
cargo new ../my-scene
cp Cargo.lock ../my-scene/
cargo add --manifest-path ../my-scene/Cargo.toml --path .
cd ../my-scene
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore
```

`my-scene` now lies next to `symplect3d`, and you are inside it. Copying `Cargo.lock` keeps the versions of the dependencies that the engine was tested with. Copy the code of the [starter scene](starter-scene.md) with the button at its corner and save it:

```bash
pbpaste > src/main.rs
```

An agent writes this file for you when you give it one of the prompts.

## 4. Preview and one 4K frame

```bash
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 150 --end 151 --width 3840 --height 2160 --samples 8 --out out/still
```

`--end` is not included, so this draws F000–449 and then F150 alone. Every frame gives four files: `beauty_NNNN.png`, `clay_NNNN.png`, `qa_NNNN.json`, and `cut_NNNN.png`, which is a hard link to the pass shown in the cut version and takes no extra space. The starter switches to Clay at F150–254. The program stops if a frame fails its check.

## 5. Full render

Multiply the time of the 4K frame and the size of its two PNG files by the number of frames, and compare the size with the free space that `df -h .` shows.

```bash
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --out out/full
```

`caffeinate -i` keeps the Mac from sleeping while the command runs. Leave a notebook open and plugged in. If the render stops, run the same line again: finished frames are skipped. After changing the code, use a new output folder, because `--resume 1` would keep the old frames. To keep the Mac usable, put for example `RAYON_NUM_THREADS=6` in front. `sysctl -n hw.logicalcpu` shows how many threads there are.

## 6. Sound and MP4

```bash
cargo run --release -- audio --out out/sound.wav
```

This makes two films, `out/cut.mp4` with the cuts and `out/beauty.mp4` with Beauty only:

```bash
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
```

`-force_key_frames` puts key frames at the cuts, here 5 and 8.5 seconds. `-tag:v hvc1` lets QuickTime Player open the file. `-n` never overwrites an existing film.

## 7. Check the result

```bash
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
ffmpeg -hide_banner -nostats -i out/sound.wav -af ebur128=peak=true:framelog=quiet -f null -
RAYON_NUM_THREADS=1 cargo run --release -- render --start 200 --end 201 --width 640 --height 360 --samples 2 --out out/one-thread
cmp out/preview/beauty_0200.png out/one-thread/beauty_0200.png && echo same
open out/cut.mp4
```

Expect 450 frames, and `same` from `cmp`. The second line shows the loudness and the peak.

For the optional OpenCV check, use a separate Python environment. These versions of the packages need macOS 15 or newer.

```bash
brew install python@3.13
"$(brew --prefix)/bin/python3.13" -m venv ../qa-env
../qa-env/bin/python -m pip install opencv-python-headless==5.1.0.95 numpy==2.2.6
../qa-env/bin/python ../symplect3d/scripts/qa_diagnostics.py --beauty out/still/beauty_0150.png --clay out/still/clay_0150.png --qa-json out/still/qa_0150.json --diag-out out/diag
```

It prints a report with `"pass": true` and writes three pictures to `out/diag`.

## 8. Give a prompt to your agent

Open the agent in an empty folder and paste one whole block from the [owner's works](owner-works/README.md), or everything below the line of a template. The agent repeats the setup by itself, in its own crate. Look at the preview and the 4K still before you let it start the full render.

## If something fails

| Message | What to do |
|---|---|
| `cargo: command not found` | Open a new Terminal window, or run `. "$HOME/.cargo/env"` |
| `brew: command not found` | Run `eval "$(/opt/homebrew/bin/brew shellenv)"` on Apple silicon, or the same with `/usr/local/bin/brew` on Intel |
| `linker 'cc' not found` or `invalid active developer path` | Run `xcode-select --install` again |
| `Unknown encoder 'libx265'` | Another FFmpeg comes first. `which -a ffmpeg` shows it. Use the one from Homebrew |
| `zsh: command not found: #` | A comment was pasted with the command. Leave out everything from `#` on |
