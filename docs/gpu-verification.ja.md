# GPU 検証環境ガイド（macOS Metal / Google Colab ヘッドレス Vulkan）

[English](gpu-verification.md) · **日本語** · [简体中文](gpu-verification.zh-CN.md)

このドキュメントでは、CUDA 非依存・ベンダー中立の `symplect3d` GPU 計算およびプレビュー描画機能（`--features wgpu`）について、ローカルの macOS（Metal）開発環境および Google Colab（ヘッドレス Vulkan・NVIDIA GPU）での検証手順と QA の切り分けをまとめます。自作のシーンを GPU へ移す場合は、[CPU から GPU への切り替え Tips](cpu-to-gpu-tips.ja.md) を参照してください。

## CPU Ground Truth と GPU アクセラレータの QA 分離

`symplect3d` では、ビット厳密な CPU 基準出力（Ground Truth）と任意の GPU 高速化を明確に分離しています。

| 役割 | ビルド / バックエンド | 保証と対象範囲 |
| --- | --- | --- |
| **CPU Ground Truth** | 既定ビルド（`CpuRayonBackend`, `math::portable`, `--proof` / `symplect3d verify`） | CUDA 不要・グラフィックスドライバ不要。スレッド数やプラットフォームを問わずビット単位で再現可能。最終レンダリング（Beauty/Clay 整合性: `pass: true`、`geometry_parity_mismatch_px == 0`、`clay_max_chroma_diff == 0`）、音声、証明、リリースゲートの基準。 |
| **GPU ビット一致計算** | `--features wgpu`（`src/gpu.rs`、`tests/gpu.rs`、`examples/gpu_particles.rs`） | `gpu::NATIVE`（疑わしい演算の検知と厳密再実行付きネイティブ `f32`）または `gpu::EXACT`（整数演算による IEEE 754 再現）により、Metal / Vulkan / DX12 / GLES で CPU とビット単位で一致することを検証。 |
| **GPU プレビュー描画** | `--features wgpu`（`render --gpu`、`parity`、`tests/gpu_render.rs`） | 2 つの内蔵シーン（`sunset_pole_clouds`、`snow_shore_macro`）をウィンドウなしでハードウェア GPU 描画（最大 4,096 spp）。`symplect3d parity` で CPU 基準との一致度を検証（`PSNR >= 50 dB`、`SSIM >= 0.99`、2 階調超の画素 `<= 0.1%`、面 ID / 深度の不一致 `<= 0.1%`）。GPU 出力は CPU と同一バイトではないため、`--gpu` と `--proof` は併用不可。 |

## 1. クロスプラットフォーム環境診断（`scripts/check_gpu_env.py`）

ビルド前に Python 3.10+ 標準ライブラリのみで動作する診断スクリプトで、OS・GPU・グラフィックス API の状態を確認できます。

```bash
python3 scripts/check_gpu_env.py
python3 scripts/check_gpu_env.py --json --require-hardware
```

主な検査内容:

- **macOS**: `system_profiler SPDisplaysDataType`（JSON 優先・テキストフォールバック）で Apple Silicon / Metal 対応状況を確認し、任意で `vulkaninfo` も確認。
- **Linux**: `nvidia-smi`、`vulkaninfo --summary`、および参照可能な Vulkan ICD マニフェスト（`/usr/share/vulkan/icd.d`、`/etc/vulkan/icd.d`、`VK_DRIVER_FILES`、`VK_ICD_FILENAMES`）を確認。
- **Windows**: PowerShell の `Get-CimInstance Win32_VideoController`（UTF-8 出力、表示言語に依存しない `PNPDeviceID`・`InfFilename`・`VideoProcessor` とローカライズ名称を併用）を確認し、未利用時は `dxdiag` にフォールバック。
- **ソフトウェアフォールバック警告**: ソフトウェア / 仮想アダプタ（`llvmpipe` / `lavapipe` / `SwiftShader` / 基本・仮想ディスプレイアダプタ）のみが検出された場合や、`nvidia-smi` では NVIDIA 実機が見えるのに `vulkaninfo` がソフトウェア実装へ落ちている場合に明示的に警告します（`--require-hardware` 指定時は終了コード 1）。

ビルド済みバイナリの `info --json` も併せて確認できます。

