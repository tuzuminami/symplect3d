# 作例の依頼文

[English](README.md) | 日本語 | [简体中文](README.zh-CN.md)

作例名から[全 14 作の再現用レシピ](recipes.ja.md)に移れます。いずれも新たに書いたものです。隣の列には、実在した依頼文のうち残っているものを、削除箇所を示して載せています。

リポジトリそのものの出発点になった依頼文は、[抽象版](origin/README.ja.md)をご覧ください。原文ではなく、短く書き直したものです。

## 磯と砂浜

オーナーの作品は、専用のページ「[オーナーの作品の依頼文](owner-works/README.ja.md)」にまとめています。どの枠にも、Mac で動くエージェントに必要なことがすべて入っています。自分で手順を進めるときや、先に小さなシーンを試すときは、[macOS の準備と書き出し](setup-macos.ja.md)を見てください。

| 絵 | 作品と再現用レシピ | 依頼文（原文） | 雛形 |
|---|---|---|---|
| <img src="../docs/images/work-breaker.jpg" width="240" alt="黒く濡れた岩に砕ける波しぶき"> | [磯: 岩に砕ける波](owner-works/README.ja.md#岩に砕ける波) | [磯](originals/rocky-shore.md) | [雛形](templates/rocky-shore.ja.md) |
| <img src="../docs/images/work-surf-edge.svg" width="240" alt="透明な浅瀬と小石の上で巻く小さな波"> | [砂浜: 波打ち際](owner-works/README.ja.md#波打ち際) | [冬の浜](originals/winter-shore.md) | [雛形](templates/sandy-beach.ja.md) |

**ほかの作品**　[雪の海岸](owner-works/README.ja.md#雪の海岸) · [雪と砂](owner-works/README.ja.md#雪と砂) · [夕方の波](owner-works/README.ja.md#夕方の波) · [電柱と夕焼け雲](owner-works/README.ja.md#電柱と夕焼け雲)

## 絵と依頼文の対応

| 絵 | 作例と再現用レシピ | 依頼文（原文） | 雛形 |
|---|---|---|---|
| <img src="../docs/images/gallery/01-shoreline.jpg" width="240" alt="波打ち際の接写"> | [01 波打ち際の接写](recipes.ja.md#01-波打ち際の接写) | [水と氷](originals/water.md) | [雛形](templates/shoreline.ja.md) |
| <img src="../docs/images/gallery/02-coast.jpg" width="240" alt="海岸の世界"> | [02 岩礁の海](recipes.ja.md#02-岩礁の海) | [水と氷](originals/water.md) | — |
| <img src="../docs/images/gallery/03-tropical.jpg" width="240" alt="透き通る南国の浅瀬"> | [03 南国の浅瀬とコースティクス](recipes.ja.md#03-南国の浅瀬とコースティクス) | [水と氷](originals/water.md) | [雛形](templates/clear-shallows.ja.md) |
| <img src="../docs/images/gallery/04-shampoo.jpg" width="240" alt="シャンプーの泡としずく"> | [04 シャンプーの泡としずく](recipes.ja.md#04-シャンプーの泡としずく) | [動き](originals/motion.md) | [雛形](templates/foam-and-drops.ja.md) |
| <img src="../docs/images/gallery/05-rocks.jpg" width="240" alt="転がる岩"> | [05 転がる岩](recipes.ja.md#05-転がる岩) | [動き](originals/motion.md) | — |
| <img src="../docs/images/gallery/06-avalanche.jpg" width="240" alt="雪崩"> | [06 粉雪の雪崩](recipes.ja.md#06-粉雪の雪崩) | [動き](originals/motion.md) | [雛形](templates/avalanche.ja.md) |
| <img src="../docs/images/gallery/07-glacier.jpg" width="240" alt="氷河の崩落"> | [07 氷河の崩落](recipes.ja.md#07-氷河の崩落) | [水と氷](originals/water.md) | [雛形](templates/glacier-calving.ja.md) |
| <img src="../docs/images/gallery/08-cloth.jpg" width="240" alt="布の落下"> | [08 落ちる絹布](recipes.ja.md#08-落ちる絹布) | [ソルバー](originals/solvers.md) | [雛形](templates/cloth.ja.md) |
| — | [09 強風に舞う落ち葉](recipes.ja.md#09-強風に舞う落ち葉) | [ソルバー](originals/solvers.md) | — |
| <img src="../docs/images/gallery/10-translucent.jpg" width="240" alt="肌と蝋の透け感"> | [10 肌と蝋の透け感](recipes.ja.md#10-肌と蝋の透け感) | [ソルバー](originals/solvers.md) | — |
| <img src="../docs/images/gallery/11-waterfall.jpg" width="240" alt="滝"> | [11 庭園の滝](recipes.ja.md#11-庭園の滝) | — | — |

**公開 Rust 作例からの再現用レシピ**　[水風船の破裂](recipes.ja.md#水風船の破裂) · [庭のナメクジ](recipes.ja.md#庭のナメクジ)

**別に制作した 15 秒動画の再現用レシピ**　[雨のウッドデッキのナメクジ](recipes.ja.md#雨のウッドデッキのナメクジ)

この表のどの依頼にも[共通ルール](originals/common-rules.md)が適用されています。滝を指定した依頼文は残っていません。[見落とされた用途の調査](originals/waterfall-survey.md)が出発点で、そのような用途についてのオーナーの質問を受けて作られました。09 は静止画のみです。4K の 1 フレームに 14.6 秒かかり、動画は約 73 分になる見込みだったため、制作を見送りました。

## 使い方

再現用レシピは枠内の文章をコピーしてください。準備コマンド付きの詳しい雛形を使う場合は、次の手順で進めます。

1. [雛形](templates/)を選びます（[日本語](templates/shoreline.ja.md)と[英語](templates/shoreline.md)があります）。
2. 線より下を AI エージェントに渡します。大きさ、題材、上限は自由に変えてください。
3. 準備のコマンドを実行させ、画像をご自身でも見て、直してほしい点を伝えます。

雛形は経験を元に書き起こしたものです。[originals](originals/) にあるのが実際の依頼文（日本語。オーナーの作品の分は主に英語）で、ローカルのパス、担当の割り振り、締め切り、ロックの手順を除いただけです。除いた箇所は `[…]` で示しています。

## 良い依頼に共通すること

1. **実寸と重力加速度を決める。** 動きの依頼で指定しました。04 のしずくは自由落下のテストで 9,818 mm/s²、06 の雪の板は平均 4.43 m/s² で滑りました。
2. **画像を開いて足りない点を書き出させ、回数の上限を付ける。** 共通ルールでは、動画1本につき最大8回としました。ただし、それだけでは足りませんでした。02 の爆発のように見えるしぶきに気付いたのは本番の描画中でした。8回の見直しでは、その時刻を等倍で見ていなかったためです。05 と 06 では上限の8回も超えました。
3. **制作に関わっていない担当に、自己評価を読ませずに検証させる。** [レビューの依頼](originals/review.md)がこれです。布の最初の版は、ひだののこぎり状の縁と床の透けで C 評価でした。布は描き直しましたが、再レビューはしていません。
4. **エンジンに無い機能は自作を認め、記録させる。** この方法で動画が完成しました。水の検証クレートだけで Rust 11,784 行です。エンジン単体でできることではありません。
5. **決定論とテストを求める。** スレッド数を変えてもフレームは一致し、氷河に四角い穴を開ける高速化の不具合は本番前に直し、テストを追加しました。
6. **QA の数値だけを信じない。** トーンマップの上限が約 252 のため白飛びの件数は常に 0 になり、250 以上の画素を別に数えました。03 では Clay の水面が不透明なため、海底は QA で確かめられていません。

うまくいかなかった点もあります。「最高水準の質感」という指示だけでは質は保証されませんでした（10 は大部分が不透明で何の物体か分かりにくく、C 評価です）。04 と 06 にはモーションブラーがありません。05 と 06 は、直すと時間の上限を超えるため、分かっていた乱れを残しました。動きの動画（04〜06）の確認は静止画と連続フレームで行い、実時間の再生では確かめていません。

## 使ったモデル

実行記録で確認した内容です。

| 担当した作業 | モデル | effort |
|---|---|---|
| 01、02、03、07（水と氷） | Claude Opus 5.6 | max |
| 04、05、06（動き） | Claude Opus 5.6 | max |
| 11（滝） | Claude Opus 5.6 | max |
| 08、10（ソルバー。08 の描き直しを含む） | Claude Sonnet 5.5 | medium |
| 独立レビュー | Claude Opus 5.6 | max |

08 と 10 はモデルだけでなく題材も違うため、評価の差をモデルの差とは読まないでください。

## 絵の出どころ

作例は、symplect3d のコミット `b95e091`（v0.1.0）の `render::Scene` を実装した検証用クレートの作品です。水、氷、粉雪などの陰影と物理の多くは作例側で自作したもので、**そのソースはこのリポジトリにありません**。同じ依頼文を渡しても、同じ絵は出ません。10 の抽象的な指を除き、人の体は描いていません。画像は 4K 静止画を幅 1600px に縮小したものです。

## 選んだフレーム

独立レビューの評価（A: そのまま公開できる、B: 目立つ難点が1〜2個、C: 作り直しが必要）：

| 作例 | フレーム | レビュー評価 |
|---|---|---|
| 01-shoreline | 0 | B |
| 02-coast | 240 | A |
| 03-tropical | 149 | B |
| 04-shampoo | 109 | A |
| 05-rocks | 145 | A |
| 06-avalanche | 190 | B |
| 07-glacier | 170 | B |
| 08-cloth | 149 | C \* |
| 10-translucent | 149 | C |
| 11-waterfall | 112 | A |

\* 08 の評価は、描き直す前の版に対するものです。

別のレンダラーで作られたオーナーの作品は [owner-works](owner-works/README.ja.md) にあります。
