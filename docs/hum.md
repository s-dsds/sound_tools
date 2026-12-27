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

### hum tools, hum call

Everything that can be done to a song is a tool: `machine_add`, `pattern_write`, `measure`, `render` and so on. An
assistant uses them, and so can you:

```sh
hum tools                    # the list
hum tools pattern_write      # what one of them does, and its arguments
hum call guide               # how Hum works, and the notation of patterns
hum call song_read --song songs/dub
hum call song_set '{"bpm": 140}' --song songs/dub --save
```

`hum call` leaves the song on disk as it is unless `--save` is there. Some answers have a picture; `--png FILE` keeps it.

### hum run

A script is a text of such calls, and a whole song can be made by one. [crates/hum/examples/first.hum.txt](../crates/hum/examples/first.hum.txt)
is a short one that makes four bars of double bass, looks at the numbers and renders a file:

```sh
hum run first.hum.txt --save first     # makes the folder first with the song in it, and renders/first.wav
hum run louder.txt --song first --save first
```

- A line that begins with `@` is a call, with its arguments as `key=value` or as JSON. What stands in the lines below it
  is its text. A line that begins with `#` is a comment.
- `@expect WORDS` stops the script if the answer before it does not have these words in it.
- Every call is printed with its answer, the same one that an assistant would get. The first call that is refused stops
  the script; with `--keep-going` it goes on, and Hum still ends with 1. `--quiet` prints only what went wrong.
- Paths count from the song's folder, or from the script's folder as long as the song has no file. A script may save by
  itself with `@song_save path=NAME`.
- `hum run -` reads the script from standard input.

### hum render

```sh
hum render songs/dub -o dub.wav
hum render songs/dub -o drop.wav --from "bar 17" --to "bar 25" --bits 16 --rate 44100
hum render songs/dub -o beat.wav --pattern Beat
```

It prints how long the file is, how loud, and what is wrong with the sound. The end of the song gets four seconds more
for what rings on; `--tail SECONDS` changes that. The same song gives the same file every time.

### hum plugins

Lists every plugin that is found, with its id and its inputs and outputs, and the files that could not be used, with the
reason.

### hum shot

```sh
hum shot songs/dub -o machines.png --view machines
hum shot songs/dub -o later.png --theme slate --size 1920x1080 --keys "Down Down F11"
```

Draws a screen of the program as a picture, after pressing the keys. The song on disk is not changed, whatever the keys.

### hum mcp

What an assistant's program starts to reach the Hum that is running. You never start it yourself:
[hum-assistants.md](hum-assistants.md) says how to set it up.