```bash
python3 scripts/check_gpu_env.py --binary target/release/symplect3d
```

## 2. macOS（Apple Silicon / Metal）ローカル開発

Apple Silicon Mac では追加ドライバなしで `wgpu` の Metal バックエンドをそのまま検証できます。

```bash
# 1. ハードウェア Metal GPU の検出を確認
python3 scripts/check_gpu_env.py --require-hardware

# 2. symplect3d がハードウェア Metal アダプタを認識することを確認
cargo run --release --locked --features wgpu -- info

# 3. GPU 計算結合テスト (13 件)・GPU 描画結合テスト (6 件)・単体テスト (4 件) を実行
SYMPLECT3D_REQUIRE_GPU=1 WGPU_BACKEND=metal cargo test --locked --features wgpu --test gpu --test gpu_render
cargo test --locked --features wgpu --lib gpu::tests

# 4. CPU 対 GPU レンダリング速度・画質・ヒット整合性（parity）を検証
WGPU_BACKEND=metal cargo run --release --locked --features wgpu -- parity --json out/parity.json

# 5. ヘッドレス GPU プレビュー描画と QA 検証を実行
WGPU_BACKEND=metal cargo run --release --locked --features wgpu -- render --gpu \
  --scene shore --pass both --width 1920 --height 1080 --samples 4 \
  --out out/preview --qa-json out/preview/qa.json

# 6. CPU 対 GPU の粒子シミュレーション比較と速度計測
WGPU_BACKEND=metal cargo run --release --locked --features wgpu --example gpu_particles -- 100000 30
```

Apple Silicon の Metal ドライバは通常の WGSL `f32` 演算で積和融合（FMA）や演算順序の並び替えを行いますが、`tests/gpu.rs` と `examples/gpu_particles.rs` により `gpu::NATIVE` と `gpu::EXACT` が CPU と 1 ビットも違わず一致することを確認できます（例: `20000 20` では CPU・ネイティブ `f32`・整数演算のみのいずれも状態ハッシュ `bc81b0a03c94d436`）。プレビュー描画については、`symplect3d parity` が両シーンの PSNR / SSIM / ヒット基準を検証しつつ、最終出力の基準は CPU 描画に保ちます。

## 3. Google Colab（ヘッドレス Vulkan）での NVIDIA GPU 検証

[`examples/colab/symplect3d_gpu_verify.ipynb`](../examples/colab/symplect3d_gpu_verify.ipynb) を Google Colab で開き、GPU ランタイム（**ランタイム → ランタイムのタイプを変更 → GPU**）を選択して実行します。

**Colab をはじめて使う方は**、[画面操作を順に説明した手順書](../examples/colab/README.ja.md)をご覧ください。

**無料 T4** および **有料 GPU ランタイム（L4 / A100 / G4）** の両方に対応しています。

1. **Cell 1 — GPU・OS・ドライバ確認**: `nvidia-smi` で GPU モデル・ドライバ・VRAM と OS 情報を取得し、CU 節約の指針（まず T4 / L4 で検証し、必要なときのみ A100 / G4 を使う）を表示します。
2. **Cell 2 — ヘッドレス Vulkan ローダー設定**: `libvulkan1` と `vulkan-tools` を導入し、Ubuntu と NVIDIA 570/580+ ドライバ間で起きやすい Vulkan ローダー / ICD 不一致（`VK_DRIVER_FILES` / `VK_ICD_FILENAMES` による `nvidia_icd.json` 固定、または X11 / `DISPLAY` のないヘッドレス NVIDIA 580+ 環境で `libEGL_nvidia.so.0` を優先し次に `libGLX_nvidia.so.0` を試す ICD 生成）を吸収したうえで、`vulkaninfo --summary` が **実機 NVIDIA ハードウェア Vulkan デバイスを返すことを明示的に検証** します（`llvmpipe` / `lavapipe` / `SwiftShader` のみの場合はエラーで停止）。
3. **Cell 3 — Rust 導入・ビルド・検証実行**: Rust `stable` を導入し、選択可能な `GIT_REF`（既定 `main`）で `tuzuminami/symplect3d` を取得して `--release --locked --features wgpu` をビルドします。`symplect3d info`、`SYMPLECT3D_REQUIRE_GPU=1 WGPU_BACKEND=vulkan cargo test --locked --features wgpu -- --test-threads=1`（既定は `tests/gpu.rs`・`tests/gpu_render.rs`・`gpu::tests`、設定で全スイート。ヘッドレス NVIDIA 580+ の `libEGL_nvidia.so.0` では複数スレッド同時の Vulkan インスタンス／デバイス生成で `SIGSEGV` が起きることがあるため `--test-threads=1` で直列実行します）、`symplect3d parity --json`、両内蔵シーンの `symplect3d render --gpu --qa-json` スモーク検証、`examples/gpu_particles.rs` を実行します。
4. **Cell 4 — 構造化レポート生成・Google Drive 保存**: `parity` および `render --gpu` QA 結果の表を含む `/content/symplect3d_gpu_report.json` と `/content/symplect3d_gpu_report.md` を出力します。`/content` リセット前に Google Drive へ保存（`parity.json` を含む）またはローカルダウンロードするオプション付きです。
5. **Cell 5 — ランタイム切断リマインダー**: アイドル時の CU 消費を防ぐため、レポート保存後に **ランタイム → ランタイムを接続解除して削除**（または `DISCONNECT_RUNTIME_NOW = True` で切断）する案内を表示します。

