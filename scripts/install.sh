#!/bin/sh
# Builds Hum and all plugins in release mode and installs them for the current user.
#
#   scripts/install.sh            # the program to ~/.local/bin, the plugins to ~/.clap
#   scripts/install.sh plugins    # only the plugins
#   scripts/install.sh hum        # only the program
#   BIN_DIR=/some/dir CLAP_DIR=/other/dir scripts/install.sh
#   CARGO_BUILD_TARGET=aarch64-unknown-linux-gnu BIN_DIR=... CLAP_DIR=... scripts/install.sh    # for another processor
set -eu
cd "$(dirname "$0")/.."
: "${CLAP_DIR:=$HOME/.clap}"
: "${BIN_DIR:=$HOME/.local/bin}"
# Cargo builds for another processor into a folder named after it.
built="${CARGO_TARGET_DIR:-target}/${CARGO_BUILD_TARGET:+$CARGO_BUILD_TARGET/}release"

case "${1:-all}" in
    all) program=yes; plugins=yes ;;
    hum) program=yes; plugins=no ;;
    plugins) program=no; plugins=yes ;;
    *) echo "usage: scripts/install.sh [hum|plugins]" >&2; exit 2 ;;
esac

# Every folder under plugins/ is a plugin; its file is named after it, with a capital.
names=""
if [ "$plugins" = yes ]; then
    for folder in plugins/*/; do
        names="$names $(basename "$folder")"
    done
fi

set --
[ "$program" = yes ] && set -- "$@" -p hum
for name in $names; do
    set -- "$@" -p "$name"
done
cargo build --release "$@"

# Through a file beside it that takes the name at the end, so that a program that has the old one open keeps a
# whole file.
install_file() {
    cp "$1" "$2/.$3.new"
    mv -f "$2/.$3.new" "$2/$3"
    echo "installed $2/$3"
}

if [ "$plugins" = yes ]; then
    mkdir -p "$CLAP_DIR"
    for name in $names; do
        first=$(printf %s "$name" | cut -c1 | tr '[:lower:]' '[:upper:]')
        # On Linux a .clap is the shared library itself.
        install_file "$built/lib$name.so" "$CLAP_DIR" "$first$(printf %s "$name" | cut -c2-).clap"
    done
fi
if [ "$program" = yes ]; then
    mkdir -p "$BIN_DIR"
    install_file "$built/hum" "$BIN_DIR" hum
    case ":$PATH:" in
        *":$BIN_DIR:"*) ;;
        *) echo "note: $BIN_DIR is not in your PATH; start Hum as $BIN_DIR/hum, or add the folder" ;;
    esac
fi
