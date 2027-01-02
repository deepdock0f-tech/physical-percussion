// Physical Percussion ユーザーマニュアル（原稿。英語版は manual_en.typ）
// PDF の作り方: typst compile docs/manual/manual.typ docs/manual/manual.pdf
// （macOS では brew install typst で入る）
// 記述は v0.2.0 のコード（plugin/src/lib.rs、plugin/src/gui.rs、src/kind.rs、src/module.rs、src/rack.rs）に合わせてある。
// 操作仕様を変えたら、この文書と manual_en.typ も同じコミットで直すこと。

#let version = "0.2.0"
#let date = "2027年1月2日"

#set document(title: "Physical Percussion ユーザーマニュアル", author: "Physical Percussion")
#set text(lang: "ja", font: ("Hiragino Sans", "Hiragino Kaku Gothic ProN", "Noto Sans CJK JP", (name: "DejaVu Sans", covers: "latin-in-cjk"), "IPAGothic"), size: 10pt)
// 和文の字間（和文の改行で空白を入れない、和文と欧文・半角括弧の間に空きを入れる）。cjk-spacer 0.2.1（MIT、ryuryu-ymj。初回のコンパイルで Typst が自動で取ってくる）
#import "@preview/cjk-spacer:0.2.1": cjk-spacer
#show: cjk-spacer
#set page(paper: "a4", margin: (x: 22mm, top: 22mm, bottom: 24mm),
  numbering: "1",
  footer: context {
    if counter(page).get().first() > 1 [
      #set text(size: 8pt, fill: luma(110))
      Physical Percussion v#version ユーザーマニュアル #h(1fr) #counter(page).display()
    ]
  })
#set par(justify: true, leading: 0.8em, first-line-indent: 0pt, spacing: 1.1em)
#set heading(numbering: "1.1")
#show heading.where(level: 1): it => block(above: 2.2em, below: 1em, sticky: true, text(size: 16pt, it))
#show figure: set block(breakable: false)
#show table: it => block(breakable: false, it)
#show heading.where(level: 2): it => block(above: 1.6em, below: 0.8em, sticky: true, text(size: 12pt, it))
#show heading.where(level: 3): it => block(above: 1.3em, below: 0.6em, sticky: true, text(size: 10.5pt, it))
#show raw: set text(font: ("DejaVu Sans Mono", "Hiragino Sans", "Noto Sans CJK JP"))
#show raw.where(block: true): it => block(fill: luma(244), inset: 8pt, radius: 3pt, width: 100%, text(size: 8.5pt, it))
#show raw.where(block: false): it => text(size: 9pt, it)
#set table(stroke: 0.5pt + luma(170), inset: (x: 6pt, y: 5pt))
#show table.cell.where(y: 0): set text(weight: "bold")
#show table.cell: set par(justify: false)
#set table(fill: (x, y) => if y == 0 { luma(232) })

#let note(body) = block(fill: rgb("#f3efe6"), inset: 9pt, radius: 3pt, width: 100%, stroke: (left: 2.5pt + rgb("#b08a4a")), body)
#let ks(s) = box(stroke: 0.5pt + luma(120), inset: (x: 3pt, y: 1.5pt), radius: 2pt, text(size: 9pt, s))
// 1つの楽器の鍵: キー、奏法、内容
#let keys(..rows) = table(columns: (auto, 34%, 1fr), [キー], [奏法], [内容], ..rows)

// ---------------------------------------------------------------- 表紙
#page(numbering: none, footer: none)[
  #v(55mm)
  #text(size: 30pt, weight: "bold")[Physical Percussion]
  #v(4mm)
  #text(size: 16pt)[ユーザーマニュアル]
  #v(10mm)
  #line(length: 60%, stroke: 1pt + rgb("#b08a4a"))
  #v(6mm)
  #text(size: 11pt)[
    物理モデルによるオーケストラ打楽器音源 \
    VST3 インストゥルメント（macOS / Apple Silicon）
  ]
  #v(1fr)
  #text(size: 10pt)[
    対象バージョン: v#version \
    #date
  ]
]

#[
  #set text(size: 8.5pt)
  #set par(leading: 0.5em, spacing: 0.7em)
  #outline(title: "目次", indent: auto, depth: 2)
]

// ---------------------------------------------------------------- 1
#pagebreak(weak: true)
= はじめに

== この音源について
Physical Percussion は、録音（サンプル）を使わずに、物理計算だけで音を作る打楽器音源です。
打つたびに、撥や手などが膜・金属・木に当たる様子、そのあとの楽器の振動、そこから出る音を計算します。
そのため、続けて打つと、前の振動が残った楽器を打つことになります。ロールや連打の音もこの計算から出るので、一般的な音源にありがちな「マシンガン効果」が抑えられます。

- 楽器: 14 種類（Gran Cassa、Snare Drum、Tomtom、Triangle、Suspended Cymbal、Piatti、Tamtam、Woodblocks、Tambourine、Castanets、Sleigh Bells、Almglocken、Bell Plates、Sound Effects）。Sound Effects には、むち、マーラーのハンマー、ウィンドマシン、大小のカミナリマシンが入っています
- 1 つのプラグインに 12 個まで楽器を入れられます。楽器 1 つが「スロット」1 つに入ります（同じ楽器を複数使うこともできます）
- 多くの楽器で、大きさと撥を選べます（@sec-instruments）
- 出力: ステレオ 1 系統（全楽器をまとめて出力。楽器ごとに舞台上の位置を設定）

== 動作環境
#table(columns: (auto, 1fr),
  [項目], [内容],
  [OS / CPU], [macOS、Apple Silicon],
  [形式], [VST3 インストゥルメントのみ（AU・AAX・スタンドアロンはありません）],
  [DAW], [REAPER 用に作っています。ほかの DAW では確認していません],
)

== 表記について
- 音名は C4 = 60（REAPER の初期設定）で書きます。C2 = 36、C1 = 24、C0 = 12 です。
- キーは、スロットの基準ノートが初期設定の C1 のときの音名で書きます。スロットの音域を動かすと、キーも一緒に動きます。
- 「CC11」は MIDI のコントロールチェンジ 11 番です。CC の番号は固定です。
- 画面とパラメータの名前は英語のまま書きます（例:「Roll speed」）。