### GPU のない Linux 環境でのソフトウェアフォールバック確認

GPU のない Linux 環境で動作のみを確認したい場合は、`mesa-vulkan-drivers`（lavapipe）を導入し、`parity` / `render --gpu` には `--gpu-allow-software` を、`gpu_particles` には第 3 引数 `any` を明示的に指定します。

```bash
WGPU_BACKEND=vulkan cargo run --release --locked --features wgpu -- parity --gpu-allow-software --width 640 --height 360 --samples 1 --runs 1
WGPU_BACKEND=vulkan LP_NUM_THREADS=1 RAYON_NUM_THREADS=1 \
  cargo run --release --locked --features wgpu --example gpu_particles -- 20000 20 any
```

ソフトウェアフォールバックでの結果は、ハードウェア NVIDIA 検証や性能測定の根拠としては扱いません。

## 4. 検証結果の記録

[AGENTS.md](../AGENTS.md) および [CONTRIBUTING.md](../CONTRIBUTING.md) に従います。

- 実測値・推定値・未検証環境を明確に分けて記録してください。
- コミット SHA、Rust バージョン、OS / ドライババージョン、アダプタ名、バックエンド（`metal` / `vulkan` / `dx12`）、実行コマンド、`parity` 指標、ビット一致ハッシュを記録してください。
- 生成した証拠ファイルは Git 管理外の `out/` に置き、共有前にローカルのホームディレクトリパスが含まれていないことを確認してください。

## 5. お使いの GPU の結果を共有する

次のコマンド 1 つで、GPU の結果を同じコンピューターの CPU と比べ、共有できる JSON ファイルを書き出します。

```bash
git clone https://github.com/tuzuminami/symplect3d.git
cd symplect3d
git checkout v0.6.1
cargo run --release --locked --features wgpu -- parity report
```

必要なものは、Git、Rust 1.85 以降、最新のグラフィックスドライバです。CUDA は不要です。出力先は `out/parity-report.json` で、`--json` で変更できます。結果が一致しない場合もファイルを書き出し、終了コード `1` で終わります。ビルドには、変更を加えていない Git のチェックアウトを使ってください。ダウンロードしたアーカイブからのビルドなど、commit が分からないレポートは、ほかのレポートと比較できません。その場合は、結果のあとにその旨を表示します。

このコマンドを含む最初のリリースは v0.6.1 です。より新しいリリースがある場合は、`git checkout` にそのタグを指定してください。同じタグから作ったレポートは版と commit がそろうため、最も確実に比較できます。

### レポートの内容

