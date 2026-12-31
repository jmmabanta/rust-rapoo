#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_NAME="rust-rapoo"
BIN_PATH="${1:-$ROOT_DIR/target/release/$APP_NAME}"
OUT_DIR="${2:-$ROOT_DIR/dist}"
ARCH="$(uname -m)"
URUNTIME_VERSION="v0.8.5"

if [[ ! -x "$BIN_PATH" ]]; then
  echo "Error: release binary not found or not executable at $BIN_PATH" >&2
  echo "Run 'cargo build --release' first." >&2
  exit 1
fi

WORK_DIR="$(mktemp -d)"
trap 'rm -rf "$WORK_DIR"' EXIT

APPDIR="$WORK_DIR/${APP_NAME}.AppDir"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/lib" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps"

cp "$BIN_PATH" "$APPDIR/usr/bin/$APP_NAME"
chmod +x "$APPDIR/usr/bin/$APP_NAME"

cp "$ROOT_DIR/assets/$APP_NAME.desktop" "$APPDIR/$APP_NAME.desktop"
cp "$ROOT_DIR/assets/$APP_NAME.desktop" "$APPDIR/usr/share/applications/$APP_NAME.desktop"
cp "$ROOT_DIR/assets/$APP_NAME.png" "$APPDIR/$APP_NAME.png"
cp "$ROOT_DIR/assets/$APP_NAME.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/$APP_NAME.png"
cp "$ROOT_DIR/assets/$APP_NAME.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_NAME.svg"

# Bundle libhidapi-hidraw if dynamically linked (by default hidapi crate links it statically).
HIDAPI_LIB="$(ldd "$BIN_PATH" | awk '/libhidapi-hidraw\.so/ { print $3; exit }')"
if [[ -n "${HIDAPI_LIB:-}" && -f "$HIDAPI_LIB" ]]; then
  cp -L "$HIDAPI_LIB" "$APPDIR/usr/lib/$(basename "$HIDAPI_LIB")"
  echo "Bundled $HIDAPI_LIB"
fi

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="${HERE}/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "${HERE}/usr/bin/rust-rapoo" "$@"
EOF
chmod +x "$APPDIR/AppRun"

APPIMAGETOOL="${APPIMAGETOOL:-$WORK_DIR/appimagetool-${ARCH}.AppImage}"
if [[ ! -x "$APPIMAGETOOL" ]]; then
  echo "Downloading appimagetool for ${ARCH}..."
  curl -fsSL \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage" \
    -o "$APPIMAGETOOL"
  chmod +x "$APPIMAGETOOL"
fi

# Use uruntime (FUSE 3 / fusermount3 + automatic no-FUSE fallback) so users never need legacy FUSE 2.
RUNTIME_FILE="${URUNTIME_FILE:-$WORK_DIR/uruntime-appimage-squashfs-lite-${ARCH}}"
if [[ ! -f "$RUNTIME_FILE" ]]; then
  echo "Downloading FUSE 3 uruntime (${URUNTIME_VERSION}) for ${ARCH}..."
  curl -fsSL \
    "https://github.com/VHSgunzo/uruntime/releases/download/${URUNTIME_VERSION}/uruntime-appimage-squashfs-lite-${ARCH}" \
    -o "$RUNTIME_FILE"
fi

mkdir -p "$OUT_DIR"
TMP_OUT="$WORK_DIR/${APP_NAME}-${ARCH}.AppImage"
OUT_FILE="$OUT_DIR/${APP_NAME}-${ARCH}.AppImage"

# Use --appimage-extract-and-run so packaging itself works without FUSE (containers & CI).
# Write to a temp file then atomically replace OUT_FILE so rebuilding while the previous
# AppImage is running never fails with ETXTBSY ("Text file busy").
ARCH="$ARCH" "$APPIMAGETOOL" \
  --appimage-extract-and-run \
  --no-appstream \
  --runtime-file "$RUNTIME_FILE" \
  "$APPDIR" \
  "$TMP_OUT"
chmod +x "$TMP_OUT"
mv -f "$TMP_OUT" "$OUT_FILE"

echo "Built FUSE 3 AppImage: $OUT_FILE"
