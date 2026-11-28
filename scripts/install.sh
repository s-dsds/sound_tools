#!/bin/sh
# Builds the plugins in release mode and installs them for the current user.
#
#   scripts/install.sh            # build and install to ~/.clap
#   CLAP_DIR=/some/dir scripts/install.sh
set -eu
cd "$(dirname "$0")/.."
: "${CLAP_DIR:=$HOME/.clap}"

cargo build --release -p scratch
mkdir -p "$CLAP_DIR"
# On Linux a .clap is the shared library itself. Install via a temp file so a host that has the
# old one open keeps a consistent file.
cp target/release/libscratch.so "$CLAP_DIR/.Scratch.clap.tmp"
mv -f "$CLAP_DIR/.Scratch.clap.tmp" "$CLAP_DIR/Scratch.clap"
echo "installed $CLAP_DIR/Scratch.clap"
