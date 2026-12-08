#!/usr/bin/env bash
# Regenerates every CraftDrop icon from render_icon.swift (macOS only:
# needs swiftc and iconutil). Outputs are committed, so builds don't need this.
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$(cd ../.. && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

swiftc -O render_icon.swift -o "$WORK/render"
R="$WORK/render"

# Master artwork (README, store pages).
"$R" 1024 0.1 icon-1024.png

# macOS: .icns with Apple's ~10% margin around the tile.
SET="$WORK/CraftDrop.iconset"
mkdir -p "$SET"
for n in 16 32 128 256 512; do
  "$R" "$n" 0.1 "$SET/icon_${n}x${n}.png"
  "$R" $((n * 2)) 0.1 "$SET/icon_${n}x${n}@2x.png"
done
iconutil -c icns "$SET" -o CraftDrop.icns

# Windows: .ico, the tile filling the square as Windows icons do.
ICO_SIZES=(16 20 24 32 40 48 64 128 256)
for n in "${ICO_SIZES[@]}"; do "$R" "$n" 0.02 "$WORK/ico_$n.png"; done
python3 - "$WORK" craftdrop.ico "${ICO_SIZES[@]}" <<'EOF'
import struct, sys
work, out, sizes = sys.argv[1], sys.argv[2], [int(s) for s in sys.argv[3:]]
pngs = [open(f"{work}/ico_{n}.png", "rb").read() for n in sizes]
head = struct.pack("<HHH", 0, 1, len(sizes))
offset = 6 + 16 * len(sizes)
entries = b""
for n, data in zip(sizes, pngs):
    entries += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
open(out, "wb").write(head + entries + b"".join(pngs))
EOF

# Runtime icons as raw RGBA, compiled into the binary.
"$R" 36 0.04 "$ROOT/assets/tray-36.rgba"     # macOS menu bar: 18 pt at 2×
"$R" 32 0.02 "$ROOT/assets/tray-32.rgba"     # Windows notification area
"$R" 128 0.02 "$ROOT/assets/window-128.rgba" # Windows title bar and taskbar

echo "Icons written."