// ---------------------------------------------------------------- 2
= インストール <sec-install>

== ダウンロード
+ #link("https://github.com/deepdock0f-tech/physical-percussion/releases")[GitHub の Releases のページ]（`github.com/deepdock0f-tech/physical-percussion/releases`）を開きます。
+ いちばん上（最新）の版の「Assets」から #raw("Physical-Percussion-v" + version + ".zip") をダウンロードします。
+ ダウンロードした zip をダブルクリックして展開します。`Physical Percussion` というフォルダができ、中に `Physical Percussion.vst3` と `install.command` が入っています。

Apple Silicon の Mac 用です。Intel の Mac では読み込めません。

== インストール
+ 展開したフォルダの `install.command` を右クリック（または Control キーを押しながらクリック）し、「開く」を選びます。確認の画面が出たら、もう一度「開く」を押します。
+ ターミナルが開き、次を順に行います。
  - ダウンロードしたファイルに付く印（隔離属性）を外す
  - `Physical Percussion.vst3` を `~/Library/Audio/Plug-Ins/VST3/` にコピーする（同じ名前の古い版は置き換え）
  - その Mac で署名（ad-hoc）を付け直す
+ 「完了しました」と出たら、何かキーを押して閉じます。
+ REAPER を再起動します（起動中に入れ替えた場合は必ず再起動してください）。

== 止められたとき
この音源は Apple の開発者登録（Developer ID）と公証をしていないため、macOS が開くのを止めることがあります。

- 「開けません」「開発元を確認できません」と出て「開く」が選べないときは、「システム設定 → プライバシーとセキュリティ」の下の方に出る「このまま開く」を押してから、もう一度 `install.command` を開きます。
- それでも開けないときは、ターミナルを開き、`zsh` と空白を1つ打ってから `install.command` をウィンドウにドラッグし、Enter を押します（毎回この方法でもかまいません）。
  ```
  zsh ~/Downloads/Physical\ Percussion/install.command    # ドラッグするとこの形になる
  ```
- VST3 を直接コピーして「確認できないためゴミ箱に入れます」と出る場合は、`install.command` で入れ直すか、ターミナルで次を実行します。
  ```
  xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
  codesign --force --deep -s - ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
  ```

== REAPER で読み込む
+ 「Options → Preferences → Plug-ins → VST」で「Re-scan」を押します（新しく入れたときだけ）。
+ トラックの FX に「Physical Percussion」（VST3、インストゥルメント）を挿入します。
+ トラックの MIDI 入力を有効にするか、MIDI アイテムを置いて再生します。

一覧に出ても読み込めない場合は、上の `xattr` と `codesign` の2行を実行してから再スキャンしてください。

== 更新と削除
- *更新*: 新しい版の zip をダウンロードして同じ手順で入れ、REAPER を再起動します。プロジェクトに保存した設定はそのまま読み込まれます。
- *削除*: `~/Library/Audio/Plug-Ins/VST3/Physical Percussion.vst3` を削除します。

// ---------------------------------------------------------------- 3
= まず音を出す

挿入した直後は、楽器が 1 つも入っていないので、音は出ません。使う楽器を足します。

+ 画面左の「+ Add instrument」を押し、たとえば Gran Cassa を選びます。最初の楽器はスロット 1 に入り、MIDI チャンネル 1 で鳴ります。次の楽器はスロット 2 でチャンネル 2、という順です。
+ そのチャンネルで #ks[C1]（24）を弾くと、単打が鳴ります。ベロシティが打つ強さです。
+ #ks[C\#1]（25）を押し続けると、ロールになります。ノートの長さだけ続きます。強さは CC11 で変えます。
+ 「Keys」タブを開くと、その楽器のほかのキーの奏法が分かります。
+ 撥は「Playing」タブの「Beater」のボタンで選びます。

#note[
  白鍵が単打、そのすぐ上の黒鍵がロールです。
  例外は、キー 1 つが鐘 1 個、板 1 枚に当たる Almglocken と Bell Plates、白鍵ごとに違う楽器が入っている Sound Effects です（@sec-instruments）。
]

// ---------------------------------------------------------------- 4
= 画面

#figure(
  image("gui_playing.png", width: 80%),
  caption: [画面の「Playing」タブ（12 スロットすべてを使ったとき）],
)

左に全体の音量と楽器の一覧、右に一覧で選んだ楽器の設定があります。

== ツマミの操作
- 上下にドラッグして値を変えます。Shift を押しながらだと細かく動きます。
- ダブルクリックで、その楽器の初期値に戻ります。
- ツマミの下に今の値が表示されます。名前の横の小さい「CC20」などは、同じ設定を動かす CC の番号です。

== 楽器の一覧
#table(columns: (auto, 1fr),
  [項目], [内容],
  [Master], [全楽器を合わせた音量（−24〜+12 dB）],
  [\+ Add instrument], [空いているいちばん若いスロットに、初期設定の楽器を入れます。そのスロットの MIDI チャンネルが使われていれば、空いているチャンネルになります],
  [一覧], [スロット番号、楽器、MIDI チャンネル、キーの範囲。押すと、右にその設定が出ます],
)

== 選んだスロット
#table(columns: (auto, 1fr),
  [項目], [内容],
  [Duplicate], [スロットを設定ごと、空いているスロットに写します。MIDI チャンネルは空いているものになります],
  [Remove], [スロットを空にします],
  [Instrument], [楽器を替えます。設定はすべて新しい楽器の初期値になり、MIDI チャンネルとキーの範囲は残ります（Bell Plates に替えるときと、Bell Plates から替えるときは、キーの範囲も変わります）],
  [Size], [楽器の大きさ（@sec-instruments）。Sound Effects では「Hammer strikes」と出て、ハンマーで打つものを選びます],
  [MIDI channel], [スロットが受ける MIDI チャンネル（1〜16）],
  [Keys], [スロットが受けるキーの範囲。C から上の 1 オクターブ（12 鍵）で、C-1〜C8 からオクターブ単位で選びます],
)
楽器や大きさを変えると、新しい楽器を裏で計算して作ります。できるまでは前の楽器で鳴り続けます。

