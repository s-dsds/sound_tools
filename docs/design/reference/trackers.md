# How the trackers we follow behave

A reference for the people building Hum. It says what the older programs do, so
nobody has to look it up. It is not a specification of Hum: the last page says
which behaviours we want to keep.

How to read it:

- "Unconfirmed" means remembered or guessed, not found in a source. Do not build
  something that is hard to undo on an unconfirmed line.
- Where a program's manual and its source code disagree, the source code wins,
  and the text says so.
- "Row" is one line of a pattern. "Tick" is the small step inside a row, except
  in Buzz, where a tick *is* a row.
- `x` and `y` are the two hex digits of an effect value. `h` marks a hex number.
- "Memory" means that value `00` repeats the last value used.
- Letters for keys are given for a US keyboard. In the original programs the
  piano keys go by position, so they fall in the same place on an AZERTY keyboard.

Contents

1. Impulse Tracker: pattern editor
2. Impulse Tracker: samples and instruments
3. Impulse Tracker: effects and timing
4. FastTracker II and MilkyTracker
5. Matilde Tracker, the tracker machine of Buzz
6. Renoise
7. Jeskola Buzz
8. Sound Forge and Poise
9. What could not be confirmed
10. What Hum should take from each

---

## 1. Impulse Tracker: pattern editor

Sources for this section, unless a table says otherwise:

- Original program source, `IT_PE.ASM`, `IT_K.ASM`, `IT_OBJ1.ASM`, and the manuals
  `IT.TXT`, `SUMMARY.TXT`, `UPDATE.TXT`: <https://github.com/jthlim/impulse-tracker>
- Schism Tracker help text (the modern open-source remake), used to cross-check
  keys: <https://github.com/schismtracker/schismtracker/tree/master/helptext>

"Schism" in a table marks something the original does not have.

### 1.1 Limits and layout

| Thing | Value |
|---|---|
| Channels | 64 |
| Samples, instruments | 99 each |
| Patterns | 200 |
| Rows in a pattern | 32 to 200, default 64 |
| Orders | 256 |
| Notes | C-0 to B-9 (0 to 119), middle note C-5 |
| Number style | decimal everywhere, except the effect column, which is hex |

One channel looks like `C-5 01 23 A02`: note, instrument, volume or panning,
effect. An empty one looks like `··· ·· ·· .00`.

The cursor has nine stops in each channel:

| Stop | Field |
|---|---|
| 1 | note |
| 2 | octave digit |
| 3, 4 | instrument tens, units |
| 5, 6 | volume tens, units |
| 7 | effect letter |
| 8, 9 | effect value, high digit, low digit |

### 1.2 Typing notes

| Keys, by position | Notes |
|---|---|
| `Z S X D C V G B H N J M` | C to B in the base octave |
| `Q 2 W 3 E R 5 T 6 Y 7 U` | C to B, one octave higher |
| `I 9 O 0 P` | C C# D D# E, two octaves higher |

| Key on the note column | Does |
|---|---|
| `1` | note cut, shown `^^^`: stops the sound at once |
| `` ` `` (under Esc) | note off, shown `===`: releases the note |
| Shift-`` ` `` | note fade, shown `~~~`: starts the fade-out. Schism only. The original plays it but has no key for it |
| `.` | clear the cell |
| Space | write the last note again |
| `4` | play the note under the cursor |
| `8` | play the whole row |
| Enter | pick up note, instrument, volume and effect under the cursor as the "last" values |
| `0` to `9` on the octave digit | replace the octave only |

Rules:

- A key that would give a note outside C-0 to B-9 writes nothing.
- Writing a note also writes the masked fields from their "last" values. The mask
  has a switch for instrument, volume and effect. Default: instrument and volume.
- `,` switches the mask for the field under the cursor.
- Clearing, cutting or note off on the note column also clears the masked fields.
- The note is heard as it is typed. With Caps Lock held it is heard but not written.
- Enter on a cell with no instrument keeps the old "last" instrument. It also
  turns templates off, unless the template mode is "notes only".
- There is no separate record mode. The pattern editor always writes.

### 1.3 Typing in the other columns

| Column | What you type | Notes |
|---|---|---|
| Instrument | two decimal digits, 01 to 99 | A digit replaces only its own place. After tens the cursor goes to units. After units it goes back to tens and down by the skip value. Typing also changes the "last" instrument |
| Volume | two decimal digits, 00 to 64 | Above 64 becomes 64 |
| Panning | same column, 00 to 64, another colour | `` ` `` on this column switches between typing volume and typing panning |
| Volume effect | a letter A to H, then one digit 0 to 9 | See 3.5 |
| Effect | a letter, then two hex digits | An option decides whether the cursor goes to the value after the letter ("link") or down ("split") |
| All of them | Space writes the last value, `.` clears | `.` on an effect value makes it 00 |

### 1.4 Octave, instrument, step

| Key | Does |
|---|---|
| Grey `/`, grey `*` | base octave down, up |
| `<` or `;` or Ctrl-Up | previous instrument |
| `>` or `'` or Ctrl-Down | next instrument |
| Alt-`0` to Alt-`9` | set the skip value (rows moved after each entry) |

The manual says Ctrl-Up and Ctrl-Down change the octave. The source and Schism say
instrument.

How skip works:

- After an entry the row moves down by the skip value, if that stays inside the
  pattern. If not, the cursor stays where it is.
- Up and Down also move by the skip value, but always by at least 1.
- With skip 0 an entry moves to the next channel. After the last channel it goes to
  channel 1 on the next row. This is how to type chords.
- Backspace moves the cursor back by exactly one entry.

### 1.5 Moving

| Key | Does |
|---|---|
| Left, Right | one stop |
| Alt-Left, Alt-Right | one channel |
| Tab | note column of the next channel |
| Shift-Tab | start of this channel, then the previous channel |
| PgUp, PgDn | by the major row highlight, default 16 |
| Alt-Home, Alt-End | by the minor row highlight, default 4 (Schism uses these for octave) |
| Ctrl-Home, Ctrl-End | one row, whatever the skip value is |
| Home | first press: start of the channel. Second: first channel. Third: first row |
| End | first press: end of the channel. Second: last used channel. Third: last row |
| Ctrl-PgUp, Ctrl-PgDn | first row, last row |
| Alt-Up, Alt-Down | scroll the view, keep the cursor |
| Ctrl-C | keep the cursor in the middle, on or off |
| Scroll Lock | follow the playing row, on or off |
| Ctrl-H | row highlight on or off |
| Ctrl-V | show the sample's own volume where the volume cell is empty |

| Key | Moves between patterns |
|---|---|
| Grey `+`, grey `-` | next, previous pattern number |
| Shift with those | four patterns |
| Ctrl with those | the pattern of the next or previous order |
| F2 on this screen | pattern options: rows, base octave, skip, highlights |
| Ctrl-F2 | set the length of several patterns |

### 1.6 Rows and undo

| Key | Does |
|---|---|
| Ins, Del | insert, delete a row in this channel only |
| Alt-Ins, Alt-Del | insert, delete a row in every channel |
| Ctrl-Ins, Ctrl-Del | roll the block down, up |
| Alt-Enter | store the pattern as the safe copy |
| Alt-Backspace | go back to the safe copy |
| Ctrl-Backspace | list of the last 10 undo states |

Undo records block commands, revert, and row insert or delete. It does **not** record
notes typed one by one. Choosing a state from the list adds a "redo" state.

### 1.7 Blocks

| Key | Does |
|---|---|
| Alt-B, Alt-E | mark the start, the end |
| Shift-arrows | mark while moving |
| Alt-D | mark 16 rows (the major highlight) of this channel. Press again: 32, 64... |
| Alt-L | mark the channel. Press again: the whole pattern |
| Alt-U | unmark. Press again: empty the clipboard |
| Alt-C | copy |
| Alt-Z | cut |
| Alt-P | paste by inserting: rows below move down |
| Alt-O | paste over (Schism: twice makes the pattern longer to fit) |
| Alt-M | mix: write only into cells that are empty. Twice: field by field instead of cell by cell |
| Alt-Y | swap the block with the one at the cursor. They must not overlap |
| Alt-Q, Alt-A | semitone up, down. Without a block: the note under the cursor |
| Alt-Shift-Q, Alt-Shift-A | octave up, down |
| Alt-S | set the instrument in the block to the current one |
| Alt-V | set the volume or panning to the last one typed |
| Alt-W | remove volumes that have no note or instrument beside them |
| Alt-K | slide volume or panning in a straight line from first to last row. Twice: clear them |
| Alt-X | slide effect values in a straight line. Twice: clear them |
| Alt-J | multiply volumes, 0 to 200 % |
| Ctrl-J | "fast volume" mode: Alt-J makes quieter and Alt-I louder by a set percentage, 67 % at first |
| Alt-F | double the block length: an empty row after each row |
| Alt-G | halve it: every second row is dropped |
| Shift-L | copy without the muted channels. Schism only |
| Ctrl-U, Ctrl-Y, Ctrl-K | vary volume, panning, effect values at random. Schism only |
| Ctrl-O, Ctrl-B | render the pattern to a sample. Schism only |