| 項目 | 比較の方法 | 合格の条件 |
| --- | --- | --- |
| `particles` | **ビット単位の比較。** 20,000 個の粒子を、CPU と GPU（`gpu::NATIVE` と `gpu::EXACT`）で 20 ステップ進めます。全粒子の位置と速度のハッシュを、ステップごとに記録します | すべてのハッシュが CPU と同じ。異なる場合は、最初に違ったステップが `first_different_step` に入ります。20 ステップを 1 回の起動でまとめて進めた結果（`one_launch_hash`）だけが違う場合は `null` です |
| `images` | **しきい値による比較で、ビット単位の比較ではありません。** 2 つの組み込みシーンを 640×360、1 サンプルで描き、`parity` と同じ方法で測ります | PSNR が 50 dB 以上、SSIM が 0.99 以上で、差が 2 階調を超える画素が 0.1% 以下。面または奥行きが異なる画素も 0.1% 以下 |
| 布、軟体、剛体 | **比較の対象外です。** これらの物理は CPU だけで動きます | — |

画像が合格しても、バイト単位で一致したことにはなりません。粒子の一致を示すものでもありません。ファイルには、symplect3d の版と commit、OS、アダプタ、ドライバ、API も入ります。それ以外の項目の `null` は、主に不明な値を表します。各項目の意味は [`parity-report.schema.json`](parity-report.schema.json) にあります。

レポートには、ユーザー名、コンピューター名、パスを書く項目がありません。アダプタとドライバの名前には、グラフィックスドライバが返す文字列を使います。その中にユーザー名、コンピューター名、ホームディレクトリが単語として含まれていれば、大文字と小文字を区別せずに `[removed]` に置き換えます。置き換えられるのは、システムから取得できた名前だけです。長い単語の一部になっている名前は残ります。共有する前にファイルの内容を確認してください。普通の単語でも、これらの名前と同じであれば置き換えます。

### メーカー別の手順

AMD、Intel、DirectX 12 の結果はまだ届いていません。そのため、これらの環境では以下の手順も未検証です。

| GPU | Linux | Windows |
| --- | --- | --- |
| NVIDIA | ディストリビューションの NVIDIA ドライバを、Vulkan の部分も含めて入れる | NVIDIA のドライバを入れる |
| AMD | Mesa の Vulkan ドライバを入れる（Ubuntu と Debian では `mesa-vulkan-drivers`） | AMD のドライバを入れる |
| Intel | Mesa の Vulkan ドライバを入れる（Ubuntu と Debian では `mesa-vulkan-drivers`） | Intel のドライバを入れる |

1. `cargo run --release --locked --features wgpu -- info` を実行し、お使いの GPU が `hardware` と表示されることを確認します。Linux では `vulkaninfo --summary` でドライバの動作を確認できます。Google Colab の NVIDIA GPU では、先に第 3 節の手順で Vulkan を準備します。
2. 上記の `parity report` を実行します。symplect3d は、内蔵 GPU より単体 GPU を優先します。Linux で内蔵 GPU を試す場合は、`VK_DRIVER_FILES` に、`/usr/share/vulkan/icd.d` にあるそのドライバのマニフェストを指定します。
3. Windows では DirectX 12 でも試します。PowerShell では次のとおりです。

   ```powershell
   $env:WGPU_BACKEND = "vulkan"
   cargo run --release --locked --features wgpu -- parity report --json out/vulkan.json
   $env:WGPU_BACKEND = "dx12"
   cargo run --release --locked --features wgpu -- parity report --json out/dx12.json
   Remove-Item Env:WGPU_BACKEND
   ```

