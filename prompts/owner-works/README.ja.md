# オーナーの作品の依頼文

[English](README.md) | 日本語 | [简体中文](README.zh-CN.md) | [依頼文の一覧](../README.ja.md)

オーナーの作品6点と、それぞれの再現用レシピです。問い合わせの多い磯と砂浜には、準備のコマンドと受け入れ条件まで入った詳しい雛形も用意しました。

- **磯**: [雛形](../templates/rocky-shore.ja.md) · [短いレシピ](#岩に砕ける波)
- **砂浜**: [雛形](../templates/sandy-beach.ja.md) · [短いレシピ](#波打ち際)

| 絵 | 作品とレシピ | 依頼文（原文） | 雛形 |
|---|---|---|---|
| <img src="../../docs/images/work-breaker.jpg" width="240" alt="黒く濡れた岩に砕ける波しぶき"> | [岩に砕ける波](#岩に砕ける波) | [磯](../originals/rocky-shore.md) | [雛形](../templates/rocky-shore.ja.md) |
| <img src="../../docs/images/work-surf-edge.svg" width="240" alt="透明な浅瀬と小石の上で巻く小さな波"> | [波打ち際](#波打ち際) | [冬の浜](../originals/winter-shore.md) | [雛形](../templates/sandy-beach.ja.md) |
| <img src="../../docs/images/work-winter-shore.jpg" width="240" alt="山並みの下の雪の浜に寄せる波"> | [雪の海岸](#雪の海岸) | [冬の浜](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-snow-edge.jpg" width="240" alt="濡れた砂の上で解ける雪の縁"> | [雪と砂](#雪と砂) | [冬の浜](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-sunset-waves.svg" width="240" alt="波頭を透かす低い太陽"> | [夕方の波](#夕方の波) | [冬の浜](../originals/winter-shore.md) | — |
| <img src="../../docs/images/work-evening.jpg" width="240" alt="夕焼け雲を背にした電柱と電線"> | [電柱と夕焼け雲](#電柱と夕焼け雲) | [電柱と雲](../originals/pole-clouds.md) | — |

## 原文と、新しく書いたもの

- **レシピと雛形は新しく書いたものです。** 依頼文、報告、修正の記録を元に、後からまとめました。
- **原文は、実際の依頼文の抜粋です。** GrokBot が、動画を作るエージェントに宛てて、主に英語で書きました。オーナーの言葉は日本語の引用で残っています。省いた箇所は `[…]` で示しています。
- **動画は symplect3d で作ったものではありません。** 作品の系統ごとに専用の Rust レンダラーがあり、このリポジトリには入っていません。同じ依頼をしても、同じ絵にはなりません。砕ける波、しぶき、海の泡は、自分のシーンのコードで書く必要があります。

枠内を丸ごと、Mac で動かしているエージェントに渡してください。枠の中だけで完結します。絵の内容、エンジンにない部分の作り方と出発点の値、macOS の準備、プレビューから本番の描画、音、MP4 までのコマンドが入っています。人が読む手順と、先に試せる小さなシーンは、[macOS の準備と書き出し](../setup-macos.ja.md)にあります。数値は動画のコードと報告から取りました。それでも、同じ絵にはなりません。どのレシピも Beauty と Clay を1フレームで切り替えます。切り替えには、`clay_windows` を自分で指定した `render::TimelineSchedule` を使います。コマンドラインにあるのは、30秒の固定の構成だけです。

## 岩に砕ける波

```text
作品「岩に砕ける波」を、火山岩の磯に寄った一続きのマクロ映像にする。
symplect3d を使い、別のクレートに Rust のシーンを作る。
屈折は examples/clear_water.rs を参考にする。
しぶきの計算は自作する。岩と衝突する3次元の粒子と、約 1 mm の格子を使う。
ぎざぎざで孔の多い玄武岩の岩棚を、24 cm 離れて 25° 見下ろし、幅 23 cm で写す。
海は右から寄せる。再生は実際の約 1/9 の速さ。
強さの違う3回の波が、膜と 0.3〜5 mm の水滴に裂け、引いていく。
濡れた岩は暗く艶やかに、乾いた岩は艶なしにする。
水中に 7〜36 mm の白っぽい石を約30個、不揃いにまとめて置く。
水の色は、屈折した光路の長さから計算する。泡は塊に集め、間に透明な水を見せる。
計算領域の外まで水面を続け、箱の壁を見せない。
画素が覆う広さで光をならし、濡れた岩のちらつきを抑える。どちらも等倍で確かめる。
F270–449 と F690–779 は、同じ形のまま1フレームで艶のない灰色の Clay に切り替える。
音は計算した衝突から合成する。
まず 640×360 で確かめる。完成版は 900 フレーム、3840×2160、30 fps の MP4。
要所の Beauty と Clay の PNG、実行コマンド、近似、確認できなかった点を添える。

== エンジンにないものを作る ==
元の動画は専用のレンダラーで作った。以下はその方法と、出発点になる値。自分の
クレートに書き、近似はコメントに残し、絵を見て調整する。
- 単位：1 SU = 144.4 mm、1 TU = 0.38 秒とし、計算の中でも重力を 9.81 のままにする。
  映像の1フレームは実時間 3.62 ms、つまり 0.0095 TU。以下、SU と TU は計算上の
  単位、ほかは実寸。
- 水の計算：領域は 292×246×118 mm、1.07 mm の格子で 282×234×114。食い違い
  （MAC）格子に、1セル8個の粒子をずらして置く。粒子は位置、速度、速度勾配の3行、
  乱れ、水から離れてからの分割ステップ数を持つ。APIC に FLIP の差分を足して受け
  渡す。粒子は並列の計数ソートで列ごとに並べる。1フレームを2〜3回に分け、
  本番前に90フレーム進める。
- 圧力：マルチグリッドを前処理にした共役勾配法。相対残差は 0.002 以下（約12回）。
  自由表面までの距離（0.12〜1 に制限）と、セルの角で求めた岩の符号付き距離を使う。
  速度は空気と岩の中へ延長する。水面は半分の格子（0.53 mm）のレベルセットにする。
- 寄せ波：開いた側を、波頭の時刻、高さ、半幅、引きの深さを持つ波で動かす。
  形は a(1−k·s²)·exp(−s²)、k は波頭の前で約2.3、後で1.5。流速は浅水の関係から
  求め、外側の帯で粒子を足し引きする。主な衝突では、むらのある扇状の
  速度（0.9〜1.0 SU/TU、減衰 0.022 TU）と、巻き込んだ空気に当たる短い
  発散（約 0.03 TU）を加える。
- 岩：岩棚、入り江、岬、奥の壁の平面図を手で決める。符号付き距離をノイズで歪め、
  段、溝、深い切れ込みのある高さに直す。次に、地層、目地を開けてセルごとにずらし
  傾けた塊、縁の鋭い椀形の孔のまとまり、欠けと小片で変位させる。レンズの
  側へ 40° 傾けた面の上の高さとして保存し、張り出しを残す。衝突と描画に同じ面を使う。
- 水滴：発生源は3つ。裂けた膜は水滴を散らす（半径は対数正規分布、中央値 0.00062 SU、
  σ 0.55）。0.5 SU/TU を超える正面衝突は細かい飛沫を飛ばす（中央値 0.0005 SU）。
  裂けた縁からは短い噴流（指）が出る。寿命 0.014〜0.084 TU、間隔 0.0024〜0.007 SU、
  新しいものは1フレーム最大1,800本で、数珠状の水滴と少しの小滴を残す。間隔を
  空けないと、櫛のように平行に並ぶ。重力と抵抗 v ← v/(1 + 0.00024/r·|v|·dt) を
  与える。1.1 SU/TU を超えて岩に当たった水滴は2つに割る。山では 25,000〜75,000 個に
  なる。
- 泡：1つの粒子リストに、飛沫、泡、気泡、岩への付着の4状態を持たせる。水面近くで
  乱れの強い所に泡と気泡を作る。気泡は 0.07 + 90r、最大 0.24 SU/TU で昇る。泡の
  寿命は 0.5〜5.9 TU で、孤立したものは短くする。混み合った泡は密度の勾配に沿って
  外へ押す。押さないと線につぶれる。
- レース状の泡：泡の量を 0.7 mm（0.005 SU）の格子に集める。模様の座標を2組、流れで
  運び、それぞれ重みが0の瞬間に54フレームごとに作り直す。気泡のタイルを量のしきい
  値で切ると、薄くなるにつれ、塊、レース、糸、単独の気泡へ変わる。透明な窓を
  空けるには、覆い 1−exp(−量) を狭いぼかしと広いぼかしで比べる。砕ける前線は残し、
  静かな水面の散った粒子は 4% に減らし、55% をレースへ移す。
- さざ波：0.29 mm（0.002 SU）の格子 1,024² の高さ場を重ねる。落ちた水滴がくぼみを
  残す。波はフーリエ空間で厳密に進め、傾きを細かい法線に使う。
- 水の色：屈折率 1.333。画素ごとに屈折光線を1本追い、当たった点を保存して、
  Beauty、Clay、形状の検査値で共有する。吸収は1 m あたり (44.7, 17.7, 20.2)、
  白っぽい石へ届く光路は (14.1, 11.1, 12.9)。どちらも意図した誇張。s 偏光の
  反射を 80% 除く。これらの効果は光路の最初の 1〜5 mm で徐々に効かせ、薄い膜を
  濁らせない。コースティクスは、水面の2階微分（5セル幅）から面積比を求め、3倍に
  誇張し、上限を 3.6 にする。以上で、底から届く光の割合は約 10% から 39〜53% に
  増えた。
- 白っぽい石：少し角張った楕円体を30個、光線との交点は解析的に求める。6群に分けて
  手で置く。大半は 7〜20 mm、1個だけ 36 mm。それぞれ 24〜42% を埋め、中心の間隔は
  半径の和の 0.96 倍以上、最も低い水位でも 4.3 mm 以上の水をかぶせる。アルベドは
  白 (0.66, 0.68, 0.67)、薄い灰 (0.47, 0.49, 0.50)、灰 (0.29, 0.32, 0.32)。暖色は
  水中でオリーブ色に見えるので使わない。
- カメラ：衝突点から 240 mm、26.5° 見下ろし、垂直画角 18.8°、f/20。奥行きを
  考えたぼかしを使う。
- 検査で分かった直し方：箱の手前の縁より先まで水面を続けるか、鏡写しにする。壁の
  映るフレームは 900 中 560 から 0 になった。下に水がない所に積もる泡は
  平らにする。並列処理での小数の合計は順番を固定する。固定しないと、検査値が
  実行ごとに変わる。作り直したデータは新しいフォルダへ書き、計算結果の保存先には
  上書きしない。
- 元の作品の負荷：900フレームで計算 1,568 秒、保存データ 11 GB、粒子は
  最大1,130万個。4K の描画は Beauty が1枚 2.8 秒、Clay が 1.6 秒。いずれも Linux の8
  コアで、専用レンダラーを使った値。メモリの少ない Mac では 2 mm の格子から始める。

== 準備（macOS、zsh） ==
最初に xcode-select -p、cargo --version（1.85 以上）、ffmpeg -version を確かめる。
足りないものがあれば、下の該当する行を私に示して待つ。勝手にインストールしない。
入れた後は、Homebrew のインストーラが最後に示す手順を行い、ターミナルを開き直す。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

続いて空のフォルダで次を実行する。最初の cargo コマンドで beauty_0000.png と
clay_0000.png ができ、qa.json が "pass": true になること。残りは、エンジンの隣に
自分のクレートを作る。以後はそのクレートの中で作業し、エンジンは変更しない。
作例は ../symplect3d/examples にある。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../waves-on-rocks
cp Cargo.lock ../waves-on-rocks/
cargo add --manifest-path ../waves-on-rocks/Cargo.toml --path .
cd ../waves-on-rocks
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== プログラム ==
- simulate --end N --cache DIR は、1フレームに1ファイルを書く。同じシードなら同じ
  ファイルになる。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。B は含まない。
- フレームごとに beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json を書き、
  最後に cut_NNNN.png を作る。cut は、切り替え版で映す方へのハードリンク。
  --resume 1は、cut のあるフレームを飛ばす。
- render::Scene を実装する。描画は try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())。
  これで Beauty と Clay が一次ヒットを共有する。ぼかしのレンズは RenderOptions に
  入れる。
- QaReport::evaluate(name, frame, &pair).pass が false なら、エラーで止める。
  ベクトルは symplect3d::glam を使う。
- 切り替え: TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(270,
  450), (690, 780)] }。区間の終わりは含まない。
- audio [--cache DIR] --out FILE.wav は、絵と同じ計算結果から作った 30 秒、
  48 kHz のステレオを audio::save_wav で書く。
- 同じフレームを RAYON_NUM_THREADS=1 と全スレッドで描き、PNG が一致すること
  （cmp で比べる）。

== 描画と書き出し ==
自分のクレートの中で、1つずつ実行する。絵を見てから次へ進む。全編の時間と
ディスク容量を 4K の数フレームから見積もり、始める前に私に確認する。途中で
止まったら、同じ行をもう一度実行する。コードを変えた後は、新しいフォルダへ書き
出す。--resume 1 は古いフレームを残すため。

cargo run --release -- simulate --end 900 --cache out/cache
cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 270 --end 271 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 9,15,23,26 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**効く理由**　センチメートルで寸法を決めると、水滴、格子、再生速度が決まります。白っぽい石は、水の透明さを見せます。途中の絵を見たオーナーの要望で入れました。

**版**　3つあります。最初の版（15秒）は潮の通る水路を見下ろす絵で、Clay へは徐々に変わりました。2番目（15秒）は岩に寄り、1フレームの切り替えになりました。3番目（30秒）は、さらに約 5.7 倍寄っています。公開中の絵は、修正後の3番目の版の F270 です。

**直した点**　3番目の版は、最終検査で一度不合格になりました。左下に計算領域の壁が映り、白いはずの石が緑に見えたためです。水面を領域の外まで続け、石に届く光の吸収を弱めました。後者は演出で、物理どおりではありません。

[雛形](../templates/rocky-shore.ja.md) · [clear_water.rs](../../examples/clear_water.rs)

**試すなら**　横幅を 2 m に広げ、格子を 6 mm、再生を実際の速さにして、2つの岩棚の間の水路をのぞき込みます。

## 波打ち際

```text
作品「波打ち際」を、砂浜に寄った一続きの映像にする。
symplect3d を使い、別のクレートに Rust のシーンを作る。
examples/open_sea.rs と examples/clear_water.rs を参考にする。
遡上は自作する。格子 2 cm の2次元の浅水流を沖の小さな波で動かし、
最初のフレームの前に 14 秒進めておく。
砂の上 0.5 m、67 mm のレンズで、水際に沿って 0.4 m 滑らせる。
水平線は入れず、画面の下端に幅 0.6 m の砂を写す。
小さな波を、別に作った薄い膜として巻かせ、水滴に砕く。
透明な水を砂と半ば埋まった小石の上に走らせ、レース状の泡を残して引かせる。
カメラの近くでは気泡を一つずつ描く。
砂が暖かい空を映すのは、水が砂粒より上にある間だけ。その後は暗いまま艶を失う。
太陽は波の奥の高度 5° に置き、空からは冷たい光を当てる。
巻く波、水の先端、水の引いた砂を等倍で確かめる。伸びた気泡、水際の縞、
灰色の斑、1フレームで消える波を直す。
F150–254 は、同じ形のまま1フレームで艶のない灰色の Clay に切り替える。
音は計算した波から合成する。
まず 640×360 で確かめる。完成版は 450 フレーム、3840×2160、30 fps の MP4。
要所の Beauty と Clay の PNG、実行コマンド、近似、確認できなかった点を添える。

== エンジンにないものを作る ==
元の動画は専用のレンダラーで作った。以下はその方法と、出発点になる値。自分の
クレートに書き、近似はコメントに残し、絵を見て調整する。
- 遡上：非線形の浅水方程式を、2 cm の格子 1040×512 で解く。MUSCL 再構成、底での
  静水圧再構成、HLL 流束、SSP-RK2、1フレーム14分割。水深 1.5 mm 未満は乾きとする。
  浜の勾配は約 0.118。水際の 0.45〜1.55 m 沖に急な段、低い砂州の裏に浅い溝を置く。
  汀線は視線に対して 40°。
- 沖の波：JONSWAP スペクトル、γ 3.3、有義波高 0.36 m、ピーク周期 2.65 秒。
  8.3 m 沖から始まる緩和域で、計算結果をこの波へなじませる。F000 の前に14秒進め、
  途中の状態を保存する。
- 砕け方：砕けの強さ = smoothstep(2.6, 8 /s, 収束) × smoothstep(0.16, 0.85, 傾き) ×
  smoothstep(8, 30 mm, 水深)。1フレームに3回調べる。これを、寿命の違う場に入れる。
  白い巻き 0.38 秒、濃い泡 0.95 秒、レース 2.3 秒（薄い膜では ×0.65）、巻き込んだ
  空気 1.25 秒、取り残された泡 0.9 秒、濡れた艶 3.2 秒。
- 巻く波：格子の列ごとに、高さ 4.5 cm 超、傾き 0.7 超の段を探す。差が 7.5 cm 未満の
  隣どうしをつなぎ、14列以上続くものを波頭の線として、線に沿ってならす。各線から、
  波に対して 0.9 m/s で薄い膜を投げ出す。落ち幅は 9.81/(2·0.9²)·x²。縁はノイズで
  裂き、5.5 mm の丸い縁を付け、波頭につながらない破片は捨てる。探索範囲の端に届く
  前に薄くして消す。
- 水滴：直径は、乱数 u から 0.6 mm · u^(−1/2.3) とし、上限 4.6 mm。膜の縁、落ちた
  線、進む波の先端から飛ばす。重力、Schiller–Naumann の抵抗、対数分布の風を
  与える。露光は 1/2000 秒。
- 泡の模様：模様の座標を2世代、約 18 cm でならした流れで運ぶ。それぞれ 1.6 秒続き、
  半周期ずらし、作り直すときの重みは0にする。穴は、ボロノイの縁の距離（F2−F1）と
  ノイズを混ぜて標準正規分布にそろえ、probit(1−覆い) で切って作る。模様の大きさは
  約 13 cm。
- 気泡：間隔 16、7.4、3.7、2.0 mm、半径 3.2〜6.6、1.7〜3.4、1.0〜1.9、0.6〜1.1 mm の
  4群。高さが半径の 0.88 倍のドームにする。半径4画素を超える気泡は、フレームごとに
  一度、丸ごとの物体として16画素角のタイルに登録し、セルの境で切れないようにする。
  白い泡と気泡は同じ割合で薄くし、模様が伸びた所では描かない。
- 水と砂：吸収は1 m あたり (1.01, 1.31, 3.64)。泡 (0.93, 0.865, 0.775)、濡れた
  砂 (0.186, 0.126, 0.088)。偏光した反射を 62% 除く。砂粒は 160 mm 角、1,024² の
  タイルをミップマップで読む。屈折で拡大される所では、底のフィルターを横へ広げる。
- 水面の求め方：撮像面を垂直に保つと、画像の1列が1枚の鉛直面に収まる。その面を
  手前から奥へ約0.6画素ずつ進み、覆う割合を正確に足す。最も近い水より手前から
  始める。三角形メッシュと BVH など、ほかの正確な方法でもよい。
- 検査で分かった直し方：遠い水に金色の輪と縫い目のような点が出た。急な面ではさざ
  波を角度で傾け、傾きを画素の広さでならし、残りを粗さに移す。水際に縞が出た。
  水面を砂へ滑らかに沈める。水の引いた砂に灰色の斑が出た。白さと気泡を一緒に薄くする。
- 音：波の砕け、走る水、はじける泡の音量を、砕けの強さ、先端の速さ、消える気泡から
  決める。半径 R m の気泡は 3.26/R Hz で鳴る。
- 元の作品の負荷：4K の1フレームに 4.15 秒。Linux の8コアで、専用レンダラーを
  使った値。

== 準備（macOS、zsh） ==
最初に xcode-select -p、cargo --version（1.85 以上）、ffmpeg -version を確かめる。
足りないものがあれば、下の該当する行を私に示して待つ。勝手にインストールしない。
入れた後は、Homebrew のインストーラが最後に示す手順を行い、ターミナルを開き直す。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

続いて空のフォルダで次を実行する。最初の cargo コマンドで beauty_0000.png と
clay_0000.png ができ、qa.json が "pass": true になること。残りは、エンジンの隣に
自分のクレートを作る。以後はそのクレートの中で作業し、エンジンは変更しない。
作例は ../symplect3d/examples にある。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../surf-edge
cp Cargo.lock ../surf-edge/
cargo add --manifest-path ../surf-edge/Cargo.toml --path .
cd ../surf-edge
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== プログラム ==
- simulate --end N --cache DIR は、1フレームに1ファイルを書く。同じシードなら同じ
  ファイルになる。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。B は含まない。
- フレームごとに beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json を書き、
  最後に cut_NNNN.png を作る。cut は、切り替え版で映す方へのハードリンク。
  --resume 1は、cut のあるフレームを飛ばす。
- render::Scene を実装する。描画は try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())。
  これで Beauty と Clay が一次ヒットを共有する。ぼかしのレンズは RenderOptions に
  入れる。
- QaReport::evaluate(name, frame, &pair).pass が false なら、エラーで止める。
  ベクトルは symplect3d::glam を使う。
- 切り替え: TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }。区間の終わりは含まない。
- audio [--cache DIR] --out FILE.wav は、絵と同じ計算結果から作った 15 秒、
  48 kHz のステレオを audio::save_wav で書く。
- 同じフレームを RAYON_NUM_THREADS=1 と全スレッドで描き、PNG が一致すること
  （cmp で比べる）。

== 描画と書き出し ==
自分のクレートの中で、1つずつ実行する。絵を見てから次へ進む。全編の時間と
ディスク容量を 4K の数フレームから見積もり、始める前に私に確認する。途中で
止まったら、同じ行をもう一度実行する。コードを変えた後は、新しいフォルダへ書き
出す。--resume 1 は古いフレームを残すため。

cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 180 --end 181 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**効く理由**　画面の横幅をメートルで決めるので、主役が風景に埋もれません。この作品も、最初の絵は引きすぎで、構図を取り直しました。

**絵について**　F180 です。元の作品では、右下に雪の縁も写ります。

[雛形](../templates/sandy-beach.ja.md) · [open_sea.rs](../../examples/open_sea.rs) · [clear_water.rs](../../examples/clear_water.rs)

**試すなら**　水はそのままで、低い太陽を高い太陽に、砂を白い砂に替えます。

## 雪の海岸

```text
作品「雪の海岸」を一続きの映像にする。
symplect3d を使い、別のクレートに Rust のシーンを作る。
examples/open_sea.rs と examples/horizon_haze.rs を参考にする。
遡上、砕ける波、泡は自作する。
高さ 1.7 m、水平画角 62° で、岸に沿って 0.8 m ゆっくり進む。
吹きだまった雪、水を含んだ雪、濡れた茶色の砂、小さな波を一つの場所につなげる。
雪の起伏、吹きだまり、泡の穴は、大きさを約 13 cm にそろえる。
太陽は右の高度 5° に置き、雪の面をかすめて照らす。
画面の外の暖かい雲で、濡れた砂を色づける。
重なる山並みは霞に溶かし、左を冷たく、右を暖かくする。
雪と泡を見比べる。雪は冷たい色、泡は暖かめで穴が多い。
繰り返しに見える吹きだまり、最初の数フレームの暗い斑、急に変わる泡を確かめる。
F270–449 と F690–779 は、同じ形のまま1フレームで艶のない灰色の Clay に切り替える。
まず 640×360 で確かめる。完成版は 900 フレーム、3840×2160、30 fps の MP4。
要所の Beauty と Clay の PNG、実行コマンド、近似、確認できなかった点を添える。

== エンジンにないものを作る ==
元の動画は専用のレンダラーで作った。以下はその方法と、出発点になる値。自分の
クレートに書き、近似はコメントに残し、絵を見て調整する。
- カメラ：浜から 1.68 m、水平画角 61.8°。0.84 m 進みながら −1.7° から +1.3° へ
  向きを変える。太陽は高度 5°、右へ 41°。
- 水：非線形の浅水方程式を、3 cm の格子 832×352 で解く（MUSCL、静水圧再構成、HLL、
  1フレーム9分割）。11.2 m 沖から FFT の海へなじませる。繰り返しが見えないよう、
  43.0、31.7、9.1、1.61 m の4枚を重ねる。砂が濡れ、古い泡が残るまで、F000 の前に
  進めておく。
- 砕けと泡：砕けの強さ = smoothstep(3, 9 /s, 収束) × smoothstep(0.35, 1.35, 傾き) ×
  smoothstep(18, 50 mm, 水深)。白い巻き、濃い泡、レースを別の場に分け、寿命を
  約 0.4、1、2.3 秒にする。模様は2世代を運び、1世代は 1.25 秒。重みの変わる速さに
  上限を設ける。元の作品では、強く巻いた泡が約5フレームで別の模様に変わる所が残った。
- 共通の大きさ：吹きだまり、雪の風紋、泡の穴を、どれも 0.130 m を基準に作る。
- 雪の凹凸：波長ごとの RMS 高さ（mm）で帯域ノイズを足す。200→7.4、100→4.2、
  50→1.3、25→0.51、12.5→0.42、6.25→0.28、3.1→0.18、1.56→0.11。カメラに近いほど
  細かい、入れ子の格子に焼き込む。
- 雪の光：雪に届く光を、ガウス関数の和でにじませる。半径（mm）と重みは 0: 0.207、
  1.6: 0.075、5: 0.245、16: 0.293、50: 0.125、160: 0.055。陰の赤/青は 0.79 以上に
  保つ。下回ると青いプラスチックに見える。雪と砂の間に、暗めのシャーベット状の
  雪を 5〜30 cm 置く。
- 山とかすみ：稜線は 5.2、8.8、13.5、21 km に置く。L = B·exp(−τ) + A(方位)·(1 −
  exp(−τ))。A は −12° の冷たい色 (0.526, 0.624, 0.665) から +18° の暖かい
  色 (0.703, 0.610, 0.550) へ変わる。元の作品では、τ を麓より稜線で大きくした。
- 暖かい映り込み：映り込みだけに見える雲を画面の外に置く。位置は（方位、
  高度）(−28°,19°)、(−11.5°, 10.8°)、(17°, 17.5°)、(37°, 13°)、明るさは
  空の 1.5〜3.8倍。
- 細かなもの：1.4〜7 mm の水滴、風に飛ぶ雪の粒、約53,000個の小石。Clay の
  アルベドは、砂 0.46、雪 0.60、水 0.50、泡 0.74、水滴 0.80。
- 音：砕ける波、走る水、泡の音の大きさを、計算結果の7方向から取り、ステレオに
  配置する。

== 準備（macOS、zsh） ==
最初に xcode-select -p、cargo --version（1.85 以上）、ffmpeg -version を確かめる。
足りないものがあれば、下の該当する行を私に示して待つ。勝手にインストールしない。
入れた後は、Homebrew のインストーラが最後に示す手順を行い、ターミナルを開き直す。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

続いて空のフォルダで次を実行する。最初の cargo コマンドで beauty_0000.png と
clay_0000.png ができ、qa.json が "pass": true になること。残りは、エンジンの隣に
自分のクレートを作る。以後はそのクレートの中で作業し、エンジンは変更しない。
作例は ../symplect3d/examples にある。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../snowy-coast
cp Cargo.lock ../snowy-coast/
cargo add --manifest-path ../snowy-coast/Cargo.toml --path .
cd ../snowy-coast
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== プログラム ==
- simulate --end N --cache DIR は、1フレームに1ファイルを書く。同じシードなら同じ
  ファイルになる。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。B は含まない。
- フレームごとに beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json を書き、
  最後に cut_NNNN.png を作る。cut は、切り替え版で映す方へのハードリンク。
  --resume 1は、cut のあるフレームを飛ばす。
- render::Scene を実装する。描画は try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())。
  これで Beauty と Clay が一次ヒットを共有する。ぼかしのレンズは RenderOptions に
  入れる。
- QaReport::evaluate(name, frame, &pair).pass が false なら、エラーで止める。
  ベクトルは symplect3d::glam を使う。
- 切り替え: TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(270,
  450), (690, 780)] }。区間の終わりは含まない。
- audio [--cache DIR] --out FILE.wav は、絵と同じ計算結果から作った 30 秒、
  48 kHz のステレオを audio::save_wav で書く。
- 同じフレームを RAYON_NUM_THREADS=1 と全スレッドで描き、PNG が一致すること
  （cmp で比べる）。

== 描画と書き出し ==
自分のクレートの中で、1つずつ実行する。絵を見てから次へ進む。全編の時間と
ディスク容量を 4K の数フレームから見積もり、始める前に私に確認する。途中で
止まったら、同じ行をもう一度実行する。コードを変えた後は、新しいフォルダへ書き
出す。--resume 1 は古いフレームを残すため。

cargo run --release -- simulate --end 900 --cache out/cache
cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 530 --end 531 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 9,15,23,26 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**効く理由**　大きさをそろえると雪と水がなじみます。霞は、細部を増やさずに奥行きを出します。公開中のカラーの絵は F530 です。

[open_sea.rs](../../examples/open_sea.rs) · [horizon_haze.rs](../../examples/horizon_haze.rs)

**試すなら**　ほかは変えず、途中で雲に太陽を隠させます。

## 雪と砂

```text
作品「雪と砂」を、一続きの接写にする。
symplect3d を使い、別のクレートに Rust のシーンを作る。
examples/clear_water.rs と examples/lens_and_light.rs を参考にする。
砂の上 0.44 m、41 mm、f/6.3 で、解ける雪の縁に沿って 0.7 m ゆっくり進む。
ピントは 0.8〜1.6 m に合わせる。
雪の下を 3〜9 cm えぐる。その下に水を含んだ雪の帯、暗く濡れた砂、
寄せては引く薄い水を並べる。
氷の粒は 0.4〜1.9 mm。小石と枯れ枝は手で置く。
太陽は右 34°、高度 7.5°。雪のきらめきは少なく小さくする。
薄い縁を等倍で確かめる。折り紙のような雪、水際の縞、階段状の枝、
1フレームだけ光る雪煙を直す。
F150–254 は、同じ形のまま1フレームで艶のない灰色の Clay に切り替える。
まず 640×360 で確かめる。完成版は 450 フレーム、3840×2160、30 fps の MP4。
要所の Beauty と Clay の PNG、実行コマンド、近似、確認できなかった点を添える。

== エンジンにないものを作る ==
元の動画は専用のレンダラーで作った。以下はその方法と、出発点になる値。自分の
クレートに書き、近似はコメントに残し、絵を見て調整する。
- 水：非線形の浅水方程式を、15 mm の格子 468×322 で解く。1フレーム10分割、
  0.7 mm 未満は乾き。沖の波は水深 0.28 m で高さ 0.036 m、周期 1.55 秒とし、
  2.45 m 沖からなじませる。F000 の前に9秒進める。寿命は、白い巻き 0.24 秒、濃い
  泡 0.70 秒、レース 1.9 秒、取り残された泡 0.80 秒、濡れた艶 4.2 秒。
- 解ける縁：幅 118 mm と 47 mm の丸い欠けを2系列並べて雪を削り、14 mm の滑らかな
  最小値でつなぐ。52、14、6 mm のノイズで荒らす。縁の高さは 32〜89 mm、
  えぐれは 20〜95 mm。面に足す変位の傾きは 0.3 未満にする。超えると折り紙のように
  見える。
- シャーベット状の雪：幅 1.8〜21 cm の帯。32、12.5、5.8 mm の塊を混ぜ、雪より
  暗く、艶を強くする。
- 粒：氷の粒は 0.4〜1.9 mm。205 mm 角、1画素 0.2 mm のタイルに作る。砂粒は 0.3〜1.9
  mm で5種類の色。半径 4〜27 mm の小石37個と、枯れ枝を数本、手で置く。一部を埋め、
  接する所に影を付ける。
- 濡れた砂：砂の隙間の水と、その上の膜を別々に追う。反射率は、乾いた (0.225, 0.180,
  0.138) から、水を含んだ (0.080, 0.063, 0.051) まで。0.05 mm より薄い膜は
  描かない。水際に縞が出ないよう、2つ目の乾いたセルから先は、水面を 15 mm の
  格子ごとに 6 mm ずつ下げて描く。
- 光：太陽は高度 7.5°、右へ 34°。強さは空の光の約 1.4 倍。陰の赤/青は 0.60 以上に
  保つ。雪の中では、1〜160 mm の複数の半径で光を散らす。きらめきは 2〜6 mm の
  セルに置き、少なくする。
- 飛ぶ雪：最大7,500粒。薄いベールは、1フレームに動く距離（5〜8 cm）で平均する。
  平均しないと、1フレームだけ光る。
- レンズと Clay：ぼかしは、トーンマッピング前の線形の光で集める。Clay の
  アルベドは、砂 0.40、雪 0.56、水 0.44、泡 0.66、枝 0.50。

== 準備（macOS、zsh） ==
最初に xcode-select -p、cargo --version（1.85 以上）、ffmpeg -version を確かめる。
足りないものがあれば、下の該当する行を私に示して待つ。勝手にインストールしない。
入れた後は、Homebrew のインストーラが最後に示す手順を行い、ターミナルを開き直す。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

続いて空のフォルダで次を実行する。最初の cargo コマンドで beauty_0000.png と
clay_0000.png ができ、qa.json が "pass": true になること。残りは、エンジンの隣に
自分のクレートを作る。以後はそのクレートの中で作業し、エンジンは変更しない。
作例は ../symplect3d/examples にある。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../snow-and-sand
cp Cargo.lock ../snow-and-sand/
cargo add --manifest-path ../snow-and-sand/Cargo.toml --path .
cd ../snow-and-sand
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== プログラム ==
- simulate --end N --cache DIR は、1フレームに1ファイルを書く。同じシードなら同じ
  ファイルになる。
- render --start A --end B --width W --height H --samples S [--resume 1] [--cache
  DIR] --out DIR。B は含まない。
- フレームごとに beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json を書き、
  最後に cut_NNNN.png を作る。cut は、切り替え版で映す方へのハードリンク。
  --resume 1は、cut のあるフレームを飛ばす。
- render::Scene を実装する。描画は try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())。
  これで Beauty と Clay が一次ヒットを共有する。ぼかしのレンズは RenderOptions に
  入れる。
- QaReport::evaluate(name, frame, &pair).pass が false なら、エラーで止める。
  ベクトルは symplect3d::glam を使う。
- 切り替え: TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }。区間の終わりは含まない。
- audio [--cache DIR] --out FILE.wav は、絵と同じ計算結果から作った 15 秒、
  48 kHz のステレオを audio::save_wav で書く。
- 同じフレームを RAYON_NUM_THREADS=1 と全スレッドで描き、PNG が一致すること
  （cmp で比べる）。

== 描画と書き出し ==
自分のクレートの中で、1つずつ実行する。絵を見てから次へ進む。全編の時間と
ディスク容量を 4K の数フレームから見積もり、始める前に私に確認する。途中で
止まったら、同じ行をもう一度実行する。コードを変えた後は、新しいフォルダへ書き
出す。--resume 1 は古いフレームを残すため。

cargo run --release -- simulate --end 450 --cache out/cache
cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --cache out/cache --out out/preview
cargo run --release -- render --start 345 --end 346 --width 3840 --height 2160 --samples 8 --cache out/cache --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --cache out/cache --out out/full
cargo run --release -- audio --cache out/cache --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**効く理由**　濡れ方の違う3つの素材が狭い帯で接し、互いの違いを引き立てます。公開中のカラーの絵は F345 です。

[clear_water.rs](../../examples/clear_water.rs) · [lens_and_light.rs](../../examples/lens_and_light.rs)

**試すなら**　水を含んだ雪から水へ、ピントをゆっくり移します。

## 夕方の波

```text
作品「夕方の波」を、望遠の一続きの映像にする。
symplect3d を使い、別のクレートに Rust のシーンを作る。
examples/open_sea.rs と examples/open_water.rs を参考にする。
砕ける波頭、泡、しぶきは自作する。
うねる波の上 0.55〜0.95 m を、100 mm のレンズでかすめるように進む。
太陽は高度 7°、片側に寄せ、光の道が波頭を斜めに横切るようにする。
薄い波頭には日の光を透かす。金から銅色、藍へ変え、緑にはしない。
波の谷は冷たい紺色に保つ。しぶきは後ろから照らす。
きらめきは、画素の中の傾きの分布から計算する。点を乱数でまかない。
明るい波頭を等倍で確かめる。階段状の縁、蜂の巣のような泡、水色の帯、
貼り付けたような太陽を直す。波がレンズに届かないことも確かめる。
F150–254 は、同じ形のまま1フレームで艶のない灰色の Clay に切り替える。
まず 640×360 で確かめる。完成版は 450 フレーム、3840×2160、30 fps の MP4。
要所の Beauty と Clay の PNG、実行コマンド、近似、確認できなかった点を添える。

== エンジンにないものを作る ==
元の動画は専用のレンダラーで作った。以下はその方法と、出発点になる値。自分の
クレートに書き、近似はコメントに残し、絵を見て調整する。
- 計算の保存は不要：海全体を時刻だけの関数にする。どのフレームも単独で描け、
  計算結果を保存しなくてよい。
- 海：FFT の風波（ピーク周期 1.9 秒、水深 1.25 m）に、長い波頭のうねりを重ねる。
  速さ3.08 m/s、周期 2.0 秒、高さ 0.60 m。波頭ごとに、大きさ、砕ける位置、崩れる
  向き、山の位置を決め、5.0 秒と 8.5 秒の切り替えで良い形が来るようにする。波頭に
  沿って2次スプラインでつなぐ。
- 波の断面：波が立つにつれ、丸い形（sech² に近い）から尖った形へ混ぜる。前面の
  長さを1.20 から 0.62 m、背面を 1.30 から 1.10 m に縮め、波頭を前へ傾ける。高さ
  場ではなくパラメトリックな曲面を使い、縁を張り出させる。縁は厚さ 4.5 cm で、
  垂れて泡の巻きに落ちる。
- 描き方：海を変位させたメッシュにする。カメラに近いほど細かくし、1画素に4つの
  奥行きサンプルを取る。波頭の縁では、表示後の明るさを重みにして平均する。
  そうしないと、明るい縁が階段状になる。
- 波頭を抜ける光：水面から太陽の方向へ水の厚さを測り、1 m あたり (9.4, 11.3, 15.6)
  で減衰させる。これで金色と銅色になる。抜けてくる空の光は (5.2, 2.7, 2.2) で
  減衰させ、弱く保つ。強いと波頭が緑になる。深い水の色は (0.0085, 0.020, 0.037)。
- きらめき：画素で見分けられない傾きの分散を、GGX の粗さに入れる。強さは、
  煉瓦のようにずらした2枚の格子を流しながら滑らかに混ぜて変える。点が
  単独でついたり消えたりしないようにする。
- 泡としぶき：レースは2つの大きさ、気泡の半径は 0.9〜6.8 mm。水滴は、
  直前の44フレームに飛んだ分を、軌道の式から毎フレーム求め直す。波頭に
  沿った 45 mm のセルごとに1フレーム15粒、最大190,000粒。露光は 1/4000 秒。
  高さ 2.6 m までの霧を8層に分けて置き、後ろから照らす。
- 背景：太陽は高度 7.2°、横へ 10.5°。かすんだ4列の山と、Perlin–Worley ノイズの雲を
  置く。
- 元の作品の負荷：4K の1フレームに 2.2 秒。Linux の8コアで、専用レンダラーを使った値。

== 準備（macOS、zsh） ==
最初に xcode-select -p、cargo --version（1.85 以上）、ffmpeg -version を確かめる。
足りないものがあれば、下の該当する行を私に示して待つ。勝手にインストールしない。
入れた後は、Homebrew のインストーラが最後に示す手順を行い、ターミナルを開き直す。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

続いて空のフォルダで次を実行する。最初の cargo コマンドで beauty_0000.png と
clay_0000.png ができ、qa.json が "pass": true になること。残りは、エンジンの隣に
自分のクレートを作る。以後はそのクレートの中で作業し、エンジンは変更しない。
作例は ../symplect3d/examples にある。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../sunset-waves
cp Cargo.lock ../sunset-waves/
cargo add --manifest-path ../sunset-waves/Cargo.toml --path .
cd ../sunset-waves
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== プログラム ==
- render --start A --end B --width W --height H --samples S [--resume 1] --out DIR。
  B は含まない。
- フレームごとに beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json を書き、
  最後に cut_NNNN.png を作る。cut は、切り替え版で映す方へのハードリンク。
  --resume 1は、cut のあるフレームを飛ばす。
- render::Scene を実装する。描画は try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())。
  これで Beauty と Clay が一次ヒットを共有する。ぼかしのレンズは RenderOptions に
  入れる。
- QaReport::evaluate(name, frame, &pair).pass が false なら、エラーで止める。
  ベクトルは symplect3d::glam を使う。
- 切り替え: TimelineSchedule { fps: 30, total_frames: 450, clay_windows: vec![(150,
  255)] }。区間の終わりは含まない。
- audio --out FILE.wav は、絵と同じ時刻の関数から作った 15 秒、48 kHz の
  ステレオを audio::save_wav で書く。
- 同じフレームを RAYON_NUM_THREADS=1 と全スレッドで描き、PNG が一致すること
  （cmp で比べる）。

== 描画と書き出し ==
自分のクレートの中で、1つずつ実行する。絵を見てから次へ進む。全編の時間と
ディスク容量を 4K の数フレームから見積もり、始める前に私に確認する。途中で
止まったら、同じ行をもう一度実行する。コードを変えた後は、新しいフォルダへ書き
出す。--resume 1 は古いフレームを残すため。

cargo run --release -- render --start 0 --end 450 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 386 --end 387 --width 3840 --height 2160 --samples 8 --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 450 --width 3840 --height 2160 --samples 8 --resume 1 --out out/full
cargo run --release -- audio --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 5,8.5 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**効く理由**　長いレンズが波頭を重ね、暖かい光と冷たい陰の差が形を見せます。モーションブラーは、きらめきが鈍ったため試したうえで外しました。

[open_sea.rs](../../examples/open_sea.rs) · [open_water.rs](../../examples/open_water.rs)

**試すなら**　太陽を 3° に下げ、光が波頭のどこまで届くかを比べます。

## 電柱と夕焼け雲

```text
作品「電柱と夕焼け雲」を、一続きの周回映像にする。
symplect3d を使い、別のクレートに Rust のシーンを作る。
examples/ground_cloud.rs と examples/twisted_rope.rs を参考にする。
古びた日本のコンクリート電柱を、高さ 3.7 m、約 8 m 離れた位置から見上げる。
30 秒で 220°、ゆっくり回る。建物と文字は入れない。
バンド、ボルト、腕金、ひだのあるがいし、変圧器、垂れたケーブルを形で作る。
電線の端は金具に固定する。電線を揺らす突風で、風の音も動かす。
立体の雲を風で流し、形も変える。
太陽は高度 11.5°。片側を暖かい橙に照らし、反対側は冷たい紫の陰にする。
雨だれ、バンドの下の錆、溝の汚れを加える。
細い電線を、連続するフレームの等倍で確かめる。途切れる線、浮いた部品、
雲に出る縦の光の筋、影絵のようにつぶれた電柱を直す。
F240–389 と F630–749 は、雲も含めて1フレームで艶のない灰色の Clay に切り替える。
まず 640×360 で確かめる。完成版は 900 フレーム、3840×2160、30 fps の MP4。
要所の Beauty と Clay の PNG、実行コマンド、近似、確認できなかった点を添える。

== エンジンにないものを作る ==
元の動画は専用のレンダラーで作った。以下はその方法と、出発点になる値。自分の
クレートに書き、近似はコメントに残し、絵を見て調整する。
- 計算の保存は不要：雲、電線、突風、カメラを時刻だけの関数にする。どのフレームも
  単独で描け、計算結果を保存しなくてよい。
- カメラ：半径 7.78 ± 0.44 m で、方位 −60° から +159° まで回る。1.7° の正弦の
  揺れを足す。目の高さ 3.65 ± 0.45 m、垂直画角 45.8°。太陽は高度 11.5°、方位 −18°。
- 雲の形：太陽の向きにそろえた 24 m の格子 384×80×384。楕円体の塊を3つの輪に
  置く。2.2 km に15、3.1 km に24、4.2 km に31。それぞれに6つのこぶ、各こぶに8つの
  小さな塊を付け、滑らかな最大値でつなぐ。36 m と 130 m のカールノイズで歪める。
  光線を進めるときに、振幅 41、17、8 m のノイズで削る。ノイズは風で流し、ゆっくり
  変える。
- 雲の光：太陽までの光学的厚さを格子に保存する。位相関数は、Henyey–Greenstein の g =
  0.69 を 0.81、g = −0.32 を 0.19 で足す。多重散乱の近似、粉のような暗い縁の項、
  空の遮蔽を加える。空の遮蔽は横へ ±12 ボクセルぼかす。ぼかさないと縦の光の筋が
  出る。光線は 6〜13 m ずつ進める。Clay では最初に当たる面を使い、法線は 48 m 幅の
  大きな形から 70%、細部から 30% を取る。
- 電線：電柱の間隔は 36 m。たるみに合う懸垂線を、ニュートン法3回で求める。
  架空地線 0.53 m、高圧 0.65、低圧 0.89、電話 1.24、引込 1.59。端の金具を結ぶ線を
  軸に、0.16〜0.52 秒遅れて突風に従う角度で揺らし、端で0になる定在波を足す。
  固有振動数は順に 0.56、0.46、0.42、0.32、0.62 Hz。1本を112の線分で描く。
  1画素より細い線は幅を1画素に広げ、覆う割合を下げる。
- 風：一定の風に、ガウス形の突風を9つ足す。中心は −0.25、2.7、5.4、8.05、12.6、
  16.9、20.95、25.1、28.6 秒。電線、雲、音がすべてこれを読む。
- 柱と経年：金具はすべて形として作り、BVH に入れる。バンド、ボルト、腕金、
  ひだのあるがいし、放熱フィン24枚とふたのボルト16本の変圧器。錆と雨だれは、留め
  具の位置から始めて下へ流す。がいしの溝に汚れを入れる。陰の側の縁に暖かい光を少し
  回り込ませ、柱が影絵にならないようにする。
- 品質と負荷：1画素16サンプル。元の作品は、Linux の8コアと専用レンダラーで、
  4K の1フレームに 3.3〜4.8 秒かかった。

== 準備（macOS、zsh） ==
最初に xcode-select -p、cargo --version（1.85 以上）、ffmpeg -version を確かめる。
足りないものがあれば、下の該当する行を私に示して待つ。勝手にインストールしない。
入れた後は、Homebrew のインストーラが最後に示す手順を行い、ターミナルを開き直す。

xcode-select --install
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
brew install ffmpeg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

続いて空のフォルダで次を実行する。最初の cargo コマンドで beauty_0000.png と
clay_0000.png ができ、qa.json が "pass": true になること。残りは、エンジンの隣に
自分のクレートを作る。以後はそのクレートの中で作業し、エンジンは変更しない。
作例は ../symplect3d/examples にある。

git clone --branch v0.3.0 https://github.com/tuzuminami/symplect3d
cd symplect3d
cargo run --release --locked -- render --scene shore --pass both --width 640 --height 360 --samples 1 --out ./out/reference --qa-json ./out/reference/qa.json
cargo new ../pole-and-clouds
cp Cargo.lock ../pole-and-clouds/
cargo add --manifest-path ../pole-and-clouds/Cargo.toml --path .
cd ../pole-and-clouds
printf '\n[profile.release]\ncodegen-units = 1\nlto = "fat"\n' >> Cargo.toml
printf '/out\n' >> .gitignore

== プログラム ==
- render --start A --end B --width W --height H --samples S [--resume 1] --out DIR。
  B は含まない。
- フレームごとに beauty_NNNN.png、clay_NNNN.png、qa_NNNN.json を書き、
  最後に cut_NNNN.png を作る。cut は、切り替え版で映す方へのハードリンク。
  --resume 1は、cut のあるフレームを飛ばす。
- render::Scene を実装する。描画は try_render_with(&scene, &CpuRayonBackend::new(),
  RenderConfig { width, height, frame, fps: 30, samples }, RenderOptions::default())。
  これで Beauty と Clay が一次ヒットを共有する。ぼかしのレンズは RenderOptions に
  入れる。
- QaReport::evaluate(name, frame, &pair).pass が false なら、エラーで止める。
  ベクトルは symplect3d::glam を使う。
- 切り替え: TimelineSchedule { fps: 30, total_frames: 900, clay_windows: vec![(240,
  390), (630, 750)] }。区間の終わりは含まない。
- audio --out FILE.wav は、絵と同じ時刻の関数から作った 30 秒、48 kHz の
  ステレオを audio::save_wav で書く。
- 同じフレームを RAYON_NUM_THREADS=1 と全スレッドで描き、PNG が一致すること
  （cmp で比べる）。

== 描画と書き出し ==
自分のクレートの中で、1つずつ実行する。絵を見てから次へ進む。全編の時間と
ディスク容量を 4K の数フレームから見積もり、始める前に私に確認する。途中で
止まったら、同じ行をもう一度実行する。コードを変えた後は、新しいフォルダへ書き
出す。--resume 1 は古いフレームを残すため。

cargo run --release -- render --start 0 --end 900 --width 640 --height 360 --samples 2 --out out/preview
cargo run --release -- render --start 480 --end 481 --width 3840 --height 2160 --samples 16 --out out/still
caffeinate -i cargo run --release -- render --start 0 --end 900 --width 3840 --height 2160 --samples 16 --resume 1 --out out/full
cargo run --release -- audio --out out/sound.wav
for pass in cut beauty; do
  ffmpeg -nostdin -n -framerate 30 -i "out/full/${pass}_%04d.png" -i out/sound.wav \
    -vf "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int+full_chroma_inp,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709" \
    -c:v libx265 -preset medium -crf 16 -pix_fmt yuv420p10le -x265-params "open-gop=0:no-sao=1" \
    -force_key_frames 8,13,21,25 -tag:v hvc1 -c:a aac -b:a 192k -movflags +faststart "out/$pass.mp4"
done
ffprobe -v error -select_streams v -count_frames -show_entries stream=nb_read_frames,width,height,pix_fmt -of default out/cut.mp4
open out/cut.mp4
```

**効く理由**　最初の版は平板な昼の光で、素材は新品のように見え、カメラも速すぎました。オーナーは、夕日、使い込んだ質感、半分の速さを求めました。公開中のカラーの絵は、2番目の版の F480 です。

[ground_cloud.rs](../../examples/ground_cloud.rs) · [twisted_rope.rs](../../examples/twisted_rope.rs)

**試すなら**　周回はそのままで、太陽の高度 5° と 20° を比べます。
