[English](craft-tips.md) | 日本語 | [简体中文](craft-tips.zh-CN.md) | [ガイドに戻る](guide.ja.md#64-テクスチャと外部素材)

# 画づくりのコツ: まず形、次に表面

symplect3d で画を作るときの実践的な助言です。手作業でもコーディングエージェントを使う場合でも同じように使えます。特定のエディタやモデルに依存せず、ここで挙げるツールはどれも必須ではありません。

- [1. まず形](#1-まず形)
- [2. 手続き的な表面](#2-手続き的な表面)
- [3. 画像生成テクスチャ](#3-画像生成テクスチャ)
- [4. コーディングエージェントとの進め方](#4-コーディングエージェントとの進め方)
- [5. 外部素材を探す](#5-外部素材を探す)
- [6. 外部素材を安全に使う](#6-外部素材を安全に使う)
- [7. 物理計算の前に形状を確認する](#7-物理計算の前に形状を確認する)
- [8. 完成した映像に効果音を後付けする](#8-完成した映像に効果音を後付けする)
- [9. 確認した範囲](#9-確認した範囲)

## 1. まず形

画を支えるのは、形、色、シェーディング、光です。テクスチャは仕上げの味付けにすぎません。Clay で何であるか読み取れない被写体は、テクスチャを足しても直りません。

次の順で進め、今の段階が成り立ってから次へ移ります。

1. **形。** 輪郭、比率、厚み、部品の接し方、地面への載り方。
2. **光。** 主となる 1 方向の光、空からの補い光、接地の影。
3. **単色。** 部品ごとに 1 色。
4. **粗さ。** どこがつや消しで、どこが磨かれているか。
5. **時間の跡。** 摩耗、汚れ、水。
6. **細部。** 粒子感と小さな凹凸を、見える範囲で最も弱い強度で加えます。

`clay_0000.png` を等倍で開き、次を確認します。

- 輪郭だけで被写体が分かるか。
- 縁に面取りや厚みがあるか。折った紙のように見えないか。
- 各物体が浮いたりめり込んだりせず、地面に接しているか。
- 大、中、小の形の階層があるか。

これらは QA では判定できません。`pass: true` が示すのは、両パスが同じ形状を共有し、Clay が灰色であることだけです。形の良し悪しは分かりません。

**以降の段階の確認方法:** 表面だけを変えたときは、Clay の PNG が 1 バイトも変わってはいけません。着手前に写しを取り、`cmp` で比較します。

## 2. 手続き的な表面

まず手続き的な表面を試します。コードから計算するため、ビット単位で再現でき、差分としてレビューでき、他者の画像も必要ありません。

- **ノイズは物体の座標系で 3 次元に評価します。** 交差位置で `math::fbm3` を使えば、UV は不要で、継ぎ目も出ません。動く物体では、交差位置を物体の座標系に戻してから使います。戻さないと、模様が表面の上を滑ります。
- **単位はメートルにします。** 周波数 18 なら模様は数センチ幅になり、同じコードを次のシーンでも使えます。
- **マスクは原因ごとに分けます。** 色、粗さ、凹凸、摩耗、濡れは、それぞれ単独で調整し、確認できるようにします。1 つのノイズですべてを動かすと、履歴ではなくノイズに見えます。
- **時間は起きる順に重ねます。** 使用で塗装がはげ、その上にほこりが積もり、最後に水がかかります。摩耗は手や物が触れる所に、ほこりは上を向いた面に、濡れは低い所やくぼみに集まります。

```rust
use symplect3d::glam::Vec3;
use symplect3d::material::Material;
use symplect3d::math::{fbm3, lerp, smoothstep};

/// 屋外に置かれた塗装金属。`p`（メートル）と `n` は物体の座標系で、Y が上。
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

/// 小さな凹凸で傾けた法線。Beauty だけで使う。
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

`aged_paint` と `bumped` は `shade_beauty` から呼び、`shade_clay` は `hit.normal` のままにします。こうすると Clay には本当の形が写ります。Clay に写したい凹凸や、影を落とす凹凸は、形状そのものに入れます。`trace_primary` で SDF を変位させる（境界も広げる）か、メッシュの頂点を動かします。

カメラから遠い細部は、動画でちらつきます。`hit.t` に応じて強度を弱め、静止画 1 枚ではなく前後 6～8 フレームを確認します。

## 3. 画像生成テクスチャ

**エンジンができること。** symplect3d は写真や画像のテクスチャを読み込みません。`envmap::EnvMap` で読めるのは HDRI の環境光（Radiance `.hdr` と OpenEXR の一部）です。画像をテクスチャとして使うには、利用者側のクレートで画像を復号し、`shade_beauty` の中で参照する必要があります。このリポジトリにその作例はないため、この方法は試験的なものとして扱ってください。

**陰影を除いたアルベドを依頼します。** 画像には素材の色だけを持たせます。画像に描き込まれた影やハイライトは、シーンの光と矛盾します。プロンプトの出発点は次のとおりです。

```text
Top-down orthographic photo of <material>, filling the frame.
Flat, even, shadowless lighting. No highlights, no reflections, no vignette.
Uniform scale, no focal subject, no text, no logo, no border.
Tileable on all four edges. The square covers about <size> meters.
```

プロンプトは依頼であり、保証ではありません。結果は毎回確認します。

- 3×3 に並べて、継ぎ目と、目印のように繰り返す染みや石がないかを見ます。
- 端から端への明るさの勾配と、影の付いた溝がないかを見ます。
- 純黒と純白は避けます。光が働く余地がなくなります。

**変換するのは色だけで、データは変換しません。** symplect3d はリニア RGB でシェーディングします。アルベドは `math::portable::powf` を使って sRGB からリニアへ復号します。粗さ、凹凸、摩耗、濡れのマスクは、変換せずに数値として読みます。これらのマスクは、すべてを色画像から作るのではなく、個別に作るか編集してください。

**トライプラナー投影**を使うと、UV のない形状にタイル画像を貼れます。

```rust
use symplect3d::glam::Vec3;

/// `sample(u, v)` はタイル画像をリニア RGB で読み、`u` と `v` を 1 で繰り返す。
fn triplanar(p: Vec3, n: Vec3, tiles_per_meter: f32, sample: impl Fn(f32, f32) -> Vec3) -> Vec3 {
    let a = n.abs();
    let w = a * a * a * a;
    let w = w / (w.x + w.y + w.z).max(1e-6);
    let q = p * tiles_per_meter;
    sample(q.z, q.y) * w.x + sample(q.x, q.z) * w.y + sample(q.x, q.y) * w.z
}
```

向かい合う面では画像が左右反転します。コンクリートや土では問題ありませんが、文字には使えません。木目には、部材に沿った UV が必要です。

**画像はこのリポジトリの外に置きます。** ソースの検査は、登録されていない画像ファイルを拒否します。画像ごとに、ツール、モデル、日付、プロンプト全文、編集内容を記録し、出力の利用条件はサービスの最新の規約で確認してください。ブランド、実在の人物、他者が権利を持つキャラクターは依頼しないでください。

## 4. コーディングエージェントとの進め方

どのエージェントでも進め方は同じです。

1. Clay をレンダリングし、表面の作業に入る前に形を確定します。
2. 短い素材の指示書を求めます。何でできているか、どのくらい古いか、手、風、水がどこに届くかをまとめます。
3. まず手続き的に実装します。同じフレームとシードで、1 回に 1 つのマスクだけを変えます。
4. 画像が役立ちそうなら生成し、上記の確認をして、記録と一緒に保存します。
5. Beauty の前後を比較し、Clay が変わっていないことを確認します。違いが目で分かる場合だけ採用します。
6. 測定したこと、目で見ただけのこと、試していないことを分けて報告します。

自分で画像を生成できるエージェントもあります。次は 2026-12-30 時点の各社の説明に基づく例です。

| 例 | 画像生成 | 出典 |
| --- | --- | --- |
| Google Antigravity | エージェントに内蔵。Nano Banana Pro を使用（利用できないユーザーには初代の Nano Banana） | [Antigravity ブログ](https://antigravity.google/blog/nano-banana-pro) |
| OpenAI Codex CLI | 内蔵。対話セッションまたは `$imagegen` スキルから `gpt-image-2` を使用 | [Codex ドキュメント](https://learn.chatgpt.com/codex/image-generation) |

製品は短期間で変わるため、最新のページを確認してください。画像生成機能のないエージェントでも、第 1 節と第 2 節の作業はすべて実行できます。

参考画像と依頼文を一緒に渡す手順は、
[画像生成とコーディングエージェントを組み合わせる Tips](../prompts/ai-image-prompt-workflow.ja.md) にまとめました。
[v0.5.0 の ASMR 映像 2 本](../prompts/v050-snow-crab-asmr-tips.ja.md)のページには、制作の記録があります。
掲載した依頼文の雛形は制作記録から書き起こしたもので、そのままエージェントで通して実行したことはありません。

## 5. 外部素材を探す

最初に、本当に必要かを判断します。壁、配管、小石は、SDF で作る方が早いことがよくあります。作ったことのない被写体では、良いベースメッシュが比率の手本になります。

探す前に、確認できる実寸を 1 つ（自転車の車輪は直径約 0.7 m）、正面、側面、上面の参考写真、どの部品が動くかを書き出します。検索は英語で、被写体の名前に `base mesh`、`scan`、`low poly` を加えます。候補をいくつかに絞り、それぞれのライセンスを**ダウンロードする前に**読んでください。

このページの「パブリックドメイン献呈」は、[ガイドの 6.4 節](guide.ja.md#64-テクスチャと外部素材)に名称を記載した権利放棄を指します。このリポジトリのソース検査は、その略称の使用を README とガイドに限定しています。

次のライセンス情報は 2026-12-30 に確認したものです。ダウンロードする日にもう一度確認してください。

| 入手元 | 向いている用途 | ライセンス | 注意点 |
| --- | --- | --- | --- |
| [Blender のデモファイル](https://www.blender.org/download/demo-files/)（Blender Studio のベースメッシュ） | 整ったトポロジーの全身、頭、手、足 | 項目ごとに記載があります。Human Base Meshes バンドルはパブリックドメイン献呈と記載されています | 他の項目は条件が異なります。第 6 節のリグの注意も参照 |
| [Poly Haven](https://polyhaven.com/license) | HDRI、マテリアル、モデル | すべてのアセットがパブリックドメイン献呈 | サイトの文章とロゴはアセットではありません |
| [ambientCG](https://docs.ambientcg.com/license) | マップが分かれた表面マテリアル、HDRI | すべてのアセットがパブリックドメイン献呈 | 容量が大きいため、必要な解像度を選びます |
| [Kenney](https://kenney.nl/support) | 簡素なゲーム調の小物とキット | アセットページのゲーム素材はパブリックドメイン献呈 | 様式化された寸法なので、実寸を確認します |
| [Quaternius](https://quaternius.com/faq.html) | ローポリのキャラクター、動物、自然物 | **キットごと:** パブリックドメイン献呈、または [Quaternius Asset License](https://quaternius.com/license.html)（素材単体の再配布は禁止） | キットのページと、同梱の `.txt` を読みます |
| [Sketchfab](https://sketchfab.com/) | スキャンを含むほぼあらゆる被写体 | **モデルごと。** 非常に自由なものから、非営利限定、改変禁止、報道等の編集用途限定まで | ライセンスで絞り込んだうえで、モデルのページのライセンス表記を読みます |

検索の絞り込みは、候補を探す助けにはなります。投稿者がその作品の権利を持つことの証明にはなりません。

## 6. 外部素材を安全に使う

**実際に起こる落とし穴:**

- **ライセンスが混在する同梱物。** 1 つの圧縮ファイルに、異なるライセンスの部品が入ることがあります。パブリックドメインとして配布されるファイルに CC BY のリグが含まれる、といった例です。Human Base Meshes バンドル v1.4.1 の `.blend` は、提供する素材をパブリックドメイン献呈としていますが、同じファイル内の別のテキストには CC BY 4.0 の「Rain Rig」という記載があります。ライセンスファイル、readme、埋め込まれたテキストをすべて読んでください。
- **許諾の実体がないもの。** `LICENSE` ファイルのないリポジトリ、「Pending」のライセンス、「free to use」とだけ書かれた注記からは、再配布や改変ができるかは分かりません。使わないか、作者に書面で問い合わせてください。
- **再投稿。** テクスチャやプレビューに素材販売サイトの透かしがある、スタジオ名が投稿者と一致しない、有名なゲームのキャラクターである、といった場合は、投稿者に許諾する権利がなかった可能性があります。
- **その他の権利。** パブリックドメイン献呈があっても、商標、製品デザイン、実在の人物の肖像は処理されません。
- **サイト全体で 1 つのライセンスとは限りません。** 素材ごとに、毎回確認します。

**素材はエンジンのコードから分けます。** クローンの外のフォルダに置き、リポジトリにはコミットしないでください。素材ごとに `credits.txt` を添えます。

```text
asset:        <公開されている名称>
page_url:     <ダウンロード元のページ>
file_url:     <ファイルの直接リンク>
creator:      <ページに記載された作者>
license:      <作者が記載したライセンス名>
license_url:  <そのライセンス本文>
sha256:       <ダウンロードしたままのファイルのハッシュ>
retrieved:    <YYYY-MM-DD>
also_inside:  <同梱物にあった他のライセンス。なければ "none found">
changes:      <縮尺、軸、削除した部品、編集内容>
```

ハッシュは `shasum -a 256 <file>`（Linux は `sha256sum <file>`）で取得します。ページは変わるため、ライセンス表記の写しも保存してください。

ダウンロードしたファイルは信用できないものとして扱います。新しい空のフォルダに展開してください。`.blend` を開くときは、スクリプトの自動実行を無効にします。ライセンスが表示を求めない場合も、作品には作者名を記載してください。これがこのプロジェクトの慣行です。

## 7. 物理計算の前に形状を確認する

symplect3d には glTF、OBJ、USD、`.blend` の読み込み機能がありません。利用者のコードが頂点と三角形の配列を `mesh::TriangleMesh` に渡します。誤りはシミュレーション後ほど追いにくくなるため、先に確認します。

- **単位。** 長さはメートルです。身長が 170 のキャラクターは、おそらくセンチメートルです。
- **軸。** 組み込みのライティングは Y が上です。Z が上のファイルは `(x, z, -y)` に変換します。書き出し時に変換するツールもあるため、二重に変換しないでください。
- **法線と頂点の順序。** 鏡像や負の拡大率をかけた部品は、裏返ります。外向きの面を持つ閉じた立体では、`signed_volume` が正になります。
- **面積ゼロの三角形。** `TriangleMesh::new` はメッシュ全体を拒否します。モデリングツールで取り除き、穴が開いていないかをもう一度確認してください。

```rust
use std::io;
use std::ops::RangeInclusive;
use symplect3d::glam::Vec3;
use symplect3d::mesh::TriangleMesh;

/// 閉じた立体を検査する。座標はメートルで、Y が上。
fn check_solid(
    positions: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    height_m: RangeInclusive<f32>,
) -> io::Result<TriangleMesh> {
    // 範囲外の番号、有限でない座標、面積のない三角形を拒否する。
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

布のような開いた面は閉じていないため、最後の 2 つの検査は省きます。これらの検査では自己交差は見つからないので、Clay を複数の方向から確認してください。布のソルバーには固有の制約があり、[ガイド](guide.ja.md#5-アーキテクチャと中核不変条件ai-エージェント契約)で説明しています。

## 8. 完成した映像に効果音を後付けする

無音で完成した動画にも、描き直さずに音を付けられます。必要なのは、映像と、その映像を作ったときの動きの記録です。シミュレーションの実行中に音を置く場合は、ガイドの[水・運動・音の連動](guide.ja.md#水運動音の連動)を参照してください。

効果音の機能（`audio::synthesize_sfx`、`audio::SoundTimeline`、`sfx` コマンド）は v0.6.0 で加わります。2027-01-01 時点で v0.6.0 は未公開のため、`main` をビルドして使います。音はすべてモデルによる合成で、録音は使っていません。

1. **出来事を CSV から取り出します。** シミュレーションや描画の記録から、時刻、速さ、位置、大きさを 1 行ずつ書き出します。接触なら接触した時刻、続く動きなら速さの山と、その前後の谷です。記録がなければ、目分量で合わせる前に記録を作り直します。カメラの動きは出来事に含めません。画面の中で触れ合う物だけが音を出します。
2. **出来事ごとに、種類、強さ、大きさ、シードを決めます。** 種類は、何と何が触れるかで選びます。強さは、その映像で最も激しい出来事との比から決めます。大きさは物の寸法から決め、シードは出来事ごとに変えます。`sfx inspect <id>` で、用途と設定の範囲を先に確かめます。
3. **音の山を、動きの山に合わせます。** 衝突音は先頭のサンプルが出来事です。衣擦れのように続く音は途中で最も強くなるため、先頭を動きの山に置くと遅れて聞こえます。
4. **層に分けて混ぜます。** 主役、脇役、背景を別々の WAV にし、層ごとに音量を決めてから重ねます。問題のある音がどの層のものか、すぐに分かります。
5. **ラウドネスとトゥルーピークを測ります。** 層の釣り合いが決まったら、全体には 1 つのゲインだけをかけます。`save_wav_at_loudness` は目標のラウドネスに合わせ、トゥルーピークが上限を超えるときは、その分だけ小さく書き出します。圧縮はしません。
6. **映像を複写して結合します。** 映像は符号化し直しません。
7. **結合後のファイルを検査します。** 映像のハッシュが元と同じか、音が遅れていないか、符号化後のピークが上限以内かを確かめます。
8. **人が聴いて決めます。** 測定で分かるのは、時刻、音量、欠陥の有無だけです。心地よいか、素材らしく聞こえるかは分かりません。

次の関数は、布の動きの山ごとに衣擦れを 1 つ置き、-21 LUFS の WAV を書き出します。

```rust
use std::io;
use symplect3d::audio::{
    save_wav_at_loudness, Listener, LoudnessMeasure, LoudnessTarget, Sfx, SfxParams, Sound,
    SoundEvent, SoundTimeline,
};

/// 布の動きの山。山の時刻（秒）、前後の谷の間隔（秒）、山の速さ（m/s）。
struct Stroke {
    peak: f64,
    valley_to_valley: f32,
    speed: f32,
}

/// `fastest` は、映像全体で最も速い山の速さ。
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
        // 衣擦れは長さの 35～50 % で最も速い。42 % の位置を動きの山に合わせる。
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

結合と検査は FFmpeg でできます。2 つの `streamhash` が同じなら、映像は 1 ビットも変わっていません。

```bash
ffmpeg -i film.mp4 -i mix.wav -map 0:v:0 -map 1:a:0 -c:v copy -c:a aac -b:a 320k -movflags +faststart dubbed.mp4
ffmpeg -v error -i film.mp4 -map 0:v -c copy -f streamhash -
ffmpeg -v error -i dubbed.mp4 -map 0:v -c copy -f streamhash -
ffmpeg -hide_banner -nostats -i dubbed.mp4 -map 0:a -af ebur128=peak=true -f null -
```

**同期は、同じ種類の量どうしで比べます。** 布の速さと音の包絡線のように時間変化を並べ、山の位置のずれと、区間全体の相互相関の遅れを測ります。音の立ち上がりと速さの山のように別の量を比べると、ずれていないものを遅れと判定したり、その逆が起きたりします。出来事の一覧を [`examples/falling_stones.rs`](../examples/falling_stones.rs) と同じ形式の JSON でも書き出せば、`scripts/sound_sheet.py` で波形に時刻を重ねて描けます。

水音と衣擦れを付けた実例、設定値、失敗と直し方、空間オーディオ版の書き出しは、[着衣ソフトボディ Tips](../prompts/dressed-softbody-tips.ja.md) の Tip 5 にまとめました。

## 9. 確認した範囲

2026-12-30 に、symplect3d 0.4.0 を対象に確認しました。

| 項目 | 状況 |
| --- | --- |
| 上記の Rust コード | 別のクレートでコンパイルして実行 |
| 凹凸を含め、Beauty 側の表面だけを変えても Clay が変わらないこと | 小さなテストシーンで確認 |
| `check_solid` が面積ゼロの三角形、内向きの面、開いたメッシュを拒否すること | テスト用の立方体で確認 |
| 上記エージェントの画像生成 | 提供元のページで確認。**実際には未試行** |
| symplect3d の画での画像生成テクスチャ（継ぎ目と陰影除去を含む） | **試験的。未試行** |
| 掲載サイトのライセンス表記 | 各ページ、またはその検索結果の抜粋で確認。このページの作成では素材を 1 つもダウンロードしていません |

第 8 節は、2027-01-01 に、`main` のコミット `b0fdd8b` を対象に確認しました。

| 項目 | 状況 |
| --- | --- |
| `dub` 関数 | 別のクレートでコンパイルして実行。書き出した WAV は -21.0 LUFS |
| FFmpeg のコマンド | 34 秒の映像で実行。映像のハッシュは変わらず、音の遅れもなし |
| 完成した音の聞こえ方 | **人の耳では未確認**。測定のみ |
