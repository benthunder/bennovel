#!/usr/bin/env bash
# Lets the Tauri plugins' Swift code build for iOS 12: they declare iOS 13 and use a
# few iOS 13 APIs without a version check. Patches the cargo registry copies (CI only).
set -euo pipefail

cargo fetch --manifest-path src-tauri/Cargo.toml
REGISTRY="${CARGO_HOME:-$HOME/.cargo}/registry/src"

find "$REGISTRY" -path '*/tauri-plugin-*/ios/Package.swift' \
  -exec perl -pi -e 's/\.iOS\(\.v13\)/.iOS(.v12)/' {} +

# UIDocumentPickerViewController.directoryURL is iOS 13+; older iOS opens at the default folder.
find "$REGISTRY" -path '*/tauri-plugin-dialog-*/ios/Sources/DialogPlugin.swift' \
  -exec perl -pi -e 's/if let defaultPath = args\.defaultPath \{/if #available(iOS 13, *), let defaultPath = args.defaultPath {/' {} +
