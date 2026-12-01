#!/usr/bin/env bash
# Build BenNovel for Linux (AppImage + deb) and/or Android (APK) inside Docker.
# Usage: docker/build.sh [linux|android|all]   (default: all)
# The container runs once with --rm and publishes no ports. Files land in $OUT_DIR.
#
# Optional env:
#   OUT_DIR                     output folder on the host (default: ./build-output)
#   ANDROID_KEYSTORE_PATH       release keystore file on the host (mounted read-only)
#   ANDROID_KEYSTORE_PASSWORD   its password (passed by name, never on the command line)
#   ANDROID_KEY_ALIAS           key alias in that keystore
#   CARGO_BUILD_JOBS            limit parallel rustc jobs (less RAM)
#   DOCKER_MEMORY               e.g. 8g, cap the container's RAM
set -euo pipefail

TARGET="${1:-all}"
case "$TARGET" in linux|android|all) ;; *) echo "Usage: $0 [linux|android|all]" >&2; exit 2 ;; esac

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="${IMAGE:-bennovel-builder:local}"
OUT_DIR="${OUT_DIR:-$ROOT/build-output}"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

echo "==> Building image $IMAGE (cached after the first time)"
docker build --platform linux/amd64 -t "$IMAGE" "$ROOT/docker"

args=(--rm --platform linux/amd64
  -v "$ROOT:/src"
  -v "$OUT_DIR:/out"
  -v bennovel-node-modules:/src/node_modules
  -v bennovel-cache:/cache
  -e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)")
[ -t 1 ] && args+=(-t)
[ -n "${CARGO_BUILD_JOBS:-}" ] && args+=(-e CARGO_BUILD_JOBS)
[ -n "${DOCKER_MEMORY:-}" ] && args+=(--memory "$DOCKER_MEMORY")

if [ -n "${ANDROID_KEYSTORE_PATH:-}" ]; then
  [ -f "$ANDROID_KEYSTORE_PATH" ] || { echo "Keystore not found: $ANDROID_KEYSTORE_PATH" >&2; exit 1; }
  : "${ANDROID_KEYSTORE_PASSWORD:?set ANDROID_KEYSTORE_PASSWORD}" "${ANDROID_KEY_ALIAS:?set ANDROID_KEY_ALIAS}"
  ks_abs="$(cd "$(dirname "$ANDROID_KEYSTORE_PATH")" && pwd)/$(basename "$ANDROID_KEYSTORE_PATH")"
  args+=(-v "$ks_abs:/run/secrets/keystore:ro" -e ANDROID_KEYSTORE_PASSWORD -e ANDROID_KEY_ALIAS)
fi

docker run "${args[@]}" "$IMAGE" "$TARGET"
echo "==> Output: $OUT_DIR"