== Playing
#table(columns: (auto, 1fr),
  [項目], [内容],
  [Beater], [楽器ごとの撥と「Custom」（@sec-beater）。CC21 と同じもの。Sound Effects では「Hammer」と出ます],
  [Muffle], [膜に布を載せる（Gran Cassa のみ）],
  [Snares on], [響き線のオン／オフ（Snare Drum のみ）（@sec-snares）。CC22 と同じもの],
  [Free / Tempo sync / Linked], [ロールの速さの決め方（@sec-roll）],
  [Position], [打点（@sec-position）。CC20 と同じもの。Sound Effects では「Hammer spot」と出ます],
  [Roll speed], [ロールの 1 秒あたりの打数（@sec-roll）],
  [Level], [このスロットの音量（−36〜+12 dB）],
  [Dyn. range], [弱い音と強い音の音量差（@sec-dyn）],
  [Humanize], [ロールの間隔と強さのばらつき（0〜1、初期 0.30）],
  [Mute], [楽器に手を置く（@sec-hand）。CC64 と同じもの。Piatti では「Sustain」と出ます],
  [Flam], [両手のずれ（Castanets のみ）。CC23 と同じもの],
  [Beater hardness / mass / radius], [撥が「Custom」のときの硬さ・重さ・半径（「Custom」を選ぶと出ます）],
  [Spatial], [Pan と Distance の値。「Open tab」で Spatial タブに移ります],
)
パラメータと CC の両方がある項目は、最後に動かした方の値が使われます。CC19 だけは別で、0 に戻すまで、スロットのロールの速さより優先されます。

== Spatial
「Pan」「Distance」「lowers level」があります（@sec-space）。Sound Effects では、Pan が音ごとに 5 つあります。

== Keys
スロットの各キーの奏法が表示されます。「free」のキーは鳴りません。

#figure(
  image("gui_keys.png", width: 72%),
  caption: [「Keys」タブ（Suspended Cymbal）],
)

// ---------------------------------------------------------------- 5
= 演奏

== キーの割り当て
何で、どこを、どう打つかはキーで選びます。楽器や奏者の手の状態は CC で変えます。

