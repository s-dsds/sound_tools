# The demo songs

Nineteen songs. **All of them were written and mixed by measurements alone**: loudness, true peak, spectrum and stereo width.
The first fourteen have been heard since; what was said of them is why the five under [Clean and
played](#clean-and-played-round-five) were made. Nobody had listened to those five when this was written.

No sound file is shipped with them. Where a song uses samples (breaks, stabs, kicks and so on), its script makes each
one with the plugins of this repository before it plays it. The other songs play the plugins directly.

Three folders:

- `scripts/` holds each song as a `.hum.txt` file: a list of tool calls that builds it from nothing. These are what
  the repository keeps.
- `hum/` holds each song built, one folder per song with its `song.hum` and the samples it made: open these in Hum
  (`hum songs/hum/NAME`, or from the files screen).
- `mp3/` holds each song rendered. It is not kept in the repository.

`scripts/songs.sh` makes `hum/` and `mp3/` again from the scripts. The built songs name no file of the computer they
were built on: Hum finds a plugin by its id and a sample in the song's folder.

| File | Title | Style | Tempo and key | Length |
|---|---|---|---|---|
| `concrete-canopy` | Concrete Canopy | jungle | 165, F minor | 2:28 |
| `night-bus-north` | Night Bus North | jungle, atmospheric | 160, A minor | 2:30 |
| `warehouse-keys` | Warehouse Keys | early breakbeat rave | 140, A minor | 2:33 |
| `strobe-factory` | Strobe Factory | early breakbeat rave, darker | 148, E minor | 2:23 |
| `hammer-harbour` | Hammer Harbour | gabber | 190, D minor | 2:24 |
| `sodium-lights` | Sodium Lights | early gabber with a tune | 184, F sharp minor, ends in G sharp minor | 2:16 |
| `parade-ground` | Parade Ground | ska, the old way | 126, B flat major | 2:19 |
| `checker-run` | Checker Run | ska, fast | 164, E minor | 2:15 |
| `echo-chamber-version` | Echo Chamber Version | dub, one drop | 72, G minor | 2:27 |
| `steppers-dawn` | Steppers Dawn | dub, steppers | 140, D minor | 2:17 |
| `pocket-change` | Pocket Change | funk | 102, E, dominant ninth | 2:35 |
| `slow-burn` | Slow Burn | funk, slow | 88, C minor | 2:33 |
| `low-orbit` | Low Orbit | drum and bass, hard | 172, F sharp minor | 2:28 |
| `glass-river` | Glass River | drum and bass, soulful | 174, D minor | 2:34 |

Lengths are those of the arrangement. The sound file is a little longer: it keeps the tail that rings on.

## What each one shows

**Concrete Canopy.** A drum machine plays two bars below the song's tempo; they are rendered, pitched up three
semitones and cut in sixteen. The patterns replay the slices in other orders, with rolls and with columns that tune or
reverse a slice. One macro knob opens two filters and lowers the echo's repeats. The whole drum bus keys the
compressors on the bass and the pad.

**Night Bus North.** Two recordings of a break, each in sixteen slices, one of them put through the old-sampler
effect so that it can answer the other. A piano chord is rendered and reversed into a swell. One knob moves the pad,
the piano and the drums together, each by its own rule. Echo throws are drawn on the gain of the cables.

**Warehouse Keys.** The break is rendered slow and sped up; the chord stab is three synthesizers rendered once and
played on single keys, so the chord moves in parallel. A note hub gives one piano part to two instruments. The kick
keys the compressors on the bass and the strings. One knob moves five parameters, among them the rate of the
old-sampler effect.

**Strobe Factory.** The kick, the break and a minor chord are all rendered to samples; the chord is clipped hard in
the sampler. The siren is a sine with a looping pitch envelope. One knob opens a line's filter, raises its drive and
opens its way into the echo, and is drawn across the build-up. The kick keys the compressors.

**Hammer Harbour.** A plain drum machine kick is rendered and driven far into clipping in the sampler; the key it is
played on is the note of its tail, so the kick is the bass line too. One knob turns the plain kick into the hard one
through five parameters. One note hub splits the riff, so that a second synth gets only the high notes.

**Sodium Lights.** A rendered sine is driven into clipping in two samplers, for a short kick and a long one, and both
duck the music by a key cable. The tune is written once into a note hub, which plays it on two machines an octave
apart. Cables are drawn over time: in the intro the tune is heard only through the old-sampler effect.

**Parade Ground.** No samples. The tune is written once into a note hub that hands it to three horns. Three macro
knobs set how hard the band blows, how notes end and how the phrases breathe. A bugler walks up to the listener: the
trumpet's cables to the desk and to a distant wall are drawn over time.

**Checker Run.** No samples. A note hub gives the horns' line to an organ an octave up as well, but the organ's cable
opens only near the end. One knob makes the guitar's chops longer and brighter and the bass and drums brighter.
Columns beside the notes say how the horns are voiced and when the trumpet rests.

**Echo Chamber Version.** No samples. The cables into the echo are mostly shut, and the song is made by drawing them
open for a rim shot, a chop or the end of a horn phrase. One knob makes the tape repeat more, darker and more worn.
A high-pass is swept over the drums, and the spring is kicked by automation.

**Steppers Dawn.** A note hub gives one bass line to a bass guitar and to a low synth under it. The kick's drum
machine keys the bass compressor. A knob is turned up over each cut so that the echo holds across the gap. The siren
is a sine in the sampler, wobbled by a looping pitch envelope.

**Pocket Change.** No samples. The wah pedal is a column of values beside the guitar's notes, and columns say how the
horns attack and share their notes. A unison riff is one line of notes that a note hub passes to the bass, the
keyboard and the horns. Snares and horn endings are thrown into the echo.

**Slow Burn.** No samples. Columns beside the notes move the wah pedal, the bass's glide time, the piano's tremolo
and how the horns swell. One knob is shut all song and turned up across the last chorus, where it drives the bass and
the piano and brightens the horns.

**Low Orbit.** Single drum hits and a break are rendered, and both go through the old-sampler effect. The kick and
snare key the bass compressor. The bass pattern has columns for filter, drive and width beside the notes. Two knobs:
one opens the bass, the other sends the break away. Bar 32 is nothing but echo.

**Glass River.** A two-bar break and four guitar licks are played once, rendered and cut back into the song. A note
hub gives one bass line to a sub and to a layer an octave up, and the kick keys the bass down. One knob moves five
things. The break has a filter of its own, so it can go far away while the hats stay near.

## Clean and played (round five)

Written after the first fourteen had been heard and found a little gritty: no old-sampler effect, no colour on a bus or
on the master (the loud ones are pushed into a clean clipper and limiter at the very end), rooms on sends, and the
instruments that were built for them.

| File | Title | Style | Tempo and key | Length |
|---|---|---|---|---|
| `pressure-hull` | Pressure Hull | neurofunk | 174, F minor | 2:59 |
| `demolition-permit` | Demolition Permit | dubstep, brostep, hardstyle, frenchcore | 145, 160, 200, G minor, ends in A minor | 3:03 |
| `second-bus-home` | Second Bus Home | ska, a band in a room | 146, G minor and B flat major | 2:38 |
| `corner-table` | Corner Table | funk, the seventies | 104, D minor | 2:37 |
| `rooftop-after-rain` | Rooftop After Rain | city pop | 112, F major, ends in F sharp major | 3:00 |

**Pressure Hull.** No samples. Six clean bass sounds, each a machine of its own with its own place in the spectrum, take
turns in short phrases over one sub: a low one calls and moves slowly, a nasal one answers and moves fast, and before
nearly every snare all of them are silent for a moment. Columns beside the notes choose how each word wobbles. The kick
opens a hole in the sub and the snare one in the middle, by where they begin and not by how loud they are. The tune of the
intro is played to its end in the break, first low and then an octave higher; in the last drop the basses walk through its
chords and it comes back on top. Risers, falls and impacts are Sweeps: each riser ends on a beat, a moment of nothing
follows, and a hit turned round leads into the drop.

**Demolition Permit.** No samples. The tempo is drawn like any other parameter: a line from 145 to 160 while the hard
kick's drives are switched on one by one, a shorter one to 200, and a jump to 100 for the last joke. Nine growls take
turns in two drops; a column beside each says how it wobbles. Every kick, whichever machine plays it, opens
the holes in the bass and in the music by its notes: a note hub plays the kick and the two Ducks, so that nothing has to
hear it, not even in the rolls at 200. In the hard part the kick's own tail is the bass, and nothing else plays down
there. The risers, the siren over the ramp to 200 and the falls are one plugin that ends its notes on the bar, whatever
the tempo does. One small tune goes through all of it: on a glass pluck, as an anthem, twice as fast, answered once by a
second one, a tone higher, and at last played by the kick itself.

**Second Bus Home.** No samples. A whole kit, a bass guitar, two guitars and an upright piano on the off-beat, an organ, a
horn section with two soloists, a tambourine for the end, and one room they share. Every bar of drums is written out and
no two are the same; then `pattern_edit` plays the band: "feel" puts the guitars before the beat and the horns on it, which
means writing them some 15 ms early, since a horn takes that long to speak, and lets the drummer lean into the fills;
"spread" rolls the piano's chords, "phrase" lets a horn line swell and fall with a breath, no two alike. The guitars' chop
length is a column of values beside the notes, so that a light stroke is also a short one, and the pianist lets each chord
go at another moment. The organ is played by its swell and its rotary speaker, not by force. In the break the drummer goes
to the ride and keeps two and four with the foot. The tempo is drawn: it rises by some three beats a minute from the verse
to the last chorus, pushes a little in every fill, and holds the last chord back by a hair.

**Corner Table.** No samples, and nothing is driven, not even the guitars' small amps. Every player has patterns of his own,
each bar is written out, and no two bars of drums are the same. Then the same light swing and a feel are laid over all of
them, with one seed for each section, so that the band drifts together: guitars and hands lean forward, bass and snare sit
back. The bass has the one and is silent, or only a dead string, before most backbeats, so that the snare falls into a hole.
The horns' riff is a rhythm first, two sixteenths, one, two sixteenths (D F, D, G A), then it slides back down over A flat;
the chords that turn round have the same rhythm, and at the end the whole band plays it three times. Two guitars share the
sixteenths: the left one is mostly dead strokes, the right one has a pedal that opens with the force of the stroke, and is
moved by a drawn foot in the bridge. The tips of kick and snare go into a clean clipper, which costs less than a limiter.

**Rooftop After Rain.** No samples and no singer: one trumpet has the singer's part from the verse to the end, and everybody
else answers it, goes along under it or waits. The chorus sings its hook twice, climbs, and keeps its highest note for the last
line. The ninth chords move by small steps; they are pushed before the bar and held over it, bars 30 and 46 borrow two from
the minor key, and one bar on C sharp lifts the last chorus a semitone, where the bass is slapped, hands clap and a flute line
runs against the tune. The big drums come from a gated plate that shuts just before the next eighth: snare and toms have
cables of their own into it, turned down so far that the ghosts of the other drums stay under the gate's threshold. A
column of the trumpet's breath opens its held notes. The end is slowed by hand.

## Building them

You need `hum` and the plugins of this repository. `scripts/install.sh` puts the program in `~/.local/bin` and the
plugins in `~/.clap`. Then, from the top of the repository:

```sh
scripts/songs.sh                   # all of them, into songs/hum/NAME and songs/mp3/NAME.mp3
scripts/songs.sh steppers-dawn     # only the ones named
```

It runs this for each song, turns what was rendered into an MP3 and removes the sound file:

```sh
hum run songs/scripts/steppers-dawn.hum.txt --save songs/hum/steppers-dawn
```

- `--save FOLDER` gives the song its folder from the first call on. When the script has run, the folder holds
  `song.hum`, the sound file in `renders/`, and in `samples/` the samples of a song that has them. A song already
  saved there is written over.
- Keep `--save`. Without it the song is not saved, and paths in the script count from the script's folder, so what
  it renders lands in a folder `renders` there.
- `--renders FOLDER` writes what the script renders into another folder.
- `--plugins FOLDER` looks for plugins in that folder only, for plugins that are not installed in a usual place.

Each call is printed with its answer, and the first call that is refused ends the script; nothing is saved by `--save`
then. The last answers give the loudness, the true peak and the balance of the finished song. A song takes from half
a minute to a few minutes.
`hum run --help` lists the other options.

## Opening one

```sh
hum songs/hum/steppers-dawn
```

The window opens with the song: its machines and cables, its patterns, the arrangement and the drawn envelopes. F1
shows the keys of the screen you are on; [the manual](../docs/hum.md) has the rest.
