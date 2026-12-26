# Plugin effects: on every strip, and played with notes

**Audience:** an agent working in the OTAkit RUST source tree.
**Goal:** insert a CLAP effect on a track, a drum voice, a group or the master; send it notes when it
wants some; draw curves for its parameters.
**Reference plugins:** Repeater (`com.dsds.repeater`) and Glitch (`com.dsds.glitch`), two effects that
are played from the keyboard, and Dubwise (`com.dsds.dubwise`), one that is not: stereo in and out, no note port, a latency
of 32 frames, a tail that changes with its knobs (`clap.tail`), and pads that want to be recorded and drawn as curves
(`desk_drop`, `desk_hold`, `desk_kick`, `throw`). It is the one to begin with: it works on the master today, and part B is all
that is missing for it on a track.

Overview of all gaps: [otakit-build104.md](otakit-build104.md). What the two plugins declare, their
keys and the parameters that work without notes: [otakit-keyed-effects.md](otakit-keyed-effects.md).

Contents: [A. The master bug](#a-an-effect-with-a-note-port-silences-the-master) ·
[B. Effects on every strip](#b-effects-on-every-strip) · [C. Notes for effects](#c-notes-for-effects) ·
[D. Curves](#d-curves-for-the-parameters-of-effects) · [E. How to verify](#e-how-to-verify)

## What "done" looks like

1. Repeater on the master: the song goes through it unchanged until a key is held.
2. Repeater on the drum track only: the drums stutter, the bass plays on.
3. The effect has a piano roll with its own key names, or takes the notes of another track.
4. "+ Courbe" lists the parameters of every plugin effect, on tracks and on the master.
5. The routing diagram shows them.

---

## A. An effect with a note port silences the master

**This is the urgent one.** It is a bug, not a missing feature, and build 89 has it too.

![Master with Repeater: the strips play, the master meter is dark](otakit-build104/real-master-silent.png)

*Real screenshot, playing. The strips of Rythme, TB-303, Juno-106 and Jupiter-8 move; the master's
meter is black. The only insert is Repeater.*

Measured on the master, song playing:

| Insert | note input port | peak of the input it is given | master |
|---|---|---|---|
| Repeater | yes | not printed by it | **silent** |
| Probe FX | yes | **0.0000**, always | **silent** |
| Probe FX no keys (the same code without the port) | no | 1.02 to 1.04 | plays |
| LSP Limiter Stereo | no | not printed by it | plays |

The two probes differ in nothing but `clap.note-ports`. The loader shows where it goes wrong:

```
1 greffon(s) dans le fichier
  Repeater (dsds) instrument=false id=com.dsds.repeater      ← the file scan: right
chargé : Repeater (dsds), instrument=true, 19 paramètres     ← the loader: wrong
```

What I conclude (not seen in the source): the loader calls a plugin an instrument as soon as it has a
note input port, an instrument gets no audio input, and its output (silence) replaces the song.

**What to do**

```rust
/// What a plugin is, from what it says it is.
fn role(features: &[&str], audio_inputs: usize, note_inputs: usize) -> Role {
    if features.contains(&"instrument")      { Role::Instrument }
    else if features.contains(&"audio-effect") { Role::Effect { plays_notes: note_inputs > 0 } }
    else if features.contains(&"note-effect")  { Role::NoteEffect }
    else if audio_inputs > 0                 { Role::Effect { plays_notes: note_inputs > 0 } }
    else                                     { Role::Instrument }
}
```

- One function, used by the scan, the loader, the menus and the engine.
- On an insert slot, connect the strip's audio to the plugin's main input **whatever the role is**. A
  plugin that is on an insert is used as an effect.
- If a plugin on an insert has no audio input at all, do not replace the signal by its output: refuse
  it with a message, or add the output to the signal.

---

## B. Effects on every strip

Today (measured): plugin effects can only be added under "EFFETS D'INSERTION (greffons)" of the
master. The menu "Effets / Filtres" of a track offers OTAkit's own effects. An effect can also be
added as a *track*, where it has no use: its input is silent and it has no piano roll.

![An effect added as a track](otakit-build104/real-effect-as-track.png)

*Real screenshot (the line with the file's path is blanked). OTAkit knows it is an "effet", yet makes
it a track: no input, no piano roll below OTAmation.*

Wanted:

![Plugins in the effects menu of a strip](otakit-build104/mock-track-effects.png)

- **Same list, same order.** Plugin effects join the list "Ordre d'application" that a strip already
  has, with the same arrows. Tracks, drum voices, groups and the master are alike; the separate
  "EFFETS D'INSERTION" block of the master then goes into its "Effets / Filtres" too.
- **Contourner** (bypass): pass the input on, but keep calling the plugin's `process`, so that echoes
  go on and nothing clicks. If the plugin has a parameter flagged `CLAP_PARAM_IS_BYPASS`, use that.
- **Adding an effect as a track**: in "Ajouter au studio", choosing an effect should ask "Sur quelle
  piste ?" and insert it there.
- **Buffers**: Repeater and Glitch declare `in_place_pair`; the input and output pointers may be the
  same. Give stereo in, stereo out.
- **A silent strip still calls its effects.** The tail of a delay has to be heard after the last note.
  `CLAP_PROCESS_SLEEP` and `CLAP_PROCESS_CONTINUE_IF_NOT_QUIET` tell when the plugin can rest.
- **Projects**: save the plugin's id, its state and its place in the order, as for the master today.
- **Exports**: separate tracks keep the plugin effects of their strip, like the other strip effects.
- **Latency**: with effects on single tracks, `clap.latency` starts to matter (limiters with
  lookahead). Our plugins have none; it can come later.

The diagram, with plugins on the lines:

![Routing diagram with plugin effects](otakit-build104/mock-diagram.png)

---

## C. Notes for effects

Today: an effect on the master is sent no notes while patterns play (measured: the probe's count of
held notes stays 0), and nothing in the menus lets one choose where they would come from (read).

**The choice "Notes de"**, on the panel of any insert whose plugin has a note input port:

| Choice | What reaches the plugin |
|---|---|
| **Ses propres motifs** (default) | the effect has patterns A to H of its own, switched together with those of the tracks |
| **Piste n** | the notes of that track, at the same frames as its instrument gets them. The track goes on playing |
| **Aucune note** | nothing |

In all three cases the on-screen keyboard and a MIDI keyboard play the effect while it is the one on
display.

![Piano roll of an effect](otakit-build104/mock-effect-roll.png)

*Reached by clicking the effect in the mixer, or with the small tabs beside the track's name.*

If only one of the two is possible at first, take **Piste n**: it needs a routing and one menu, no
new editor. A track with a quiet instrument then plays the effect.

What to send, as for an instrument:

- `CLAP_EVENT_NOTE_ON/OFF` at the exact frame, sorted by time, parameter events before notes at the
  same frame;
- key names from `clap.note-name` in the roll (Repeater names 18 keys, Glitch 24);
- pitch bend, wheel and other CCs, if the track sends them;
- on stop, on bypass, and when "Notes de" changes: a note-off for every held note, or `CC 123`. A
  repeat that never ends is the worst that can happen here;
- the same `clap_event_transport` as the instruments get
  ([otakit-song-position.md](otakit-song-position.md)).

---

## D. Curves for the parameters of effects

Today (measured): "+ Courbe › Sortie maître" lists OTAkit's own settings (Volume, Filtre, Compression,
Écho, Réverbération, KISScool, OTATA). Parameters of plugins on the master are not there.

Wanted: under "Tranche" of a track and under "Sortie maître", one group for each plugin effect, with
the same rows as "Greffon" has for instruments, and the same recording with ÉCR. The slot must be
identified by something that survives reordering (an id given when it is inserted, not its number).

For Repeater and Glitch this alone makes a lot possible without notes: *Hold*, *Rate*, *Reverse*,
*Play Pad*, *Chaos* ([list](otakit-keyed-effects.md#if-notes-cannot-reach-an-effect-yet)).

---

## E. How to verify

Run OTAkit with `PLUGIN_KIT_TRACE=1` and watch stderr. The probe is described in the
[overview](otakit-build104.md#how-this-was-measured).

| # | Do | Expect |
|---|---|---|
| 1 | `--test-greffon clap ~/.clap/Repeater.clap` | `instrument=false` in both lines |
| 2 | Song playing, Repeater on the master, no key held | the song sounds as without it; the master's meter moves |
| 3 | Probe FX on the master | its log says `input peak` above 0 |
| 4 | Repeater on the drum track; "Ses propres motifs", a note on C2 + 7 (G2, `1/16`) at beat 4 | the drums stutter in sixteenths from beat 4 to the note's end, the other tracks play on. Trace: `NOTE_ON key 43` |
| 5 | "Notes de : piste 2" | the notes of track 2 appear in Repeater's trace and still play track 2's instrument |
| 6 | Stop in the middle of a held note | a note-off or CC 123 arrives, the repeat ends |
| 7 | Glitch on a bass track, hold D3 (key 50, *Crush*) on the on-screen keyboard | the bass is crushed while the key is down |
| 8 | Two effects on a strip, swap them | the sound changes; curves still belong to the right plugin |
| 9 | "+ Courbe", master, Repeater, *Hold*: a step from Off to On at beat 3 | one `PARAM_VALUE id 1 value 1` at that beat |
| 10 | Bypass while Glitch's delay rings | no click |
| 11 | Save, close, reopen | plugins, order, states, "Notes de", patterns and curves are back |
| 12 | Export the mix and the separate tracks | both contain the effects |
