#!/bin/zsh
# Physical Percussion: build the VST3 and install it into ~/Library/Audio/Plug-Ins/VST3
# Double-click this file in Finder (it opens in Terminal).
set -e
cd "$(dirname "$0")"
echo "== Physical Percussion: ビルドとインストール =="

# Rust
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
if ! command -v cargo >/dev/null 2>&1; then
  echo "Rust（cargo）が見つかりません。https://rustup.rs の手順で Rust を入れてから、もう一度実行してください。"
  read -k1 "?何かキーを押すと閉じます"; exit 1
fi
echo "Rust: $(rustc --version)"
# nice-plug needs Rust 1.88 or newer
ver=$(rustc --version | awk '{print $2}')
major=${ver%%.*}; rest=${ver#*.}; minor=${rest%%.*}
if [ "$major" -lt 1 ] || { [ "$major" -eq 1 ] && [ "$minor" -lt 88 ]; }; then
  echo "Rust $ver は古いので更新します（rustup update stable）..."
  rustup update stable
fi

# Xcode command line tools (linker)
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Xcode のコマンドラインツールがありません。ダイアログが出たらインストールし、終わったらもう一度実行してください。"
  xcode-select --install || true
  read -k1 "?何かキーを押すと閉じます"; exit 1
fi

echo "ビルド中（初回は部品のダウンロードで数分かかります）..."
cargo xtask bundle phys_percussion --release

# the bundle is in cargo's target directory (which CARGO_TARGET_DIR or a cargo config can move)
TARGET_DIR=$(cargo metadata --format-version 1 --no-deps 2>/dev/null | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
[ -z "$TARGET_DIR" ] && TARGET_DIR="$(pwd)/target"
SRC="$TARGET_DIR/bundled/Physical Percussion.vst3"
if [ ! -d "$SRC" ]; then
  echo "ビルドしたプラグインが見つかりません: $SRC"
  echo "このフォルダ: $(pwd)"
  read -k1 "?何かキーを押すと閉じます"; exit 1
fi
# local (ad-hoc) signature on the built bundle itself, so copies carry it
codesign --force --deep -s - "$SRC" >/dev/null 2>&1 || true
DEST_DIR="$HOME/Library/Audio/Plug-Ins/VST3"
DEST="$DEST_DIR/Physical Percussion.vst3"
mkdir -p "$DEST_DIR"
# replace a previous copy of this same plugin only
[ -d "$DEST" ] && rm -rf "$DEST"
cp -R "$SRC" "$DEST"
codesign --force --deep -s - "$DEST" >/dev/null 2>&1 || true

# package for your other Macs: dist/Physical Percussion/ (bundle + install.command) and a zip of it
PKG_DIR="dist/Physical Percussion"
rm -rf "$PKG_DIR" "dist/Physical Percussion.zip"
mkdir -p "$PKG_DIR"
ditto "$SRC" "$PKG_DIR/Physical Percussion.vst3"
cp tools/install.command "$PKG_DIR/install.command"
chmod +x "$PKG_DIR/install.command"
(cd dist && ditto -c -k --sequesterRsrc --keepParent "Physical Percussion" "Physical Percussion.zip")

echo ""
echo "完了しました: $DEST"
echo "他の Mac 用: $(pwd)/dist/Physical Percussion.zip"
echo "  （展開して install.command をダブルクリック。開けないときはマニュアルのインストールの章）"
echo "REAPER で Options → Preferences → Plug-ins → VST の「Re-scan」を押し、"
echo "トラックに「Physical Percussion」をインストゥルメントとして挿入してください。"
read -k1 "?何かキーを押すと閉じます"
