# The fourteen demo songs

The owner asked that Hum does, out of the box, "amazing jungle, early hardcore breakbeat rave, gabber tracks, ska, dub,
funk, dnb (do 2 tests songs for each)". These are the fourteen. Each is a script of tool calls under `songs/`
(`hum run songs/NAME.hum.txt --save FOLDER` builds it in that folder and renders it), so that each one is also a test of the
tools, and so that the owner can open any of them, see how it is made and change it.

## Rules for all of them

- **No sound ships with Hum.** Every sample in a song is made in its script: a pattern is written for one of our
  machines, rendered to a sample, and then cut, pitched, stretched and played by the sampler. That is also the history
  of half of these styles, so it is shown rather than hidden: a break is a bar of a drummer, resampled.
- **Machines are our plugins**, wired in the machine view; echo and reverb sit outside the instruments, on cables
  with their own gain, so that a send can be automated. Every song uses at least one thing that only a modular
  tracker does well: a cable whose gain is drawn over time, one macro knob that moves several parameters by different
  rules, a parameter column next to the notes, notes of one pattern going to two machines.
- **Length** 1:40 to 2:40. Something changes every eight bars; there is an intro one can mix in, a break-down, a
  second part that is not the first one again, and an ending that is not a cut.
- **Mix by the numbers** (`measure`): true peak below -1 dB, no clipped samples at the master, integrated loudness
  between -13 and -9 LUFS (the fast, hard styles at the loud end, dub and ska at the quiet end), the bass in mono,
  kick and bass not masking each other, nothing louder than the drums that should not be.
- **Alive, not a loop.** Velocities move, ghost notes are quiet, fills come before changes, the swing is the style's.
  The owner's verdict on earlier demos of ours was "a bit dull" and "weak and electronic": the cure was never to
  darken or to add effects, but more of the player in the notes.
- Titles are our own: no artists, labels, songs or films.

## The songs

