#!/bin/sh
# Collects the plugins that cargo has built for Windows or macOS into DIR/clap, each as the .clap that hosts of that
# system load. The releases are made with it, see .github/workflows/build.yml; scripts/install.sh is the one for Linux.
#
#   cargo build --release --target x86_64-pc-windows-msvc -p growl -p pads ...
#   scripts/collect-plugins.sh windows DIR x86_64-pc-windows-msvc
#
#   scripts/collect-plugins.sh macos DIR aarch64-apple-darwin x86_64-apple-darwin
#
# On Windows a .clap is the library itself. On macOS it is a folder, a bundle, with the library in it; two targets
# make a library for both processors. The bundles are signed without an identity, which a Mac asks of everything it
# runs, and are not notarized.
set -eu
cd "$(dirname "$0")/.."
if [ $# -lt 3 ]; then
    echo "usage: scripts/collect-plugins.sh windows|macos DIR TARGET [TARGET]" >&2
    exit 2
fi
system=$1
out=$2/clap
shift 2
built="${CARGO_TARGET_DIR:-target}"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
mkdir -p "$out"

for folder in plugins/*/; do
    name=$(basename "$folder")
    first=$(printf %s "$name" | cut -c1 | tr '[:lower:]' '[:upper:]')
    title="$first$(printf %s "$name" | cut -c2-)"
    case "$system" in
        windows)
            cp "$built/$1/release/$name.dll" "$out/$title.clap"
            ;;
        macos)
            bundle="$out/$title.clap"
            rm -rf "$bundle"
            mkdir -p "$bundle/Contents/MacOS"
            libraries=""
            for target in "$@"; do
                libraries="$libraries $built/$target/release/lib$name.dylib"
            done
            # shellcheck disable=SC2086
            lipo -create -output "$bundle/Contents/MacOS/$title" $libraries
            printf 'BNDL????' > "$bundle/Contents/PkgInfo"
            cat > "$bundle/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>$title</string>
    <key>CFBundleIdentifier</key>
    <string>com.dsds.$name</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$title</string>
    <key>CFBundlePackageType</key>
    <string>BNDL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF
            codesign --force --sign - "$bundle"
            ;;
        *)
            echo "the system is windows or macos, not $system" >&2
            exit 2
            ;;
    esac
    echo "collected $out/$title.clap"
done