#table(columns: (auto, auto, 1fr),
  [キー], [ノート番号], [働き],
  [#ks[C1] / #ks[C\#1]], [24 / 25], [単打 / ロール],
  [#ks[D1] / #ks[D\#1]], [26 / 27], [空き（Suspended Cymbal はエッジ / そのロール、Sound Effects は #ks[D1] がハンマー）],
  [#ks[E1]], [28], [空き],
  [#ks[F1] / #ks[F\#1]], [29 / 30], [楽器固有の奏法 1 / そのロール],
  [#ks[G1] / #ks[G\#1]], [31 / 32], [楽器固有の奏法 2 / そのロール],
  [#ks[A1] / #ks[A\#1]], [33 / 34], [楽器固有の奏法 3 / そのロール],
  [#ks[B1]], [35], [楽器固有の奏法 4（単打のみ）],
)
楽器固有の奏法は、楽器ごとに違います（@sec-instruments）。楽器が使わないキーと、ロールのない奏法の黒鍵は鳴りません。

== 打つ強さ（ベロシティ）
ベロシティは音量ではなく、楽器を打つ強さです。強く打つと、当たっている時間が短くなり、高い音が増えるなど、音色も変わります。
キーを離しても音は止まりません（例外は @sec-instruments に書いてあります）。

== ロール <sec-roll>
黒鍵を押しているあいだ、ロールが続きます。離したあとは、楽器がそのまま響きます。

- *強さ*: 最初の一打はノートのベロシティ。2 打目以降は、CC11 の値を一打ごとのベロシティとして使います。そのチャンネルで CC11 を一度も受けていなければ、ノートのベロシティのまま続きます。クレッシェンドやディミヌエンドは CC11 で描きます。
- *速さ*: 3 つのボタンで決め方を選びます。
  - 「Free」: 「Roll speed」のツマミの打数/秒（4〜30）。
  - 「Tempo sync」: DAW のテンポに合わせます。1 打の音価を 1/8〜1/64 から選びます（T は 3 連符）。
  - 「Linked」: 中くらいの強さでツマミの速さになり、強いほど速く、弱いほど遅くなります（最大 ±25%）。
- *CC19*: 1〜127 で 6〜24 打/秒。上の 3 つのどれよりも優先されます。0 でスロットの設定に戻ります。
- *重なり*: 1 つのスロットで同時に続くロールは 1 つで、後から押したロールに替わります。ロール中に弾いた単打は、ロールと一緒に鳴ります。

ロールの速さの初期値は 14 打/秒です。ただし Snare Drum と Tamtam は 8、Woodblocks は 12、Sleigh Bells は 10.5、Tambourine は 16.7、Castanets は 28 です。

#note[
  黒鍵の中には、打の連続ではなく、ひと続きの音になるものがあります。Suspended Cymbal の弓とスーパーボール、Tambourine の親指ロール、Piatti の #ks[C\#1]、Sound Effects の風とカミナリです。
  押しているあいだ CC11 で強さが変わるのは同じですが、ロールの速さは効きません。風と大小のカミナリは、同時に続けられます。
]

== 打点 <sec-position>
「Position」と CC20 で、打つ場所を決めます。0 = 中心、64 = 普通の打点、127 = 縁です。

*Snare Drum* では、いちばん上（CC20 の 127）が「Auto」です。打点が強さに合わせて動き、弱いと縁寄り、強いと中心寄りになります。Snare Drum の初期値はこの Auto です。縁を打つときは 126 にします。

*Sound Effects* では、ハンマーの打点だけが変わります。

Piatti、Castanets、Sleigh Bells、Almglocken と、打つ場所の決まった奏法（シンバルのエッジやカップなど）では、打点は効きません。

== 撥 <sec-beater>
画面のボタン、オートメーション、CC21 で選びます。CC21 の値と撥の対応は、楽器ごとに次のとおりです。値を変えると、次の一打から替わります。

#figure(
  {
    set text(size: 9pt)
    set align(left)
    table(columns: (25mm,) + (1fr,) * 3,
      [楽器], [0〜42], [43〜84], [85〜127],
      [Tomtom], [*Stick* \ スティック], [Soft mallet \ 柔らかいマレット], [Brush \ ブラシ],
      [Tambourine], [*Fingertips* \ 指先], [Stick \ スティック], [Fist \ こぶし],
      [Sound Effects （ハンマー）], [*Wooden hammer 9 kg* \ 木のハンマー], [Padded hammer \ 革やフェルトを巻いたハンマー], [Wooden hammer 5 kg \ 木のハンマー],
    )
    table(columns: (25mm,) + (1fr,) * 4,
      [楽器], [0〜31], [32〜63], [64〜95], [96〜127],
      [Gran Cassa], [*Felt* \ フェルト], [Hard felt \ 硬いフェルト], [Wood stick \ 木の撥], [Rute \ ルーテ],
      [Triangle], [*Beater* \ ビーター], [Thin beater \ 細い], [Thick beater \ 太い], [Wood stick \ 木の棒],
      [Woodblocks], [*Hard rubber mallet* \ 硬いゴム], [Soft rubber mallet \ 柔らかいゴム], [Plastic mallet \ プラスチックのマレット], [Stick \ スティック],
      [Bell Plates], [*Rubber hammer* \ ゴムの槌], [Covered disc \ 布をかぶせた円盤], [Hard hammer \ 硬い槌], [Small mallet \ 小さいマレット],
    )
    table(columns: (25mm,) + (1fr,) * 6,
      [楽器], [0〜21], [22〜42], [43〜63], [64〜84], [85〜105], [106〜127],
      [Suspended Cymbal], [*Yarn mallet* \ 毛糸マレット], [Stick \ スティック], [Brush \ ブラシ], [Triangle beater \ トライアングルのビーター], [Timpani mallet \ ティンパニのマレット], [Hard yarn mallet \ 硬い毛糸マレット],
      [Tamtam], [*Soft beater* \ 柔らかいビーター], [Hard beater \ 硬いビーター], [Stick \ スティック], [Plastic mallet \ プラスチックのマレット], [Timpani mallet \ ティンパニのマレット], [Triangle beater \ トライアングルのビーター],
    )
  },
  caption: [CC21 の値と撥（太字が初期値）。表にない楽器は撥が1種類で、CC21 で選ぶものはありません],
) <tbl-beaters>

「Custom」は CC21 では選べません。Custom では、硬さ（0〜1）、重さ（5〜2000 g）、当たる面の半径（0.5〜60 mm）を自分で決めます。

== 手を置く: 止める・ミュート <sec-hand>
CC64 と「Mute」で、楽器に手を置きます。

- *64〜127*: 手を離した状態で、普通に響きます。CC64 を一度も送っていないときはこの状態です。
- *63 以下になったとき*: 鳴っている音を止めます。
- *0〜63 のあいだ*: #ks[C1]・#ks[C\#1] と一部の奏法が、ミュートした音になります。続いているロールは、ミュートしたロールになって続きます。弓のようなひと続きの音は終わります。

#block(sticky: true)[次の楽器は働きが違います。]

#table(columns: (30%, 1fr),
  [楽器], [CC64 の働き],
  [Piatti], [サステインペダルと同じです。0〜63（初期設定）ではキーを押しているあいだ響き、離すと胸に当てて止めます。64〜127 では、離しても響き続けます],
  [Tamtam・Triangle・Bell Plates], [63〜0 が押さえる強さです。64 のすぐ下はごく軽く、0 がいちばん強く押さえます。音は少しずつ消え、強く押さえるほど速く消えます],
  [Woodblocks], [鳴っている音を止めます。新しく打つ音は変わりません],
  [Castanets], [太ももに当てる奏法（#ks[C1]・#ks[F1] とそのロール）が、指で押さえた音になります],
  [Sound Effects], [続いている音も含めて、全部の音を止めます。もう一度弾けば普通に鳴ります],
  [Sleigh Bells・Almglocken], [効きません],
)

#note[
  ペダルを踏んでいないあいだ CC64 = 0 を送る鍵盤や、再生を止めたときに 0 を送る DAW があります。このとき楽器には手が置かれた状態になります。どの音もミュートされて聞こえるときは、CC64 を確かめてください。
]

== 響き線（スナッピー） <sec-snares>
CC22 または「Snares on」で、Snare Drum の響き線を切り替えます。64〜127 がオン、0〜63 がオフです。すべての奏法に効き、鳴っている途中でも切り替えられます。

// ---------------------------------------------------------------- 6
#pagebreak(weak: true)
= 複数の楽器を使う <sec-multi>

ノートは、MIDI チャンネルとキーの範囲が合うスロットすべてに届きます。並べ方は 2 通りあります。

== 楽器ごとにチャンネルを分ける（おすすめ）
どのスロットも同じキー（C1〜B1）のまま、MIDI チャンネルを変えます。「+ Add instrument」で足すと、この形になります。
CC はチャンネルごとに独立しているので、クレッシェンド、打点、撥の切り替えを楽器ごとに書けます。

== 1 つのチャンネルにまとめる
どのスロットも同じ MIDI チャンネルにして、「Keys」を 1 オクターブずつずらします。選べるオクターブは 10 個です。この場合、CC はそのチャンネルの全楽器に共通です。

== 同じ楽器を 2 つ以上使う
「Duplicate」で写して、大きさを変えます。大小のサスペンデッドシンバルや、タムのセットなどに使えます。

== 重ねる
同じチャンネルでキーの範囲が重なっている 2 つのスロットは、両方とも鳴ります。

// ---------------------------------------------------------------- 7
= 舞台上の位置と音量 <sec-space>

== Pan
楽器が舞台のどこに立つかを、客席から見て決めます。−1.00 が中央から左に 3 m、+1.00 が右に 3 m です。聴く位置が遠いほど、中央に寄って聞こえます。
初期値は楽器ごとに違い、どれも左側です（@tbl-sizes）。MIDI の CC10 は使っていません。

Sound Effects には、1 つの Pan の代わりに、「Slapstick」「Hammer」「Wind」「Large thunder」「Small thunder」の 5 つがあります。Distance と Level は 5 つの音に共通です。

== Distance
聴く位置までの距離を 0〜10 m で決めます（初期 8 m）。

- 0.2 m 未満は近くのマイクの音で、反射も空気による吸収もありません。
- 0.2 m 以上では、舞台（幅 20 m・奥行き 15 m・高さ 12 m）の床・壁・天井からの初期反射を加えます。遠いほど、直接の音に対して反射が強くなります。空気による高音の吸収も距離に応じて計算します。
- 長い残響は含まないので、リバーブと組み合わせて使います。
- 「lowers level」（初期オフ）をオンにすると、距離に応じて音量も下がります。オフのときは、音の感じだけが変わります。

== Level
どの楽器の「Level」も 0 dB のとき、楽器どうしの音量の比が実物に近くなるようにしてあります。「Level」はそのスロット、「Master」は全体の音量です。MIDI の CC7 は使っていません。

== Dyn. range <sec-dyn>
ベロシティ 1 と 127 の音量差を決めます（ダイナミックレンジ）。ほかの音源と合わせるときや、弱い音が埋もれるときに使います。

- いちばん上の「natural」（初期値）は、楽器のままの幅です。
- 下げるほど幅が狭くなり、弱い音が大きくなります。ベロシティ 127 の音量と、それぞれの強さの音色は変わりません。
- 値は「C」の一打での幅です。リムショットやロールなど、ほかの奏法の幅も同じ割合で狭くなります。Sound Effects では、もとの幅に対する割合（%）で出ます。
- ロールや、キーを押しているあいだ続く音（弓、風、サンダーなど）にも効きます。
- 強い音がまだ響いているところに弱い音を重ねると、響きが不自然に持ち上がらないように、弱い音の上がり方は小さくなります。

// ---------------------------------------------------------------- 8
#pagebreak(weak: true)
= 楽器 <sec-instruments>

== 大きさと位置の一覧

#figure(
  table(columns: (auto, 1fr, auto), align: left,
    [楽器], [大きさ（*太字*が初期値）], [Pan],
    [Gran Cassa], [32\"、34\"、*36\"*、38\"、40\"、42\"], [−0.80],
    [Snare Drum], [14\" x 5\"、*14\" x 6.5\"*], [−0.50],
    [Tomtom], [6\"、8\"、10\"、*12\"*、14\"、16\"（両面）], [−0.55],
    [Triangle], [6\"、*8\"*、10\"], [−0.45],
    [Suspended Cymbal], [14\" thin、16\" thin、*18\" medium*、20\" medium], [−0.60],
    [Piatti], [14\" medium、16\" medium、*18\" medium*、20\" heavy], [−0.70],
    [Tamtam], [28\"、*32\"*、38\"], [−1.00],
    [Woodblocks], [Tiny 5 3/4\"、Small 6 5/8\"、*Medium 8 1/8\"*、Large 8 7/8\"、X large 10 1/2\"], [−0.40],
    [Tambourine], [*10\" double row*（ジングル 2 列）、10\" single row（1 列）、12\" single row], [−0.40],
    [Castanets], [2 7/8\"], [−0.40],
    [Sleigh Bells], [25 bells（鈴 25 個）], [−0.40],
    [Almglocken], [12 bells（7〜20 cm の鐘 12 個）], [−0.40],
    [Bell Plates], [C2〜B2（12 枚）], [−0.95],
    [Sound Effects], [ハンマーで打つもの: Block on a box（箱に載せた木の台）、*Large box*（大きい箱）], [Slapstick −0.35 \ ほか −0.90],
  ),
  caption: [大きさと、舞台上の位置の初期値],
) <tbl-sizes>

撥と CC21 の値は@tbl-beaters にあります。

== Gran Cassa（バスドラム）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [スロットの撥で膜を打つ],
  [#ks[F1] / #ks[F\#1]], [Rim（枠） / そのロール], [スロットの撥で木の枠を打つ],
)
「Muffle」は、膜に布を載せた状態です。手（CC64）と一緒に使えます。

== Snare Drum（スネアドラム）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / バズロール], [スティックで膜を打つ。ロールではスティックが跳ねる],
  [#ks[F1]], [Open rimshot], [1 本のスティックで膜と枠を同時に打つ],
  [#ks[G1]], [Closed rimshot（クロススティック）], [先を手で膜に押さえ、柄で枠を打つ],
  [#ks[A1]], [Stick on stick], [1 本を膜と枠に載せ、もう 1 本で打つ],
  [#ks[B1]], [Rim only（sul cerchio）], [膜でなく、金属の枠だけをスティックの先で打つ],
)
響き線のオン／オフは CC22（@sec-snares）、打点の「Auto」は @sec-position を見てください。

== Tomtom（タム）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [スロットの撥で膜を打つ],
  [#ks[F1]], [Rimshot], [1 本のスティックで膜と枠を同時に打つ],
  [#ks[G1] / #ks[G\#1]], [Shell（胴） / そのロール], [スティックで胴を打つ],
)

== Triangle（トライアングル）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [底辺を斜めに打つ。ロールは底辺の閉じた角で往復する],
  [#ks[F1] / #ks[F\#1]], [Upper side / そのロール], [吊ってある側の辺を打つ。ロールは上の角で],
  [#ks[G1] / #ks[G\#1]], [Straight / そのロール], [底辺をまっすぐ打つ。細い音],
)

== Suspended Cymbal（サスペンデッドシンバル）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [スロットの撥で打つ],
  [#ks[D1] / #ks[D\#1]], [Edge / そのロール], [縁の端をスティックの肩で打つ（スロットの撥によらない）],
  [#ks[F1] / #ks[F\#1]], [Bell / そのロール], [中央のカップを打つ],
  [#ks[G1]], [Scratch], [金属の棒で、溝を外へ 1 回こする。途中でキーを離すと、そこで終わる],
  [#ks[G\#1]], [Superball], [押しているあいだ、ゴムの玉で面をこする],
  [#ks[A\#1]], [Bow], [押しているあいだ、縁を弓で弾く],
)
スクラッチの速さはベロシティで決まり、強いほど速く短くなります。スーパーボールと弓の強さは CC11 で変わります。

== Piatti（合わせシンバル）
#keys(
  [#ks[C1]], [単打（a2）], [2 枚を打ち合わせる。弱い合わせは弱いベロシティで],
  [#ks[C\#1]], [ロール], [押しているあいだ、2 枚をこすり合わせる。クレッシェンドは CC11 で],
  [#ks[G1]], [Slide（zischend）], [一方の縁で、もう一方の面を 1 回こする],
)
キーを離すと止まります（secco）。響きを伸ばすには、音符を長くするか、CC64 を 64 以上にします（@sec-hand）。
吊ったシンバルをマレットでロールする音は、Suspended Cymbal のスロットで鳴らします。

== Tamtam（銅鑼）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [スロットの撥で、中心から少し外れた所を打つ],
  [#ks[G1]], [Scratch], [トライアングルビーターで、面を外へ 1 回こする。途中でキーを離すと、そこで終わる],
)

== Woodblocks（ウッドブロック）
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [スロットの大きさのブロック（高い方）],
  [#ks[F1] / #ks[F\#1]], [Next larger block / そのロール], [1 つ大きいブロック（低い方）。X large では同じブロック],
)
3 個以上使うときは、大きさの違うスロットを足します。

== Tambourine（タンバリン）
#keys(
  [#ks[C1]], [単打], [スロットの撥（初期設定は指先）で膜を打つ],
  [#ks[C\#1]], [シェイク], [立てて持って振る。ロールの速さは向きを変える回数で、1 往復が 2 回],
  [#ks[F\#1]], [Thumb roll（親指ロール）], [押しているあいだ、膜の縁を親指でこする],
  [#ks[A1]], [Jingles only], [面を横に向け、持っている手の親指の付け根を、反対の手で叩く],
)

== Castanets（カスタネット）
柄つきのカスタネットを、両手に 1 つずつ持ちます。
#keys(
  [#ks[C1] / #ks[C\#1]], [単打 / ロール], [片手で太ももに当てる。ロールは、下ろす打と戻す打の繰り返し],
  [#ks[F1] / #ks[F\#1]], [Both hands, thigh / ロール], [両手で太ももに当てる],
  [#ks[G1] / #ks[G\#1]], [One hand, air / ロール], [片手で振る。ゆるく高めの音で、戻すときに小さく 2 つ目が鳴る],
  [#ks[A1] / #ks[A\#1]], [Both hands, air / ロール], [両手で振る],
)
CC23 または「Flam」で、#ks[F1]・#ks[A1] とそのロールの、両手のずれを決めます。0 = 同時、127 = 50 ms（初期 20 ms）です。

== Sleigh Bells（スレイベル）
#keys(
  [#ks[C1]], [単打], [下げて持ち、持っている手を反対の手で叩く],
  [#ks[C\#1]], [シェイク], [下げて持ち、小刻みに回す],
  [#ks[F1] / #ks[F\#1]], [Snap / そのロール], [立てて持ち、すばやく 1 回ひねる。ロールは回し続ける],
  [#ks[G1]], [Swing down], [振り下ろして止める],
)

== Almglocken（カウベル）
舌の入った鐘 12 個を、黒鍵も含めて 1 鍵に 1 個ずつ並べてあります。すべて単打です。キーの音名に調律したものではありません。

#table(columns: (auto, 1fr, 1fr, auto, 1fr, 1fr),
  [キー], [幅], [最も低い音], [キー], [幅], [最も低い音],
  [#ks[C1]], [20 cm], [231 Hz], [#ks[F\#1]], [12 cm], [469 Hz],
  [#ks[C\#1]], [18 cm], [272 Hz], [#ks[G1]], [11 cm], [513 Hz],
  [#ks[D1]], [16 cm], [346 Hz], [#ks[G\#1]], [10 cm], [573 Hz],
  [#ks[D\#1]], [15 cm], [361 Hz], [#ks[A1]], [9 cm], [667 Hz],
  [#ks[E1]], [14 cm], [390 Hz], [#ks[A\#1]], [8 cm], [887 Hz],
  [#ks[F1]], [13 cm], [438 Hz], [#ks[B1]], [7 cm], [1210 Hz],
)
群れの音（マーラーの Herdenglocken）は、DAW でたくさんの鐘を不規則に打ち込んで作ります。効くのはベロシティだけで、CC は効きません。

== Bell Plates（ベルプレート）
大きな金属の板 12 枚を、黒鍵も含めて C2（36）から B2（47）まで、1 鍵に 1 枚ずつ並べてあります。すべて単打です。キーの範囲が C2〜B2 のままなら、キーの音名が鳴る高さです。板の寸法は「Keys」タブに出ます。
キーを離しても、ほかの板を打っても鳴り続けます。CC64 で少しずつ止められます（@sec-hand）。

== Sound Effects（効果音）
5 つの楽器を 1 つのスロットに入れ、キーを分けてあります。全部を重ねて鳴らせます。
#keys(
  [#ks[C1]], [Slapstick（むち、frusta）], [2 枚の板を打ち合わせる],
  [#ks[D1]], [Hammer（ハンマー）], [マーラーの交響曲第 6 番のハンマー。大きな槌で、木の台や箱を打つ],
  [#ks[F1]], [Wind: one push], [ウィンドマシンのクランクをひと押しして、手を離す],
  [#ks[F\#1]], [Wind: turned], [押しているあいだ、クランクを回す],
  [#ks[G1]], [Thunder, large: one shake], [吊り下げた 1.0 × 3.0 m の板を、ひと揺すり],
  [#ks[G\#1]], [Thunder, large: shaken], [同じ板を、押しているあいだ揺すり続ける],
  [#ks[A1]], [Thunder, small: one shake], [手で持った 0.42 × 0.95 m の板を、ひと揺すり],
  [#ks[A\#1]], [Thunder, small: shaken], [同じ板を、押しているあいだ揺すり続ける],
)

- *ハンマー*: 「Hammer strikes」、「Hammer」のボタン（CC21）、「Hammer spot」（CC20）は、ハンマーだけに効きます。
- *風*: ベロシティと CC11 は音量ではなく、奏者がめざす回転の速さです。ドラムが重いので、強く弾いても速さが乗るまでに約 1 秒かかります。速く回るほど、大きく、高く、明るい音になります。
- *カミナリ*: ベロシティと CC11 は音量ではなく、腕の力の入れ具合です。音は遅れて膨らみます。
- *CC11*: 続く音の出だしはベロシティで決まり、そのあと CC11 が動くと、なめらかにその値へ移ります。ノートより前に送った CC11 の値は使いません。CC11 は、そのスロットで続いている風とカミナリの全部に効きます。別々に動かすときは、Sound Effects を 2 つのスロットに入れ、MIDI チャンネルを分けます。
- *Pan*: 5 つの音それぞれの位置を、「Spatial」タブで決めます（@sec-space）。

// ---------------------------------------------------------------- 9
#pagebreak(weak: true)
= MIDI の早見表

== キー
（ ）は単打だけの奏法、「持続」は押しているあいだ続くひと続きの音です。空欄のキーは鳴りません。

#table(columns: (auto, auto, auto, auto, auto, auto, auto),
  [楽器], [C / C\#], [D / D\#], [F / F\#], [G / G\#], [A / A\#], [B],
  [Gran Cassa], [単打 / ロール], [], [枠 / ロール], [], [], [],
  [Snare Drum], [単打 / ロール], [], [（オープンリムショット）], [（クローズドリムショット）], [（スティックオンスティック）], [（枠）],
  [Tomtom], [単打 / ロール], [], [（リムショット）], [胴 / ロール], [], [],
  [Triangle], [単打 / ロール], [], [上の辺 / ロール], [まっすぐ / ロール], [], [],
  [Susp. Cymbal], [単打 / ロール], [縁 / ロール], [カップ / ロール], [スクラッチ / スーパーボール（持続）], [– / 弓（持続）], [],
  [Piatti], [単打 / ロール（持続）], [], [], [（スライド）], [], [],
  [Tamtam], [単打 / ロール], [], [], [（スクラッチ）], [], [],
  [Woodblocks], [高 / ロール], [], [低 / ロール], [], [], [],
  [Tambourine], [単打 / 振る], [], [– / 親指ロール（持続）], [], [（ジングル）], [],
  [Castanets], [片手・太もも / ロール], [], [両手・太もも / ロール], [片手・振る / ロール], [両手・振る / ロール], [],
  [Sleigh Bells], [単打 / 振る], [], [ひねる / ロール], [（振り下ろす）], [], [],
  [Sound Effects], [（むち）], [（ハンマー）], [風: ひと押し / 回す（持続）], [カミナリ大: ひと揺すり / 揺する（持続）], [カミナリ小: ひと揺すり / 揺する（持続）], [],
)
Almglocken は 12 鍵に鐘 12 個、Bell Plates は C2〜B2 に板 12 枚です。

== コントロールチェンジ <sec-cc>
#table(columns: (auto, auto, 1fr),
  [CC], [画面の項目], [働き],
  [CC11], [–], [ロールの 2 打目以降と、持続する音の強さ（ベロシティとして使う）],
  [CC19], [Roll speed], [ロールの速さ（1〜127 で 6〜24 打/秒）。0 または送らなければスロットの設定],
  [CC20], [Position], [打点（0 中心、64 普通、127 縁。Snare Drum は 126 が縁、127 が Auto）。Sound Effects ではハンマーだけ],
  [CC21], [Beater], [撥。値は@tbl-beaters。Sound Effects ではハンマーだけ],
  [CC22], [Snares on], [響き線（0〜63 オフ、64〜127 オン）。Snare Drum のみ],
  [CC23], [Flam], [両手のずれ（0〜127 で 0〜50 ms）。Castanets のみ],
  [CC64], [Mute / Sustain], [楽器に手を置く（0〜63 置く、64〜127 離す）。Piatti ではサステインペダル（@sec-hand）],
)
CC は、同じ MIDI チャンネルのスロットすべてに効きます。CC の番号は変えられません。

== 同じ時刻の処理の順 <sec-order>
同じ時刻にある MIDI は、CC、ノートオフ、ノートオンの順に処理します。
このため、ノートと同じ時刻に置いた CC は、そのノートから効きます。
例外は Sound Effects の風とカミナリの CC11 で、ノートより後に来たものだけが効きます。

// ---------------------------------------------------------------- 10
#pagebreak(weak: true)
= パラメータ一覧

DAW の標準のパラメータ画面やオートメーションに出る名前です。「自動化」は DAW のオートメーションで動かせるかどうかです。スロットごとに 1 組あり、最後の Master 以外は、名前の前に「Slot 1」〜「Slot 12」が付きます（例:「Slot 3 level」）。

#table(columns: (auto, 1fr, auto, auto),
  [名前], [範囲], [初期値], [自動化],
  [instrument], [Off と 14 種類の楽器 \*\*], [Off], [不可],
  [size], [楽器ごとの大きさ], [@tbl-sizes], [不可],
  [MIDI channel], [1〜16], [スロットの番号], [不可],
  [base note], [C-1〜G\#8（画面では C だけ）], [C1（Bell Plates は C2）\*], [不可],
  [level], [−36〜+12 dB], [0 dB], [可],
  [dynamic range], [natural〜20 dB（もとの幅が 40 dB より狭い楽器は、その半分まで）], [natural], [可],
  [pan], [−1.00〜+1.00（±3 m）], [@tbl-sizes], [可],
  [pan slapstick など], [−1.00〜+1.00（Sound Effects）\*\*\*], [@tbl-sizes], [可],
  [distance], [0〜10 m（0.2 m 未満は近くのマイク）], [8 m], [可],
  [distance lowers level], [オン / オフ], [オフ], [可],
  [roll speed mode], [Free (strokes/s) / Tempo sync / Linked to dynamics], [Free], [可],
  [roll speed], [4〜30 /s], [14 /s \*], [可],
  [roll sync note], [1/8、1/8T、1/16、1/16T、1/32、1/32T、1/64], [1/32], [可],
  [strike position], [center（0）〜normal（0.5）〜edge（1）], [normal（Snare Drum は Auto）], [可],
  [beater], [楽器ごとの撥、Custom], [最初の撥], [可],
  [custom beater hardness], [0〜1], [0.5], [可],
  [custom beater mass], [5〜2000 g], [60 g], [可],
  [custom beater contact radius], [0.5〜60 mm], [10 mm], [可],
  [muffle], [オン / オフ（Gran Cassa）], [オフ], [可],
  [snares], [オン / オフ（Snare Drum）], [オン], [可],
  [hands apart], [0〜50 ms（Castanets。画面では「Flam」）], [20 ms], [可],
  [mute], [0〜127（表示は 0〜63 が On、64〜127 が Off）], [Off（Piatti は On）], [可],
  [humanize], [0〜1], [0.30], [可],
  [Master], [−24〜+12 dB], [0 dB], [可],
)
\* 楽器によって違う初期値（size、base note、pan、roll speed、strike position、mute）は、画面で楽器を選んだときに入ります。DAW のパラメータ画面で「Slot 1 instrument」などを変えたときは、ほかの設定は変わりません。

\*\* DAW の一覧には、Slapstick、Hammer、Wind Machine、Thunder Sheet も単独の楽器として出ます。前に保存したプロジェクトをそのまま開くためのもので、画面では Sound Effects としてだけ選べます。

\*\*\* Sound Effects で「pan」の代わりに使う 5 つのパラメータです。「pan slapstick」「pan hammer」「pan wind」「pan large thunder」「pan small thunder」があります。

Piatti では、DAW に「mute」と出るパラメータが、画面では「Sustain」になります。mute の On が Sustain の Off です。

// ---------------------------------------------------------------- 11
= 処理の重さ

音を毎サンプル計算するため、一般的なサンプル音源より CPU を使います。

- 負荷は、鳴っている楽器で変わります。Woodblocks のような小さい楽器はごく軽く、太鼓、Piatti、Tambourine、カミナリマシンは重めです。鳴り終わった楽器は、ほとんど CPU を使いません。
- 目安として、開発用のコンピュータ（Mac ではありません）では、7 つの楽器の短い行進曲で 1 コアの約 20%、12 スロットすべてで同時に強めのロールをすると約 77% でした。測った中で単独でいちばん重いのは Piatti の最も強いロールで、約 40% です。Mac では測っていません。
- 全スロットを 1 つのコアで順に計算します。負荷を分けたいときは、楽器を複数のトラックに分け、それぞれにプラグインを挿入してください。
- 音切れ（プチッという音）が出るときは、オーディオのバッファサイズを大きく（256 サンプル以上）してください。REAPER の通常の書き出し（オフラインの Render）では、処理が間に合わないことによる音切れは起きません。

// ---------------------------------------------------------------- 12
= 制限事項

- 対応は macOS（Apple Silicon）の VST3 だけです。
- 初期の版（v#version）なので、音や設定は今後変わることがあります。
- Apple の開発者登録と公証をしていないため、macOS の確認を通す必要がある場合があります（@sec-install）。
- 長い残響は含みません（Distance で加わるのは初期反射だけです）。リバーブと組み合わせてください。
- 出力は全スロットで 1 つのステレオです。別々のトラックに分けたいときは、プラグインを複数使ってください。
- MIDI の CC10（パン）・CC7（音量）・アフタータッチは使いません。

// ---------------------------------------------------------------- 13
= 困ったとき

#table(columns: (36%, 1fr),
  [症状], [確かめること],
  [「開けません」「確認できないためゴミ箱に入れます」と出る], [インストールの章の「止められたとき」],
  [REAPER の一覧に出ない], [`~/Library/Audio/Plug-Ins/VST3/` に `Physical Percussion.vst3` があるか。「Re-scan」を押したか。読み込めない場合は `codesign` の行（インストールの章）を実行して再スキャン],
  [音が出ない], [楽器を足してあるか。ノートの MIDI チャンネルがスロットと合っているか。ノートがスロットの「Keys」の範囲（初めは C1〜B1）にあるか。「Keys」タブで「free」のキーではないか。トラックの MIDI 入力が有効か],
  [最初の楽器しか鳴らない], [ほかのスロットは別の MIDI チャンネルで受けています。ノートをそのチャンネルで送るか、スロットの設定を変えます（@sec-multi）],
  [どの音もミュートされる、すぐ止まる], [CC64 が 63 以下になっていないか。踏んでいないペダルが 0 を送っていることがあります（@sec-hand）],
  [Piatti がすぐ止まる], [キーを離すと止まります。音符を長くするか、CC64 を 64 以上にします],
  [ロールが「Roll speed」の速さにならない], [CC19 を受けていると、そちらが優先されます。CC19 = 0 を送ります],
  [ロールの 2 打目から強さが急に変わる], [前に送った CC11 の値が残っています。ロールの始まりに CC11 を書きます],
  [風やカミナリの出だしが遅れる], [ドラムや板が動き出すまでに時間がかかる作りです。ノートを早めに始めます],
  [2 つの楽器が同時に鳴る], [MIDI チャンネルが同じで、キーの範囲が重なっているスロットがあります],
  [楽器を変えた直後に前の音のまま], [新しい楽器は裏で作るので、少し時間がかかります],
  [音切れする], [バッファサイズを 256 サンプル以上に。楽器を複数のトラックに分ける],
)
