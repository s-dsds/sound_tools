# Hum: a modular tracker

Working name: **Hum**. Binary: `hum`. Work branch: `hum`. Started 2026-12-27.

This file is the shared ground for everyone who builds a part. Read it before you design. Where it leaves room,
decide, and say what you decided in your report.

## What the owner asked for (their words)

> I want a more modern version of "jeskola buzz", a modular tracker with lots of issues.. (compatibility with buzz
> plugins would be nice). The interface should stay "clean", almost brutalist, you could even go for MS DOS fonts, as
> my go to reference for trackers is "impulse tracker". Lots of stuffs from renoise are nice too.. but the way to
> input notes should be closer to impulse, milky, or matilde on buzz.
>
> It should be able to be modular in all senses, rerouting midi, audio, etc from anything to anything with
> visualizations easily accessible on each cables between modules.. bidule, bitwig, blub (discodsp), can be
> references.
>
> I also want to be able to modulate over patterns "visually" as in a DAW like reaper and handle big recordings or
> samples visually (eg "a vocal track", or loops like on a more "classic DAW" like Reaper / live), and have a
> flexible pattern editor (hide columns, merge columns from different modules.. ability to put notes in one pattern
> to control multiple other modules, and modulate one parameter than would modulate multiple paramaters, possiblity
> with "rules" eg control is 75% ends up 75% on module 1 and 33% on module 2, think of something highly flexible)..
> renoise is amazing (ofc) so look at it.
>
> Also I want to be able out of the box to do amazing jungle, early hardcore breakbeat rave, gabber tracks, ska,
> dub, funk, dnb (do 2 tests songs for each) (all "modules" as in "generators and effects" should be independant to
> the DAW itself) use all of the tools we've built before, vsts etc.. so including effects like AKAI sampling effects
> or amiga sound algorithm to apply on anything.
>
> I want to be able to render patterns easily, either from the pattern list, or record quickly out of one of the
> cables.
>
> I want a sample editor like in buzz, but more advanced, enabling easy slicing, shortcuts, easy click fixes, or
> maybe applying plugins or plugins chains to sample.. my go-to sample editor today is sound forge.. and I love the
> power. On buzz or impulse you could put enveloppes on samples (this kinda didn't work well, make it better)
> (impulse had the possiblity to create "instruments" too, eg different instruments out of one samples.. we could
> push this to different instruments, eg envelop/loop settings with multiple layers of samples like on poise but
> better). Also: on impulse tracker, two features I love was volume gain on the sample, instantly creating distorted
> kicks, and the fact you could load *any file* as raw (eg a text file, exe file etc.. that would give you instant
> random noise with love).
>
> My go to daw is Reaper today.. make it as flexible as reaper for handling big audio tracks.. or maybe piano rolls
> too (yeh, I'm loosing it, we're doing everything). You could have an "horizontal" view and "vertical view" for the
> more "tracker pattern list" view and "reaper like" view.

Added later: "nice blub feature: Claude and ChatGPT can work on the open song through the built-in MCP server."

## What Hum is

- **Machines and cables.** A song is a graph of machines. Every generator and every effect is a plugin (CLAP today),
  independent of Hum and usable in any host. Hum itself only brings plumbing machines: Master, Tape (plays audio
  clips), Macro (knobs), Note hub, MIDI in.
- **Three kinds of cable, each with its own rule.** Audio (gain, pan). Notes (key range, transpose, a velocity curve,
  a channel). Control (a parameter of one machine moves a parameter of another through a transfer curve: one knob
  with several such cables is a macro with rules). Any output to any input. Every cable can be looked at: a level
  on the wire all the time, and a scope, spectrum, note monitor or value plot when it is picked.
- **Patterns.** Rows of cells in tracks. A track has note columns (note, instrument, volume, pan, delay, two effect
  commands) and parameter columns (hex values for any parameter of any machine, or a macro knob). One pattern may
  hold tracks for any number of machines. Columns can be hidden. Notes name an *instrument*, a number from the
  song's instrument list that stands for a machine, as on the classic trackers; a track has a default instrument so
  the column can stay hidden.
- **The arrangement.** Lanes hold clips in beats: pattern clips and audio clips (pieces of pool samples, for
  recordings and loops), plus envelopes drawn over time for any parameter. Two views of the same lanes: the
  vertical one of a tracker's sequence editor, and the horizontal one of a tape-style workstation.
- **Samples.** The song has a pool of sound files, a sample editor that changes them, and a sampler plugin
  (Layers) for playing them as instruments.
- **Everything through one set of operations.** The interface, the built-in MCP server for assistants, the script
  runner (`hum run`) and the tests all change a song through the same operations.

## What must be better than in the classic modular tracker

Undo for everything. No crash from a bad plugin while scanning. Sample-accurate notes and parameter changes with
ramps, not one step per tick. Patterns of any resolution, and patterns that span machines. Audio clips and long
recordings. Drawn automation. Envelopes that work, in the sampler. MIDI from anywhere to anywhere. Rendering a
pattern, a range or the song, and recording from any cable. A level on every cable. Stereo everywhere.

## Decisions already made

1. **The song is a value** (`crates/hum-song`). Large parts are behind `Arc`. An edit copies the song and changes
   the copy; the old one is the undo step. The engine compares old and new by `Arc::ptr_eq`.
2. **Time is in beats** (quarter notes, `f64`) from the song's start. A pattern has rows and rows-per-beat
   (`lpb`, 0 = the song's); row `r` of a pattern clip is at `clip.start + (r - first_row) / lpb`. The delay column
   moves a cell later by 256ths of a row. Effect commands run on ticks: `tpl` ticks in a row (6 by default).
3. **Positions never accumulate.** The player counts frames from an anchor (the last start, jump or tempo change)
   and computes beats from that, so that nothing depends on how the time is cut into blocks.
4. **All audio ports are stereo** in the engine. A mono port of a plugin is summed or spread at the plugin.
5. **Devices** are `plugin_host::Device`, with `Block`, `Event`, `EventList`, `Transport`. Built-in machines
   implement the same trait. At one frame, parameter events come before notes.
6. **The tempo** is parameter `MASTER_TEMPO` of the master. Patterns and envelopes change it like any parameter.
7. **The pool holds files.** A sample edit writes a new file and repoints the sample.
8. **No sound ships with Hum.** Demo songs make their own samples by rendering our plugins.
9. **The interface is drawn on the CPU** into text cells and pixels (`crates/hum-screen`): a DOS-style bitmap
   font, box-drawing frames, straight lines, very few colours. Every view can be rendered in a test and read back
   as text.
10. **Keys follow the DOS tracker.** F1 help, F2 pattern editor, F3 samples, F4 machines, F5 play song, F6 play
    pattern, F7 play from cursor, F8 stop, F9 load, F10 save, F11 arrangement (again: vertical / horizontal),
    F12 song settings. Notes are typed on the two piano rows *by key position*, not by letter.
11. **The boxes of the machine view lay themselves out** (`Song::tidy_up`): sources left, the master at the right edge.
    `Song::tidy` says that the places are still the layout's own. While it is true, every edit that adds or removes
    machines or cables lays the song out again within the same undo step (`Workspace`). A box that is moved by hand or
    a place given to a tool makes it false, and then nothing moves by itself; Alt+T makes it true again.

## Crates

| Crate | What it is | Depends on |
|---|---|---|
| `plugin-host` | Hosting CLAP plugins; the device types | clack |
| `audio-io` | Sound card output, MIDI input (ALSA at run time) | |
| `sample-kit`, `sample-ops` | Samples in memory, files, peaks; editing operations | |
| `hum-song` | The song as data, and the functions that edit it safely | |
| `hum-seq` | The sequencer: a song in, timed events for machines out | hum-song, plugin-host (types) |
| `hum-graph` | Runs devices and cables on the audio thread; meters and taps | plugin-host (types) |
| `hum-tape` | The Tape device: audio clips from the pool | plugin-host (types), sample-kit |
| `hum-link` | What the rest of Hum sees of its engine: the trait `Link`, its plain types, and `Fake` for tests | hum-song, sample-kit |
| `hum-engine` | The engine: implements `Link` by joining seq, graph, tape, plugins and the sound card; live and offline | all of the above but sample-ops, and hum-editors |
| `hum-editors` | A top-level window for each plugin's own editor | plugin-host |
| `hum-ops` | `Workspace` (the open song, undo, the engine), the deeds beyond an edit (files, sounds, renders), and the tools that the remote control and scripts call | hum-song, hum-link, sample-kit, sample-ops |
| `hum-mcp` | The remote control's protocol and transport (MCP); knows nothing of songs | |
| `hum-screen` | Pixel buffer, fonts, text cells, input types, widgets | |
| `hum-ui` | The contract between a view and the program: `View`, `Ctx`, `Session`, `Action`; `Harness` for tests | hum-screen, hum-ops |
| `hum-view-pattern`, `-machines`, `-arrange`, `-samples`, `-misc` | The views | hum-ui |
| `hum-app` | The program around the views: global keys, actions, the window | hum-ui, the views |
| `hum` | The program's main function and command line: window, render, scripts, remote control | everything |
| `layers`, `grit`, `raver`, `bubble`, `horns`, `keys`, `strip` | The first plugins made along with Hum: sampler, old-sampler effect, rave synth, organ, horn section, electric keyboards, mixing desk channel. Each is a folder in `plugins/` and has its sound in `crates/NAME-engine` | plugin-kit |
| `drummer`, `percussion`, `piano`, `glass`, `stomp`, `sweep` | The instruments of round five, made the same way: acoustic kit, hand percussion, acoustic piano, six sine operators, hard kicks, risers and impacts | plugin-kit; `drummer` and `percussion` also amp-kit, `drummer` also drum-synth |
| `space`, `duck`, `sway`, `finish` | The effects of round five: rooms and plates, ducking by a key or the beat, chorus and phaser, the end of the chain | plugin-kit; `duck` and `finish` also strip-engine |

### Who talks to whom

- A **view** never touches the engine's insides or the window. It gets a `Ctx`: the `Workspace` to read and edit the
  song (`ctx.edit("label", |song| ...)`, using hum-song's functions), the engine as `&mut dyn Link` (play a note,
  read a level, ask for a plugin's parameters), the `Session` shared by all views (current pattern, instrument,
  octave, step), and a list of `Action`s for what only the program can do (show another view, ask for a file,
  carry out a `Deed`).
- The **engine** is told the whole song after every edit (`Link::set_song`) and finds out by itself what changed.
  Nothing else tells it anything about the song.
- A **deed** (`hum_ops::Deed`) is whatever changes more than the song value: reading and writing song files,
  bringing a sound into the pool, rendering, recording. Views ask for deeds; the program, the remote control and
  scripts carry them out with the same function, `hum_ops::perform`.
- The **remote control** and **scripts** call the tools of hum-ops, which work on the same `Workspace`: one tool
  call is one undo step.

## How a song plays (for `hum-seq` and `hum-engine`)

- **Clips.** A lane's pattern clips play their pattern from `first_row`, repeating it while the clip lasts. Muted
  lanes, clips and tracks are silent; if any lane is solo, only solo lanes play.
- **Notes over the end of a clip.** A note that nothing ended sounds on into the clip that follows at once on the same
  lane. There the first note or note-off in the column of its own machine ends it, wherever that column stands in the
  pattern, or the first one in the column with the same number, whatever machine that plays, if it comes earlier. The note
  ends with its clip when no clip follows, when the next pattern has no note column with its number (the same track, the same
  column in it), and when that column is empty and none in the pattern is of its machine. `sequence_write`, `measure` and `render`
  name a note that sounds on for two bars or more after its clip (one bar if the next pattern has no column of its machine), for
  that is seldom meant. They play the song through the sequencer without a sound (`hum_seq::overhangs`), so they follow its rule.
- **A start in the middle.** `hum_seq::Arrival` plays the song unheard up to the beat, and hands over what is held there, the
  tempo and every value. Live, held notes are struck again, but for drums and samplers. A render begins 8 to 30 seconds
  before the beat, at a bar that cuts no note still heard, and throws the way there away (`hum_link::RunUp`).
- **Notes.** A note in a note column starts a note on the machine of its instrument (the cell's, else the last one
  named in that column, else the track's default), with the instrument's transpose. It first ends the note that the
  same column was sounding. `===` releases, `^^^` chokes, `~~~` releases (a fade for machines that know none).
  Volume with a note is its velocity (`7F` = 1.0); alone it is a volume expression on the sounding note. Pan is a
  pan expression. Every note gets its own note id, so expressions reach exactly that note.
- **Parameter columns.** A value sets the parameter at the row's time (`0000` = minimum, `FFFF` = maximum; two-digit
  columns write `xx` as `xxxx`). With `glide` the value moves in a straight line to the next value below it.
- **Curves and envelopes.** Evaluated every 64 frames and at their points; an event is sent when the value changed.
  A point's `shape` says how it goes on to the next: line, hold, smooth.
- **Control cables.** Whenever a parameter that has control cables changes (from a pattern, an envelope, the user,
  a controller), each cable's target gets `transfer.at(normalized)`, mapped to the target's range. Chains are
  followed; a loop is cut after eight steps.
- **Tempo.** A change of `MASTER_TEMPO` takes effect at its frame; the player ends a segment there.
- **Latency.** Everything that is heard together is late by the same amount. A machine that follows the beat is told the
  place in the song of the sound that reaches it, so it may stand behind machines that are late themselves. Notes for a
  machine whose sound arrives late wait for that sound, also those that come over a cable.
- **Stops and jumps.** Stopping, jumping and the loop's end release every note the player started.

### Effect commands (letter, two hex digits)

They act on the note of their column, through note expressions wherever possible, so that they work on any
instrument that supports expressions. `mem` = with value 00 the command repeats its last value in that column.

| Cmd | Does | Detail |
|---|---|---|
| `Dxy` | Volume slide | `Dx0` up, `D0y` down by x or y per tick (of 64); `DxF`/`DFy` once at the row's start. mem |
| `Exx` `Fxx` | Pitch slide down / up | xx sixteenths of a semitone per tick; `EFx`/`FFx` fine (once), `EEx`/`FEx` extra fine. mem |
| `Gxx` | Slide to the note | The cell's note does not start: the sounding note slides to it, xx/16 semitone per tick. mem |
| `Hxy` `Uxy` | Vibrato, fine vibrato | speed x, depth y. mem |
| `Jxy` | Arpeggio | per tick: +0, +x, +y semitones. mem |
| `Kxy` `Lxy` | `H00`+`Dxy`, `G00`+`Dxy` | |
| `Ixy` | Tremor | on for x ticks, off for y. mem |
| `Mxx` `Nxy` | Column volume (00–40), its slide | multiplies the note's volume. `N`: mem |
| `Oxx` | Start offset | sets the instrument's `offset_param` to xx/100h before the note, and back to 0 before the next |
| `Pxy` `Xxx` | Pan slide, set pan | `X80` is the middle. `P`: mem |
| `Qxy` | Retrigger | every y ticks; x changes the volume each time as on the classic trackers. mem |
| `Rxy` | Tremolo | speed x, depth y. mem |
| `SCx` `SDx` | Cut after x ticks, start after x ticks | |
| `Txx` | Tempo | 20h–FFh sets it; `T0x` down, `T1x` up per tick. mem |
| `Vxx` `Wxy` | Master volume (00–80), its slide | `W`: mem |
| `Yxy` | Panbrello | speed x, depth y. mem |
| `Zxx` | Free | sets the instrument's `z_param` to xx/7Fh |

Unknown commands do nothing. `Axx`, `Bxx`, `Cxx` (speed, jump, break) are not used: the arrangement does that.

## Rules for everyone

- **Audio thread:** never allocate, free, lock or panic. Queues between threads are lock-free and of fixed size;
  say what happens when one is full. Prove it with a counting-allocator test.
- **Block size must not matter:** the same song rendered in blocks of 64, 256 and 1000 frames gives the same samples.
- **Neither must the number of threads:** `hum-graph` runs machines that do not listen to each other side by side
  (`HUM_THREADS`, a number or `auto`; 1 unless set), and gives the same samples to the last bit with any number.
  So a machine keeps nothing outside of itself, and every thread that makes sound follows the audio thread's rules.
  Live, its workers ask for the priority of the audio thread; in a render they do not.
- **Test first.** Test names are sentences. Know for each test which change in the code would break it.
- **Files under about 600 lines.** Comments short and plain: why, not what. Every `unsafe` has a `// SAFETY:` line.
- **Nothing copied** from other projects: no code, tables, fonts or samples. Papers, published measurements and
  public format documentation are the sources.
- **No brand, product, artist, label, song or film names** in anything the user sees or in identifiers.
- **The owner's machine:** never open a window on their display, never play sound, stop only what you started,
  read nothing outside the repo and the scratch folder. Cargo only through the wrapper, with your own target folder.
- **Stay in your folders.** If something outside them has to change, say so in your report.
