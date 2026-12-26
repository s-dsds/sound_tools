# Writing notes for a plugin: piano roll, velocity, keyboard, file drops

**Audience:** an agent working in the OTAkit RUST source tree.
**Goal:** the panel of a plugin track is comfortable: the piano roll opens where one plays, loudness
can be drawn, the space bar always starts the song, files can be dropped on a plugin.
**Reference plugins:** Upright, Offbeat, Wacka, Roots, Pads, Scratch.

Overview of all gaps: [otakit-build104.md](otakit-build104.md). Five separate parts, in order of use:
[A. Opening octave](#a-where-the-piano-roll-opens) · [B. Velocity](#b-velocity-in-the-piano-roll) ·
[C. Room](#c-the-roll-is-below-the-editor) · [D. Space bar](#d-the-space-bar-and-the-keyboard) ·
[E. File drops](#e-dropping-files-on-a-plugin)

---

## A. Where the piano roll opens

Key names are shown since build 90, and that works well. But the roll opens on the **highest named
keys**, and names are not where one plays: they label the *switches*.

![Upright's roll opens at C#6 to C7](otakit-build104/real-roll-upright.png)

*Real screenshot. Upright plays from C1 to C5. The roll opens at C#6–C7, on the keys for the right
hand. The bass is five octaves further down, "Octave −" once for each.*

![Pads' roll opens at F2 to E3](otakit-build104/real-roll-pads.png)

*Real screenshot. Pads' sixteen pads are C2 to D#3. It opens at F2–E3: Kick, Side stick, Snare, Clap and
Snare 2 are below the edge.*

What the instruments name (24 keys each):

| Plugin | plays | style keys | right hand |
|---|---|---|---|
| Upright, Roots | C1 and up | C0–B0 (12–23) | C6–B6 (84–95) |
| Offbeat, Wacka | C2 and up | C1–B1 (24–35) | C6–B6 (84–95) |

The roll does go down to C-1 (measured), so every key can be reached.

**Rule for the first opening of a track's roll:**

1. If the pattern has notes: the lowest one near the bottom.
2. Else, if the plugin names keys: split the names into groups (a group ends where more than two keys in
   a row have no name).
   - Two groups with **three octaves or more** between them: that gap is where one plays. Put its lowest
     key at the bottom.
   - Otherwise put the lowest key of the **largest** group at the bottom.
3. Else as today.

| Plugin | named groups | opens at |
|---|---|---|
| Upright, Roots | 12–23, 84–95 | the gap: C1 (24) |
| Offbeat, Wacka | 24–35, 84–95 | the gap: C2 (36) |
| Pads | 36–51 | C2 (36), *Kick* |
| Glitch | 36–59 | C2 (36) |
| Repeater | 24–29, 36–47 | the larger one: C2 (36), *1/1* |
| Scratch | 36 (a key for each cue), 60–69 | the larger one: C4 (60), *Baby* |

Then **remember the position** for each track, and save it with the project. Better still:

![Roll with places to go to and velocities](otakit-build104/mock-roll-range.png)

- "Aller à": a button for each group of names and one for the gap. Their titles can simply be the range
  ("C0–B0"); the titles in the picture are what the user might like to type instead.
- Marks on the scrollbar where named keys lie.
- The on-screen keyboard colours the named keys and shows the name when the pointer is over one.

---

## B. Velocity in the piano roll

Measured: the tracker's column "vél" works for plugin tracks. Values 20, 50 and 99 arrive as velocity
0.205, 0.520 and 1.000, the default as 0.709. In the piano roll there is no trace of it, nothing to
see and nothing to set.

For our instruments it is half of the playing. A soft note is a ghost note on Upright, a hard one makes
the string slap against the neck, Pads chooses other samples.

- A lane under the notes, one bar for each note (see the picture above): drag a bar, or draw across many.
- The colour of a note shows its loudness: pale is soft.
- Mouse wheel over a note: louder, softer. *Alt* + drag does the same.
- "Durée saisie" gets a neighbour "Vélocité saisie", for new notes.
- Same data as the tracker, so both views agree. Chords: the tracker has one value for each line; the roll
  should allow one for each note, and the tracker then shows the loudest.

A CLAP note can also carry `CLAP_EVENT_NOTE_EXPRESSION`; not needed for this.

---

## C. The roll is below the editor

Measured at 1480 × 920: with Upright's window (1180 × 740) in the panel, roll and curves are below the
edge, and the mouse wheel over the editor goes to the plugin, so the panel scrolls only with the pointer
beside it.

- A button to **fold the editor** ("Éditeur ▾"), remembered for each track. "Fenêtre séparée" helps only
  with a second screen.
- Or the roll in a part of its own with a movable border, as OTAkit's own instruments seem to get by
  limiting the height of their panels (build 82, read).
- The wheel over the editor should stay with the plugin: lists and knobs need it.

---

## D. The space bar and the keyboard

Measured (hidden display, no window manager):

| Keyboard focus | pointer | space bar |
|---|---|---|
| OTAkit | beside the editor | starts and stops |
| OTAkit | over the editor, not clicked | **nothing** |
| editor, after a click on one of its knobs | anywhere | **nothing** |
| editor, then a click on an empty spot of OTAkit | beside | **nothing**: the focus stays with the editor |

The first cause was ours: our editors took the focus at every click and dropped keys they had no use for.
That is changed since (26 December, after this was measured): they listen for keys and take the focus only
while a text field or a menu is open, and give it back afterwards. Else X11 hands the keys to OTAkit's window
by itself, except Ctrl+Z and Ctrl+Y, and Escape while one of our pages is open, with the pointer over the
editor. Tried with real key events in a window of our own, not yet in OTAkit.

What the host can do, for all plugins:

1. **Take the focus back** when the user clicks anywhere in OTAkit's own area
   (`XSetInputFocus` on its window if the focus is on a child), and when an editor is closed. With a
   window manager this may partly happen by itself; not measured.
2. **Nothing special for keys over an editor**: they now arrive at OTAkit's window as normal `KeyPress`
   events, both the space bar and the letters that play notes (Q S D F … on the on-screen keyboard).
   Plugins by others may instead send theirs with `XSendEvent`, marked `send_event`: treat those alike.

On X11 a key goes to the window under the pointer if that lies inside the focused one, which explains
line 2 of the table: the host has the focus and still gets nothing.

---

## E. Dropping files on a plugin

Pads and Scratch take audio files dropped on them: a sample on a pad, a record on the deck. Both windows,
OTAkit's and the embedded one, are marked `XdndAware` (measured in the window tree). A file manager looks
for the target from the outside in and stops at the first window with that mark: OTAkit's. So the drop
goes to OTAkit, which opens MIDI files that way (read), and not to the plugin.

*This follows from the XDND protocol; I have not tried it with a real drag.*

**What to do:** act as a go-between while the pointer is over an embedded editor whose window (or one
inside it) has `XdndAware`:

| From the file manager | OTAkit does |
|---|---|
| `XdndPosition` over the editor | sends the plugin's window an `XdndEnter` the first time (types copied), then `XdndPosition`; as sender (`data.l[0]`) it gives **its own** window |
| `XdndStatus` from the plugin | passes it on to the file manager, again with its own window as sender, and with an empty rectangle so that positions keep coming |
| pointer leaves the editor | `XdndLeave` to the plugin, from here on its own handling |
| `XdndDrop` | passes it on with the same timestamp |
| `XdndFinished` from the plugin | passes it on |

The data itself needs no go-between: the plugin asks the owner of the `XdndSelection` directly.

Without this, a hint would already help: when an audio file is dropped over an editor, say "Ouvrez le
greffon en fenêtre séparée pour y déposer des fichiers" (if a drop works there, which I have not tested).

---

## How to verify

| # | Do | Expect |
|---|---|---|
| 1 | New track with Upright | the roll shows C1 near its lower edge |
| 2 | New track with Pads | *Kick* is the lowest row |
| 3 | Scroll elsewhere, change tracks, come back; save and reopen | the roll is where it was |
| 4 | Three notes with bars at 20, 50 and 99 | trace: `velocity 0.205`, `0.520`, `1.000`; the tracker shows the same numbers |
| 5 | Fold the editor, change tracks, come back | still folded |
| 6 | Click a knob in the editor, click an empty spot in OTAkit, space bar | the song starts |
| 7 | Pointer over the editor, space bar | the song starts (needs our half as well) |
| 8 | Type a name with spaces into the text field of a plugin | the spaces go into the field, the song does not start |
| 9 | Drag a WAV file from the file manager onto a pad of the embedded Pads | the pad lights up while over it, and plays the file afterwards |
| 10 | Drag a MIDI file onto OTAkit beside the editor | OTAkit opens it, as today |
