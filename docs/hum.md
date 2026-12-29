# Hum

Hum is a modular tracker. A song is a graph of machines wired with cables; patterns of rows play them; an arrangement
puts patterns, recordings and drawn envelopes in time. Every instrument and every effect is a plugin (CLAP), those of
this repository and those you have already.

This page is the manual: installing the program, working in its window, and what it does from a terminal. How to let an
assistant work on the open song is in [hum-assistants.md](hum-assistants.md).

## Install

```sh
scripts/install.sh
```

builds everything in release mode and puts the program in `~/.local/bin/hum` and the plugins, 27 of them, in `~/.clap`.
What each is for is told in the [README](../README.md#the-plugins-made-along-with-hum). Other folders:
`BIN_DIR=... CLAP_DIR=... scripts/install.sh`. Only one half: `scripts/install.sh hum`, `scripts/install.sh plugins`.

## Start

```sh
hum                          # opens the song that was open last
hum songs/dub                # opens this one: a folder with a song in it, or a .hum file
hum --no-audio               # without a sound card and MIDI devices
```

The sound card is chosen on the setup screen: press F12 twice. There are also the MIDI devices to listen to, the
colours and the size of the letters, folders with more plugins, and the switch that lets assistants in.

The list of sound cards begins with the default output, which is the right one for most. Then come the sound servers,
and each output of each card twice, both without other programs beside Hum: "direct" plays only what the card itself
can do, "with conversions" any rate. Below the line stands all else that the system offers: rate converters, surround, other
ways to the same cards. Enter opens a card. The screen says which one is open, at what rate, with blocks of how many
frames, and how many gaps there were in the sound since then; if there are any, take larger blocks. A card that does
not open leaves its reason there, and the one before goes on. If the card of the last time cannot be opened at the
start, Hum says so in its last line and works without sound. If the card stops while it is open, because it was pulled
out or has taken no sound for some seconds, the song stops and the last line says why; Enter on a card in the list
opens it again. After `--no-audio` no card is open until you open one.

A song is one file, `NAME.hum`, and the folder `NAME-samples` beside it with the sounds it uses. A folder of its own with
the file `song.hum` and the folder `samples` is as good. Without a name Hum opens the song you had last.

A song that is opened is followed to its sounds only in that folder, in `renders` beside it and in the folders you last used
on the files screen, but there to nothing whose name begins with a dot. If the song file names a sound anywhere else, which
one from somebody else may do, Hum does not read it: the last line names such files, the samples are silent, a save does
not copy them, and the file goes on naming them. If you want one, load it yourself: Alt+R on the samples screen takes a file
for the sample in view, as for one whose file is gone, and the Layers machines that played it follow; what only Layers plays
is loaded in the window of Layers. The commands below keep to the same rule. Pads and Scratch read their own files, from
wherever you took them.

All other sounds are copied to the song when you save it, so a song you saved asks nothing of you, but for two cases. An
earlier Hum left a sound where it was if it lay beside the song file: such a sound is read, and copied by the next save, only
if the folder is one you used on the files screen; to open the song there is enough. And if the folder of the sounds, or
`renders`, is a link to another place, say on another disk, Hum does not follow it, unless the place it leads to is a folder
you used. A save that puts sounds into such a folder says so.

A file may hold keys that this Hum does not know: a later one wrote them, or they were misspelled by hand. Such a song
opens, and Hum says how many there are, which is the first, and whether the file has a later format. They are not in the
song, so the first save over that file keeps it as it was beside the new one, as `NAME as it was.hum`. A line of a
pattern that cannot be read is not passed over: the song does not open, and Hum says which line it is.

If the window is ever lost while a song has changes that were not saved, the song is kept as it was under
`~/.local/share/hum/rescued`; the file it came from stays as it is. The terminal says where, and the next start opens that
copy, with a line that says what it is and where the song came from. If it cannot be kept there, the sounds that were
recorded or made in this session stay where they are, and the terminal names the folder. A copy is kept in the same way when
an assistant opens another song while yours has changes that you did not save.

The file holds the sound of every plugin as it is at that moment. If a plugin cannot save its sound, the last line names the
machine, and so does the answer to Ctrl+S. The song then has the sound that the plugin gave before, and the plugin
is asked again with the next save.

## The screens

One screen is in front at a time. **F1 shows every key of that screen.** Esc or the right mouse button opens a menu with
most of them, except where Esc closes something first. The tables below are the ones to begin with.

The keys of the next table work while a menu, a list or a question with buttons is open as well: it is closed, and the key
does what it always does. Only where you are typing a name, a path or a value do they wait until you are done: Enter or Esc.
The question about changes that were not saved stays as well, until you answer it: S, D, or C and Esc.

| Key | Screen, or what it does |
|---|---|
| F1 | Help for this screen; again: the messages so far |
| F2 | Pattern editor |
| F3 | Samples |
| F4 | Machines; again: instruments |
| F11 | Arrangement; again: turn it on its side, or back |
| F12 | Song settings; again: setup |
| F5 | Play the song from its start; while nothing is arranged yet, the pattern |
| F6 | Play the pattern, over and over |
| F7 | Play from the cursor |
| F8 | Stop; again: silence, and back to the start |
| F9 | Open a song (Shift+F9: a new one). Where a screen has no other use for them, Ctrl+O and Ctrl+N do the same |
| F10 | Save under another name (Ctrl+S: save) |
| Ctrl+Z, Ctrl+Y | Take back the last change, bring it again |
| Ctrl+Q | Leave Hum |

In a small window, or with letters of double size, the setup screen shows its parts below each other: `▼ more` says that
there are others, and Tab leads to them. When a sound is loaded, the places and the files take turns there; Left and Right
go between them.

### Patterns (F2)

Rows run down, tracks stand side by side. A track has note columns (note, instrument, volume, pan, delay, effects) and
parameter columns. One pattern can play any number of machines. It has up to 65,536 rows, and at that length up to 256
columns, more if it is shorter; all patterns of a song together may be four times as large as that.

Notes are typed on two rows of keys, by their place and not by what is printed on them: `Z S X D C V` ... is one octave,
`Q 2 W 3 E R` ... the next one up. With the cursor on a note, these keys write; elsewhere digits and letters write the
field under the cursor.

The octave, the step and the instrument in hand stand in the top line of the window, beside the marks Rec and Follow. The
mouse works there on every screen: the wheel turns the octave and the step, a click switches Rec and Follow, a click on
the instrument shows the list of them. Where a column hides its instrument numbers (Alt+H), a `*` behind a note says that
another instrument than the track's plays it.

In a small window the names in the top line get shorter and then go. Where there is no room left for the octave, the step
and the instrument, the line over the rows of the pattern editor shows them, as far as they fit.

The key in the middle is C-5 here, as in the old trackers. Plugins' own windows usually write it C4: a key has there an
octave number that is one lower. Drummer, Percussion, Piano, Glass, Stomp and Sweep write their keys as Hum does. The
sampler's keyboard shows the number of the key under the pointer as well, 60 for this one.

A new song has no machine yet: F4 and Insert add one, F2 and Enter make the first pattern for it. While the song plays,
Follow (Ctrl+F) shows the pattern that plays; a pattern you choose yourself stays, and the line under the rows says which
one plays meanwhile.

| Key | |
|---|---|
| `` ` ``, 1, Shift+`` ` `` | On a note: note off, cut, fade |
| . / Space / Enter | Clear the field / write the last value again / pick up what is here |
| Tab, Shift+Tab | Next track, previous track |
| Alt+Up, Alt+Down | Octave up, down |
| Ctrl+Up, Ctrl+Down | Previous, next instrument |
| Alt+N | How many rows the cursor moves after a note |
| Alt+B, Alt+E | A block begins, ends here; Shift with the arrows marks too |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut, paste over |
| Alt+Q, Alt+A | The block a semitone up, down |
| Alt+K | Ramp the field under the cursor over the block |
| Ctrl+N, Ctrl+P, Ctrl+Left/Right | New pattern, choose one, go to the one before or after |
| Ctrl+L, Ctrl+B | Number of rows, rows per beat |
| Ctrl+T | Add a track |
| Ctrl+Shift+N, Ctrl+Shift+P | Add a note column, a parameter column |
| Alt+H, Alt+T | Which parts of a column are shown; fold the track |
| Ctrl+R, Ctrl+Shift+R | Render the pattern to a sample, to a file |
| Ctrl+P, then Ctrl+R or Ctrl+Shift+R | Render the pattern marked in the list, without opening it: to a sample, to a file |
| Alt+R | Rec: write what is played into the pattern, see [MIDI keyboards](#midi-keyboards) |

#### Notes that are played

Notes that are typed sit on the grid, and one is as hard as the next. Three commands write into a pattern what a player
does to it, in the marked block, or in the whole pattern if nothing is marked:

| Key | |
|---|---|
| Alt+W | Feel: when and how hard each sixteenth comes, early or late |
| Alt+Shift+W | Spread the chords: their notes one after the other |
| Alt+Y | Phrase: volumes that swell to the middle of the rows and fall back |

Each opens the same box; Tab goes to the next of the three. Up and Down go from line to line, Left and Right change the value,
digits type it, and Enter does it. The numbers stay for the next time. If more than one is wanted, spread the chords first,
then give the feel, then the phrase, each once: a second time adds to the first.

An [assistant](#assistants) has them as operations of the tool `pattern_edit`, and so have you with
[`hum call`](#hum-tools-hum-call) or in a [script](#hum-run):

```
@pattern_edit pattern=Verse op=spread amount=12 columns=["Keys"]
@pattern_edit pattern=Verse op=feel amount=Pocket push=4 seed=7 columns=["Bass"]
@pattern_edit pattern=Verse op=phrase amount=70-110% rows=00-1F columns=["Horns"]
```

There are six feels: Straight, Pocket, Laid Back, Evening, Upstroke and Shuffle Light. `push` moves the whole part by so many
milliseconds, `loose` moves each note by itself, and `drift` leans slowly to and fro, together in all columns that got the
same `seed`. The same seed gives the same notes again.

Nothing of this is hidden: it stands in the volume and delay columns, where you can change it, and one step of Ctrl+Z takes
it back. A note that comes early stands at the end of the row before, with a large delay (F7 is 9 of 256 parts of a row early).
If that row is not free, the note stays where it is, and the answer says how many did.
`hum call guide '{"topic": "pattern"}'` tells the rest.

#### Patterns as text

A script and an assistant write patterns as text with the tool `pattern_write`, and so can you with `hum call`. The grid looks as
on the screen; `hits` and `line` are short forms for drums and for melodies and chords:

```
@pattern_write pattern=Verse rows=32
hits Drums C-3  X.......X.......
line Organ step=4  C-5+E-5+G-5*2 === . | D-5+F-5+A-5*3 ===
line Bass step=4   D-3*1.5 ===*2.5 A-2*4
```

- **Lengths may be parts of a step.** `D-3*1.5` takes one and a half; the `===` behind it then comes in the middle of a step, as a
  note off with a delay.
- **A `===` in a line ends the whole chord that the same line began.** A line that *begins* with `===` knows no chord yet: it ends
  the note of its own first column only, and the other notes of a chord from an earlier line or pattern sound on. So does a
  line that begins with fewer notes than are held.
- **`===+` ends the notes in its column and in all columns to its right** in the track. Put it at the head of such a line:
  `line Organ at=10 step=4  ===+ . D-5+F-5+A-5*2`. `^^^+` cuts them, `~~~+` lets them fade, `-+` is another way to write `===+`, and
  a length may follow: `===+*2`. The line then speaks for all those columns, and empties what stood in them between its
  `at=` and `to=`. In the grid, write `===` into each column.
- **`pattern_write` warns** of notes that such a line leaves sounding: in the same pattern it says which and until which row,
  and for a chord of another pattern behind which one this would happen. It knows only chords whose notes were struck in one row.

`pattern_read` gives the text back. One answer holds about 20,000 characters, which can be as few as 45 lines of a pattern with
many columns. Where there is more, its last line says so and how to go on: `from_line=46`. Or ask for less, with `rows` and
`columns`. `hum tools pattern_read` lists the arguments.

### Machines and cables (F4)

Every machine is a box; the master is where the song ends. There are three kinds of cables: sound, notes and control. A
control cable lets a parameter of one machine move a parameter of another, along a curve that you draw. The panel at the
side shows what is selected: the parameters of a machine, or for a cable its settings and a picture of what passes.

For a sound cable and for the master, "Level" in the panel says how loud it is: `3 s`, the loudness of the last three seconds in
LUFS; `all`, the loudness of everything since play began (or since you selected it, if that was later); `true peak`, the highest
point of the wave since then in dB; `sides`, the share of the sound from 200 Hz to 8 kHz that differs left and right (0 % is mono).
"all" is missing when the window was too busy to get every bit of the sound.

A box with the mark `no cable` has an output that sounds and leads nowhere, while another output of the same machine has a cable: a
pad of Pads, say, that was sent to an output of its own. The panel names the output. Drummer is left out, since its other
outputs only repeat what is in the first one.

| Key | |
|---|---|
| Insert | Add a machine |
| Arrows | Select the next box; Ctrl+Arrows move it |
| Enter | Open the plugin's own window |
| Alt+L | Choose one of the plugin's sounds |
| Alt+C | Connect: choose the other box, Enter |
| PageUp, PageDown | Go through the cables of the box |
| Alt+E | Put an effect into the cable |
| Alt+M, Alt+S, Alt+B | Mute; solo; bypass the effect |
| Tab | To the panel and back. There: Up, Down to a line, Left, Right to change it |
| Ctrl+Shift+R | Record what passes the box or the cable; again: stop |
| Delete, Ctrl+Delete | Delete; take an effect out and join its cables |
| Alt+P | Hide the panel, so that the boxes have the whole window; again, or Tab: open it. The mouse does it at the ▶ in the panel's first line and at the strip that is left |
| Alt+T | Put all boxes in order, from the sources at the left to the master at the right. They are kept so when machines or cables come and go, until you move a box by hand |

While a machine is solo, only sound that passes through it gets to the master. What feeds it stays, and so do the effects
behind it: an instrument is heard with its echo, a bus with all that goes into it, an echo without the dry sound beside
it. With several solos, what passes through any of them is heard. The cables that carry nothing for that are dashed, and
the names of the machines that are cut off are dim; the list of instruments and the heads of the tracks show no level
for them. A muted machine stays silent, solo or not. Machines for notes and
macros go on as before. Solo is kept in the song and counts when the song is rendered; a render, a measurement or a
sample of one machine takes no notice of it.

With the mouse: drag a box to move it, drag its edge to connect it, drag the arrow on a sound cable for its gain,
double-click a box for the plugin's own window. While a plugin's window is in front, the note keys play that plugin, and
F1 to F12, Ctrl+S, Ctrl+Z and Ctrl+Y work as in Hum's window.

Some plugins are late: a limiter has to look ahead. Hum evens that out, so that all that is heard together stays together.
Notes wait as well, those of a pattern and those that come over a cable, if the machine they lead to gets its sound late.

#### One row of notes for a kick and the hole it needs

A note hub passes its notes on to every machine it has a cable to. So one column can play a kick and, with the same notes, a
Duck that takes the bass out of its way:

```
@song_set bpm=200
@machine_add
Hits type=note_hub
Kick type=Stomp sound="Frenchcore Bounce" to="Master gain=-6dB"
BassRoom type=Duck sound="Fast Hard Kick by Notes" to="Master gain=-8dB"
Bass type=Growl sound="Clean Sub" to=BassRoom
@cable_set
Hits -> Kick notes
Hits -> BassRoom notes
@pattern_write pattern="Hard" rows=32
hits Hits G-2 X...X...X...X... X.X.X.X.XXXXXXXX
hits Bass G-1 X...............
@sequence_write text="at b1 Hard"
```

Run as it stands, the bass is 34 to 60 dB down in the 12 ms after each of the sixteen kicks, against the same bass before the
Duck. At the rows between the first, slow ones it is back to within 3 dB.

This is the way for distorted kicks. A Duck can also listen to the kick itself (`Kick -> BassRoom:2` and a sound such as Neuro
Bass), but there a long distorted tail hides the next kick; see [Duck](../README.md#the-plugins-made-along-with-hum). A second
Duck for pads and leads needs only one more cable, `Hits -> MusicRoom notes`.

### Samples (F3)

The song has a pool of sounds. This screen shows one of them and changes it. Every change can be taken back.

| Key | |
|---|---|
| Space, Enter | Play the selection or from the cursor; play everything |
| Up, Down, Ctrl+Up, Ctrl+Down | Zoom in, out, to the selection, all the way out |
| Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+M | Cut, copy, paste in, mix in |
| Ctrl+T | Crop to the selection |
| Alt+M | Amplify in percent, far into distortion |
| Ctrl+N, Ctrl+F, Ctrl+Shift+F | Normalise, fade in, fade out |
| Alt+G | Reverse |
| Alt+T, Alt+Shift+T, Ctrl+Shift+T | Speed, pitch at the same length, length at the same pitch |
| Alt+X, Alt+Shift+X | Repair the selection as a click; find clicks |
| Ctrl+L, Ctrl+U, Alt+V | Loop the selection, find a good end, crossfade the loop |
| Ctrl+H, Ctrl+Shift+H, Insert | Slice by hits, evenly, at the cursor; the mouse moves a slice by its line or its number |
| Alt+S | In a small window: more of the numbers below the wave |
| 1 to 9, 0 | Hear one of the first ten slices; with Shift the next ten |
| Alt+1 | A new instrument that plays the sample: its slices on keys of their own, or the whole of it on all keys |
| Alt+5 | One more layer of the instrument in hand, if that is a sampler |
| Alt+2, Alt+3 | A pattern that plays the slices in order; each slice a sample of its own |
| Ctrl+P | Process through effects |
| Ctrl+R | The last edit again, on what is selected now |

Ctrl+P lists the effects of the song, as they are set there, and every other effect plugin that Hum has found. Enter on a
plugin shows its sounds; Enter on one of them runs the selection, or all of the sample, through it. The plugin does not
become a machine of the song. For several in a row press Insert instead of Enter: it takes the effect and asks for the
next, Backspace takes the last one out again, and the first line, "Go", runs them all as one step of Ctrl+Z. Left and
Right choose what becomes of an echo or a room that rings on after the end: it is kept until it is silent, up to the time
shown, or cut. Behind the last slice or a loop it is cut unless you choose otherwise, since the length matters there.

The numbers below the wave need a wide window to stand side by side. In a narrower one they take two rows, and where there is
no room for those either, the last line says "Alt+S more 1/4": the key, a click there or the wheel over the numbers goes on
to the next ones.

### Arrangement (F11)

Lanes hold pattern clips, pieces of recordings, and envelopes for any parameter. F11 again turns the same lanes on their
side: time runs down as in a tracker, or to the right. The keys below are those for time that runs down. When it runs to the
right, the arrows turn with it: Ctrl+Shift+Left and Ctrl+Shift+Right make a clip shorter and longer.

A note that nothing ends goes on into the clip that follows at once on the same lane. There the first note or `===` in the
column of its own machine ends it, or the first one in the column with the same number if that comes earlier. It ends with
its clip if no clip follows, if the next pattern has no column with that number (it has fewer tracks, say), or if
nothing stands in that column and none is of its machine. Write `===` where a long note is to end.

A pick-up that nobody ended is easy to miss, so `sequence_write`, [`measure` and `render`](#hum-tools-hum-call) name such notes,
with machine, row and pattern: those that sound on for two bars or more after their clip, or for one if the next pattern has no
column of their machine. They leave out drums, and samplers whose notes the song never ends. **They do not see** a note that
hangs inside of its pattern, nor a shorter one after it, and name four places at most. A chord of which one note was let go and
the rest not is mostly of that kind: `pattern_write` [warns of it](#patterns-as-text) when the text is written, and nothing does
later.

A click on the line of an envelope makes a point there, a point is moved by pulling it, and the right button on a point
removes it. The line at the bottom says the value while the point is held.

| Key | |
|---|---|
| P, N | Put a pattern here from a list; a new pattern here |
| Enter | Open the pattern or the sample of the clip |
| I, O | Import a sound file here; a sample from a list |
| S, M | Split at the cursor; mute |
| Ctrl+D | Duplicate behind itself |
| Alt+Arrows | Move the clip |
| Ctrl+Shift+Up, Ctrl+Shift+Down | Shorter, longer by a row |
| Alt+Home, Alt+End | Fade in until the cursor, fade out from it |
| Ctrl+Enter, R, Ctrl+M, Ctrl+L | Add a lane, rename it, mute it, solo it |
| V, Shift+Enter, Y | Add an envelope; a point at the cursor; the shape after it |
| L, Shift+L | Loop the block or the clip; loop on or off |
| K, J | Set a marker; go to the next one |

#### The tempo

A song has the tempo that is set on the song screen (F12), until something changes it:

- **An envelope of the master's Tempo** in the arrangement (V, then the master and Tempo). A line between two points is a ramp,
  straight in beats a minute over the beats; the shape Hold stays until the next point and jumps there. In a script or
  for an assistant:

  ```
  @automation_write target=Master.Tempo points="b1=150 hold b33=150 b41=190 hold"
  ```

  This plays at 150, climbs to 190 from bar 33 to bar 41, and stays there. For a jump leave the ramp out: `b1=150 hold b33=190 hold`.
- **A column for the master's Tempo** in a pattern (Ctrl+Shift+P), with a value where it changes.
- **The command T** in an effect column: T20 to TFF set the tempo in hex (TAC is 172), T0x and T1x make it slower and faster
  by x with each tick.

Notes, envelopes, echoes and effects that follow the beat go along. Recordings and long samples do not: they keep their speed. The
position in minutes and the length of a render count with the envelope, not with commands and columns inside of patterns.

A pattern that is played or rendered alone has the tempo that is set, since it has no place in the song. Rendered from its
clip in the arrangement (Shift+R) it has the tempo that the envelope has where the clip begins, from its first row to its
last. An assistant that measures a pattern by its name hears it at the tempo where it first plays.

## MIDI keyboards

Hum listens to every MIDI device, also to one that is plugged in later. The setup screen (F12 twice) lists them; Enter or a
click switches one off, and it stays off the next time. Other programs find Hum as the MIDI port `Hum` and can send to it.

What is played goes to the instrument in hand, with its velocity. Pitch bend, controllers, the pedal and pressure go to the
same plugin, which does with them what it does; Hum itself does not tie a knob to a controller. To send a keyboard elsewhere,
add a "MIDI in" machine (F4, Insert) and draw a notes cable from it to an instrument or a note hub: then its notes go there
and no longer to the instrument in hand. In the panel it can be told to listen to one device only. Notes that are held
while a sound card is opened, or opened anew with other blocks, end there; what is played while none is open is not heard.

With Rec on (Alt+R) the pattern editor writes down what is played:

- While the pattern in view plays, each note goes into the row in which you heard it, on the track of the cursor. If it
  came later than the row, the delay column says by how much (80 is half a row). Letting go writes a note off. What the
  buffer of the sound card holds back is taken off; the delay of a sound server or of the loudspeakers is not known to Hum.
- While nothing plays, a note goes to the cursor, which moves on by the step (Alt+N). The end of a note is not written.
- Notes that are struck together go into note columns side by side. If the track has too few, new ones are made.

## Rendering and recording

A pattern becomes a sample with Ctrl+R in the pattern editor. The arrangement renders a clip (Ctrl+R), its pattern alone
(Shift+R) or the marked range (Alt+R) to a sample; its menu has the same for files, and for the whole song. Rendering
does not need the sound card and does not wait for the time to pass. While it goes on, the last line shows how far it
is, and Esc gives it up. The whole song is offered its title as the name of the file; when the file is done, the last
line says where it is.

The tool `render` can also write the parts of a mix: `stems=machines` gives a file for everything that goes into the
master, `stems=buses` one for each cable into the first machine of the chain before the master, before its effects. Where
several cables lead into the master, both give the same files. The song is rendered once for the mix and once more for each file,
so this takes long: ask for the bars you need with `from` and `to`.

### A start in the middle

What starts at bar 33 should have the notes that were struck in bar 32, and the echo of bar 31. So a render or a measurement of a
part of the song begins earlier and leaves that out of the file. The argument `run_up` of `render` and `measure` says how much:

| `run_up=` | |
|---|---|
| `short` | The usual one: 8 to 30 seconds before, from a bar where it cuts no held note in two if there is one. Good to some tenths of a decibel in a mix |
| `whole` | From the start of the song: the same as that part of a render of all of it, and as slow |
| `none` | It begins in silence: notes that began before, echoes and rooms are missing |

What `short` cannot get right is all that runs freely: slow oscillators, a chorus, the chance in played strings and drums stand
elsewhere than in the whole song. In six parts of three songs that made 0 to 0.4 LU. For many exact numbers of one song render
it once and measure the file: `file=mix.wav` with `from` and `to`. `hum render --from` and the renders of the window take the
short one.

In the window there is no run-up: F7 and a jump while the song plays strike held notes again at once, but not those of drums and
samplers.

To record what one machine or cable gives, select it on the machine screen and press Ctrl+Shift+R; the same keys stop.
Leaving Hum, a new song and opening another one end a recording as well: it is a sample of the song then, and the usual
question about changes that were not saved comes after it. An assistant cannot open another song while you record.

## Mixing by numbers

The tool `measure` renders the song, a part of it, a pattern or one machine without playing it, and says in numbers what
would be heard. An [assistant](#assistants) uses it, and so can you, with [`hum call`](#hum-tools-hum-call):

```sh
hum call measure '{"each": "section"}' --song songs/dub
hum call measure '{"from": "bar 17", "to": "bar 25", "each": "machine"}' --song songs/dub
hum call measure '{"from": "bar 17", "to": "bar 25", "without": ["Desk.Colour On"]}' --song songs/dub
```

- **Loudness** in LUFS and **true peak** in dB, for the whole and over time, and **PLR**, the true peak minus the loudness: how
  far the peaks stand out.
- **Tilt**: by how many dB per octave the mix falls from the bass to the highs, and the band that stands out most from
  that line. **Sides**: the share of the sound that differs left and right.
- `each=machine` renders every machine alone as well: how loud it is, which two are in each other's way, and which room comes
  back so quietly that it is hardly heard.
- `without` renders the same bars again with the parameters you name at 0 or Off, and says how much new sound, distortion or
  noise, they add. The song is not changed. Here `Desk` is the name of a machine in your song. Chance in an instrument
  counts as new sound too, and so do a limiter that moves quickly and an echo or a room of more than a tenth of a second. A
  filter, a split into bands, a delay and a wider image do not. For a stage on a bus, listen `at` that bus.
- With `from`, a [run-up](#a-start-in-the-middle) that is not heard is played first; the line `run-up` says from where.
- **Warnings** come last, in words: a sound that is clipped or nearly mono, [a note that is held long after its
  pattern](#arrangement-f11), an output that sounds and has no cable.

The guide to mixing has a table of what these numbers should be for each style, how the machines are wired for a clean
mix, and what to do when a number is off:

```sh
hum call guide '{"topic": "mixing"}'
```

Its aims were measured and reckoned, not listened to.

The three bands of Finish add little: -35 dB of new sound and less with nothing behind them, in two songs and three sounds.
Earlier versions of `measure` read -13 to -17 dB, because they took the turned phase of the split for new sound. On a loud mix
`without=["End.Bands On"]` still reads about -20: the clipper behind the bands then cuts other peaks. `without=["End.Amount"]`
leaves the split in both, and says what the bands do. The five demo songs have no bands
on the master. They end in the sound Only the Limiter with `"Clip On"=On`, in Clean and Open, or in Hard Dance with `"Bands
On"=Off`. [More about the bands](../README.md#the-bands-of-finish).

## Assistants

With "Assistants" switched on on the setup screen, an assistant such as Claude can work on the song that is open while
you watch. Each thing it does is said in the last line, and each change of the song is one step of Ctrl+Z. If it opens
another song, a copy is kept of what you did not save. Besides the tools for songs it has `look`, a picture of any screen.
It can read and write files only in a few places: the song's sounds and renders, the folders you last used on the files
screen, and Hum's own folder for songs. [hum-assistants.md](hum-assistants.md) says how to set it up, and tells exactly
which files it may touch.

## Commands

`hum --help` lists the commands, `hum COMMAND --help` explains one. Those below need no window and
no sound card, and never make a sound.

### Where plugins are looked for

1. In the folders given with `--plugins DIR` (as often as you like), and only there.
2. Otherwise in the folders that the environment variable `HUM_PLUGINS` names, separated by colons, and only there.
3. Otherwise in the plugin folders of Hum's setup screen, in those of `CLAP_PATH`, and in `~/.clap` and `/usr/lib/clap`.

A new plugin file is looked into by a process of its own, so one that crashes does no harm. What was found is
remembered; only changed files are looked into again. Files that failed are remembered too, so that they do not cost
their time at every start. `hum plugins`, and a second search in the same session (Ctrl+R on the setup screen), look into
them again: do that after you have installed something that a plugin missed.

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

`hum call` leaves the song on disk as it is unless `--save` is there: `machine_set` or `pattern_write` without it answer as if all
were done, and the change is gone when the command ends. A last line says so, which is easy to miss in a script. Two tools write by
themselves: `render` its files, and `song_save`.

Renders go into the folder `renders` of the song, or to a place below the song's folder. A path that leads elsewhere is refused,
also for the `file` that `measure` listens to; `--renders DIR` names another folder, for both. `hum render -o` writes anywhere.
Some answers have a picture; `--png FILE` keeps it.

### hum run

A script is a text of such calls, and a whole song can be made by one. [crates/hum/examples/first.hum.txt](../crates/hum/examples/first.hum.txt)
is a short one that makes four bars of double bass, looks at the numbers and renders a file:

```sh
hum run first.hum.txt --save first     # makes the folder first with the song in it, and first/renders/first.wav
hum run louder.txt --song first --save first
```

- A line that begins with `@` is a call, with its arguments as `key=value` or as JSON. What stands in the lines below it
  is its text. A line that begins with `#` is a comment.
- `@expect WORDS` stops the script if the answer before it does not have these words in it.
- Every call is printed with its answer, the same one that an assistant would get. The first call that is refused stops
  the script; with `--keep-going` it goes on, and Hum still ends with 1. `--quiet` prints only what went wrong.
- With `--save FOLDER` the song belongs into that folder from the first call on: what the script renders goes to
  `FOLDER/renders`, and the song is saved at the end. `--renders FOLDER` sends the renders somewhere else.
- Without `--save`, paths count from the song's folder, or from the script's folder as long as the song has no file. A
  script may save by itself with `@song_save path=NAME`.
- `hum run -` reads the script from standard input.

### hum render

```sh
hum render songs/dub -o dub.wav
hum render songs/dub -o drop.wav --from "bar 17" --to "bar 25" --bits 16 --rate 44100
hum render songs/dub -o beat.wav --pattern Beat
```

It prints how long the file is, how loud, and what is wrong with the sound. The end of the song gets four seconds more
for what rings on; `--tail SECONDS` changes that. With `--from` it has the short [run-up](#a-start-in-the-middle). The same song gives the same file every time.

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

## What is not there yet

- **Playing live is hardly tried.** While Hum was built, sound was only played into the `null` device, and as silence into
  the default output. The first fourteen demo songs have been heard since, as files. The newer plugins and songs, the
  feels and the aims in the guide to mixing are made by measurement alone.
- **Real-time priority** for the audio thread is asked for the plain way only, which works where your user has an
  `rtprio` limit (`/etc/security/limits.d`). Desktop systems also grant it through RealtimeKit; Hum does not ask there.
  Without either, sound may drop out when the computer is busy.
- **A plugin that crashes takes Hum down.** Plugins run inside the program; only the look into a new plugin file is made
  by a process of its own.
- **Only CLAP plugins.** No other plugin format is hosted, and the machines of the old modular trackers cannot be loaded.
  [design/reference/compat.md](design/reference/compat.md) holds the research.
- **No piano roll.**
- **No control machines** such as a slow oscillator or an envelope follower. Parameters are moved by macro knobs, pattern
  columns, drawn envelopes and controllers from outside.
- **Long work holds the window.** A render, or what an assistant measures, says in the last line how far it is, and Esc
  gives it up; so does closing the window. Nothing else can be done meanwhile: the rest of the screen stands still. Keys
  that are pressed while an assistant's work runs are carried out after it.
- **Long recordings are held in memory as a whole.** They can be of any length, but an hour in stereo at 48 kHz takes
  about 1.4 GB, and as much again for a moment while it is read. One recording ends by itself after some three hours at
  that rate, where a WAV file cannot be longer.
- **No automatic saving.** A song with changes that were not saved is kept only when the window is lost, or
  when an assistant opens another one.
