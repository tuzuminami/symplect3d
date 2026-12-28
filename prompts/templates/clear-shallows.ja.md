# 雛形: 透き通る南国の浅瀬

[English](clear-shallows.md) | [依頼文の一覧](../README.ja.md)

これは、作例を作った経験を元に後から書き起こした雛形です。実際に使った原文ではありません（原文は [originals](../originals/) にあります）。同じ依頼をしても、同じ絵が出るとは限りません。線より下をエージェントに渡し、自由に書き換えてください。

---

## 目的

白い砂の浅瀬です。主役は水で、屈折、深さで濃くなる色、海底で動くコースティクス、空の反射を見せます。10秒以上、30fps、3840×2160。

## 準備

最初の `cargo` コマンドで、エンジンがお使いのマシンでビルドでき、動くことを確かめます。最後の3つは、リポジトリの隣に自分のクレートを作って実行します。

```bash
git clone --branch v0.1.3 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../shallows-work
cargo add --manifest-path ../shallows-work/Cargo.toml --path .
cargo run --release --manifest-path ../shallows-work/Cargo.toml
```

コードは `../shallows-work/` に書きます。エンジンの追跡ファイルは変更しません。自分のクレートの `Cargo.toml` では、`[profile.release]` に `codegen-units = 1` と `lto = "fat"` を指定します。

コードを書く前に、`README.ja.md` と、以下のモジュールのソースを読んでください。

## エンジンで使えるもの

- 水面の高さに `field::WaveField`、空に `field::CloudField` と `field::WindField`。
- 水面に映るものに `material::LightingRig::sample_sky`。
- 海底の砂紋に `math::fbm2`、`math::Fbm2Memo`。
- 自分の形状は `render::Scene` を実装して描きます。

## 自分で作るもの

着手時に現在のソースで確認してください。使った近似はコードのコメントに書き、報告にも挙げます。

- 屈折、水中の経路に沿った色ごとの吸収、反射とのフレネル混合。いずれもエンジンにはありません。
- 描いている水面と同じ形から計算するコースティクス。
- Clay に何を写すかを決めます。水面を一次ヒットにすると Clay は不透明になり、QA では海底を確かめられません。どちらにしたかを報告に書きます。

## 見た目と動き

- 深さはメートルの実寸にし、色は塗ったグラデーションではなく吸収から出します。
- 模様の変化が速すぎて目で追えないときは再生を遅くし、倍率を書きます。
- 水平線と遠くの水面に、繰り返しやギザギザがないか等倍で確かめます。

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