For Alt-K both ends must be the same kind, volume or panning. If the first end is
empty but has a note, the sample's own volume is used.

### 1.8 Templates

A template is the clipboard used as a brush. Alt-I steps through the modes, `:` turns
them off.

| Mode | When a note is typed |
|---|---|
| Overwrite | the whole clipboard is written at the cursor |
| Mix, pattern first | written only where the pattern is empty |
| Mix, clipboard first | clipboard wins where it has something |
| Notes only | only the notes; other fields follow the edit mask |

- The clipboard is moved in pitch by (typed note − note at its top left).
- The top-left cell must hold a note. If not, an error is shown.
- Notes are held inside C-0 to B-9.
- A template one row high also works for note cut, note off and clear, and all
  its notes sound when typed.
- With skip 0 the cursor moves down by the height of the template.

This is the quick way to type chords and drum stacks.

### 1.9 Several channels at once

- Alt-N adds this channel to a list, or takes it out. Alt-N twice opens the list.
- After a note, the cursor goes to the next channel in the list, on the row given by
  the skip value. With skip 0 the row moves down only after the last channel in the list.
- In the newer build, holding Shift while playing keys spreads a chord over the
  channels and stays on the row.

### 1.10 Channel views and muting

| Key | Does |
|---|---|
| Alt-T | step the channel through the view widths |
| Ctrl-`1` to Ctrl-`5` | choose a width: 13, 10, 7, 3 or 2 characters |
| Ctrl-`0` | normal view for this channel |
| Alt-R | clear all views |
| Alt-H | dividers between channels |
| Alt-F9 | mute the channel |
| Alt-F10 | solo the channel |
| `\` | mute on or off |
| `/` (main keyboard) | mute on or off, go to the next channel |
| `?` | mute on or off, go to the previous channel |
| Vertical bar | solo, go to the next channel |
| Alt-`\` | unmute all |

A muted channel still runs its global effects, such as tempo and jumps.

### 1.11 Playing and screens

| Key | Does |
|---|---|
| F5 | play the song and show the info page |
| Ctrl-F5 | play the song from the start |
| F6 | loop the current pattern |
| Shift-F6 | play from the current order |
| Ctrl-F6 | play the pattern from the current row |
| F7 | play from the mark, or from the current row if no mark |
| Ctrl-F7 | set or clear the mark |
| F8 | stop |
| F1, F2, F3, F4 | help, patterns, samples, instruments |
| F9, F10, Ctrl-S | load, save as, save |
| F11 | orders with channel panning. Again: channel volume |
| F12 | song settings |
| Shift-F9 | song message |
| `[` `]` | global volume down, up |
| `{` `}` | speed down, up (Schism: Ctrl-`[` and Ctrl-`]` for tempo) |
| Ctrl-P | length of the song |

Order list:

| Key | Does |
|---|---|
| digits | type a pattern number |
| N | the next pattern number after the order above |
| `+` | skip mark `+++`: this order is passed over |
| `-` | end mark `---`: the song goes back to the start |
| Ins, Del | insert, delete an order |
| Ctrl-F7 | play this order next |
| G on the info page | go to the pattern now playing |
| Q, S on the info page | mute, solo a channel |

---

## 2. Impulse Tracker: samples and instruments

Sources: as in section 1, plus `IT_I.ASM`, `ITTECH.TXT`, `FILTERS.TXT`, `HINTS.TXT` in
<https://github.com/jthlim/impulse-tracker>; Schism `sample-list` and `instrument-list`
help; Schism raw loader
<https://github.com/schismtracker/schismtracker/blob/master/fmt/raw.c>.

### 2.1 What a sample holds

| Field | Range | Meaning |
|---|---|---|
| Default volume | 0 to 64 | used when the volume cell is empty |
| Global volume | 0 to 64 | always multiplied in |
| Default pan | 0 to 64, or off | |
| C5 speed | 0 to 9 999 999 Hz | rate at which C-5 plays the recording as it is |
| Loop | off, forward, ping-pong; begin, end | |
| Sustain loop | off, forward, ping-pong; begin, end | runs until note off, then the normal loop takes over |
| Vibrato | speed, depth, rate 0 to 64; sine, ramp down, square, random | automatic, on every note. Rate is how fast it fades in |

Loop points can be moved with `+` and `-` while the note sounds.

### 2.2 Sample functions

| Key | Function | Exact behaviour |
|---|---|---|
| Enter | load | |
| Alt-A | change sign | flips the top bit of each value. In 16 bit the high byte only. Turns noise into sound, or sound into noise |
| Alt-B | cut before the loop | |
| Alt-L | cut after the loop | |
| Alt-E | resize, smoothed | new length in samples. Pitch changes unless C5 speed is corrected |
| Alt-F | resize, not smoothed | rougher, keeps the edges |
| Alt-G | reverse | |
| Alt-H | centre | moves the wave by −(lowest + highest) / 2 |
| Alt-I | invert | every value times −1 |
| Alt-M | **amplifier** | **0 to 400 %. Values past full scale are cut flat.** See below |
| Alt-J | scale the volume of all samples | 0 to 200 % |
| Alt-Q | 8 or 16 bit | asks whether to convert the data or only read the same bytes the other way |
| Alt-Y | work out C5 speed | bound in the source, but switched off: the code is commented out. It was meant to find the pitch of the sample. In Schism, Alt-Y turns text into a sample |
| Alt-grey `+`, `-` | C5 speed times 2, divided by 2 | |
| Ctrl-grey `+`, `-` | C5 speed up, down a semitone | |
| Alt-N | play new notes on new channels | so notes overlap while testing |
| Alt-C | clear the name | |
| Alt-D | delete the sample | |
| Alt-R | replace this sample by another one in the song | patterns follow |
| Alt-S | swap two samples | patterns follow |
| Alt-X | exchange two samples | in the list only, patterns stay |
| Alt-Ins, Alt-Del | insert, remove a slot | patterns follow |
| Alt-O, Alt-T | save as Impulse, as Scream Tracker sample | |
| Alt-W | save raw | newer build: saves WAV |
| Alt-P, Alt-V | copy a sample; crossfade the loop | Schism only |

The amplifier, in detail:

- It works on the whole sample and changes the data for good.
- It opens on the largest percentage that does not clip: 32768 / peak × 100,
  never more than 400.
- Anything typed above that clips hard. That is the well-known way to make a
  distorted kick. Repeating it at 400 % drives it further each time.
- There is no undo in the original.

### 2.3 Loading any file as raw sound

- Any file can be loaded. An unknown one is listed as "Unknown sample format" and still
  loads.
- The bytes are read as **8 bit, unsigned, mono**, from the first byte of the file,
  headers included.
- Volume 64, C5 speed 8363 Hz. These defaults, and "unsigned", come from Schism's
  loader, whose comment says the original does the same. The original's manual only
  says "assumed 8 bit".
- Schism reads at most 4 MB. The original's limit is unconfirmed.
- To read a headerless 16-bit file: Alt-A with conversion, then Alt-Q to 16 bit
  **without** conversion, then Alt-A again if the file is unsigned. The first step
  undoes the unsigned reading.

### 2.4 What an instrument holds

Note map: 120 rows, each saying "this key plays that note of that sample".

| Key on the note map | Does |
|---|---|
| Enter | pick up the sample |
| `<` `>` | previous, next sample |
| Alt-A | the same sample on every key |
| Alt-N, Alt-P | write the next, the previous note in order |
| Alt-Up, Alt-Down | move all notes a semitone |
| Alt-Ins, Alt-Del | insert, delete a row |

| Setting | Values | Meaning |
|---|---|---|
| New note action (NNA) | cut, continue, note off, note fade | what happens to the note already sounding on the channel when a new one comes |
| Duplicate check | off, note, sample, instrument | look for the same thing already sounding from this channel |
| Duplicate action | cut, note off, note fade | what to do to that one |
| Fade-out | 0 to 256 on screen, 0 to 128 in the file | how fast "fade" is: subtracted from a counter of 1024 each tick |
| Global volume | 0 to 128 | |
| Default pan | 0 to 64, or off | |
| Pitch-pan separation, centre note | −32 to +32 | pan moves by (note − centre) × separation / 8 |
| Volume swing | 0 to 100 % | random change for each note |
| Pan swing | 0 to 64 | random change for each note |
| Filter cutoff, resonance | 0 to 127, or off | a low-pass filter per note. Cutoff 127 with resonance 0 is "off" |
| MIDI | channel, program, bank | |

A useful setting from the manual, for strummed guitar: NNA continue, duplicate check
sample, duplicate action fade.

When the fade-out starts:

- a note fade is given, by an action, a command or the pattern;
- the volume envelope reaches its end;
- note off comes and there is no volume envelope, or the envelope has a normal loop.

"Update pattern data" (Alt-U) rewrites the patterns so that note and sample pairs become
note and instrument pairs. Without it a song made of samples breaks when instruments are
turned on.

### 2.5 Envelopes

There are three: volume, panning, pitch. The pitch one can be switched to drive the filter
instead.

| Thing | Value |
|---|---|
| Volume | 0 to 64 |
| Panning | −32 to +32 around the note's pan |
| Pitch | −32 to +32, in half semitones |
| Points | up to 25, straight lines between them |
| Time | in ticks, so it follows the tempo; 0 to 9999 |
| Loop | from one point to another, runs always |
| Sustain loop | from one point to another, runs until note off |
| Carry | a new note goes on from where the last note's envelope was, not from the start |
| Presets | 10 slots |

Keys: Enter picks up and drops a point, Ins adds one, Del removes one, Alt-arrows move
fast. Space plays a note and releasing it gives a note off, so the release can be heard.
Schism adds: double, halve, resize, build from attack-decay-sustain-release, cut before or
after the loop.

### 2.6 How loud a note is

With instruments:
note volume × sample global × instrument global × channel volume × global volume ×
volume envelope × fade-out.
Volumes multiply. Nothing is added.

---

## 3. Impulse Tracker: effects and timing

Sources: `IT_M_EFF.INC` and `IT_MUSIC.ASM` in
<https://github.com/jthlim/impulse-tracker>; `ITTECH.TXT` there; the OpenMPT effect
reference <https://wiki.openmpt.org/Manual:_Effect_Reference> and its test cases
<https://wiki.openmpt.org/Development:_Test_Cases/IT>.

### 3.1 Time

| Rule | Value |
|---|---|
| Length of a tick | 2.5 / tempo seconds |
| Ticks in a second | 0.4 × tempo |
| Length of a row | speed × length of a tick |
| Defaults | speed 6, tempo 125: a tick is 20 ms, a row 120 ms |
| Tempo range | 32 to 255 |
| Beats per minute | equals the tempo at speed 6 with 4 rows to a beat |

First tick of a row: notes, sets and "fine" changes. The other ticks: slides. So a slide of
`D01` at speed 6 moves the volume by 5, not 6.

### 3.2 Memory

| Effects | Memory |
|---|---|
| D, K, L | one shared |
| E, F, and G | one shared. With "Compatible Gxx" on, G has its own |
| H, U | one shared, speed and depth remembered apart |
| R, Y | own, both digits remembered apart |
| I, J, N, O, P, Q, S, T, W | own |
| A, B, C, M, V, X, Z | none |

`A00` does nothing. `ITTECH.TXT` has the sentence about Compatible Gxx the wrong way round.
Memory belongs to the channel.

### 3.3 Effects A to Z

| Effect | Does | Unit and rule |
|---|---|---|
| Axx | speed | ticks in a row |
| Bxx | jump to order | after this row |
| Cxx | go to row xx of the next order | hex |
| Dx0, D0x | volume up, down | x per tick, not on the first. 0 to 64 |
| DxF, DFx | fine volume up, down | x once, on the first tick. `D0F` and `DF0` slide, and on the first tick too |
| Exx, Fxx | pitch down, up | 1/16 semitone per tick, not on the first. 00 to DF |
| EFx, FFx | fine | 1/16 semitone, once |
| EEx, FEx | extra fine | 1/64 semitone, once |
| Gxx | slide to the note in this cell | same unit; stops at the note |
| Hxy | vibrato | x speed, y depth |
| Uxy | fine vibrato | four times less depth |
| Ixy | tremor | x ticks on, y ticks off |
| Jxy | arpeggio | tick by tick: note, note + x, note + y semitones |
| Kxx | H00 with a volume slide Dxx | |
| Lxx | G00 with a volume slide Dxx | |
| Mxx | channel volume | 00 to 40h; higher is ignored |
| Nxx | channel volume slide | like D |
| Oxx | start the sample at xx × 256 | needs a note; SAy adds y × 65536; past the end is ignored |
| Px0, P0x | pan left, right | per tick |
| PFx, PxF | fine pan right, left | once |
| Qxy | play the note again every y ticks | x changes the volume each time, table 3.4 |
| Rxy | tremolo | x speed, y depth |
| Sxy | special | 3.6 |
| Txx | tempo | 20h or more: set. T0x: x slower per tick. T1x: x faster per tick |
| Vxx | global volume | 00 to 80h |
| Wxx | global volume slide | like D |
| Xxx | pan | 00 left, 80h middle, FF right |
| Yxy | autopan (panbrello) | x speed, y depth. With the random shape x is a delay in ticks |
| Zxx | MIDI macro; filter by default | Z00 to Z7F cutoff, Z80 to Z8F resonance |

More exact:

- Order of tests for D: `Dx0`, `D0x`, `DxF`, `DFx`.
- Pitch slides are "linear": frequency × 2^(value × 4 / 768) at each tick. "Amiga" mode
  slides the period instead, so the same value bends more at high notes.
- The vibrato position moves by 4 × speed in a table of 256 steps at each tick.
- The "old effects" option brings back Scream Tracker behaviour: vibrato not on the first
  tick and twice as deep, tremor one tick longer, sample offset past the end plays from the
  end.
- A sample change under G starts the new sample.
- The counter of Q runs on from row to row, so the rhythm of `Q03` at speed 4 is even.

### 3.4 Volume change of Q

| x | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
|---|---|---|---|---|---|---|---|---|
| volume | same | −1 | −2 | −4 | −8 | −16 | × 2/3 | × 1/2 |

| x | 8 | 9 | A | B | C | D | E | F |
|---|---|---|---|---|---|---|---|---|
| volume | same | +1 | +2 | +4 | +8 | +16 | × 3/2 | × 2 |

### 3.5 Volume column effects

One digit, 0 to 9. 0 repeats the last one.

| Letter | Does | Unit |
|---|---|---|
| Ax, Bx | fine volume up, down | once per row |
| Cx, Dx | volume slide up, down | per tick |
| Ex, Fx | pitch down, up | 4 × the unit of E and F; shares their memory |
| Gx | slide to note | 1 to 9 mean 01 04 08 10 20 40 60 80 FF hex; shares the memory of G |
| Hx | vibrato depth | speed comes from the last H or U |

A to D share a memory of their own, not that of effect D.

### 3.6 S commands

| Command | Does |
|---|---|
| S3x, S4x, S5x | shape of vibrato, tremolo, autopan: 0 sine, 1 ramp down, 2 square, 3 random |
| S6x | this row lasts x ticks more |
| S70, S71, S72 | cut, release, fade the notes left sounding by the NNA |
| S73 to S76 | NNA for this note only: cut, continue, off, fade |
| S77, S78 | volume envelope off, on |
| S79, S7A | panning envelope off, on |
| S7B, S7C | pitch envelope off, on |
| S8x | coarse pan |
| S91 | surround |
| SAy | high part of the sample offset |
| SB0, SBx | start of a loop; repeat it x times. Each channel has its own. After it is done the start moves to the next row |
| SCx | cut the note after x ticks |
| SDx | wait x ticks before the whole cell |
| SEx | play this row x times more. If two channels say so, the leftmost wins |
| SFx | choose the macro for Z |

- `SC0` and `SD0` count as 1. If x is not smaller than the speed, SC does nothing and SD never
  plays the note.
- `IT.TXT` swaps shapes 1 and 2, and says the highest channel wins for SE. The source says
  otherwise.
- S1x and S2x of older formats are not used here.
- S9E and S9F (play forwards, backwards) are OpenMPT additions, not Impulse Tracker.

---

## 4. FastTracker II and MilkyTracker

MilkyTracker keeps two sets of keys: its own, and those of FastTracker II ("FT2").

Source: MilkyTracker manual,
<https://github.com/milkytracker/MilkyTracker/blob/master/docs/MilkyTracker.html>.
Slide units: <https://wiki.openmpt.org/Manual:_Effect_Reference>, XM section.

### 4.1 What differs from Impulse Tracker

| Point | FT2 and MilkyTracker | Impulse Tracker |
|---|---|---|
| Record mode | yes. Space switches "edit" on and off. Off, keys only play | none, always writes |
| Step | "Add", changed by one key up and another down | Alt-digit sets it |
| Octave | F1 to F8 choose it | grey `/` and `*` move it |
| Numbers | instrument, volume in hex | decimal |
| Volume cell | 00 to 40h, plus letters | 0 to 64, plus letters |
| Effects | first column is a digit 0 to F, then letters | letters A to Z |
| Note stop | one kind: key-off | cut, off, fade |
| Old notes | no NNA: a new note stops the old one (unconfirmed in this manual) | NNA |
| Selection | Shift or Alt with arrows; per block, track, pattern | Alt-B, Alt-E |
| Middle note | written C-4 | written C-5 |

### 4.2 Keys

The piano keys are the same as in 1.2.

| Action | MilkyTracker keys | FT2 keys |
|---|---|---|
| Edit on or off | Space | Space (also stops the song) |
| Live recording of notes | | Shift-R |
| Key-off | the key right of left Shift; the key under Esc on Windows | same key, Caps Lock on Windows, or `1` |
| Play song | Enter | right Ctrl or Enter |
| Play pattern | Ctrl-Enter | right Alt or Ctrl-Enter |
| Play pattern from cursor | Shift-Enter | Shift-Enter |
| Play from here while held | Alt-Space | Alt-Space |
| Play row by row | Shift-Space | Shift-Space |
| Stop | Esc | Space |
| Jump to 0, 1/4, 1/2, 3/4 of the pattern | F9, F10, F11, F12 | same |
| Play from those points | Shift-F9 to Shift-F12 | same |
| Next, previous channel | Tab, Ctrl-Tab | Tab, Shift-Tab |
| Go to channel 1 to 8, 9 to 16 | | Alt-Q to I, Alt-A to K |
| Add (step) up, down | Ctrl-plus, Ctrl-minus | key under Esc, with Shift for down |
| Next, previous instrument | Ctrl-Down, Ctrl-Up | same, or Shift-Down, Shift-Up |
| Pick an instrument by number | | hex digits on the number pad |
| Cut, copy, paste | Ctrl-X, C, V | F3, F4, F5 with Shift for track, Ctrl for pattern, Alt for block |
| Paste only into empty cells | | the same with F6 ("porous") |
| Transpose −1, +1, this instrument | F7, F8 with Shift, Ctrl, Alt | same |
| Transpose, all instruments | F1, F2 with Shift, Ctrl, Alt | same |
| Delete the cell | Del | Del |
| Delete note, volume and effect | Shift-Del | Shift-Del |
| Delete volume and effect | Ctrl-Del | Ctrl-Del |
| Delete the effect | Alt-Del | Alt-Del |
| Insert a gap in the channel, a whole row | Ins, Shift-Ins | same |
| Delete the note above and pull up | Backspace; Shift for a whole row | same |
| Interpolate values | Ctrl-I | Shift-I |
| Undo, redo | Ctrl-Z, Ctrl-Y | Ctrl-Alt-Z, Ctrl-Alt-Y |
| Store, write an effect | | Shift-Alt-digit, Alt-digit |
| Render the pattern to a sample | Ctrl-Shift-V | Ctrl-Shift-V |
| Mute the channel | Shift-M | Shift-M |

MilkyTracker also turns Shift plus the rows `Q` to `K` into a 16-step drum grid: a key switches
one step of the current channel on or off.

The FT2 rule worth copying: F-key = action, modifier = how much (block, track, pattern).

### 4.3 Effects

Slide unit: 1/16 semitone at each tick except the first, for 1, 2 and 3. Fine ones act once.

| FT2 | Does | Impulse |
|---|---|---|
| 0xy | arpeggio. The 0 is not typed, just the value | J |
| 1xx, 2xx | pitch up, down | F, E |
| 3xx | slide to note | G |
| 4xy | vibrato | H |
| 5xy, 6xy | volume slide with 3, with 4 | L, K |
| 7xy | tremolo | R |
| 8xx | pan, 00 to FF | X |
| 9xx | sample offset, × 256 | O |
| Axy | volume slide, x up, y down | D |
| Bxx | jump to order | B |
| Cxx | volume, 00 to 40h | volume cell |
| Dxx | go to row of the next pattern, **typed in decimal**, up to 63 | C (hex) |
| E1x, E2x | fine pitch up, down | FFx, EFx |
| E3x | slide in semitones | none |
| E4x, E7x | vibrato, tremolo shape: 0 sine, 1 ramp down, 2 square; +4 goes on over new notes | S3x, S4x |
| E5x | fine tune of this note | none |
| E60, E6x | pattern loop | SB |
| E9x | play again every x ticks | Q0x |
| EAx, EBx | fine volume up, down | DxF, DFx |
| ECx, EDx, EEx | cut, delay, repeat row | SC, SD, SE |
| F01 to F1F | speed | A |
| F20 to FFF | tempo | T |
| Gxx, Hxy | global volume, 00 to 40h; its slide | V, W |
| Kxx | key-off at tick xx | none |
| Lxx | move the envelope to tick xx | none |
| Pxy | pan slide, **x right, y left** | P (the other way) |
| Rxy | play again with volume change | Q |
| Txy | tremor, x + 1 on, y + 1 off | I |
| X1x, X2x | extra fine pitch up, down, 1/64 semitone | FEx, EEx |

FT2 plays the arpeggio as note, y, x. ProTracker plays note, x, y. In ProTracker 1, 2 and A have
no memory.

| Volume cell | Does |
|---|---|
| 00 to 40 | volume |
| `+x`, `-x` | slide per tick |
| `Ux`, `Dx` | fine up, down |
| `Vx`, `Sx` | vibrato depth, vibrato speed |
| `Px` | pan, one digit |
| `Lx`, `Rx` | pan slide left, right |
| `Mx` | slide to note, same as 3xx |

Known FT2 fault, do not copy: after E60 on row x, the next pattern also starts on row x.

MilkyTracker, like FT2, loads any file as raw sound.

---

## 5. Matilde Tracker, the tracker machine of Buzz

**A correction first.** Our notes called its commands "Impulse style". They are not. Its own
help says it behaves like ProTracker: numbered commands, `00` arpeggio, `01` slide up, `0A`
volume slide. What it shares with Impulse Tracker is the note keys (they belong to Buzz) and a
loose form of new note actions, called virtual channels.

Sources:

- Help file: <https://github.com/clvn/matilde/blob/master/Matilde%20Tracker2.html>
- Source: <https://github.com/clvn/matilde> (`Tracker.cpp`, `Track.cpp`)
- Versions: <https://buzz.robotplanet.dk/machineinfo.php?id=7996>. Written by Carsten
  Sørensen, extended by others; version 1.13 is from December 2025.

### 5.1 Columns of one track

| Column | Width | Range |
|---|---|---|
| Note | 3 characters | C-0 to B-9, or off |
| Wave | 2 hex digits | 01 to C8 (200 waves). Empty: the last one used |
| Volume | 2 hex digits | 00 to FE. 80 is full, 40 half, FE about double |
| Effect 1, argument 1 | 2 + 2 hex digits | |
| Effect 2, argument 2 | 2 + 2 hex digits | |

Four columns before the tracks act on the whole machine: amplitude decay, sample offset for
drums, quantise of that offset, and tuning.

### 5.2 Commands

"Step" here is one of the parts a row is cut into, 6 at first. A pitch slide unit is 1/512
octave per step (from the source), about 1/43 semitone. A volume unit is 1/128 of full.

| Command | Does |
|---|---|
| 00 xy | arpeggio: note, + x, + y |
| 01 xx, 02 xx | pitch up, down |
| 03 xx | slide to note. 00 goes on |
| 04 xy | vibrato: speed, depth. 0 keeps the last |
| 05 xy | pan slide: x left, y right |
| 06 xy | autopan: speed, depth |
| 07 xy | tremolo: speed, depth |
| 08 xx | pan: 00 left, 80 middle, FF right |
| 09 xx | sample offset **as a part of the whole sample**: 80 is the middle |
| 0A xy | volume slide: x up, y down |
| 0F xx | steps in a row, for this track's effects. Does not change the song |
| 10 xx | chance of playing, 80 = 50 %. If not played, the old note stops |
| 30 xx | the same, but the old note goes on |
| 11 xx | loop fit: change the pitch so the loop lasts xx rows |
| 12 xx | the same, and follow tempo changes |
| 2F xx | the same as 12, for long loops: xx counts in units of 128 rows (a setting changes the unit) |
| 13 xy | shuffle: every x rows, by y |
| 14 xx, 15 xx, 16 xx | random volume, random delay, random pitch |
| 17 xx | multiply the frequency by xx |
| 18 xy | start on step x, release on step y |
| 19 1y, 19 2y | sustain pedal down, up, on step y |
| DC xx | release the note on step xx |
| E1 xx, E2 xx | fine pitch up, down, once |
| E4 0x, E6 0x, E7 0x | shape of vibrato, autopan, tremolo: 0 sine, 1 saw, 2 square; +4 goes on over new notes |
| E5 xx | fine tune the track: 80 is none, from half a semitone below to half above |
| E8 01 | play backwards |
| E9 xx | play again every xx steps |
| EA xx, EB xx | fine volume up, down |
| EC xx | silence on step xx |
| ED xx | wait xx steps |
| EE xx, EF xx | fine pan left, right |

The source also has commands 20 to 2E for a filter (cutoff, resonance, slides, a slow
wobble). The help does not list them, so treat them as unfinished.

### 5.3 How it differs from an old tracker

- Two effects on every note. So `05` and `06` are free for panning, and "slide with volume" is
  not needed.
- No jumps, no pattern break, no tempo. A machine cannot move the song. The Master machine
  does tempo, the sequence does order.
- Sample offset is relative. `09 80` is the middle of any break. This is much better for
  chopping than × 256.
- Chance, random and loop fit are commands. These made it popular for breakbeats.
- Envelopes for volume, pitch and panning are drawn in the wave table, per wave. They last
  64 rows by default whatever their shape. The span is a setting of the machine, not of the
  envelope.
- Virtual channels, off by default: a new note lets the old one finish, up to 64 notes. There
  is no choice of action. A looped wave with no closing envelope is cut to protect the voices.
- Known faults in its own help: a wave number with no wave can crash Buzz, and note delay does
  not combine with some effects.

---

## 6. Renoise

Source: the Renoise manual, <https://tutorials.renoise.com/>. The page is named under each
heading.

### 6.1 Tracks and columns

Pages: `tracker-interface`, `pattern-editor`, `effect-commands`

| Thing | Rule |
|---|---|
| Kinds of track | sequencer track, group, send, master |
| Note columns | 1 to 12 in a track |
| Effect columns | up to 8 in a track |
| Parts of a note column | note, instrument, volume, panning, delay, local effect |
| Hiding | volume, panning, delay and effect parts are shown or hidden per track |
| Names | tracks and note columns can be named. Tracks can be folded to a strip |
| Mute | per track and per note column |

| Part | Range |
|---|---|
| Volume | 00 to 80h; empty means full |
| Panning | 00 to 80h; 40h is the middle |
| Delay | 00 to FFh, in 1/256 of a line |

- The delay part is how notes fall off the grid. Live recording fills it in.
- A note column holds one voice. Chords use several columns of the same track.
- A note without an instrument number is a "ghost note": pitch changes, envelopes do not
  start again.
- The effect columns belong to the track and move any parameter of the track's devices.

### 6.2 Patterns, order, matrix

Pages: `pattern-sequencer`, `pattern-matrix`, `song-options`

| Thing | Rule |
|---|---|
| Pattern length | 1 to 512 lines |
| Lines per beat | 4 at first |
| Ticks per line | 12 at first |
| Order list | each entry names a pattern; a pattern used twice is the same data |
| Sections | the order can be cut into named parts |
| Clone | copy an entry with new data |
| Trigger next | choose which pattern comes after this one while playing |
| Matrix | grid of tracks across and orders down |
| Matrix, mute | one block can be muted for that place in the song only |
| Matrix, alias | one block can be a link to another. Edit one, both change |
| Matrix, drag | moves or copies blocks, also between tracks |

Every track shares the pattern's length. This is the main thing Buzz does better.

### 6.3 Typing and editing

Pages: `recording-and-editing-notes`, `playing-notes-with-the-computer-keyboard`,
`advanced-edit`, `keyboard-shortcuts`

| Key | Does |
|---|---|
| Esc | edit mode on or off |
| Ctrl-`0` to Ctrl-`9` | edit step |
| Shift held | notes go into the next columns: chords |
| Caps Lock or `A` | note off |
| Pad `/` `*` | octave |
| Pad `-` `+` | instrument |
| Space | play, stop |
| Right Alt | loop the pattern |
| Right Ctrl | play the song |
| Right Shift | record and play |
| Enter | play this line |
| Scroll Lock | follow the song |
| F1, F2 | transpose −1, +1 |
| F11, F12 | transpose −12, +12 |
| F3, F4, F5 | cut, copy, paste |
| F6 | flip upside down |
| Ctrl-I, Ctrl-L | fill between two values, straight, curved |

The F keys take a scope from the modifier: Alt selection, Ctrl-Shift column, Shift track,
Shift-Alt group, Ctrl pattern.

"Advanced Edit" is one panel with two choices, **where** (selection, column, track, pattern,
whole song) and **what** (which columns), then the action: flip, shrink, expand, transpose,
quantise, nudge, change instrument, and add, multiply or randomise values.

### 6.4 Effects

Page: `effect-commands`

| Command | Does |
|---|---|
| -A | arpeggio |
| -U, -D | pitch up, down, 1/16 semitone |
| -G | slide to note; FF is at once |
| -V, -T, -N | vibrato, tremolo, autopan |
| -I, -O | volume fade in, out |
| -C | cut |
| -S | play slice number, or start at 1/256 parts of the sample if there are no slices |
| -B | backwards, forwards |
| -E | move the envelopes |
| -M | channel volume |
| -Z | start a phrase |
| -Q | wait ticks |
| -Y | chance; also "only one of these columns" |
| -R | play again, with volume change |
| ZT, ZL, ZK, ZG | tempo, lines per beat, ticks per line, groove |
| ZB, ZD | break, wait lines |
| xyzz | device x of the track, parameter y, value zz |

The last row is the important one: the pattern can write to any effect in the track by number.

### 6.5 Drawing automation

Page: `graphical-automation`

- An envelope belongs to one parameter, in one pattern. It repeats when the pattern does.
- Shapes: points (steps), lines (each with a handle to bend it), curves (smooth).
- Places in time are finer than a line, 1/256.
- Tools: draw, straight line, snap to lines, zoom from one line to the song.
- Actions: fade, flip, humanise, copy, stretch, and generators such as sine.
- A knob move while recording becomes either pattern commands or an envelope. The user
  chooses which.

### 6.6 Instruments

Pages: `sampler-keyzones`, `sampler`, `sampler-modulation`, `sampler-effects`,
`phrase-editor`, `instruments`

| Part | What it holds |
|---|---|
| Key zones | a rectangle per sample: keys across, velocity up, with a base note. Separate layer for note off |
| Overlap | play all, take turns, or random |
| Per sample | volume, pan, transpose, fine tune, stretch to the beat, loop, one shot, mute group, what a new note does, smoothing |
| Loop | off, forward, backward, ping-pong. "Finish" lets the loop end after note off |
| Modulation sets | chains for volume, panning, pitch, and those of the filter once one is chosen |
| Devices in a set | envelope, attack-hold-decay-sustain-release, fader, key tracking, velocity, LFO, stepper, a fixed number |
| How devices join | each adds, subtracts, multiplies or divides the one before |
| Effect chains | per instrument. Each sample is sent to a chain, or none |
| Macros | 8 knobs. One knob can move many parameters, each with its own low, high and curve |
| Phrases | up to 120 small patterns inside the instrument, played by one key. Own length and speed, may follow the key |

Several samples can share one modulation set. That is how twelve kits can have one feel.

### 6.7 Sample editor and slices

Page: `sampler-waveform`

- Slices are markers. The recording is not cut.
- Place them by hand, or find hits with a sensitivity slider.
- Each slice goes to its own key, one after the other, by itself.
- Slices take the settings of the whole sample, and each can have its own.
- "Render slices to phrase" writes a pattern that plays the break as it was.
- "Destructively render" turns slices into real samples.
- Editing: cut, trim, silence, fades, louder to the maximum, reverse, centre, invert, swap
  sides, smooth, crossfade loop, draw by hand, mix paste.
- Snap to: zero crossing, zero crossing on both sides, markers, beats.
- The effects of a track, or of a sample chain, can be written into the selection.
- Undo works, stored on disk.

### 6.8 One control moving many

Pages: `meta-devices`, `routing-devices`, `doofer-splitter-notepad`

| Device | In | Out |
|---|---|---|
| Hydra | 1 value | up to 9 targets, each with low, high and curve |
| Macro | 1 knob | many targets |
| Meta mixer | 3 values, weighted | 1 |
| Formula | 3 values and a line of Lua | 1, worked out every tick |
| LFO | rate in lines, shape or drawn curve, phase | 1 |
| Signal follower | sound of the track, with filter, attack, release | 1 |
| Key tracker | the note played | 1 |
| Velocity tracker | how hard | 1 |
| XY pad | mouse | 2 |

- Curves: straight, two bent one way, two bent the other.
- A target is any parameter of any device in a chosen track.
- The signal follower only reaches devices to its right (they are worked out left to right).
- Whether low may be above high, to turn a control upside down, is not stated in the manual:
  unconfirmed.

Moving sound:

| Device | Does |
|---|---|
| Send | copies or moves the track's sound to a send track |
| Multiband send | splits in three bands to three sends |
| Sidechain | feeds another track's device |
| Line input | brings in outside sound |
| Doofer, splitter | a doofer is a chain as one device. A splitter is two chains side by side: copies, middle and sides, or low and high |
| Group | a track whose children mix into it, with its own effects |

### 6.9 Rendering

Pages: `render-song-to-audio-file`, `render-plugin-instrument-to-samples-freezing`

- Mark lines, choose "Render selection to sample" (Ctrl-Alt-Shift-R). It lands in the next
  free instrument. This is the feature to match.
- Song render can be cut per pattern or per track, and can include the tail.
- A plug-in can be turned into samples: every so many notes, so many velocities, with tail.

---

## 7. Jeskola Buzz

Sources:

- Old help, by page name, in
  <https://discmaster.textfiles.com/browse/21901/buzzmachines_massive.exe/Help/Files>
  ("old help")
- The Buzz wiki as archived in 2015:
  <https://web.archive.org/web/2015/http://buzzwiki.robotplanet.dk/index.php/Hotkeys>, and
  pages `Pattern_XP`, `Sequencer_View`, `Wavetable`, `Machine_blacklist`
- Changes since 2008: <http://jeskola.net/buzz/beta/files/changelog.txt>
- What a machine may declare: `MachineInterface.h` in <https://github.com/clvn/matilde>

### 7.1 Global keys

| Key | Does |
|---|---|
| F2, F3, F4, F9 | patterns, machines, sequence, wave table |
| F5 | play |
| F6 | play from the cursor of the sequence |
| F7 | record |
| F8 | stop |
| F10 | song text |
| F11 | show or hide all parameter windows |
| F12 | panic: silence everything |
| Enter | from the sequence to the pattern under the cursor, and back |

The old help and the archived wiki agree on these.

### 7.2 Machine view

| Action | How |
|---|---|
| Add a machine | right-click the background, or double-click for a list. Newer: **type part of its name** |
| Connect | hold Shift, drag from one machine to the other |
| Disconnect | right-click the arrow, Disconnect (menu wording unconfirmed) |
| Volume of a wire | press on the triangle in the wire and move up or down |
| Finer volume | the same with Ctrl |
| Pan | drag the small bar at the bottom of the machine |
| Look at the sound in a wire | right-click the triangle, Signal Analysis: level over time, and frequencies |
| Open the parameters | double-click the machine |
| Mute | click the light in its corner. The name gets brackets `( )` |
| Solo | double-click the light. The others get `[ ]` |
| Put an effect into a wire | drag the machine onto the triangle (newer builds) |
| Remove an effect, keep the wire | newer builds |

Rules:

- Three kinds: generators make sound, effects change it, one Master ends it. Colours tell them
  apart.
- **A wire carries sound**, mono or stereo. It does not carry notes or control. Those go through
  the machine's own pattern, or through special control machines ("peer" machines) that pick
  their target by name and show no wire.
- Many wires may enter and leave a machine. Nothing enters a generator. Sounds are added.
- Each wire has its own volume, on a curved scale. The place on the screen means nothing.
- Volume and pan of a wire belong to the machine **receiving** it. They can be written in that
  machine's patterns.
- In the old version only machines wired to the Master could be panned, and a stereo machine into
  a mono effect asked "left or right?". Newer builds pan into stereo effects and have a channel
  knob.
- A muted effect blocks everything that goes through it. It is not a bypass.
- A template is a saved song or part of one, dropped into another song with wires and patterns.
- No loops in the wiring: unconfirmed.

### 7.3 What a machine declares

| Kind | Meaning | Column in the pattern |
|---|---|---|
| Note | 1 to 156, coded as octave × 16 + semitone; 255 is off | 3 characters |
| Switch | on, off | 1 digit |
| Byte | up to 254 | 2 hex digits |
| Word | up to 65 534 | 4 hex digits |

(Highest byte and word are what is left after the "nothing here" value, usually FF and FFFF.
That is the usual habit, each machine states its own.)

| Group | Meaning |
|---|---|
| Global parameters | one set for the machine |
| Track parameters | one set for each track. Tracks are voices, or taps of a delay |
| Attributes | settings that cannot be written in a pattern, such as "highest resonance" |

- Each parameter has a short name, a longer description, lowest, highest, default, and an
  "empty" value.
- The machine turns a number into words for the status bar: "120 ms", "sine".
- A parameter either keeps its value (marked "state", with a default) or only acts when written.
- Time: 16 to 500 beats per minute, 1 to 32 ticks per beat. Samples per tick =
  60 × rate / (beats per minute × ticks per beat).

### 7.4 Pattern editor

Each machine has **its own** patterns. A pattern belongs to one machine, has its own length and
name, and shows every parameter as a column: globals on the left, then the tracks. An empty value
is dots, as many as the digits. The status bar names the column under the cursor and explains its
value.

| Key | Does |
|---|---|
| piano keys as in 1.2 | notes |
| `.` | clear |
| Ins, Del | insert, delete a row in this column |
| Tab, Shift-Tab | next, previous track |
| PgUp, PgDn | 16 rows |
| Home, End | first or last field, then track, then row |
| Grey `/`, `*` | octave |
| `<`, `>` | wave |
| Grey `-`, `+` | previous, next pattern |
| Ctrl-Up, Ctrl-Down | previous, next machine |
| Ctrl-`0` to `9` | step |
| Ctrl-Enter | new pattern |
| Ctrl-Shift-Enter | copy of this pattern |
| Ctrl-Backspace | name and length |
| Ctrl-Del | delete the pattern |
| Ctrl-plus, Ctrl-minus | add a track, remove the last one |
| Ctrl-B, Ctrl-E, Ctrl-U | start of block, end of block (again: wider), unmark |
| Shift-arrows | mark |
| Ctrl-X, C, V | cut, copy, paste over |
| Shift with grey `+`, `-` | values or notes in the block up, down by one |
| Ctrl-I | **fill between first and last value**, in every marked column |
| Ctrl-R | random values |
| Ctrl-T | **write the machine's present settings into the pattern** |
| Ctrl-L | solo the machine |
| Ctrl-Shift-I | fill, curved. Newer editor |
| Ctrl-W | roll the block, the end comes back at the start. Newer editor |
| Ctrl-G | show columns as bars; hold Ctrl to drag values. Newer editor |
| `4`, `8` | play this note, the whole row. Newer editor |
| Space | play or stop only this pattern. Newer builds |

Pattern lengths: one old page says up to 512, another up to 8192.

"Pattern XP" is the newer editor from 2009. Its good ideas:

- a pattern may show **columns from any machine**, chosen in a list, and hide its own;
- each pattern has its own rows per beat;
- compatible data can be pasted between different machines;
- a pattern can play another pattern with an offset, a loop or backwards.

### 7.5 Sequence editor

Time goes down. Each column belongs to a machine. Each cell can start one pattern.

| Key | Entry | Effect |
|---|---|---|
| `0` to `9`, `a` to `z`, `A` to `Z` | a pattern | starts it. The list on the right says which key is which pattern |
| `.` | empty `...` | whatever plays goes on |
| `,` | `<break>` | no more notes; what sounds may ring out. Also ends a mute or a thru |
| `-` | `<mute>` | silence at once, until the next pattern or break |
| `_` | `<thru>` | for effects: sound passes unchanged |

(The archived wiki gives Space for mute. The old help page and the change log give `-`.)

| Key | Does |
|---|---|
| Ctrl-Enter | add a column for a machine |
| Ctrl-Del | remove the column. Patterns stay |
| Ctrl-Left, Ctrl-Right | move the column |
| Ins, Del | insert, delete a cell in this column |
| Ctrl-I, Ctrl-D | insert, delete a row in every column |
| Ctrl-B | song start |
| Ctrl-E | loop end; again: song end |
| Shift with grey `+`, `-` | rows shown for each cell, 1 to 256 |
| Ctrl-M, Ctrl-L | mute, solo |
| Shift-arrows, Ctrl-X, C, V | mark, cut, copy, paste |

Rules:

- A new pattern ends the one before it **in the same column**.
- One machine may have several columns. So notes can loop in one, and a long filter sweep run in
  another. This is Buzz's best idea for arranging.
- Generators get a column by themselves. Effects and the Master get one when asked.
- The Master's patterns hold song volume, tempo, ticks per beat, and volume and pan of each wire
  into it.
- When the step is made coarse, patterns that start between two steps are hidden, not gone.

### 7.6 Wave table

| Thing | Rule |
|---|---|
| Slots | 200, numbered in hex 01 to C8, shared by all machines |
| Loop | on or off, begin and end typed as numbers, ping-pong (newer) |
| Volume | per wave |
| Several levels in a slot | each with a root note; the machine picks the nearest |
| Files | WAV and XI at first; others later |
| Song file | with samples (.bmx) or without (.bmw) |

Envelopes:

- They belong to one wave **and one machine**. The same wave in two machines has two envelopes.
- The machine names them: volume, panning, pitch.
- Any number of points, straight lines, one sustain point, no loop. A small tool makes
  attack-decay-sustain-release.
- They can be saved to a file.

Why this never felt right. The first four are in the sources, the last is our reading:

- With no machine that uses envelopes in the song, there is nothing to edit.
- The drawing has no real time scale. The width stands for the machine's own span (64 rows in
  Matilde), so an attack for a drum is a hair's width.
- No zoom on time, and no curved lines.
- Loops had to be typed as numbers, not seen on the wave.
- Nobody can tell from the wave table whether a machine obeys the envelope or not.

### 7.7 What users complained about

| Complaint | What the sources say | Hum must |
|---|---|---|
| It crashes, and takes the song with it | the wiki keeps a list of machines that make Buzz unstable **even when not used**; the forum blames old plug-ins and loaders | keep a bad plug-in from ending the program; save by itself |
| A song will not open again | a missing machine or a renamed MIDI port could stop a song from loading | open every song, with a silent stand-in for what is missing |
| No undo | the old help says "cannot be undone" for deleting a machine, a track, a row, and for shortening a pattern. Added piece by piece from 2008 on | one undo for everything, from the first day |
| Cannot play just this pattern | the old help says so. Later added with Space | play pattern, row, or cell from anywhere |
| Nothing finer than a row | the sequence and automation go row by row. Later: parts of a tick, as an option | delay inside a row; automation at any place |
| Sound arrives late on some paths | correction for slow machines exists, but as an option | correct it always |
| Old notes are cut | "There are no NNAs... Live with it" | new note actions for everything that plays notes |
| Envelopes and loops hard to edit | see 7.6 | draw both on the wave itself |
| Poor multi-sample support | XI files load only in part | key zones and layers |
| Control wires cannot be seen | peer machines choose a target by name | show notes, control and sound as wires |
| Mute is not bypass | a muted effect silences all that passes | two separate switches |
| Mono and stereo mixed | the user had to choose sides | everything stereo or wider, no question asked |
| Everything in hex | the help explains hex at length | hex or decimal, and the real unit beside it |
| Windows only, closed | its source was lost in October 2000; work began again in 2008 | open file format; Linux first |

Further sources for this table:

- crashes: <https://forums.jeskola.net/viewtopic.php?t=2224>,
  <https://forums.jeskola.net/viewtopic.php?t=2202>
- songs that will not open: <https://forums.jeskola.net/viewtopic.php?t=2194>
- lost source: an old copy of the Wikipedia article,
  <http://taggedwiki.zubiaga.org/new_content/25dccc78410a9939d5240ebfe8261848>
- no undo, no pattern play, no NNA: old help, pages "Removing Machines", "Editing Tracks",
  "Giving Patterns Length", "Problems, Questions and Answer"

The rows on peer machines, hex and mono are our reading of the documents, not quoted complaints.

---

## 8. Sound Forge and Poise

### 8.1 Sound Forge: keys

Source: Sound Forge Pro 2026 help,
<https://cdn.borisfx.com/borisfx/Documentation/soundforge/2026/en/content/keyboard_shortcuts.htm>

| Moving | Key |
|---|---|
| one screen pixel | Left, Right |
| one sample | Ctrl-Alt-Left, Right; or pad `-`, `+` |
| ten samples | Ctrl with pad `-`, `+` |
| next, previous marker or region edge (end of file if none) | Ctrl-Right, Ctrl-Left |
| start, end of view or selection | Home, End |
| start, end of file | Ctrl-Home, Ctrl-End |
| 10 % of the view | PgUp, PgDn |
| a whole view | Ctrl-PgUp, Ctrl-PgDn |
| marker or region number | `0` to `9` |
| cursor to the middle of the view | `\` or `.` |
| type a place | Ctrl-G |

**Shift with any of the first eight selects while moving.**

| Selecting | Key |
|---|---|
| all | Ctrl-A |
| other end of the selection | pad `5` |
| halve, double the selection | `;`, `'` |
| move the selection by its own length | `<`, `>` |
| go back through the last five selections | Backspace |
| last selection or last cursor place | S or `/` |
| mark in, mark out while playing | I, O |
| selection to zero crossings; one edge | Z, Shift-Z |
| selection to the grid; one edge | T, Shift-T |
| type start, end, length | Ctrl-Shift-D |
| next channel | Tab |

