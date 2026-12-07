#!/usr/bin/env bash
# Lets the iOS build run on iOS 12 (CI only): patches the cargo registry copies of
# dependencies that assume iOS 13. Fails if a patch no longer applies.
set -euo pipefail

cargo fetch --manifest-path src-tauri/Cargo.toml
REGISTRY="${CARGO_HOME:-$HOME/.cargo}/registry/src"
PATCHED=()

# Replaces in every file matching $1; requires at least one match per file.
patch_files() {
  local glob="$1" expr="$2" files
  files=$(find "$REGISTRY" -path "$glob")
  [ -n "$files" ] || { echo "no files match $glob" >&2; exit 1; }
  for f in $files; do
    PATCH_EXPR="$expr" perl -0pi -e 'BEGIN { $n = 0 } $n += eval($ENV{PATCH_EXPR}); END { exit($n ? 0 : 1) }' "$f" \
      || { echo "patch did not apply to $f: $expr" >&2; exit 1; }
    PATCHED+=("$(echo "${f#"$REGISTRY"/*/}" | cut -d/ -f1)")
  done
}

# Plugins declare iOS 13 in their Swift packages though their code checks the version.
patch_files '*/tauri-plugin-*/ios/Package.swift' 's/\.iOS\(\.v13\)/.iOS(.v12)/g'

# UIDocumentPickerViewController.directoryURL is iOS 13+; older iOS opens the default folder.
patch_files '*/tauri-plugin-dialog-*/ios/Sources/DialogPlugin.swift' \
  's/if let defaultPath = args\.defaultPath \{/if #available(iOS 13, *), let defaultPath = args.defaultPath {/g'

# The iOS 12 picker's catch-all public.data leaves out files of unknown type (.bnbackup);
# public.item is what iOS 14+ uses.
patch_files '*/tauri-plugin-dialog-*/ios/Sources/DialogPlugin.swift' 's/\["public\.data"\]/["public.item"]/g'

# tao calls UIScene APIs (iOS 13+) unconditionally; on iOS 12 there are no scenes.
TAO='*/tao-*/src/platform_impl/ios'
patch_files "$TAO/app_state.rs" 's/(pub unsafe fn (?:unitialized_scene|first_window_scene|scene_by_id)\([^)]*\) -> Option<Retained<UI\w+>> \{\n)/$1  if crate::platform::ios::operating_system_version().0 < 13 { return None; }\n/g'
patch_files "$TAO/scene.rs" 's/(pub unsafe fn app_supports_multiple_scenes\(\) -> bool \{\n)/$1  if crate::platform::ios::operating_system_version().0 < 13 { return false; }\n/'
patch_files "$TAO/window.rs" 's/(\b(?:window|self\s*\.window\(\))\s*)\.windowScene\(\)/(if operating_system_version().0 >= 13 { $1.windowScene() } else { None })/g'

# wry paints the webview with UIColor.systemBackgroundColor, which is iOS 13+.
patch_files '*/wry-*/src/wkwebview/mod.rs' 's/objc2_ui_kit::UIColor::systemBackgroundColor\(\)/(if util::operating_system_version().0 >= 13 { objc2_ui_kit::UIColor::systemBackgroundColor() } else { objc2_ui_kit::UIColor::whiteColor() })/g'

# wry sets private WKPreferences keys by KVC; an unknown key throws on older WebKit.
patch_files '*/wry-*/src/wkwebview/mod.rs' 's/(_preference\.setValue_forKey\(\s*Some\(&_yes\),\s*ns_string!\("(allowsPictureInPictureMediaPlayback|fullScreenEnabled)"\),?\s*\);)/if NSObject::respondsToSelector(&_preference, objc2::sel!(set\u$2:)) || NSObject::respondsToSelector(&_preference, objc2::sel!(_set\u$2:)) { $1 }/g'

# Cargo never rebuilds registry crates when their source changes, so a cached
# target dir would keep the unpatched code.
for pkg in $(printf '%s\n' "${PATCHED[@]}" | sort -u); do
  cargo clean --manifest-path src-tauri/Cargo.toml --release --target aarch64-apple-ios -p "${pkg%-[0-9]*.[0-9]*.[0-9]*}"
done