4. ファイルの `adapter` を確認します。`name` と `api` が試したい GPU と API になっていて、`software` が `false` であることが必要です。`true` のアダプタは CPU で動いているため、そのレポートは GPU については何も示しません。
5. [GPU parity report フォーム](https://github.com/tuzuminami/symplect3d/issues/new?template=gpu-parity-report.yml)からファイルの内容を投稿します。結果が一致しなかった場合も投稿してください。日本語で記入できます。

開始時の演算の検査に合格する GPU がない場合、コマンドは `does not reproduce the CPU results` と表示して終わり、ファイルを書き出しません。その場合は、表示された内容を同じフォームから投稿してください。別の GPU が合格する前に、開けなかった GPU や不合格になった GPU は、`failed_adapters` に記録されます。

### 2 つのレポートを比べる

```bash
cargo run --release --locked -- parity compare a.json b.json
```

このコマンドはどのビルドでも使え、GPU は不要です。CPU、`gpu::NATIVE`、`gpu::EXACT` の粒子の状態を 2 つのファイルの間で比べ、最初に違ったステップを示します。アダプタ、ドライバ、OS は違っていてもかまいません。版、シミュレーションの内容と初期状態、画像の設定としきい値は同じである必要があります。commit が違っていてもよいのは、CPU の状態が、全 20 ステップと 1 回の起動の両方で一致する場合だけです。このとき GPU の状態が違えば、原因がコードと GPU のどちらにあるか分からないことも示します。それ以外の条件が違う場合は、比較できないことを示し、一致・不一致を判定しません。

| 2 つのレポート | 比較 |
| --- | --- |
| 同じリリースのタグまたは同じ commit で作った、2 つの GPU またはドライバのレポート | できる |
| 上の手順で作った `out/vulkan.json` と `out/dx12.json` | できる |
| [リリース v0.6.1 に添付した M3 Pro のレポート](https://github.com/tuzuminami/symplect3d/releases/download/v0.6.1/parity-report-v0.6.1-apple-m3-pro-metal.json)と、タグ `v0.6.1` で作ったレポート | できる |
| 版が違うもの。たとえば、[このリポジトリにある M3 Pro のレポート](parity-reports/apple-m3-pro-metal.json)（版 0.6.0）と v0.6.1 で作ったレポート | できない |
| commit が違い、CPU の状態も違うもの | できない |
| 片方が、未 commit の変更があるビルドや、ダウンロードしたアーカイブからのビルドのもの | できない |

たとえば、次のコマンドで、タグ `v0.6.1` で作ったレポートを M3 Pro のレポートと比べられます。

```bash
curl -fL --create-dirs -o out/parity-report-v0.6.1-apple-m3-pro-metal.json https://github.com/tuzuminami/symplect3d/releases/download/v0.6.1/parity-report-v0.6.1-apple-m3-pro-metal.json
cargo run --release --locked -- parity compare out/parity-report-v0.6.1-apple-m3-pro-metal.json out/parity-report.json
```

Windows PowerShell では、`curl` を `curl.exe` に変えてください。

「同じ」と判定するのは、どちらの GPU もそれぞれの CPU と一致する場合だけです。2 つの GPU が CPU と同じように食い違っている場合は、「違う」と判定します。丸め方が CPU と同じだと確認できないアダプタには、`gpu::NATIVE` の状態がありません。片方のレポートだけにある場合は、もう片方の CPU の状態と比べます。最後の行に、比べた範囲を示します。2 つのレポートの画像どうしは比べません。このコマンドは、両方のファイルに全 20 ステップがあることと、各ファイルの内容に矛盾がないことを確かめます。具体的には、判定がハッシュと合うことと、画像の数値が範囲内にあることです。PSNR、最大差、外れ値の割合については、互いに矛盾しないことも確かめます。ただし、その数値になる画像が実際にあることまでは証明しません。だれが作ったか、あとから書き換えられていないかは分かりません。

| 結果 | 終了コード | `--errors json` のコード |
| --- | --- | --- |
| 粒子の状態が同じ | 0 | — |
| 粒子の状態が違う | 1 | `parity_differs` |
| 条件が違う、または不明 | 1 | `not_comparable` |
| 正しいレポートではない、または内容が矛盾している | 1 | `invalid_report` |

3 種類の失敗は、どれも終了コード `1` です。ファイルを読めない場合（`io_error`）も `1` になります。スクリプトで区別するには `--errors json` を使ってください。

### これまでの結果

記録のある結果だけを載せています。「記録なし」は、失敗したという意味ではありません。

| GPU | API、システム | 粒子の状態 | 画像（Beauty の PSNR、pole / shore） | 記録 |
| --- | --- | --- | --- | --- |
| Apple M3 Pro | Metal、macOS 27.2.1 | `NATIVE` と `EXACT` の両方で、全 20 ステップが CPU と同じビット | しきい値以内、71.08 / 75.61 dB | [レポート](parity-reports/apple-m3-pro-metal.json) |
| NVIDIA Tesla T4 | Vulkan、Google Colab の Ubuntu 24.04、ドライバ 580.82.07 | 20 ステップ後が CPU と同じビット。途中のステップは記録なし | しきい値以内、92.91 / 93.97 dB | [#184](https://github.com/tuzuminami/symplect3d/issues/184)、[#160](https://github.com/tuzuminami/symplect3d/pull/160)。このコマンドができる前の記録 |
| なし（Mesa の lavapipe と llvmpipe は CPU で動作） | Vulkan、Linux。画像は CI の Ubuntu 24.04、Mesa 25.2.8 | 20 ステップ後が CPU と同じビット。途中のステップは記録なし | しきい値以内、82.07 / 77.92 dB | [#184](https://github.com/tuzuminami/symplect3d/issues/184)、[#185](https://github.com/tuzuminami/symplect3d/pull/185)。このコマンドができる前の記録。実機の GPU については何も示さない |
| AMD | — | **未検証** | **未検証** | — |
| Intel | — | **未検証** | **未検証** | — |
| すべての GPU | DirectX 12 | **未検証** | **未検証** | — |

## CI が lavapipe で確認する内容

[Checks](../.github/workflows/checks.yml) のジョブ `GPU on lavapipe / Linux` は、プルリクエストと `main` のたびに、stable の Rust と Mesa の lavapipe を使って GPU のない環境で実行します。内容は次のとおりです。

- `tests/gpu.rs` と `tests/gpu_render.rs` を 1 件ずつ実行します（`--test-threads=1`）。`SYMPLECT3D_REQUIRE_GPU=1` を設定しているため、アダプタがない場合はスキップせず失敗します。`SYMPLECT3D_REQUIRE_NATIVE_F32=1` も設定しているため、`Gpu::open` がネイティブ f32 を無効にするアダプタでは、整数演算だけで続行せず失敗します。
- ライブラリとバイナリの単体テスト、コマンドラインのテスト（`tests/cli.rs` と `tests/cli_json.rs`）を、すべて `wgpu` feature を有効にして実行します。
- GPU のテストをアダプタがない状態でもう一度実行します。`tests/gpu.rs` と `tests/gpu_render.rs` のすべてのテスト、およびアダプタを必要とする 2 件の単体テストと `tests/cli.rs` の 2 件のテストが、`no GPU adapter found` で失敗する必要があります。
- `gpu_particles` を 20,000 粒子、20 ステップで実行します。CPU と GPU の状態を、ネイティブ演算と整数演算の両方でビット単位で比較します。
- 両方の組み込みシーンを 640×360、1 サンプルで `parity` にかけます。

ログには、ドライバの名前と版が残ります。テストの粒子と描画の比較、および `gpu_particles` は `compared` の行を、`parity` は表を出力します。そのほかのテストはテスト名と結果が残ります。

テストは `ignore` にされても成功し、`gpu_particles` は 2 つの比較のうち 1 つしか行わなくても成功します。そのため [`scripts/check_gpu_ci.py`](../scripts/check_gpu_ci.py) が出力を読み取り、次のものが実際に実行されたことを確認します。

- スクリプトに名前を列挙した GPU コードのテストがすべて成功し、比較を行うテストがそれぞれ決まった件数の比較を出力していること。`ignore` が許されるのは、スクリプトに列挙した、GPU を使わない時間のかかるテストだけです。
- アダプタがない状態では、列挙したテストがそれぞれその理由で失敗し、ほかに失敗がなく、GPU に関するそのほかのコマンドラインのテストが成功していること。
- 粒子の比較が 2 つそろっていること。`Gpu::native` の値に基づくネイティブ演算と整数演算がそれぞれ 1 回で、どちらも 20 ステップ後の 120,000 語を比較します。
- `parity` が両方のシーンを 640×360、1 サンプルで実行して合格していること。

テストやコマンドを変更するときは、スクリプトも合わせて変更してください。単体テストをすべて列挙しているわけではないため、名前がないテストを削除しても検出されません。

**成功で分かること：** lavapipe 上で、シェーダーと比較処理に退行がないことです。ノイズ、演算、粒子のカーネルは CPU と同じビットを返す必要があるため、結果が 1 ビット違うだけでも失敗します。レンダラーは `parity` のしきい値に収まればよいため、それより小さいシェーダーの変化は通ります。

**分からないこと：** 他社製を含む実機の GPU とドライバの挙動は分かりません。lavapipe は CPU 上で動作し、自ら演算を融合したり並べ替えたりしないため、そのようなドライバに対する `gpu::NATIVE` の対策は試されません。布、軟体、剛体には GPU のコードがないため、その物理を CPU と GPU で比較する検査はありません。速度についても分かりません。