| Looking and playing | Key |
|---|---|
| zoom time | Up, Down, or wheel |
| zoom level | Shift-Up, Shift-Down |
| zoom to the selection | Ctrl-Up |
| normal zoom | Ctrl-Down |
| store, recall a view, 1 to 8 | Ctrl-Shift-digit, Ctrl-digit |
| play, stop | Space |
| play all | Shift-Space |
| play, pause | Enter |
| loop playback | Q |
| scrub | J, K, L |
| **hear the join**: play skipping the selection | Ctrl-K |
| play up to the cursor | Ctrl-Shift-K |
| record | Ctrl-R |

| Editing | Key |
|---|---|
| cut, copy, paste | Ctrl-X, C, V |
| delete, close the gap | Del |
| keep only the selection | Ctrl-T |
| mix the clipboard in | Ctrl-M |
| paste into a new window | Ctrl-E |
| **do the last process again** | Ctrl-Y |
| undo, redo | Ctrl-Z, Ctrl-Shift-Z |
| marker, region | M, R |
| loop from the selection | Alt-L |
| move the start of a loop to its end ("rotate") | `:` |
| snap on, off | F8 |
| snap to zero crossings | Ctrl-B |
| next tool | D |

Note: Ctrl-Y repeats, it does not redo.

### 8.2 Sound Forge: functions

