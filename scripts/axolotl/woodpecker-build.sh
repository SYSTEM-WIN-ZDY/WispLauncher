#!/usr/bin/env bash
# Woodpecker 跨平台构建入口。各平台的 CI 步骤下载共享资源后调用本脚本，
# 由 TARGET 环境变量决定目标平台。脚本只在各自原生 agent 上运行。
set -euo pipefail

TARGET="${TARGET:?TARGET must be set (linux-x64|linux-arm64|windows|macos-arm64|macos-x64)}"
RESOURCES_DIR="${AXOLOTL_BUILD_RESOURCES:-$PWD/target/build-resources}"
OUTPUT_DIR="${RELEASE_ASSETS_DIR:-$PWD/target/release-assets/upload}"
export SQLX_OFFLINE=true
export CARGO_PROFILE_RELEASE_LTO=true
export AXOLOTL_BUILD_RESOURCES="$RESOURCES_DIR"

echo "==> woodpecker build: $TARGET"
echo "    resources: $RESOURCES_DIR"
echo "    output:    $OUTPUT_DIR"

mkdir -p "$OUTPUT_DIR"

node scripts/axolotl/prepare-build-resources.mjs --consume --output "$RESOURCES_DIR"

case "$TARGET" in
  linux-x64|linux-arm64)
    node scripts/axolotl/build-desktop.mjs --profile release
    pnpm --filter @modrinth/app tauri bundle --ci \
      --config tauri-release.conf.json --config tauri-updater.conf.json
    node scripts/axolotl/stage-release-assets.mjs \
      --input target/release/bundle --output "$OUTPUT_DIR" --platform linux
    ;;
  windows)
    # Windows x64 cross-compiled on Linux with mingw-w64 + makensis. The legacy
    # package-windows.mjs requires a Windows host; this path uses Tauri's
    # cross-platform bundler directly, which works with the Linux makensis.
    export AXOLOTL_CUBIOMES_CC="${AXOLOTL_CUBIOMES_CC:-x86_64-w64-mingw32-gcc}"
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-x86_64-w64-mingw32-gcc}"
    # Fat LTO thrashes on memory-limited CI workers; the release binary is fine
    # with default LTO. build-desktop.mjs force-checks LTO, so call cargo directly.
    export CARGO_PROFILE_RELEASE_LTO=false
    local triple="x86_64-pc-windows-gnu"
    rustup target add "$triple"
    (cd apps/app && cargo build --release --target "$triple" --locked)
    cp "target/${triple}/release/theseus_gui.exe" "target/${triple}/release/WispLauncher.exe"
    (cd apps/app && pnpm tauri bundle --ci --bundles nsis --target "$triple" \
      --config tauri-release.conf.json --config tauri-native.conf.json)
    cp target/${triple}/release/bundle/nsis/*.exe "$OUTPUT_DIR/"
    ;;
  macos-arm64|macos-x64)
    ARCH_TRIPLE="$([ "$TARGET" = macos-arm64 ] && echo aarch64-apple-darwin || echo x86_64-apple-darwin)"
    rustup target add "$ARCH_TRIPLE"
    node scripts/axolotl/build-desktop.mjs --profile release --target "$ARCH_TRIPLE"
    # 二进制与 build 元数据上传后由 macos-universal job 合并打包。
    ;;
  *)
    echo "Unknown TARGET: $TARGET" >&2
    exit 1
    ;;
esac

echo "==> build $TARGET done"
