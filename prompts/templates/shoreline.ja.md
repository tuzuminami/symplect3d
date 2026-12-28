# 雛形: 波打ち際の接写

[English](shoreline.md) | [依頼文の一覧](../README.ja.md)

これは、作例を作った経験を元に後から書き起こした雛形です。実際に使った原文ではありません（原文は [originals](../originals/) にあります）。同じ依頼をしても、同じ絵が出るとは限りません。線より下をエージェントに渡し、自由に書き換えてください。

---

## 目的

砂浜に波が寄せて引く接写です。薄い水の膜、前縁の泡のレース模様、水が引いたあとに暗くなって反射する濡れた砂、一粒ずつの砂を見せます。10秒以上、30fps、3840×2160。人は描きません。

## 準備

最初の `cargo` コマンドで、エンジンがお使いのマシンでビルドでき、動くことを確かめます。最後の3つは、リポジトリの隣に自分のクレートを作って実行します。

```bash
git clone --branch v0.1.3 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../shoreline-work
cargo add --manifest-path ../shoreline-work/Cargo.toml --path .
cargo run --release --manifest-path ../shoreline-work/Cargo.toml
```

コードは `../shoreline-work/` に書きます。エンジンの追跡ファイルは変更しません。自分のクレートの `Cargo.toml` では、`[profile.release]` に `codegen-units = 1` と `lto = "fat"` を指定します。

コードを書く前に、`README.ja.md` と、以下のモジュールのソースを読んでください。

## エンジンで使えるもの

- `field::WaveField { amplitude, wavelength, speed, direction }`。`at_time(t)` が返す `WaveFrame` に `height(xz)` と `foam(xz)` があります。
- `material::wet_sand_material(p, wetness)` と `material::LightingRig`（`shade_beauty`、`shade_clay`、`sample_sky`、`apply_aerial_perspective`）。
- `film::Film` と `film::Liquid::WATER` は、平らな区画の薄い液膜を解けます。液は全面を濡らし、玉にはなりません。
- `sdf::sphere_trace`、`sdf::soft_shadow`、`math::fbm2`、`math::Fbm2Memo`。

## 自分で作るもの

着手時に現在のソースで確認してください。使った近似はコードのコメントに書き、報告にも挙げます。

- 水の膜の遡上と引き。`WaveField` は波の形であり、浜の上の流れではありません。
- 水に運ばれて薄れていく泡のレース模様。
- 水を通した屈折と、砂の濡れ具合の記憶。

## 見た目と動き

- 最初に実寸を決めます（例: 画面の横幅が 2 m）。砂粒の大きさ、波の高さと速さはそこから決めます。
- 前縁が直線の平らな帯に見えないようにします。
- 濡れた砂は乾いた砂より暗く、少しずつ乾きます。変化に縞が出ないか確かめます。

## 進め方

1. 動きは 640×360 で、質感は 4K の静止画で確かめます。
2. 画像を実際に開き、何に見えるか、写実として何が足りないかを書き出して直します。
3. **この見直しは1ショットあたり最大8回です。改善が見えなくなったら、そこで止めて報告します。**
4. 主な現象が起きている瞬間を含め、複数のフレームを等倍で確認し、連続するフレームも見比べます。
5. 同じ失敗が3回直らなければ、失敗として記録して次へ進みます。検査を通すために条件を緩めてはいけません。

## 受け入れ条件

- Clay と Beauty が一次ヒットを共有し、`QaReport::evaluate` の `geometry_parity_mismatch_px` と `clay_max_chroma_diff` が 0 です。これは形が正しい証明ではないため、画像でも確かめます。
- 同じフレームを `RAYON_NUM_THREADS=1` と複数スレッドで描くと、PNG がバイト単位で一致します。
- 連続するフレームに、ちらつき、急な飛び、すり抜け、浮きがありません。
- 広い白飛びがありません。エンジンのトーンマッピングでは純白の QA 件数が 0 のままになることがあるため、250 以上の画素を自分で数えます。
- 報告に、作ったもの、近似したこと、1フレームの描画時間、サンプル数、未完と未確認の項目を書きます。