Source: Sound Forge Pro 10 manual, chapters 5, 7, 9, 11, 12 and 17:
<https://archive.org/download/manualsonline-id-3a4b455b-a726-4cfa-975e-df9da3174d61/3a4b455b-a726-4cfa-975e-df9da3174d61.pdf>.
Menus may have moved in later versions.

| Menu | Holds |
|---|---|
| Process | trim silence by itself, bit depth, channels, centre, equaliser, fade in, out, drawn, invert, silence, normalise, pan and width, change rate, reverse, rotate, smooth, stretch time, volume |
| Effects | room by impulse, amplitude modulation, chorus, delays, distortion, dynamics (drawn, and in bands), drawn envelope, flange and wah, gapper, gate, pitch bend, pitch shift, resonant filter, reverb, vibrato, limiter |
| Tools | find a click, repair, detect clipping, regions by itself, one file per region, crossfade loop, statistics, noise and click removal, many files at once |
| Insert | marker, region, loop, silence, tones, simple synthesis |

Behaviour worth knowing:

| Function | How it behaves |
|---|---|
| Scope | acts on the selection, or on the whole file when nothing is selected |
| Preview | every process can be heard, and bypassed, before it is applied |
| Presets | every process has named presets |
| Repeat | Shift while choosing a command uses the last settings with no window |
| Normalise | to a peak, or to an average level. For the average: ignore below a threshold; if it would clip choose limit, lower the gain, let it clip, or stop |
| Graphic fade | up to 16 points, drawn over the wave, each piece with its own curve |
| Mix | own volume for both sounds, invert either, fade in and out |
| Crossfade loop | mixes the sound before the loop into its end, by a percentage; can also smooth the way out of the loop |
| Regions by itself | by attacks: attack and release sensitivity, lowest level, shortest length. Or by tempo |
| Undo | a list with names; can be kept after saving |

