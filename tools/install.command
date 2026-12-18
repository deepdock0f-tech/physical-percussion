#!/bin/zsh
# Physical Percussion: install the prebuilt VST3 that sits next to this file.
# For your own Macs only (ad-hoc signature, no Apple Developer ID).
# Double-click in Finder. If macOS refuses to open this file, open Terminal,
# type "zsh " (with a space), drag this file into the window and press Enter.
cd "$(dirname "$0")"
echo "== Physical Percussion: インストール =="

SRC="Physical Percussion.vst3"
DEST_DIR="$HOME/Library/Audio/Plug-Ins/VST3"
DEST="$DEST_DIR/$SRC"

if [ ! -d "$SRC" ]; then
  echo "このファイルと同じフォルダに「$SRC」が見つかりません。"
  read -k1 "?何かキーを押すと閉じます"; exit 1
fi
if [ "$(uname -m)" != "arm64" ]; then
  echo "注意: この Mac は Apple Silicon ではありません（$(uname -m)）。このビルドは読み込めない見込みです。"
fi

# Remove the "downloaded from the internet" mark (AirDrop, mail, browser, cloud)
xattr -dr com.apple.quarantine . 2>/dev/null || true

mkdir -p "$DEST_DIR"
# replace a previous copy of this same plugin only
[ -d "$DEST" ] && rm -rf "$DEST"
ditto "$SRC" "$DEST"
xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
# local (ad-hoc) signature for this Mac
if ! codesign --force --deep -s - "$DEST" >/dev/null 2>&1; then
  echo "署名（codesign）に失敗しました。コピーはできています。"
fi

echo ""
echo "完了しました: $DEST"
echo "REAPER を起動中なら再起動してください。"
echo "初めて入れた Mac では Options → Preferences → Plug-ins → VST の「Re-scan」を押してください。"
read -k1 "?何かキーを押すと閉じます"