| # | Style | Title | Tempo | Key | What it must have |
|---|---|---|---|---|---|
| 1 | Jungle | Concrete Canopy | 165 | F minor | A two-bar break played on the natural kit, rendered, pitched up three semitones, cut in sixteen slices and re-ordered with ghost snares, rolls (retrigger), a reversed slice and a pitched-down fill; a long sine sub with slides that leaves room for the break; a dark pad; one stab stretched the old samplers' way; echo throws on the snare. Intro with the filtered break, drop at bar 17, a switch to a second arrangement of the slices, break-down, second drop with a different bass line, outro. |
| 2 | Jungle | Night Bus North | 160 | A minor | The atmospheric side: electric piano chords with ninths, a rolling break with the ride on top and soft ghost notes, a deep detuned bass that moves little, a high pad, a call-and-answer between two versions of the break. Long intro, the break arrives in pieces. |
| 3 | Early hardcore breakbeat rave | Warehouse Keys | 140 | A minor | Bright piano-like chord stabs in a two-bar riff, a four-on-the-floor kick under a sped-up breakbeat, a sub "bleep" bass that follows the kick, a hoover answering the stabs, a rave stab made with chord memory and played up and down in parallel. Piano break-down with hand claps, a snare roll that doubles its speed, everything back. The stabs go through the old-sampler effect at a low rate. |
| 4 | Early hardcore breakbeat rave | Strobe Factory | 148 | E minor | The darker kind: hoover riffs with pitch bends, a distorted stab, breakbeat and kick together, a rising filtered line, sirens made from a sine through echo. One macro knob opens filter, drive and echo send together by different rules, and is drawn across the build-up. |
| 5 | Gabber | Hammer Harbour | 190 | D minor | The kick is the song: a drum machine kick rendered to a sample, given gain into clipping in the sampler until it is a square with a tail, pitched by an envelope, played four to the bar with rolls of three and four before changes; open hat on the off-beats; a screeching hoover riff; claps and a ride in the second part; a break-down on the detuned lead alone, then the kick back with the bass an octave down. Loud. |
| 6 | Gabber | Sodium Lights | 184 | F# minor | Early style, more melody: a simple anthem line in thirds over the distorted kick, a second kick sound with a longer pitch drop for the changes, chord stabs on the off-beats, snare rolls, a quiet intro with the melody through the old-sampler effect, a key change up a tone for the last part. |
| 7 | Ska | Parade Ground | 126 | Bb major | Sixties style: walking double bass on every beat, guitar on every off-beat (short, dry), organ bubbling in sixteenths behind it, the horn section (trumpet, trombone, tenor sax) with the tune in octaves and a trombone solo over the second chorus, drums with the rim shot on two and four and fills into each section. Sixteen-bar tune, twelve-bar solo, tune again, a held chord with a horn fall at the end. Dry and close; a little room on the horns. |
| 8 | Ska | Checker Run | 164 | E minor | The fast late-seventies kind: bass guitar in eighths, choppier guitar with up-strokes, organ stabs, a horn riff that answers a (missing) singer, a drop to drums and bass for eight bars, a double-time hi-hat build, tight snare fills. Brighter and harder than number 7. |
| 9 | Dub | Echo Chamber Version | 72 | G minor | Roots one-drop: kick and rim together on three, round deep bass with a melody of its own and long rests, guitar and organ skank coming and going through a tape echo and a spring reverb whose sends are drawn over time (the mix is the performance), a high-pass sweep over the drums, a horn phrase thrown into the echo and left to ring, the spring kicked now and then. Drums and bass alone for a long stretch in the middle. Quiet, heavy, wide. |
| 10 | Dub | Steppers Dawn | 140 | D minor | Steppers: kick on every beat, militant hi-hat, a two-bar bass ostinato heavy below 80 Hz, an organ lead through echo, a siren from a sine with a slow wobble into a long feedback, sudden cuts to bass alone, the echo held (feedback up) across the gaps. A second half where the skank comes in and the bass changes its last note. |
| 11 | Funk | Pocket Change | 102 | E (dominant ninth) | A drummer in the pocket: sixteenth hats with accents, ghost snares, a kick that answers the bass; a syncopated bass line with dead notes and an octave pop; wah guitar in sixteenths; a clavinet-style keyboard riff in the gaps of the guitar; horn stabs with falls on the turnarounds; organ pad in the bridge. One bar of drums alone before the last chorus. Every instrument short and dry; the groove is in what is left out. |
| 12 | Funk | Slow Burn | 88 | C minor | Slower and wider: electric piano chords with tremolo, a round synth bass with glides, the muted keyboard on the off-beats, a guitar that only answers, horns as a soft pad that swells into the chorus, a half-time bridge. A macro "heat" raises the bass drive, the piano's bark and the horn brightness together across the last chorus. |
| 13 | Drum and bass | Low Orbit | 172 | F# minor | The hard late-nineties kind: a two-step beat (kick, snare on two and four, ghosted hats) built from single hits and a rendered break underneath, both through the old-sampler effect; a detuned growling bass whose filter, drive and width are moved by parameter columns in the pattern and by one macro with different rules for each; sparse cold stabs; edits (a bar of silence but for the echo, a triplet fill, the break alone). Drop at bar 17, second drop with the bass line turned around. |
| 14 | Drum and bass | Glass River | 174 | D minor (Dm9, Bbmaj7, Gm9, A7#9) | The soulful kind: electric piano chords, a rolling break with shuffled hats and soft ghost notes, a warm sub with a quiet mid layer an octave up, guitar licks rendered and cut into the gaps, horns as a pad in the second half, a break-down on piano and pad with the break filtered far away. Smooth but moving. |

## What each script does

1. `song_set`, then the machines and cables (`machine_add`, `cable_set`), choosing sounds by name.
2. The samples it needs: a pattern for a source machine, `render` with `to_sample`, `sample_edit` (slice, gain, pitch,
   reverse, stretch), `instrument_set` for the sampler. Source machines that are only there to be sampled are muted
   or removed afterwards.
3. Patterns (`pattern_write`, drums in lanes, the rest in the grid), with parameter columns where a sound moves.
4. The arrangement (`sequence_write`), envelopes (`automation_write`), macros (`modulation_set`).
5. `measure` with `each: "machine"` and by section; then the mix is corrected in the script itself (the script is the
   song: nothing is fixed by hand afterwards).
6. `render` to `renders/NAME.wav`. The script does not save the song itself: `--save FOLDER` does, at the end.