Click repair, four ways:

| Tool | For | How |
|---|---|---|
| Pencil | one click seen close | draw over it. Works at 1:32 zoom or closer |
| Interpolate | under 2 ms | a straight line from the start to the end of the selection |
| Replace | 5 to 50 ms, at most half a second | copy the sound just before it, with quick crossfades |
| Copy other channel | a click on one side only, up to 50 ms | take the other side, with quick crossfades |

Find: jumps to the next click, set by slope and sensitivity.

Plug-in chain:

- up to 32 plug-ins in a row, heard live while the selection is changed;
- each can be bypassed, moved, saved; the chain can be saved whole;
- the tail after the selection has three choices: drop it, mix it into what follows (the most
  natural), or push what follows later;
- then "Process Selection" writes it into the sound.

Two ways of working live side by side: the plain tool changes the file; the event tool cuts it into
blocks that can be moved, faded and crossed over without changing the sound.

### 8.3 Poise

A drum sampler plug-in for Windows by One Small Clue, now free.

Sources: maker's page <https://www.onesmallclue.com/>; first release
<https://rekkerd.org/one-small-clue-releases-poise/>; update
<https://rekkerd.org/one-small-clue-updates-poise-v1-1-50-72/>; review
<http://soundsandgear.com/poise-is-the-best-mpc-style-drum-sampling-software-available/>.

