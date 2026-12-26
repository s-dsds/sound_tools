#!/bin/sh
# Builds the plugins in release mode and installs them for the current user.
#
#   scripts/install.sh            # build and install to ~/.clap
#   CLAP_DIR=/some/dir scripts/install.sh
set -eu
cd "$(dirname "$0")/.."
: "${CLAP_DIR:=$HOME/.clap}"

cargo build --release -p scratch -p repeater -p glitch -p pads -p growl \
    -p upright -p offbeat -p wacka -p roots -p dubwise
mkdir -p "$CLAP_DIR"
# On Linux a .clap is the shared library itself. Install via a temp file so a host that has the
# old one open keeps a consistent file.
install_plugin() {
    cp "target/release/lib$1.so" "$CLAP_DIR/.$2.clap.tmp"
    mv -f "$CLAP_DIR/.$2.clap.tmp" "$CLAP_DIR/$2.clap"
    echo "installed $CLAP_DIR/$2.clap"
}
install_plugin scratch Scratch
install_plugin repeater Repeater
install_plugin glitch Glitch
install_plugin pads Pads
install_plugin growl Growl
install_plugin upright Upright
install_plugin offbeat Offbeat
install_plugin wacka Wacka
install_plugin roots Roots
install_plugin dubwise Dubwise
