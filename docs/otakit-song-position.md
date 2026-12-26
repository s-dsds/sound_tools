# Telling plugins where the song is

**Audience:** an agent working in the OTAkit RUST source tree.
**Goal:** a plugin that follows the song (a groove, a synced wobble, a beat repeater) lands on the
same beat as OTAkit's own pattern, at every press of Play.
**Mechanism:** the fields of `clap_event_transport` that build 104 already sends, with other values.
**Reference plugins:** Upright, Offbeat, Wacka, Roots (Groove, *Start: Song*), Growl, Glitch, Repeater.

Overview of all gaps: [otakit-build104.md](otakit-build104.md).

## What "done" looks like

1. The first note of a pattern of whole 4/4 bars arrives at a `song_pos_beats` that is a multiple of 4.
2. Stop, wait, Play: the same positions again.
3. While OTAkit is stopped the position stands still.
4. `bar_start` and `bar_number` say which bar it is.

## Where build 104 stands (measured)

![Pattern, what build 104 sends, what is wanted](otakit-build104/song-position.png)

In the running application, the same one-bar pattern (its first note on step 2) at three presses of
Play:

| Press of Play | `song_pos_beats` when `IS_PLAYING` appears | at the pattern's first note | that, modulo 4 |
|---|---:|---:|---:|
| 1 | 1267.505 | 1267.870 | 3.87 |
| 2 | 1349.019 | 1349.385 | 1.39 |
| 3 | 1430.959 | 1431.325 | 3.33 |

The last column should be the same number three times (0.25 plus swing). With a note on step 1 the
note comes 0.10 beat after `IS_PLAYING` (1513.654, then 1513.755): the pattern starts about 50 ms
after the flag.

- The number keeps running while OTAkit is stopped: it looks like the engine's age in beats, not a
  place in the song.
- `bar_number` and `bar_start` are always 0. `IS_LOOP_ACTIVE` is never set and there is no seconds
  timeline.
- Tempo, time signature and the playing flag are right.
- Build 89 did the same (Play at 580.660, the note on step 1 at 580.761), so this is not new. The headless test starts
  at 0.0 and hides it.

**What the user hears:** a Groove of Upright, or Offbeat's skank, starts somewhere inside its bar and
stays shifted against the drums, by another amount each time. Glitch's Chaos picks other pads on
each pass, Growl's synced wobbles start at another phase, Repeater's *Snap* pulls to a grid that is
nobody's.

## What to send

Keep one position in beats, in the sequencer rather than in the audio engine:

```rust
/// Where the song is. Moves only while playing.
struct SongClock { beats: f64 }

fn play(&mut self, from: StartPoint) {
    self.clock.beats = match from {
        StartPoint::Pattern        => 0.0,                    // looping one pattern
        StartPoint::Chain(entry)   => self.beats_before(entry), // "Morceau": sum of the patterns before it
        StartPoint::Cursor(line)   => line as f64 / 4.0,      // Tracker, "Depuis le curseur"
    };
}

fn transport_for_block(&self) -> clap_event_transport {
    let per_bar = tsig_num as f64 * 4.0 / tsig_denom as f64;
    let bar = (self.clock.beats / per_bar).floor();
    flags          = HAS_TEMPO | HAS_BEATS_TIMELINE | HAS_TIME_SIGNATURE | (playing ? IS_PLAYING : 0);
    song_pos_beats = (self.clock.beats * (1i64 << 31) as f64).round() as i64;   // CLAP_BEATTIME_FACTOR
    bar_start      = (bar * per_bar  * (1i64 << 31) as f64).round() as i64;
    bar_number     = bar as i32;                                                // 0 = first bar
}

// after the block, only while playing:
self.clock.beats += frames as f64 * tempo / 60.0 / sample_rate;
```

Decisions that matter:

- **One pattern looping: count on** (0, 1, 2, 3, 4, 5 …), do not jump back to 0 at each turn. A
  plugin's own pattern may be four bars long over a one-bar OTAkit pattern; if the position went back
  every bar, it would play its first bar for ever.
- **"Morceau": the place in the chain.** When the chain starts over, the position goes back to 0:
  that is a jump, and plugins handle it. If the chain loops, `IS_LOOP_ACTIVE` with
  `loop_start_beats = 0` and `loop_end_beats = length` is a welcome extra.
- **Beat 1 is where the first note sounds.** Today a note on step 1 comes 0.10 beat after
  `IS_PLAYING`. Start the clock with the pattern: either no lead-in, or `IS_PLAYING` only from the
  first step on. A block of 64 frames is precise enough (1.3 ms); for exactness send a
  `CLAP_EVENT_TRANSPORT` at the frame where it starts, our plugins read it.
- **Derive it from the sequencer's step counter** if there is one (`step / 4.0` plus the fraction),
  rather than adding up: then position and notes cannot drift apart when the tempo moves.
- **Swing** delays notes, not the position. CLAP has no field for it; the plugins have a swing of
  their own.
- **Changing pattern while playing** keeps counting. Patterns are whole bars, so the bar stays right.
- **All plugins get the same position** in a block: instruments, effects on tracks, effects on the
  master, and the offline export.

## Pitfalls

- **`steady_time` is something else**: it must keep running while stopped. It is right today; leave it.
- **While stopped**, `song_pos_beats` stays where Play will start next (0 for a pattern), `IS_PLAYING`
  is off.
- **Export** starts at the same position as Play. Otherwise the file has another groove than the
  one the user heard. Not measured in build 104.

## How to verify

```sh
PLUGIN_KIT_TRACE=1 ./OTAkit… 2>trace.txt      # a track with Upright, a note on step 1
grep -B2 NOTE_ON trace.txt
```

| # | Do | Expect |
|---|---|---|
| 1 | Play, stop, Play again, ten times at uneven moments | the first `NOTE_ON` always comes in a block at `song_pos_beats` 0.00, give or take one block |
| 2 | Let a one-bar pattern run five times | the note comes at 0, 4, 8, 12, 16 |
| 3 | Stop | `playing false`, and the position does not change from block to block |
| 4 | "Morceau" with A A B A, start at the third entry | the position starts at 8.0 (patterns of one bar) |
| 5 | Upright: Groove on, *Start: Song*, any factory pattern; hold a key; drums on the four beats | the bass is on the drums, every time |
| 6 | Glitch on a drum strip, Chaos 60 %, play the same four bars twice | both passes are the same |
| 7 | Change the tempo while playing | 5 stays true |
| 8 | Export, compare with what was played | the same groove |

The trace prints `bar` from `bar_number`: it should count 0, 1, 2 …