| Thing | Value |
|---|---|
| Pads | 16 |
| Layers in a pad | 8 samples |
| Layer modes | all together, take turns, random, split by velocity |
| Per layer | pitch, volume, balance, volume envelope, pitch envelope, start and end, velocity range |
| Per pad | hold or one shot, mono, cut group (one pad stops another), link to other pads |
| Outputs | 2 to 16, set in stereo pairs |
| Files | WAV, AIFF, SND, 8 to 32 bit |
| Sample browser | plays while browsing; drag onto a pad |
| Editing | layers together or one by one; several pads at once |

Why people like it: **dropping a second sample on a pad makes a layer**. No key map, no menu.

What it lacks, and Hum can do better:

- no filter or effect in the maker's list for each layer;
- no crossfade between velocity layers is mentioned;
- no delay or random change per layer is mentioned;
- 8 layers, with the same mode for all of them.

"Not mentioned" is not proof it is missing: unconfirmed. Exact ranges of its knobs are not
published and are unconfirmed.

---

## 9. What could not be confirmed

| Section | Point |
|---|---|
| 1 | the highest skip value in the original (16, through the options screen) |
| 2 | the original's own rate and length limit for raw files; taken from Schism |
| 4 | that FT2 always stops the old note; well known, not in the manual used |
| 5 | whether the filter commands 20 to 2E of Matilde work in released versions |
| 6 | whether a Hydra output accepts a low above its high |
| 7 | longest Buzz pattern: 512 or 8192, two help pages disagree |
| 7 | the exact words of the wire menu; whether loops in the wiring are refused |
| 7 | volume scale of a wire in numbers (only "logarithmic" is stated) |
| 8 | Poise: ranges of the knobs, velocity crossfade, filter per layer |
| 8 | Sound Forge: functions checked against version 10, keys against version 2026 |

