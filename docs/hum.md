# Hum

Hum is a modular tracker. A song is a graph of machines wired with cables; patterns of rows play them; an arrangement
puts patterns, recordings and drawn envelopes in time. Every instrument and every effect is a plugin (CLAP), those of
this repository and those you have already.

This page is about the program: installing it, and what it does from a terminal. How to let an assistant work on the
open song is in [hum-assistants.md](hum-assistants.md).

## Install

```sh
scripts/install.sh
```

builds everything in release mode and puts the program in `~/.local/bin/hum` and the plugins in `~/.clap`. Other folders:
`BIN_DIR=... CLAP_DIR=... scripts/install.sh`. Only one half: `scripts/install.sh hum`, `scripts/install.sh plugins`.

## Commands

`hum --help` lists the commands, `hum COMMAND --help` explains one. Those below need no window, no sound card and never
make a sound.

### Where plugins are looked for

1. In the folders given with `--plugins DIR` (as often as you like), and only there.
2. Otherwise in the folders that the environment variable `HUM_PLUGINS` names, separated by colons, and only there.
3. Otherwise in the plugin folders of Hum's setup screen, in those of `CLAP_PATH`, and in `~/.clap` and `/usr/lib/clap`.

A new plugin file is looked into by a process of its own, so one that crashes does no harm. What was found is
remembered; only changed files are looked into again.

### How a command ends

0: all went well. 1: the work failed, and the message says why and what (if anything) was changed. 2: the command line
was wrong, and the usage follows.
