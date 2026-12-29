# macOS の準備と書き出し

[English](setup-macos.md) | 日本語 | [简体中文](setup-macos.zh-CN.md) | [依頼文の一覧](README.ja.md)

何も入っていない Mac から MP4 の完成までを、小さなシーンで試せる手順です。[オーナーの作品](owner-works/README.ja.md)のレシピと、[磯](templates/rocky-shore.ja.md)と[砂浜](templates/sandy-beach.ja.md)の雛形も同じ手順で、必要なコマンドは枠の中に入っています。このページを読まなくても使えます。

**確認した範囲**　以下のビルド、描画、音、MP4、検査は、Linux の Rust 1.85.1、FFmpeg 7.1、Python 3.13 で実行しました。インストールの手順と、macOS にしかないコマンド（`open`、`caffeinate`、`pbpaste`）は、このページのために Mac で実行してはいません。

## 1. 道具を入れる

Apple のコマンドラインツール（Git を含みます）、[Homebrew](https://brew.sh)、FFmpeg、Rust 1.85 以上を使います。ターミナルで1行ずつ実行してください。最初の行ではウインドウが開くので、終わるまで待ちます。すでにあるものは飛ばします。

```bash
xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Homebrew は最後に「Next steps」を表示します。その手順を行い、ターミナルを開き直して確かめます。

```bash
xcode-select -p
git --version
cargo --version
ffmpeg -version
```

rustup で入れた古い Rust は、`rustup update stable` で新しくなります。

## 2. エンジンをビルドして試す

プロジェクトを置くフォルダへ移動します。描画結果は大きいので、iCloud が同期するフォルダは避けてください。

```bash
git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo build --release --locked
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
open ./out/reference/beauty_0000.png ./out/reference/clay_0000.png
```

最後の `cargo` コマンドで、`out/reference` に `beauty_0000.png`、`clay_0000.png`、`"pass": true` を含む `qa.json` ができます。

ここではリリース版の v0.3.0 を使います。これらのページに出てくる関数とコマンドは、すべてこの版にあります。

## 3. 自分のシーンのクレートを作る

`symplect3d` フォルダの中で続けます。

```bash
cargo new ../my-scene
cp Cargo.lock ../my-scene/
cargo add --manifest-path ../my-scene/Cargo.toml --path .
cd ../my-scene
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore
```

`symplect3d` の隣に `my-scene` ができ、その中に移りました。`Cargo.lock` を写すのは、依存パッケージをエンジンの検査時と同じ版にそろえるためです。[雛形のシーン](starter-scene.md)のコードを、右上のボタンでコピーして保存します。

```bash
pbpaste > src/main.rs
```

依頼文をエージェントに渡す場合は、このファイルをエージェントが書きます。

## 4. プレビューと 4K の1枚

```bash
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 150 --end 151 --width 3840 --height 2160 --samples 8 --out out/still
```

`--end` の番号は含みません。F000–449 と、F150 の1枚を描きます。1フレームごとに4つのファイルができます。`beauty_NNNN.png`、`clay_NNNN.png`、`qa_NNNN.json`、`cut_NNNN.png` です。`cut_` は、切り替え版で映す方へのハードリンクで、容量は増えません。雛形は F150–254 で Clay に切り替わります。検査に通らないフレームがあると、そこで止まります。

## 5. 本番の描画

4K の1枚にかかった時間と、PNG 2枚の大きさに、フレーム数を掛けます。大きさは、`df -h .` で分かる空き容量と比べてください。

```bash
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --out out/full
```

`caffeinate -i` は、コマンドの実行中に Mac がスリープするのを防ぎます。ノート型は開いたまま、電源につないでください。途中で止まったら、同じ行をもう一度実行します。終わったフレームは飛ばします。コードを変えた後は、出力先を新しいフォルダにしてください。`--resume 1` は古いフレームを残すためです。描画中も Mac を使いたいときは、先頭に `RAYON_NUM_THREADS=6` のように付けます。スレッドの総数は `sysctl -n hw.logicalcpu` で分かります。

## 6. 音と MP4

```bash
cargo run --release -- audio --out out/sound.wav
```

次のコマンドで、切り替えのある `out/cut.mp4` と、Beauty だけの `out/beauty.mp4` ができます。

```bash
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
```

`-force_key_frames` は、切り替えの位置（ここでは 5 秒と 8.5 秒）にキーフレームを置きます。`-tag:v hvc1` を付けると、QuickTime Player で開けます。`-n` により、既にある動画は上書きしません。

## 7. 結果を確かめる

```bash
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
ffmpeg -hide_banner -nostats -i out/sound.wav -af ebur128=peak=true:framelog=quiet -f null -
RAYON_NUM_THREADS=1 cargo run --release -- render --start 200 --end 201 --width 640 --height 360 --samples 2 --out out/one-thread
cmp out/preview/beauty_0200.png out/one-thread/beauty_0200.png && echo same
open out/cut.mp4
```

フレーム数が 450、`cmp` の行で `same` と出れば正常です。2行目では、音の大きさとピークが分かります。

OpenCV での検査は任意です。Python の環境を分けて使います。この版のパッケージには macOS 15 以上が必要です。

```bash
brew install python@3.13
"$(brew --prefix)/bin/python3.13" -m venv ../qa-env
../qa-env/bin/python -m pip install opencv-python-headless==5.1.0.95 numpy==2.2.6
../qa-env/bin/python ../symplect3d/scripts/qa_diagnostics.py --beauty out/still/beauty_0150.png --clay out/still/clay_0150.png --qa-json out/still/qa_0150.json --diag-out out/diag
```

`"pass": true` を含む報告が表示され、`out/diag` に3枚の画像ができます。

## 8. 依頼文をエージェントに渡す

空のフォルダでエージェントを開き、[オーナーの作品](owner-works/README.ja.md)の枠内を丸ごと、または雛形の線より下をすべて貼り付けます。準備もエージェントが自分のクレートで行います。本番の描画を始めさせる前に、プレビューと 4K の1枚を見てください。

## うまくいかないとき

| 表示 | 対処 |
|---|---|
| `cargo: command not found` | ターミナルを開き直すか、`. "$HOME/.cargo/env"` を実行します |
| `brew: command not found` | Apple シリコンでは `eval "$(/opt/homebrew/bin/brew shellenv)"`、Intel では `/usr/local/bin/brew` に替えて実行します |
| `linker 'cc' not found`、`invalid active developer path` | `xcode-select --install` をもう一度実行します |
| `Unknown encoder 'libx265'` | 別の FFmpeg が先に使われています。`which -a ffmpeg` で確かめ、Homebrew のものを使います |
| `zsh: command not found: #` | コメントも一緒に貼り付けています。`#` から後ろを除きます |