The old programs were not run for this document. Everything is from their documents and source
code.

---

## 10. What Hum should take from each

### Impulse Tracker

1. Piano keys by position, two and a half octaves. `1` cut, `` ` `` off, `.` clear, Space repeats.
2. A note writes instrument and volume by itself, from the last ones used. `,` chooses which.
3. Enter picks up what is under the cursor.
4. Alt-digit sets the step. Step 0 moves sideways, for chords. Backspace undoes the move.
5. Home and End in three presses. Tab by channel. PgUp and PgDn by bar.
6. Pressing a block key twice does the stronger version.
7. Straight-line slides over a block for volume and effect values.
8. The clipboard as a brush, moved in pitch by the note typed.
9. `4` and `8` to hear the note and the row.
10. Note cut, off and fade as three different things. New note actions with a duplicate check.
11. The sample amplifier to 400 % and beyond, clipping hard, opening on the "no clip" value. With
    undo.
12. Any file opens as sound: 8 bit, unsigned, 8363 Hz. Then sign and bit depth can be switched
    without converting.
13. Many instruments from one sample. Sustain loop apart from the normal loop. Carry.
14. Tick rules: sets and fine slides on the first tick, slides on the others. `00` recalls.

### FastTracker II and MilkyTracker

1. A switch for "keys only play", for those who want it. Off by default: keys write.
2. One action key, with the modifier choosing block, track or pattern.
3. Jumps to quarters of the pattern.
4. Paste into empty cells only.
5. Offer both sets of keys, and let every key be changed.

### Matilde

1. Two effects on each note.
2. Sample offset as a part of the whole, not in fixed steps.
3. Chance, random and loop fit as commands.
4. Effect speed per track, apart from the song.

### Renoise

1. Volume, panning, delay and effect parts that can be hidden per track.
2. Delay inside a row, filled in by live recording.
3. Slices as markers, found by a slider, laid on the keys, and written back as a pattern.
4. One control to many targets, each with low, high and curve. This is "75 % here is 75 % there and
   33 % over there". Low may be above high.
5. Drawn envelopes with steps, lines and curves, finer than a row.
6. Blocks in the arrangement that are links or copies, clearly marked.
7. Selection to sample with one key.
8. LFO, signal follower, key tracker and formula as things to wire up.
9. A knob move becomes pattern values or a curve; the user chooses.

### Buzz

1. Each machine has its own patterns, of any length. Several columns may play one machine.
2. Break, mute and thru as entries in the arrangement.
3. Every parameter is a column, with its name and real value shown.
4. Volume in the wire, dragged on the wire itself. A right click shows the sound in it.
5. Typing a name in the machine view adds the machine. Dropping it on a wire inserts it.
6. Ctrl-I fills in, Ctrl-R makes random, Ctrl-T writes the present settings.
7. Columns from several machines in one pattern, as in Pattern XP.
8. And the fixes of table 7.7: undo everywhere, survive a bad plug-in, open every song, correct
   delays, show control and notes as wires.

### Sound Forge

1. Shift plus any move selects. Pixel, sample, marker, view.
2. Z puts the edges on zero crossings. `;` and `'` halve and double. `<` and `>` step along.
3. Ctrl-K: hear the join before cutting.
4. Repeat the last process with one key.
5. Hear every process before it is applied, and compare with bypass.
6. Click repair: draw, line, replace, other channel, each with tiny crossfades.
7. A plug-in chain on a selection, with a choice for the tail.
8. Go back through earlier selections.

### Poise

1. Drop on a pad, and it is a layer.
2. Layer modes: all, turns, random, velocity. Hum: per group of layers, and with crossfade.
3. Each layer has pitch, volume, pan and envelopes in plain sight. Hum: also filter, delay, random
   and an effect chain.
4. Cut groups, one shot or hold, an output for each pad.
