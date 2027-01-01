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

## CI が lavapipe で確認する内容

[Checks](../.github/workflows/checks.yml) のジョブ `GPU on lavapipe / Linux` は、プルリクエストと `main` のたびに、stable の Rust と Mesa の lavapipe を使って GPU のない環境で実行します。内容は次のとおりです。

- `tests/gpu.rs` と `tests/gpu_render.rs` を 1 件ずつ実行します（`--test-threads=1`）。`SYMPLECT3D_REQUIRE_GPU=1` を設定しているため、アダプタがない場合はスキップせず失敗します。`SYMPLECT3D_REQUIRE_NATIVE_F32=1` も設定しているため、`Gpu::open` がネイティブ f32 を無効にするアダプタでは、整数演算だけで続行せず失敗します。
- ライブラリとバイナリの単体テスト、コマンドラインのテスト（`tests/cli.rs` と `tests/cli_json.rs`）を、すべて `wgpu` feature を有効にして実行します。
- GPU のテストをアダプタがない状態でもう一度実行します。`tests/gpu.rs` と `tests/gpu_render.rs` のすべてのテスト、およびアダプタを必要とする 2 件の単体テストと 1 件のコマンドラインのテストが、`no GPU adapter found` で失敗する必要があります。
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
