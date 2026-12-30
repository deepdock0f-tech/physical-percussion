# Physical Percussion — 作業の入口（Claude Code 用）

物理モデル（サンプルなし）のオーケストラ打楽器音源。[physical-timpani](https://github.com/deepdock0f-tech/physical-timpani) の姉妹プロジェクトで、
作りと約束はそちらを引き継ぐ。対象: macOS / Apple Silicon、REAPER、VST3 のみ。言語は Rust。

## 読む順番
1. この CLAUDE.md
2. **docs/SPEC.md** — 操作仕様（鍵の割り当て、スロット、ロール）。「決定」と「提案」を区別してある
3. CHANGELOG.md
3b. Gran Cassa に触るときは docs/GRAN_CASSA.md、Tomtom に触るときは docs/TOMTOM.md、Snare Drum に触るときは docs/SNARE.md、Suspended Cymbal に触るときは docs/SUSP_CYMBAL.md、Piatti に触るときは docs/PIATTI.md、Tamtam に触るときは docs/TAMTAM.md、Triangle に触るときは docs/TRIANGLE.md、Woodblocks に触るときは docs/WOODBLOCK.md、Castanets に触るときは docs/CASTANETS.md、Sleigh Bells に触るときは docs/SLEIGH_BELLS.md、Tambourine に触るときは docs/TAMBOURINE.md、Almglocken に触るときは docs/ALMGLOCKEN.md、Bell Plates に触るときは docs/BELL_PLATE.md、Slapstick に触るときは docs/SLAPSTICK.md、Wind Machine に触るときは docs/WIND_MACHINE.md、Thunder Sheet に触るときは docs/THUNDER_SHEET.md
4. 物理モデルに手を付けるときは、physical-timpani の PHYSICS.md・CLAUDE.md（音色を変える手順、パラメータの分類 A〜D）も読む

## 一番大事なこと
- **あなたは音を聴けない。** 音色の良し悪しは、測定と持ち主の A/B 試聴の両方で判断する。どちらもないまま「良くなった」「リアルになった」と書かない
- Gran Cassa・Tomtom・Snare Drum・Suspended Cymbal・Piatti・Tamtam・Triangle・Woodblocks・Castanets・Sleigh Bells・Tambourine・Almglocken・Bell Plates・Slapstick・Hammer・Wind Machine・Thunder Sheet 以外の今の音（`src/placeholder.rs`）は仮のもの。物理モデルだと書かない
- 音色を変えるときは physical-timpani の PHYSICS.md §9 の手順に従う（基準を保存 → 根拠を説明できる変更を1つ → 前後の差を見せる → 持ち主が選ぶまで既定にしない）
- git で1変更1コミット

## 構成
- `src/kind.rs` — 楽器と、楽器固有の奏法の名前
- `src/keymap.rs` — 1オクターブの鍵の割り当て（白鍵 = 単打、黒鍵 = ロール）
- `src/model.rs` — 楽器モデルの共通の形（`Model`: strike / damp / silence / tick）と `build`
- `src/modal.rs` — 太鼓に共通のモードの計算（単精度、SIMD は `src/simd.rs`）、消えたモードを止める仕組み、撥の接触の解き方。計算の重さの記録は **docs/CPU.md**（測定は `src/bin/rack_load.rs`）
- `src/placeholder.rs` — 仮の音（Gran Cassa・Tomtom・Snare Drum・Suspended Cymbal・Piatti・Tamtam・Triangle・Woodblocks・Castanets・Sleigh Bells・Tambourine・Almglocken・Bell Plates・Slapstick・Hammer・Wind Machine・Thunder Sheet 以外）
- `src/gran_cassa.rs` — Gran Cassa の物理モデル。`src/gran_cassa_table.rs` は `analysis/gc_modes.py` が生成する（手で書き換えない）。説明・出典・分類は **docs/GRAN_CASSA.md**
- `src/tomtom.rs` — Tomtom。Gran Cassa の計算（`gran_cassa::Spec`）に、`src/tomtom_table.rs`（`analysis/tom_modes.py` が生成）と値を渡すだけ。説明は **docs/TOMTOM.md**。測定は `src/bin/tom_measure.rs`
- `src/bin/gc_measure.rs` — Gran Cassa の測定と WAV（`cargo run --release --bin gc_measure -- --wav DIR`）
- `src/snare.rs` — Snare Drum の物理モデル。`src/snare_table.rs` は `analysis/sd_modes.py` が生成する（手で書き換えない）。説明・出典・分類は **docs/SNARE.md**。測定は `src/bin/sd_measure.rs`。フープを使う奏法（F・G・A・B）は `src/snare_rim.rs`、フープと胴の揺れ方は `src/snare_rim_table.rs`（`analysis/sd_rim.py` が生成、手で書き換えない）（docs/SNARE.md §10）
- `src/cymbal.rs` — Suspended Cymbal の物理モデル。`src/cymbal_table.rs` は `analysis/cym_modes.py` が生成する（手で書き換えない）。説明・出典・分類は **docs/SUSP_CYMBAL.md**。測定と WAV は `src/bin/cym_measure.rs`
- `src/piatti.rs` — Piatti の物理モデル（`cymbal.rs` の板2枚の衝突と擦れ）。`src/piatti_table.rs` は `analysis/cym_modes.py piatti` が生成する。説明は **docs/PIATTI.md**、測定は `src/bin/pi_measure.rs`
- `src/tamtam.rs` — Tamtam の値（計算は `cymbal.rs` の板に、平らな板の4つの波の結合を足したもの）。`src/tamtam_table.rs` は `analysis/tam_modes.py write` が生成する（手で書き換えない）。説明は **docs/TAMTAM.md**、測定は `src/bin/tt_measure.rs`
- `src/triangle.rs` — Triangle の物理モデル。`src/triangle_table.rs` は `analysis/tri_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/TRIANGLE.md**、測定は `src/bin/tri_measure.rs`
- `src/woodblock.rs` — Woodblocks の物理モデル。`src/woodblock_table.rs` は `analysis/wb_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/WOODBLOCK.md**、測定は `src/bin/wb_measure.rs`
- `src/castanets.rs` — Castanets の物理モデル（両手に1つずつ）。`src/castanets_table.rs` は `analysis/cast_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/CASTANETS.md**、測定は `src/bin/cast_measure.rs`
- `src/sleigh.rs` — Sleigh Bells の物理モデル（鈴の中の玉を1つずつ動かす）。`src/sleigh_table.rs` は `analysis/sb_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/SLEIGH_BELLS.md**、測定は `src/bin/sb_measure.rs`
- `src/tambourine.rs` — Tambourine の物理モデル（ジングルを1枚ずつ動かす。振る動きの `Path` は `sleigh.rs` のもの）。`src/tambourine_table.rs` は `analysis/tamb_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/TAMBOURINE.md**、測定は `src/bin/tamb_measure.rs`
- `src/almglocken.rs` — Almglocken（牛の鈴 12 個、鍵ごとに1個）の物理モデル（鐘と舌の揺れを1つずつ動かす）。`src/almglocken_table.rs` は `analysis/alm_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/ALMGLOCKEN.md**、測定は `src/bin/alm_measure.rs`
- `src/bell_plate.rs` — Bell Plates の物理モデル（C2〜B2 の 12 枚、鍵 = 音の高さ）。`src/bell_plate_table.rs` は `analysis/bp_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/BELL_PLATE.md**、測定は `src/bin/bp_measure.rs`
- `src/slapstick.rs` — Slapstick の物理モデル（丁番でつないだ板2枚と、あいだから押し出される空気）。`src/slapstick_table.rs` は `analysis/slap_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/SLAPSTICK.md**、測定は `src/bin/slap_measure.rs`
- `src/hammer.rs` — Hammer（マーラーのハンマー）の物理モデル。`src/hammer_table.rs` は `analysis/ham_modes.py write` が生成する（手で書き換えない）。説明・出典・分類は **docs/HAMMER.md**、測定は `src/bin/ham_measure.rs`
- `src/wind_machine.rs` — Wind Machine の物理モデル（クランクで回すドラムと布の摩擦）。説明・出典・分類は **docs/WIND_MACHINE.md**、測定は `src/bin/wind_measure.rs`
- `src/thunder.rs` — Thunder Sheet（カミナリマシン、大小）の物理モデル（両手で揺する横棒、波打つ鋼の板、低い響きから高い響きへの流れ）。説明・出典・分類は **docs/THUNDER_SHEET.md**、測定は `src/bin/thunder_measure.rs`
- `src/effects.rs` — Sound Effects。上の Slapstick・Hammer・Wind Machine・Thunder Sheet 大小を1つのスロットに並べるだけ（音のモデルは持たない）
- `src/bin/level_measure.rs` — 楽器どうしの音量の測定。釣り合いの値は `Kind::balance_db`、根拠は **docs/LEVELS.md**
- `src/dynamics.rs` — Dynamic range のつまみ（音色は変えず、強さに応じた音量の係数を掛ける。docs/SPEC.md §4i）。`src/dynamics_table.rs` はベロシティと音量の表で、`cargo run --release --bin dyn_measure write` が生成する（手で書き換えない）。**楽器の音や大きさ・撥を変えたら作り直す**（開発機で約 5 分）
- `src/module.rs` — 1スロット（鍵の解釈、ロール、音量・パン）
- `src/rack.rs` — 全スロット、チャンネルと基準ノートによる振り分け、ステレオ合成。テストもここ
- `src/bin/rack_load.rs` — 全スロットの負荷（無音時・1音のあと）と、変更前後の音を比べるための書き出し
- `plugin/` — nice-plug 0.4.2 による薄い VST3 の包装。`plugin/src/gui.rs` は画面（egui、左に楽器の一覧・右に選んだスロット。`GUI_SNAPSHOT=x.png [GUI_TAB=spatial|keys] cargo test -p phys_percussion snapshot` で画像に）。`plugin/assets/banner.png` は持ち主のバナー。`xtask/` — バンドラ

## コマンド
- ビルドとインストール（macOS）: `./build_and_install.command`
- テスト: `cargo test --release --workspace`

## 持ち主が決めた操作仕様（変えるときは必ず聞く。詳細は docs/SPEC.md）
- 鍵 = 何で、どこをどう打つか。CC = 楽器や手の状態。同じ操作を両方に置かない
- 白鍵 = 単打、黒鍵 = ロール。1オクターブ: C 単打、C# ロール、D・D#・E 空き（鳴らない。Suspended Cymbal は D エッジ・D# そのロール、Sound Effects は D ハンマー）、F/G/A 楽器固有の奏法とそのロール、B 楽器固有の単打（ロールはすべて黒鍵。ロールのない奏法は黒鍵が、ロールだけの奏法は白鍵が鳴らない）。Snare Drum は F オープンリムショット、G クローズドリムショット、A スティックオンスティック、B 枠打ちで、ロールは C# だけ。Suspended Cymbal は G スクラッチ、G# スーパーボール、A# 弓で、この2つの黒鍵はロールでなく、押しているあいだ続く音
- Almglocken は鍵 = 鐘（12 鍵に大きさの違う 12 個。すべて単打、ロールなし。群れの表現は DAW で打ち込む。持ち主、2026-12-25）
- Slapstick は C の単打だけ（ロールも F もなし。持ち主、2026-12-25）
- Bell Plates は鍵 = 音の高さ（基準ノートから 12 鍵、既定 C2〜B2。すべて単打、ロールなし。持ち主、2026-12-25・26）
- Wind Machine は C# 押しているあいだ回す、C ひと押し。ベロシティ = 出だし、CC11 = そのあと（持ち主、2026-12-26）。どちらも音量でなく奏者の手につなぐ（鍵と細部は提案）
- Thunder Sheet も同じ: C# 押しているあいだ揺する、C ひと揺すり。ベロシティ = 出だし、CC11 = そのあと。膨らんで大きくなる（持ち主、2026-12-26。鍵と細部は提案）。大小は大きさの選択
- Sound Effects は1つのスロットに Slapstick・Hammer・Wind Machine・Thunder Sheet 大小（持ち主、2026-12-26）: C Slapstick、D Hammer、F/F# 風、G/G# サンダー大、A/A# サンダー小。パンは音ごと、音量と距離は共通（持ち主）。この4つは単独では選べない（上の Slapstick・Wind Machine・Thunder Sheet の行は音のモデルの説明。前に保存したプロジェクトでは単独のまま鳴る）
- ダンプとミュートは CC64 とスロットのパラメータ mute（ティンパニと同じ。63 以下で手を置く、64 以上で離す。既定は離す）、スナッピーのオン/オフはスロットのパラメータと CC22（docs/SPEC.md §4h）
- CC の番号は固定（設定で変えられない）: 11 ロールの強さ、19 速さ、20 打点、21 撥、22 スナッピー、23 カスタネットの両手のずれ（提案、2026-12-24）、64 手。画面のタブ Keys はキースイッチの説明だけ
- Dynamic range はティンパニと同じ働き: 音色と 127 の音量はそのまま、弱い打の音量だけを上げる。スロットごと、既定は natural（スロットごとにしたのは提案。docs/SPEC.md §4i）
- 全体の設定は Master（音量）だけ。スロットの画面に全スロット共通の設定を置かない
- スロットごとに MIDI チャンネルと基準ノート。チャンネル分けでも、1チャンネルで基準ノートをずらしても使える
- ロールの強さ・速さは楽器ごとに: MIDI チャンネルを分けて CC（CC11 強さ、CC19 速さ）。最初の一打はベロシティ。速さはスロットごとのパラメータ（Free / Tempo sync / Linked）
- 打点はスロットごとのパラメータとチャンネルの CC20（0 中心、64 普通、127 縁）
- 撥はスロットごとのパラメータとチャンネルの CC21（楽器ごとのプリセット＋Custom）。弓・こするなどは撥でなく鍵の奏法
- 大きさはスロットごとのパラメータ（楽器ごとのプリセット、変えると作り直す）。大小のシンバルは同じ楽器を2スロットに
- Tamtam の CC64 は、63 以下が押さえる強さ（0 に近いほど強い。一瞬では止まらない。docs/SPEC.md §4h）
- Piatti の CC64 はサステインペダルと同じ: 64 以上（オン）で響きが伸び、63 以下（オフ）と未受信では鍵を離すと止まる。画面のつまみも Sustain（docs/SPEC.md §4h）
- Piatti は C 合わせ打ち、C# ロール（押しているあいだ続く音）、G スライド。ロールは2枚をこすり合わせる。吊るして撥で打つロールは Suspended Cymbal で
- ポリフォニック・アフタータッチは使わない

## ルール
- 他人の録音（音・波形・その加工物）は、エンジンにも、リポジトリにも、配布物にも入れない。数値の解析にだけ使う
- オーディオスレッドではメモリ確保もロックもしない。重い準備は `activate()` か裏のスレッドで
- JUCE は使わない。依存を足すときはライセンスを確認する
- 操作仕様を変えたら docs/SPEC.md、CHANGELOG.md、マニュアル（docs/manual/manual.typ と manual_en.typ、PDF も作り直す）、README.md（英語）を同じコミットで直す
- 持ち主とは日本語で話す。結論から短く。推測は推測と書く
