#!/usr/bin/env bash
# Runs inside the build container. Usage: entrypoint.sh [linux|android|all]
# Source is mounted at /src, artifacts go to /out, caches live in /cache.
set -euo pipefail

TARGET="${1:-all}"
PDFIUM_URL="${PDFIUM_URL:-https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8086}"
OUT=/out

export CARGO_HOME=/cache/cargo
export CARGO_TARGET_DIR=/cache/target
export GRADLE_USER_HOME=/cache/gradle
export npm_config_cache=/cache/npm
mkdir -p "$CARGO_HOME" "$CARGO_TARGET_DIR" "$GRADLE_USER_HOME" "$npm_config_cache" /cache/keys "$OUT"
cp /opt/bennovel/gradle.properties "$GRADLE_USER_HOME/gradle.properties"

# Give files written into the mounted folders back to the host user, even on failure.
fix_owner() {
  if [ -n "${HOST_UID:-}" ] && [ "$HOST_UID" != 0 ]; then
    chown -R "$HOST_UID:${HOST_GID:-$HOST_UID}" "$OUT" \
      /src/dist /src/public/tesseract /src/src-tauri/pdfium /src/src-tauri/gen 2>/dev/null || true
  fi
  rm -f /tmp/release.keystore
}
trap fix_owner EXIT

VERSION="$(node -p "require('/src/src-tauri/tauri.conf.json').version")"
echo "==> BenNovel $VERSION, target: $TARGET"

# node_modules is a container volume (never the host's), so native deps match Linux.
npm ci --no-audit --no-fund

build_linux() {
  echo "==> Linux (AppImage + deb)"
  mkdir -p src-tauri/pdfium
  curl -fsSL "$PDFIUM_URL/pdfium-linux-x64.tgz" | tar xz -C src-tauri/pdfium lib/libpdfium.so
  mv src-tauri/pdfium/lib/libpdfium.so src-tauri/pdfium/ && rmdir src-tauri/pdfium/lib
  npx tauri build --bundles appimage,deb \
    --config '{"bundle":{"resources":{"pdfium/libpdfium.so":"pdfium/libpdfium.so"}}}'
  cp "$CARGO_TARGET_DIR"/release/bundle/appimage/*_"$VERSION"_*.AppImage "$OUT/"
  cp "$CARGO_TARGET_DIR"/release/bundle/deb/*_"$VERSION"_*.deb "$OUT/"
}

build_android() {
  echo "==> Android (APK)"
  npx tauri android init --ci
  cp -r src-tauri/icons/android/* src-tauri/gen/android/app/src/main/res/
  for pair in arm64:arm64-v8a arm:armeabi-v7a x64:x86_64; do
    arch="${pair%%:*}"; abi="${pair##*:}"
    dir="src-tauri/gen/android/app/src/main/jniLibs/$abi"
    mkdir -p "$dir" /tmp/pdfium
    curl -fsSL "$PDFIUM_URL/pdfium-android-$arch.tgz" | tar xz -C /tmp/pdfium lib/libpdfium.so
    mv /tmp/pdfium/lib/libpdfium.so "$dir/"
  done

  local aab_flag=""
  [ -f /run/secrets/keystore ] && aab_flag="--aab"
  npx tauri android build --apk $aab_flag --target aarch64 --target armv7 --target x86_64

  local ks pass alias
  if [ -f /run/secrets/keystore ]; then
    ks=/run/secrets/keystore
    pass="${ANDROID_KEYSTORE_PASSWORD:?set ANDROID_KEYSTORE_PASSWORD}"
    alias="${ANDROID_KEY_ALIAS:?set ANDROID_KEY_ALIAS}"
  else
    # Test key kept in a cache volume, so the next local build can update the app in place.
    ks=/cache/keys/local-test.keystore; pass=android; alias=bennovel
    if [ ! -f "$ks" ]; then
      echo "==> No keystore given: creating a local test key"
      keytool -genkeypair -keystore "$ks" -storepass "$pass" -keypass "$pass" -alias "$alias" \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=BenNovel Local Test"
    fi
  fi

  export KS_PASS="$pass"
  local bt unsigned apk
  bt="$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)"
  unsigned="$(find src-tauri/gen/android/app/build/outputs/apk -name '*universal*release*.apk' | head -1)"
  test -n "$unsigned"
  apk="$OUT/BenNovel_${VERSION}_android.apk"
  "$bt/zipalign" -p -f 4 "$unsigned" /tmp/aligned.apk
  "$bt/apksigner" sign --ks "$ks" --ks-pass env:KS_PASS --ks-key-alias "$alias" --key-pass env:KS_PASS \
    --out "$apk" /tmp/aligned.apk
  "$bt/apksigner" verify "$apk"

  # Google Play only takes an AAB signed with the registered upload key.
  if [ -f /run/secrets/keystore ]; then
    local aab
    aab="$(find src-tauri/gen/android/app/build/outputs/bundle -name '*universal*release*.aab' | head -1)"
    test -n "$aab"
    jarsigner -keystore "$ks" -storepass:env KS_PASS -keypass:env KS_PASS \
      -sigalg SHA256withRSA -digestalg SHA-256 \
      -signedjar "$OUT/BenNovel_${VERSION}_android.aab" "$aab" "$alias"
    jarsigner -verify "$OUT/BenNovel_${VERSION}_android.aab" > /dev/null
  fi
}

case "$TARGET" in
  linux) build_linux ;;
  android) build_android ;;
  all) build_linux; build_android ;;
  *) echo "Unknown target: $TARGET (use linux, android or all)" >&2; exit 2 ;;
esac

echo "==> Done. Files:"
ls -lh "$OUT"
