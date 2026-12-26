# Physical Percussion

物理モデルによるオーケストラ打楽器の VST3 音源（開発中）。[Physical Timpani](https://github.com/deepdock0f-tech/physical-timpani) をもとに、
楽器をスロットとして追加して使う形にしたもの。

対象の楽器: Gran Cassa、Snare Drum、Tomtom、Triangle、Suspended Cymbal、Piatti、Tamtam、Slapstick、Woodblocks、Tambourine、Hammer、Castanets、Sleigh Bells、Almglocken、Bell Plates、Wind Machine、Thunder Sheet。

- 仕様案: [docs/SPEC.md](docs/SPEC.md)
- 現在は土台（v0.1.0）。鍵の割り当て・MIDI の振り分け・ロールは動くが、**音は仮のもの**で、物理モデルはこれから。

## ビルド

- macOS: `./build_and_install.command`（`cargo xtask bundle phys_percussion --release` の後、VST3 フォルダにコピー）
- テスト: `cargo test --release --workspace`

## ライセンス

GPL-3.0-or-later（[LICENSE](LICENSE)）。
