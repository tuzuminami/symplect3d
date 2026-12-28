# 雛形: 氷河の崩落

[English](glacier-calving.md) | [依頼文の一覧](../README.ja.md)

これは、作例を作った経験を元に後から書き起こした雛形です。実際に使った原文ではありません（原文は [originals](../originals/) にあります）。同じ依頼をしても、同じ絵が出るとは限りません。線より下をエージェントに渡し、自由に書き換えてください。

---

## 目的

青い氷の壁から塊がはがれて海に落ちます。亀裂、落下、水柱、しぶき、広がる波を描き、速さから重さが伝わるようにします。10秒以上、30fps、3840×2160。人は描きません。

## 準備

最初の `cargo` コマンドで、エンジンがお使いのマシンでビルドでき、動くことを確かめます。最後の3つは、リポジトリの隣に自分のクレートを作って実行します。

```bash
git clone --branch v0.1.3 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../glacier-work
cargo add --manifest-path ../glacier-work/Cargo.toml --path .
cargo run --release --manifest-path ../glacier-work/Cargo.toml
```

コードは `../glacier-work/` に書きます。エンジンの追跡ファイルは変更しません。自分のクレートの `Cargo.toml` では、`[profile.release]` に `codegen-units = 1` と `lto = "fat"` を指定します。

コードを書く前に、`README.ja.md` と、以下のモジュールのソースを読んでください。

## エンジンで使えるもの

- `sdf` の基本形状と関数（`sd_box`、`op_smooth_union`、`sphere_trace`、`estimate_normal`）。
- `field::ParticleField`。`push` で加え、`step_with(&backend, dt, |p, v| 加速度)` でしぶきを進めます。
- 海に `field::WaveField`、陰影に `material::snow_material` と `LightingRig`。

## 自分で作るもの

着手時に現在のソースで確認してください。使った近似はコードのコメントに書き、報告にも挙げます。

- 氷の破壊と剛体の運動。エンジンには剛体の接触も破壊もありません。
- 水しぶきと広がる波。エンジンに流体の計算はありません。
- 氷の内部の青い光。

## 見た目と動き

- 氷の壁の実際の高さを決め、塊を 9.81 m/s² で落とします。加速度を測るテストを書きます。
- 加速構造や高速化を自作したら、総当たりの結果と画像を比べます。不具合があると氷に穴が開きます。
- 衝突の瞬間のしぶきを等倍で確かめます。光る球や爆発のように見えてはいけません。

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
