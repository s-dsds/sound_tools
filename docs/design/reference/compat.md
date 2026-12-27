# Running other people's plugins in Hum: what is possible

A plan, written on 27 December 2026. Nothing in it was tried: this machine has no Wine and no VST2, VST3 or LV2 plugin.
What is said comes from reading public source code and documents. The letters in brackets, such as [R2], point to the
source list in part 8. **Unconfirmed** marks what is remembered or guessed and was not found in a source. Efforts are
estimates in days of work for one person who has read this page; they are judgement, not measurement.

Contents: [0 In short](#0-in-short) · [1 Buzz machines](#1-buzz-machines) · [2 Buzz songs](#2-the-buzz-song-file-bmx-and-bmw) ·
[3 VST3](#3-vst3) · [4 LV2](#4-lv2) · [5 VST2](#5-vst2) · [6 Others](#6-other-formats) ·
[7 What to do, in which order](#7-what-to-do-in-which-order) · [8 Sources](#8-sources)

Words used all through:

| Word | Meaning here |
|---|---|
| host | the program that loads a plugin: Hum |
| Buzz | Jeskola Buzz, the modular tracker for Windows. Its plugins are called machines, its cables connections |
| virtual table | the list of function addresses a C++ object points to with its first field. "Slot 3" is the fourth address |
| helper | a separate small program that loads the foreign plugin, so that its crash or its platform is not Hum's problem |
| Wine | the free program that runs Windows programs on Linux |
| placeholder | a machine in Hum that stands for one we cannot run. It keeps all data and passes sound through or is silent |
| run loop | the main thread's waiting place: it wakes up for timers and for file descriptors (numbers of open pipes or sockets) |

---

## 0 In short

| Format | Possible? | Verdict |
|---|---|---|
| Buzz songs (`.bmx`, `.bmw`) | yes, without running any machine | **Do it first.** Structure, notes and samples come over; machines become placeholders or Hum's own |
| VST3 | yes. The licence is MIT since October 2025 | **Do it second.** Also opens the door to Windows plugins and Buzz machines through other people's bridges |
| LV2 | yes, in Rust without the C libraries | **Third.** Many free Linux effects exist only as LV2 |
| LADSPA | yes, very small | with LV2, half a day to a day |
| Buzz machines | yes, under Wine. Somebody has done it this year, with about 400 of 500 machines sounding [B1] | **Try the free way first** (part 1.6), build our own helper only if that is worth it |
| JSFX (Reaper's text effects) | yes, through a C++ library or its VST3 | later, for free once VST3 works |
| VST2 | technically easy, legally disputed | **No.** Not in Hum |
| DSSI | yes | No. Dead |

---

## 1 Buzz machines

### 1.1 The file

| Question | Answer |
|---|---|
| What is it | a Windows DLL, in `Gear\Generators` or `Gear\Effects` |
| Which processor | classic ones: 32-bit x86. Since build 1351 (March 2011) there is an experimental 64-bit Buzz; its native machines must be named `*.x64.dll` [B2] |
| What does it export | two C functions: `GetInfo()` returns a constant description, `CreateMachine()` returns a new object. Plain C convention (`cdecl`) |
| How is the object called | as a C++ object with Microsoft's layout: virtual table first, `this` in register `ecx` on 32 bit (`thiscall`) [B1] |
| What else does it need | often the old Microsoft libraries `MFC42.DLL` and `MSVCRT.DLL`; some need `dsplib.dll`, a filter library that came with Buzz, exported with C++ names. Some open Windows dialogs [B3] |
| Other kinds | newer Buzz also takes managed (.NET) machines. They are a different interface and are not covered here |

**Licence.** The header `MachineInterface.h` says it may be used to write freeware machines and that anything else needs
the author's permission [B4]. So: do not copy it into Hum. The tables below describe the interface in our own words; write our
own declarations from them. Machine files themselves are freeware by hundreds of authors with unclear terms: never ship them,
let the user point to a folder. (Not legal advice.)

### 1.2 The description that `GetInfo` returns

All fields are 4 bytes on 32-bit, in this order. Pointers are 8 bytes in the 64-bit build, with normal alignment. [B4]

| Structure | Fields in order |
|---|---|
| `CMachineInfo` | Type (1 generator, 2 effect), Version, Flags, minTracks, maxTracks, numGlobalParameters, numTrackParameters, Parameters (pointer to a list of pointers, globals first), numAttributes, Attributes (the same), Name, ShortName, Author, Commands (lines for the right-click menu, separated by newline), a library pointer (ignore) |
| `CMachineParameter` | Type, Name, Description, MinValue, MaxValue, NoValue, Flags, DefValue |
| `CMachineAttribute` | Name, MinValue, MaxValue, DefValue |

Version is 15 for the classic interface and 66 for the newest. In the version field, the high 16 bits are the machine's own version.

| Parameter type | Bytes | Values |
|---|---|---|
| 0 note | 1 | `octave * 16 + semitone + 1`. 0 = none, 255 = note off, 1 = C-0, 0x9C = B-9 |
| 1 switch | 1 | 0, 1, and 255 = none |
| 2 byte | 1 | MinValue to MaxValue, NoValue = nothing in this cell |
| 3 word | 2 | the same, 16 bit |

Note to number: `(n >> 4) * 12 + (n & 15) - 1`, so Buzz's C-4 (0x41) is 48 [R1]. Whether that C-4 sounds like MIDI 48 or 60
depends on the machine: **unconfirmed**, so give the importer a "transpose by an octave" switch and check by ear.

| Parameter flag | Meaning |
|---|---|
| 1 | the value is a wave number (1 to 200) |
| 2 | state: the machine keeps the last value; it is shown as a slider and saved |
| 4 | send a tick when the value is edited |
| 8 | belongs together with the next parameter (new) |
| 16 | text characters (new) |

| Machine flag (bit) | Meaning |
|---|---|
| 0 | mono in, stereo out: call `WorkMonoToStereo` |
| 1 | plays waves from the wave table |
| 2, 3 | uses a machine library; uses instruments from it |
| 4 | mixes its inputs itself: host must call `AddInput` and `Input` |
| 5 | has no output |
| 6 | control machine: moves parameters of others |
| 7 | internal, auxiliary bus |
| 8 to 17 (new) | 8 long menus, 9 is a pattern editor, 10 no client edge, 11 controls the groove, 12 draws its pattern box, 13 stereo in and out, 14 several inputs and outputs (`MultiWork`), 15 prefers MIDI notes, 16 may load its data while running, 17 always show plugs |

### 1.3 The machine object

Virtual table of the object from `CreateMachine`. [B4]

| Slot | Function | When the host calls it |
|---|---|---|
| 0 | destructor | at the end. With Microsoft's layout it takes one hidden number: call it with 1 to also free the memory [B1] |
| 1 | `Init(input)` | once, with the saved data blob or null |
| 2 | `Tick()` | at the start of each tick, after the new values were written |
| 3 | `bool Work(samples, count, mode)` | sound. False means silence |
| 4 | `bool WorkMonoToStereo(in, out, count, mode)` | the same for flag 0 |
| 5 | `Stop()` | song stopped |
| 6 | `Save(output)` | writes the data blob |
| 7 | `AttributesChanged()` | after `Init` and after a change |
| 8 | `Command(index)` | menu line chosen |
| 9 | `SetNumTracks(n)` | after `Init`, before the first `Tick`; at least minTracks |
| 10, 11 | `MuteTrack(i)`, `bool IsTrackMuted(i)` | |
| 12 | `MidiNote(channel, note, velocity)` | live playing. Velocity 0 = off |
| 13 | `Event(data)` | answer to `ScheduleEvent` |
| 14 | `text DescribeValue(parameter, value)` | text for a value, null = show the number. The pointer is only good until the next call |
| 15 | `GetEnvelopeInfos()` | list of envelope names |
| 16, 17, 18 | `PlayWave`, `StopWave`, `GetWaveEnvPlayPos` | preview in the wave editor |

After the virtual table pointer come five pointers:

| Field | Written by | Meaning |
|---|---|---|
| GlobalVals | machine, in its constructor | packed global values in parameter order, 1 or 2 bytes each, no gaps |
| TrackVals | machine | the same for track 0, then track 1, and so on |
| AttrVals | machine | list of 32-bit attribute values |
| pMasterInfo | **host**, right after `CreateMachine` | tempo, see below |
| pCB | **host**, right after `CreateMachine` | the callback object |

`CMasterInfo`: BeatsPerMin (16 to 500), TicksPerBeat (1 to 32), SamplesPerSec, SamplesPerTick = `int(60 * rate / (bpm * tpb))`,
PosInTick, TicksPerSec (float). The new version adds GrooveSize, PosInGroove and a pointer to groove lengths.

`Init` and `Save` get an object with a single virtual function: `Read(buffer, count)` or `Write(buffer, count)`.

Newer machines give the host a second object through the callback `SetMachineInterfaceEx`. The slots that matter:

| Slot | Function |
|---|---|
| 0 | `text DescribeParam(parameter)` |
| 1, 2 | `SetInstrument(name)`, `GetSubMenu(index, output)` |
| 3, 4, 5 | `AddInput(machine, stereo)`, `DeleteInput(machine)`, `RenameInput(old, new)` |
| 6 | `Input(samples, count, amp)`: one call per cable, before `Work` |
| 7 | `MidiControlChange(controller, channel, value)` |
| 8, 9 | `SetInputChannels(machine, stereo)`, `bool HandleInput(index, amp, pan)` |
| 10 to 27 | pattern editor machines: create, copy, delete and rename patterns, own windows. Ignore |
| 28 | `int GetLatency()` |
| 29 to 37 | more for editors. Ignore |
| 38, 39 | `MultiWork(inputs, outputs, count)`, `text GetChannelName(is input, index)` |

### 1.4 The rules of sound

| Rule | |
|---|---|
| Scale | float samples, full scale is ±32768, not ±1 |
| Length | at most 256 samples per `Work`, and never across a tick |
| Channels | stereo is interleaved: left, right, left, right |
| Which call | flag 0 set, or `SetnumOutputChannels(…, 2)` was called: `WorkMonoToStereo(mono in, stereo out, frames, mode)`. Flag 13 (stereo in and out): `Work(stereo buffer, …)` with **frames times 2** as the count [R1]. Flag 14: `MultiWork`. Otherwise `Work(mono buffer, frames, mode)`. Whether the limit of 256 then counts frames or numbers is **unconfirmed**: stay at 128 frames to be safe |
| Buffer | `Work` reads its input from the buffer and writes its output over it. When it returns false, treat the output as silence |
| Mode | 0 no in or out, 1 read (there is input), 2 write (output wanted), 3 both. Generators get 2 |
| Order in a tick | write new values into GlobalVals and TrackVals, NoValue everywhere else; set PosInTick to 0; `Tick`; then `Work` in pieces, moving PosInTick on after each |
| Same thread | `Tick` and `Work` on one thread. Everything else must be locked against them |
| Cable gain | 0 to 0xFFFE, 0x4000 = unchanged |
| Cable pan | 0 left, 0x4000 middle, 0x8000 right |

Sources: [B4], [B5], [R1].

### 1.5 What the machine asks the host

The callback object `pCB` in slot order. The first slot is `GetWave`; a common copy of the header adds a destructor in front
of it, which is wrong for real machines [B4][B1]. "Need": 1 = sound depends on it, 2 = nice, 3 = answer null, zero or nothing.

| Slot | Function | Need |
|---|---|---|
| 0 | `GetWave(i)` → {Flags, float Volume}, i from 1 | 1 |
| 1 | `GetWaveLevel(i, level)` → a level, see below | 1 |
| 2 | `MessageBox(text)`: log it, never open a window | 2 |
| 3, 4 | `Lock()`, `Unlock()`: against the audio thread | 1 |
| 5, 6 | `GetWritePos()`, `GetPlayPos()`: frames since start | 2 |
| 7, 8 | `GetAuxBuffer()`, `ClearAuxBuffer()`: one shared stereo buffer of 256 frames. Mostly for the old auxiliary bus machines | 2 |
| 9, 10 | `GetFreeWave()`, `AllocateWave(i, size, name)`: machines that record | 2 |
| 11 | `ScheduleEvent(time, data)` → later `Event(data)` | 2 |
| 12 | `MidiOut(device, data)` | 2 |
| 13 | `GetOscillatorTable(waveform)` | 1 |
| 14, 15 | `GetEnvSize(wave, envelope)`, `GetEnvPoint(wave, envelope, i, &x, &y, &flags)` | 1 for samplers |
| 16 | `GetNearestWaveLevel(i, note)`: the level whose root note fits best. Has three hidden uses, see below | 1 |
| 17 | `SetNumberOfTracks(n)` | 2 |
| 18 to 24 | create, get, rename, delete patterns; read and write a cell | 3 |
| 25 to 28 | create, delete, read, write sequences | 3 |
| 29 | `SetMachineInterfaceEx(object)`: keep the pointer | 1 |
| 30 | an old `ControlChange` | 3 |
| 31, 32, 33 | `ADGetnumChannels`, `ADWrite`, `ADRead`: the sound card | 3 |
| 34 | `GetThisMachine()`: any stable non-null number | 1 |
| 35 | `ControlChange(machine, group, track, parameter, value)`: control machines | 2 |
| 36, 37 | `GetPlayingSequence`, `GetPlayingRow` | 3 |
| 38 | `GetStateFlags()`: 1 playing, 2 recording | 1 |
| 39 | `SetnumOutputChannels(machine, n)`: keep it, it tells mono or stereo | 1 |
| 40 | `SetEventHandler(...)`: double click on the machine | 3 |
| 41, 42 | `GetWaveName(i)`, `SetInternalWaveName(...)` | 2 |
| 43 to 46 | `GetMachineNames(output)`, `GetMachine(name)`, `GetMachineInfo(machine)`, `GetMachineName(machine)` | 2 |
| 47 | `bool GetInput(index, samples, count, stereo, extra buffer)` | 2 |
| 48 and on | about 90 more since version 16, starting with `GetHostVersion()`: song position, tempo, settings, other machines, connections | 3 |

- `GetNearestWaveLevel(-2, -2)` not null says "this host has the slots from 48 on". Answer null and most machines stay with the
  classic list. That is the easiest start. Newer machines may then refuse to run.
- `GetNearestWaveLevel(-3, -3)` is how ReBuzz says it is ReBuzz. Answer null.
- `GetNearestWaveLevel(-1, -1)` must return a helper object for machines written with the "MDK" kit. In it, slot 6 is `Work`,
  7 `WorkMonoToStereo`, 8 the set-up; they call back into the machine's own slots 22 (`Work`) and 23 (`MDKInit`). Written out in
  `mdkimp.cpp` [R1] and `BuzzMDKHelper.cpp` [B1]. Without it these machines crash or stay silent.

Wave table:

| Thing | Content |
|---|---|
| Level | numSamples, pointer to 16-bit samples, RootNote (Buzz note), SamplesPerSec, LoopStart, LoopEnd |
| Wave flags | 1 loop, 4 not 16 bit, 8 stereo, 16 forth-and-back loop |
| Not 16 bit | the first 8 bytes of the data say the format (1 = 32-bit float, 2 = 32-bit integer, 3 = 24 bit), then the samples. All lengths and loop points still count in 16-bit units. Give classic machines plain 16-bit |
| Oscillator table | six shapes: 0 sine, 1 saw, 2 square, 3 triangle, 4 noise, 5 saw like a TB-303. One period, 16 bit, eleven sizes behind each other: 2048, 1024 … 2 samples. We must make these ourselves; the exact shapes of the original are **unconfirmed** |

The samples must lie in the helper's own memory: map them there once per change, not per block.

### 1.6 Who has run machines outside Buzz

| Project | What it does | State | Licence |
|---|---|---|---|
| [BuzzBridge](https://github.com/aleph-void/JeskolaBuzzVST) (`JeskolaBuzzVST`) [B1] | a Windows VST3 plugin that loads one machine. 32-bit; for 64-bit hosts with its own helper. **Has a Linux way**: built with `llvm-mingw`, run through Wine and yabridge | alive, last change 25 December 2026 | MIT; contains the Buzz header with its own terms |
| [ReBuzz](https://github.com/wasteddesign/ReBuzz) [R1] | a rewrite of Buzz in C#, Windows only. Runs machines in separate 32- and 64-bit engine programs over shared memory | very alive, last change 23 December 2026 | MIT; contains the Buzz header, and `dsplib` as binary |
| [Buzztrax](https://github.com/Buzztrax/buzztrax) with [`bml`](https://github.com/Buzztrax/bml) [B3] | a Linux tracker. Loads the 32-bit DLLs without Wine, with an old piece of Wine's loader and copies of `MFC42`. On 64-bit Linux it talks to a 32-bit helper over a socket; its to-do list calls that unfinished | `bml` 2015, Buzztrax March 2024, last release 2016 | LGPL |
| [Buzztrax/buzzmachines](https://github.com/Buzztrax/buzzmachines) [B6] | about 60 machines as source code that builds on Linux | 2022 | **each author his own**; see 1.9 |
| [Buzz Revival Suite](https://github.com/Gimmeapill/buzz-revival-suite) [B7] | ten classic machines rewritten as CLAP plugins: FSM KickXP and a simpler KickaPoo, Infector, PhatMan, PanzerDelay, Geonik PrimiFun, Oomek Aggressor, Bigyo WoodOne, PizzaBuffer, rIDMa | December 2026 | none stated, so no right to ship them. The user can build them, and Hum should host them **today**, being CLAP |
| BuzzLoader (SourceForge) | runs a DLL from the command line | old | GPL 2 |
| libzzub, Aldrin, Neil | free programs like Buzz that ran ported machines | not found alive | **unconfirmed** |

What BuzzBridge measured, with each machine loaded in a program of its own (503 machines under Wine, 492 on Windows) [B1]:

| | sounds | zero output | never said "I have sound" | has no output | fails to load, crashes, hangs |
|---|---|---|---|---|---|
| Linux with Wine | 404 | 26 | 44 | 21 | 8 |
| Windows | 409 | 25 | 40 | 17 | 1 |

(The table counts machines that made any sound at all, not machines that sound right. Samplers such as Matilde Tracker are in the
"never" column because no wave was loaded.)

**The free way.** Once Hum hosts VST3: Wine + [yabridge](https://github.com/robbert-vdh/yabridge) + BuzzBridge gives Buzz machines
with notes, parameters and state, without a line of Buzz code in Hum. Its limits, from its own readme:

- It is a 32-bit plugin, so yabridge needs a Wine that can still start 32-bit Linux-side programs and a 32-bit prefix (the folder in
  which Wine keeps its Windows). New Wine packages often cannot; the project works around it by calling an older loader by its path.
- yabridge's last release, 5.1.1, does not work with Wine 9.22 and Wine 10; its readme asks for Wine 9.21 or a development build. Whether a development
  build works with Wine 11 is **unconfirmed**.
- One plugin holds one machine. Hum's cables, wave table and pattern columns do not reach into it: samplers cannot see Hum's samples.
- Parameters are shown as VST3 values from 0 to 1.

### 1.7 Our own helper: how to build it

Do this only if 1.6 shows that machines matter enough.

```
Hum (64-bit Linux)                     buzz-helper32.exe / buzz-helper64.exe (under Wine)
  Device "Buzz machine"  -- pipe  -->    reads a command, runs it, answers
                         <- pipe  --
                         == shared file ==  sound, parameters, tempo, samples
```

| Decision | Choice | Why |
|---|---|---|
| Kind of program | a plain Windows `.exe`, no Wine libraries inside | works with Wine's new mode, in which 32-bit Windows programs run without 32-bit Linux libraries. That mode is complete since Wine 11.0 (January 2026) [W1] |
| Language | C++ with `llvm-mingw` (as BuzzBridge), or C with tables of function pointers marked `__thiscall`; Rust with `extern "thiscall"` should also do (**unconfirmed** that the target is comfortable) | |
| Virtual tables | write them out by hand | `mingw`'s C++ gives a destructor **two** slots, Microsoft's **one**. Everything after shifts by one, and machines load but stay silent [B1] |
| Commands | the helper's standard input and output, which Wine passes on to Linux pipes | no named Windows objects are needed. Speed is **unconfirmed**: measure first |
| Sound | a file in `/dev/shm`, opened by the helper as `Z:\dev\shm\...` and mapped | that both sides see the same memory is expected, **unconfirmed** |
| How many machines per helper | one by default; let the user group trusted ones | a crash takes down only its group; a group costs one switch per block instead of one per machine |
| Waiting | the audio thread waits for the answer with a time limit, then writes silence and marks the machine as failed | a hung machine must never stop Hum |

Commands that are enough for sound: load, create with data blob, set tracks, set attributes, set wave (path of a shared
file per level), tick with values, work, stop, note, describe value, save, delete. BuzzBridge has 17 of this kind [B1]; ReBuzz has a
fuller list with four channels (sound, window, MIDI, host) so that a call from the machine back to the host cannot block
sound [R1]. In a call from the machine during `Work`, answer from data already in the shared file; never ask Hum.

Batch work: send `Tick` and up to four `Work` pieces in one message. A block of 1024 frames then costs one round trip, not four.

Known traps, each met by somebody [B1][B3]:

- Some machines read memory they never set. Give them zeroed memory, or keep a list of names with patches.
- Some crash in their destructor. End the whole helper instead of deleting the machine.
- Some store attribute values inside themselves and ignore a replaced `AttrVals` pointer. Write the values where the pointer
  already points if that is inside the object.
- Some open a message box while loading. Replace that function before loading.
- Some hang in `Init`. Give it three seconds.
- Set the processor to "flush denormals to zero" before `Work` (tiny numbers that make old filters a hundred times slower).

### 1.8 Honest estimate, and what stays broken

| Step | Days |
|---|---|
| Try the free way with yabridge and BuzzBridge, once VST3 works | 0.5 to 1 |
| Helper for generators and effects: parameters, tempo, state, crash handling | 5 to 7 |
| Wave table, envelopes, oscillator tables, machines that mix their inputs, MDK | 3 to 5 |
| Native Hum placeholder ↔ running machine, folder scan, list of known problems | 2 to 3 |
| Machine windows and dialogs | 4 to 8, open-ended |
| 64-bit machines (same code, other build, other pointer sizes) | 1 to 2 |

So **10 to 15 days to sound**, with windows more like three to four weeks. Risk is high: every machine has its own habits.

| Stays broken or poor | Why |
|---|---|
| machines that need other machines, patterns or the sequencer (control machines, peers, "loop jump") | they reach deep into Buzz itself |
| auxiliary bus machines | a private agreement between machines in one process |
| pattern editor machines, own drawing | they are parts of Buzz's window |
| managed (.NET) machines | another interface; would need ReBuzz itself |
| machines that load VST plugins, use DirectX or the sound card | a stack on top of a stack |
| about one in thirteen of the rest | silent, crashing or hanging in BuzzBridge's test under Wine (34 of 438); nearly as many are silent on Windows |
| installing | the user must install Wine and bring the machine files |

### 1.9 The third way: machines from source

Around 60 machines exist as source. Rewriting or building one as a Hum module gives the exact sound with no Wine. Licences as stated
in the files [B6]; check each file again before use:

| Machines | Licence found |
|---|---|
| FSM (Kick, KickXP, Infector, PhatMan, WahMan, PanzerDelay …), Ensonic-type filters | LGPL 2.1 |
| Geonik's machines | GPL, by a statement of the author |
| FireSledge Pampurfe, Elak's, Oomek's | GPL or LGPL heads in the files |
| Matilde Tracker, Makk M4, Ninja delay and others | none clear: do not copy, ask or rewrite by ear |

LGPL and GPL code must not be mixed into Hum without deciding Hum's own licence first. Building it as a **separate CLAP file** avoids
that question for Hum itself. Effort: a day or two for a common frame, then about half a day per machine.

---

## 2 The Buzz song file (`.bmx` and `.bmw`)

Sources for this whole part: the author's own `bmformat.txt` [F1], a copy with notes by HotKey in Buzztrax [F2], and the working reader
in ReBuzz, `BMXFile.cs`, `WaveUnpack.cs` and `PatternEditorUtils.cs` [R1]. Where they differ, ReBuzz was believed because it opens real songs.

`.bmw` is the same file without the sample data.

### 2.1 Basics

- All numbers little-endian. `text` = bytes up to a zero, character set Windows-1252. `u16` = unsigned 16 bit, `i32` = signed 32 bit, `f32` = float.
- File start: the four bytes `Buzz`, u32 number of sections, then per section: four letters, u32 offset from the start of the file, u32 size.
  Old Buzz always writes room for 31 entries, empty ones zero. Always go by the offsets.
- Unknown sections: keep their name, warn once, go on.

| Section | What | Needed? |
|---|---|---|
| `BVER` | version text | show it |
| `PARA` | parameter lists of all machines | yes, **read first** |
| `MACH` | machines | yes |
| `CONN` | cables | yes |
| `PATT` | patterns | yes |
| `SEQU` | sequence | yes |
| `WAVT` | wave table: names, loops, levels | yes |
| `CWAV` or `WAVE` | the sample data. Look for `CWAV` first | yes in `.bmx` |
| `BLAH` | u32 length, then song text | yes |
| `MIDI` | controller assignments | later |
| `PDLG` | window places | no |
| `CONX` | channels of cables between machines with several inputs or outputs | later |
| `Cuzz` | the same for lists of channels (ReBuzz only) | later |
| `MACX` | mute, bypass and other settings of machines | nice |
| `PATX` | which editor owns which pattern | **yes for newer songs**, see 2.4 |
| `PAT2` | pattern columns, written by newer programs | fallback |
| `SEQX` | sequences switched off | nice |
| `MGRP`, `GSBR` | machine groups, ReBuzz settings | no |
| `BGUI`, `CON2` | sub-sections with names; unknown | no |

### 2.2 Structure sections

**`PARA`**: u32 machine count, then per machine:

| Field | |
|---|---|
| text name, text DLL name | |
| u32 global parameters, u32 track parameters | |
| per parameter: u8 type, text name, i32 min, max, no value, flags, default | types and flags as in 1.2. Globals first |

**`MACH`**: u16 machine count, then per machine:

| Field | |
|---|---|
| text name | first byte 0x01 = hidden machine (a pattern editor). Not to be shown |
| u8 type | 0 master, 1 generator, 2 effect. The first machine is the master |
| text DLL name | **only if type is not 0** |
| f32 x, f32 y | place in the window, −1 to 1, y grows downwards (**unconfirmed**) |
| u32 size, bytes | the data blob the machine saved |
| u16 attribute count | read as signed: 0xFFFF means none |
| per attribute: text name, u32 value | |
| global values | per parameter of `PARA`: 1 byte, or 2 for a word |
| u16 track count | |
| values of each track | the same |

- The master has two word globals and one byte: volume (0 = full, 0x4000 = −80 dB), tempo in beats per minute, ticks per beat. No track parameters.
- The sizes of the values come **only** from `PARA`. Songs from before Buzz 1.2 have no `PARA`: then the reader must know each machine's
  parameters or stop. Tell the user "too old, please save it again in Buzz". A small built-in table can come later.

**`CONN`**: u16 count, each: u16 from, u16 to, u16 gain, u16 pan (indices into `MACH`, scales as in 1.4).

**`PATT`**: for each machine in the order of `MACH`:

| Field | |
|---|---|
| u16 pattern count, u16 track count | |
| per pattern: text name, u16 rows | one row is one tick |
| for each cable **into** this machine (not from hidden ones): u16 source machine, then per row u16 gain, u16 pan | 0xFFFF = empty cell |
| then per row: all global values | empty cell = NoValue of the parameter |
| then per track, per row: all track values | |

**`SEQU`**: u32 song end, u32 loop start, u32 loop end (in ticks), u16 sequence count, then per sequence:

| Field | |
|---|---|
| u16 machine, u32 event count | one machine may have several sequences |
| only if there are events: u8 bytes per position, u8 bytes per event | 1, 2 or 4 |
| events: position, value | 0 mute, 1 break, 2 thru, 3 off, from 0x10 on: pattern number + 0x10 |

The old text also mentions the top bit of a value as a loop mark. ReBuzz does not use it: **unconfirmed**, ignore it.

### 2.3 Samples

**`WAVT`**: u16 wave count, then per wave:

| Field | |
|---|---|
| u16 index | from 0 to 199. Patterns count from 1: index 0 is wave 01 |
| text file name, text name, f32 volume | |
| u8 flags | bit 0 loop, 1 do not save, 2 not 16 bit, 3 stereo, 4 forth-and-back loop, 7 envelopes follow |
| if bit 7: u16 envelope count; each: u16 attack, decay, sustain, release, u8 subdivide, u8 flags, u16 point count (top bit = switched off, mask it), points of u16 x, u16 y, u8 flags (1 = sustain) | |
| u8 level count; each: u32 samples, u32 loop start, u32 loop end, u32 sample rate, u8 root note | counted in frames of 16-bit samples, see "not 16 bit" in 1.5 |

A level becomes one layer of a Hum instrument; its root note sets the key.

**`CWAV` / `WAVE`**: u16 wave count, then per wave: u16 index (as in `WAVT`), u8 format.

| Format | Data |
|---|---|
| 0 | u32 total bytes, then all levels in order, raw: `samples * 2 * channels` bytes, stereo interleaved |
| 1 | all levels in order, compressed, one stream of bits per wave. After the last level go to the next whole byte |

**Unpacking a compressed level.** Bits are taken from the lowest bit of each byte upwards. "Count zeros" = read bits until a 1, the answer is
how many 0 came before.

1. Count zeros: must be 0, otherwise the data is broken.
2. 4 bits: `b`. Block size is `1 << b`.
3. 4 bits: `shift` of the result.
4. Stereo only, 1 bit: `sum`. If set, the second channel was stored minus the first.
5. For each block (the last is shorter: `samples mod block size`, if that is not 0): one part for mono; for stereo first channel 1, then channel 2.
   1. 2 bits `method`, 4 bits `n`.
   2. For each sample: `low` = `n` bits, `z` = count zeros, `u = (z << n) | low`. Then `v = u / 2` if u is even, else `v = -((u + 1) / 2)`.
   3. Update by the method. All numbers wrap at 16 bits:

| Method | In this order |
|---|---|
| 0 | `s2 = v - result - s1`; `s1 = v - result`; `result = v` |
| 1 | `s2 = v - s1`; `s1 = v`; `result += v` |
| 2 | `s2 = v`; `s1 += v`; `result += s1` |
| 3 | `s2 += v`; `s1 += s2`; `result += s1` |

`result`, `s1`, `s2` start at 0 for each level and channel, and go on from block to block. The sample is `result << shift`; for channel 2 with
`sum` set it is `(channel 2 + channel 1) << shift`, with both results before shifting.

Traps:

- ReBuzz picks the short last block only after the first block. If the whole level fits into one short block this reads too much. Decide **before** each block.
- Do the halving in 32 bits, then cut to 16.
- Broken files can count zeros for ever: stop at the end of the data.
- Write this decoder with a small encoder in the tests. We have no public song to test with: **the exact decoder has not been run**.

### 2.4 Notes of newer songs

In songs from later versions of Buzz the notes are mostly not in `PATT`. They are in the data blob of a hidden editor machine, and `PATT` holds only names and lengths.

`PATX`: u8 version (1), then per machine: u16 pattern count, per pattern u16 index of the editor machine, 0xFFFF = built-in editor (then `PATT` is right).
No `PATX` section: `PATT` is right for all.

Editors named "Jeskola Pattern XP", "Jeskola Pattern XP mod", "Modern Pattern Editor" and "Modern Pianoroll" share two layouts. First byte of the blob:

| | First byte 1, 2, 3 (Pattern XP) | First byte 255 (Modern) |
|---|---|---|
| Head | i32 pattern count | u8 version (1), i32 size, i32 pattern count |
| Pattern | text name; i32 rows per beat (from version 2, before it is 4); i32 column count | text name; i32 beats; i32 rows per beat; i32 column count |
| Column | text machine name, i32 parameter, i32 track, u8 shown as graph (from version 3) | the same, always with the last byte |
| Events | i32 count, each i32 row, i32 value | i32 count, each i32 time, i32 value |
| Then | nothing | per beat: i32 rows in this beat |
| Time | `ticks = row * 4 / rows per beat` | 240 per tick |

- Parameter: 0 and up counts the globals first, then the track parameters. Negative numbers are the editor's own columns:

| Number | Column | Number | Column |
|---|---|---|---|
| −128 | MIDI note | −10, −11, −12 | global trigger, effect, effect data |
| −129 | velocity | −110, −111, −112 | track trigger, effect, effect data |
| −130, −131 | note delay, note cut | −132, −133 | pitch wheel, controller |

- **A column names its machine.** One Buzz pattern can thus drive several machines, which is what Hum's pattern editor does too: import columns as they are.
- `Pattern XP` writes a time in rows of its own grid, which can be finer than a tick. Hum should take the pattern's rows per beat, not the song's ticks per beat.

`PAT2` (fallback): u8 version (2), per machine: u16 patterns, each: text name, i32 columns, each: u16 machine, i32 group, i32 index, i32 track,
i32 events of i32 time, value, length (240 per tick), i32 pairs of texts (settings).

### 2.5 What the importer should do

| Buzz | Hum |
|---|---|
| machine we cannot run | placeholder: name, DLL name, type, place, attributes, data blob, full parameter list with values. Generators silent, effects pass sound through (choice of the user) |
| sampler we know | Hum's sampler, notes mapped by the table below |
| machine for which there is a CLAP or own module | offer it in a list "replace with". Match parameters by **name**, not by number |
| gain | `gain / 0x4000` |
| master volume | `-80 * v / 0x4000` dB |
| ticks per beat | rows per beat of the song |
| pattern cells of a placeholder | keep them as they are, show them with name and range from `PARA` |
| sequence 0, 1, 2, 3 | mute, break, thru, off |
| saving | the placeholder writes everything back into Hum's own file. Writing `.bmx` is not planned |

Common samplers. Track parameters in order; **unconfirmed** for versions other than those the sources describe, so trust `PARA`'s names:

| Machine | Track parameters | Globals |
|---|---|---|
| Matilde Tracker [B6] | note, wave, volume (`(v / 128)` squared, so 0x80 = full), effect 1, argument 1, effect 2, argument 2 | volume decay, percussive offset, quantise, tuning |
| Jeskola Tracker [F2] | note, wave, volume, effect, argument | subdivision |

Safety: songs come from strangers. Check every count and size against the file before reserving memory; limit machines to 65535, waves to 200, tracks to
256. Fuzz the reader (feed it random files). Never load a DLL named in a song.

**Effort**: 3 to 4 days with samples, placeholders and tests; 1 to 2 more for editor data and mapping to the sampler. Needs one real song from the
owner to check, **asked for, not searched for**.

---

## 3 VST3

### 3.1 May we?

| Question | Answer [V1] |
|---|---|
| Licence | since version 3.8.0 (October 2025) the kit is MIT only. The old choice between GPL 3 and a signed agreement is gone |
| Re-declare the interfaces in Rust? | yes. Keep Steinberg's copyright line and the MIT text with the program |
| Fee, signature | none |
| Name and logo | optional; if used, Steinberg's guidelines apply. Write "hosts VST3 plugins", no logo |
| Does it cover VST2 | no, said explicitly |

### 3.2 Rust crates

State on 27 December 2026, from crates.io and the repositories [V2].

| Crate | Version | Licence | What | Verdict |
|---|---|---|---|---|
| `vst3` ([coupler-rs/vst3-rs](https://github.com/coupler-rs/vst3-rs)) | 0.3.0, Dec 2025, repository March 2026 | MIT or Apache 2 | ready-made raw declarations of all interfaces; can also implement interfaces in Rust | **use this** and write the host ourselves |
| `vst3-host` ([HelgeSverre/rust-vst3-host](https://github.com/HelgeSverre/rust-vst3-host)) | 0.12.0, Dec 2026 | MIT | a full host on top of `vst3`: Linux run loop, X11 windows, separate process, exact parameters | young and brings its own sound output. **Read it** while writing ours |
| `truce-rack-vst3` | 1.1.5, June 2026 | MIT or Apache 2 | host crate; no Linux run loop found | no |
| `rack` | 0.4.8 | MIT or Apache 2 | Linux untested by its own words | no |
| `vst3-sys` (RustAudio) | not on crates.io, last change June 2023 | **GPL 3** | older declarations | avoid |
| `plugin_host` | 0.1.0 | not looked up | empty shell | no |
| `aloe-vst-host` | not on crates.io | GPL 3 | unfinished | no |

### 3.3 Finding and opening

| | |
|---|---|
| Shape | a folder `Name.vst3/Contents/x86_64-linux/Name.so`; optional `Contents/Resources/moduleinfo.json` |
| Folders, in this order | `~/.vst3`, `/usr/lib64/vst3`, `/usr/lib/vst3`, `/usr/local/lib64/vst3`, `/usr/local/lib/vst3`, and `vst3` beside the program. With sub-folders |
| Open | load the `.so`; call `ModuleEntry(handle)`, with the handle that `dlopen` returned; then `GetPluginFactory()` |
| Close | release the factory; `ModuleExit()`; unload. Many crash here: keep modules loaded until Hum ends |
| What is in it | factory: number of classes; per class a 16-byte id, category, name, sub-categories, vendor, version |
| Take | only category `Audio Module Class`. Sub-category starts with `Instrument` → instrument, `Fx` → effect |
| Factory 3 | if the factory offers `IPluginFactory3`, call `setHostContext` before creating anything |
| Id to save | the 16 bytes as 32 hex digits. On Linux the bytes stand in reading order, on Windows the first eight are shuffled: this matters only for reading presets |

Sources: [V3], [V4], header `funknown.h` [V5].

### 3.4 What the host offers

| Interface | Must? | Functions | Notes |
|---|---|---|---|
| `IHostApplication` | yes | getName, createInstance | createInstance must make `IMessage` and `IAttributeList` |
| `IComponentHandler` | yes | beginEdit, performEdit, endEdit, restartComponent | the editor tells us what the user moves |
| `IParameterChanges`, `IParamValueQueue` | yes | in and out | one queue per changed parameter |
| `IEventList` | yes | getEventCount, getEvent, addEvent | notes |
| `IBStream` | yes | read, write, seek, tell | state. Over a byte vector |
| `IPlugFrame` | for editors | resizeView | |
| `IRunLoop` | **for editors on Linux** | register and unregister event handlers (file descriptors) and timers | without it the common toolkit VSTGUI shows a dead window [V2] |
| `IConnectionPoint` | yes | a go-between | passes messages from component to controller, on the main thread |
| `IComponentHandler2`, `IUnitHandler`, `IPlugInterfaceSupport`, `IContextMenu` | no | | later |

Rules for these objects: they are counted references. Answer `queryInterface` for the asked id and for `FUnknown`, say `kNoInterface` otherwise. Return
`kResultOk` = 0 on Linux.

### 3.5 Starting one, in order

`[M]` = main thread, `[A]` = audio thread. Sources: [V4], [V6].

| Step | |
|---|---|
| 1 [M] | factory → create the component (`IComponent`) |
| 2 [M] | component → `initialize(host)` |
| 3 [M] | controller: first ask the component itself for `IEditController`. If it has none: `getControllerClassId`, create that class, `initialize(host)` |
| 4 [M] | controller → `setComponentHandler` |
| 5 [M] | if both have `IConnectionPoint` and are two objects: connect them both ways |
| 6 [M] | component → `getState`, controller → `setComponentState` with the same bytes from the start |
| 7 [M] | read buses: count per kind (audio, event) and direction, then info of each |
| 8 [M] | `setBusArrangements` with the wanted speakers. It may refuse: then read `getBusArrangement` and take what is there |
| 9 [M] | `canProcessSampleSize(32 bit)`, then `setupProcessing` {realtime or offline, 32 bit, largest block, sample rate} |
| 10 [M] | `activateBus(…, true)` for every bus in use. **All start switched off**, the event bus too |
| 11 [M] | `setActive(true)`; now `getLatencySamples`, `getTailSamples` |
| 12 [M or A] | `setProcessing(true)` |
| 13 [A] | `process`, again and again |
| End | `setProcessing(false)`, `setActive(false)`, take the editor away, disconnect, `terminate` both (once if they are one object), release |

### 3.6 `process`

| Field | Rule |
|---|---|
| numSamples | up to the largest block. 0 with 0 buses = only pass on parameters |
| inputs, outputs | one entry for **every** bus, also for those switched off, with the right channel count. Buffers for each channel, 32-bit float, ±1 |
| silenceFlags | one bit per channel. Set ours for silent inputs; clear outputs before the call |
| inputParameterChanges | values 0 to 1 (`f64`). Points in a queue are joined by **straight lines**. A jump needs two points: old value at the frame before, new value at the frame |
| inputEvents | noteOn {channel, pitch, tuning in cents, velocity, length, note id}, noteOff, poly pressure, note expression, data (long MIDI) |
| processContext | position in frames, in quarter notes, tempo, bar start, time signature, loop. Set a flag bit for each valid field: 1<<1 playing, 1<<2 loop on, 1<<3 recording, 1<<9 position in quarter notes, 1<<10 tempo, 1<<11 bar start, 1<<12 loop points, 1<<13 time signature, 1<<17 running time |
| outputs | read outputParameterChanges and outputEvents after the call |

**MIDI controllers do not exist in VST3.** Pitch bend, pressure and controllers reach a plugin only as parameters. On the main thread ask the controller for
`IMidiMapping`: for each channel and controller number (128 = channel pressure, 129 = pitch bend) it may name a parameter. Keep that table; in the audio
thread turn Hum's `Midi` event into a parameter point. Ask again on restart flag 32.

**Two copies of each value.** The processor and the controller know nothing of each other:

| Change comes from | Host must |
|---|---|
| the editor (`performEdit`) | put it into the next block's input queue |
| Hum's pattern or knob | put it into the queue **and**, on the main thread, call `setParamNormalized` on the controller so that the editor moves |
| the processor (output queue) | call `setParamNormalized` on the main thread |

### 3.7 Parameters

| VST3 | In Hum |
|---|---|
| id, u32 | the same id. May be large; is not an index |
| value 0 to 1 | offer 0 to 1, or plain values through `normalizedParamToPlain`. **Save the 0 to 1 value** |
| stepCount 0 | continuous |
| stepCount n | n + 1 values: `step = min(n, floor(value * (n + 1)))`, `value = step / n` |
| flags: 1 automatable, 2 read only, 8 list, 16 hidden, 1<<15 program change, 1<<16 bypass | `ParamFlags` |
| text | `getParamStringByValue`, `getParamValueByString`, UTF-16, 128 units, main thread only |
| unitId | the group, a tree from `IUnitInfo`: `ParamInfo::module` |

### 3.8 State

Two streams. Save `component.getState` **and** `controller.getState`. To load: `component.setState(a)`, then `controller.setComponentState(a)`, then
`controller.setState(b)` [V7]. Never in the middle of `process`. A controller without state returns "not implemented": store an empty stream.

### 3.9 Editor in an X11 window

1. `createView("editor")`; null = no editor, show Hum's own list of parameters.
2. `isPlatformTypeSupported("X11EmbedWindowID")`.
3. `setFrame(our frame)` **before** `attached`.
4. `getSize`, make a child window of that size in real pixels.
5. If the view has `IPlugViewContentScaleSupport`: `setContentScaleFactor`.
6. `attached(window id, "X11EmbedWindowID")`.
7. Serve the run loop from the main thread: file descriptors ready → `onFDIsSet(fd)`, timers → `onTimer()`.
8. Plugin wants a new size: it calls `resizeView`; the host resizes its window and calls `onSize` **inside the same call**.
9. User resizes: only if `canResize`; ask `checkSizeConstraint`, then `onSize`.
10. Close: `removed()`, `setFrame(null)`, release, then forget all timers and descriptors the plugin left behind.

`IRunLoop` must be found both by asking our `IPlugFrame` and by asking the host object from `initialize`. Version 3.8 adds Wayland (`WaylandSurfaceID`): not needed,
X11 windows also work in Wayland sessions. Source: `iplugview.h` [V5], [V2].

### 3.10 `restartComponent`

| Flag | Do |
|---|---|
| 1 reload, 2 buses changed, 8 latency changed | take the processor back from the audio thread; `setActive(false)`; read again; `setActive(true)`; hand it back. This is `Notice::RestartWanted` |
| 4 values changed | read all values from the controller |
| 16 names, steps or defaults changed | read the parameter list again |
| 32 | ask for the MIDI table again |
| 64, 128, 256, 512, 1024, 2048 | note expression, bus names, prefetch, routing, key switches, changed ids: note them, act later |

It may be called from the wrong thread. Only set a flag and wake the main thread.

### 3.11 Traps

- Buses not switched on: silence without an error.
- Passing only the buses in use: crash.
- Latency asked before `setActive`: wrong number.
- A plugin without a controller is allowed.
- Effects that only know stereo refuse mono: give them stereo and copy.
- Controller calls from the audio thread: crash, sometimes only once a day.
- The plugin calls us while we call it (resize, edit). Hold no lock and no `RefCell` borrow during a call into a plugin.
- Scanning runs foreign code: always in a child process, as `ChildScan` does.

**Effort**: 3 days to first sound (open, buses, process, notes, parameters), 2 for state, restart, MIDI table and exact changes, 2 to 3 for editors, 1 to 2 for
scanning and tests with a small plugin of our own (the `vst3` crate can build one). **8 to 10 days**. Free test plugins that exist for Linux: Surge XT,
Vital, Dexed (**unconfirmed** which of them still offer VST3 rather than CLAP only).

---

## 4 LV2

### 4.1 With or without the C libraries?

| Way | For | Against |
|---|---|---|
| **Rust only**: `oxttl` reads the metadata, 300 lines of own C declarations | no system package, one binary, all errors ours to handle | we write the metadata search ourselves; odd plugins may need a fix |
| `lilv` (the reference C library) at build time, crates `lilv` 0.3.1, `livi` 0.9.0 (MIT, Oct 2026) | proven | needs `lilv`, `serd`, `sord`, `sratom`, `zix` on every machine that builds or runs Hum. `livi` calls itself work in progress and has no windows |
| `lilv` opened at run time if present | no build dependency | two code paths, and nothing works where it is missing |

**Choice: Rust only.** Hum needs a small part of the metadata: which plugins, which file, which ports, which demands. The licences (LV2 and `lilv`: ISC; `oxttl`:
MIT or Apache 2) allow all three ways. `rio_turtle`, the older reader, points to `oxttl` itself. [L1][L2][L3]

### 4.2 Finding

- Folders: `LV2_PATH` (separated by `:`), else `~/.lv2`, `/usr/local/lib/lv2`, `/usr/lib/lv2` [L2]. Some systems also use `/usr/lib64/lv2` and
  `/usr/lib/x86_64-linux-gnu/lv2`: add them (**unconfirmed** which system uses which).
- A plugin set is a folder `Name.lv2`. It holds `manifest.ttl`, other `.ttl` files and `.so` files.
- `.ttl` is Turtle: a text file of statements *subject, property, value*. Names are web addresses, but nothing is ever fetched from the web.

| Step | |
|---|---|
| 1 | read `manifest.ttl` with the folder as base address |
| 2 | each subject with `a lv2:Plugin` is a plugin. Its address is its **id, which never changes** |
| 3 | `lv2:binary` → the `.so`; `rdfs:seeAlso` → more files to read |
| 4 | read those only when details are wanted. Collect all statements of one plugin in one table |

Prefixes: `lv2:` = `http://lv2plug.in/ns/lv2core#`. Extensions are `http://lv2plug.in/ns/ext/NAME#` for `atom`, `midi`, `urid`, `options`, `buf-size`, `worker`,
`state`, `time`, `log`, `presets`, `patch`. Short names used below: `bufsz:` is `buf-size`, `param:` is `parameters`, `rsz:` is `resize-port`, `pprops:` is `port-props`. `ui:` = `http://lv2plug.in/ns/extensions/ui#`; `units:` = `http://lv2plug.in/ns/extensions/units#`.

What to read per plugin: `doap:name`, class (`lv2:InstrumentPlugin` → instrument; the others are effects), `lv2:requiredFeature`, `lv2:optionalFeature`,
`lv2:extensionData`, `lv2:port`.

What to read per port:

| Property | Use |
|---|---|
| `lv2:index`, `lv2:symbol`, `lv2:name` | index to connect, **symbol to save** |
| classes | `lv2:InputPort` or `OutputPort`; and `AudioPort`, `ControlPort`, `CVPort` or `atom:AtomPort` |
| `lv2:default`, `minimum`, `maximum` | range |
| `lv2:portProperty` | `toggled`, `integer`, `enumeration`, `sampleRate` (range times the sample rate), `reportsLatency`, `connectionOptional`, `pprops:logarithmic`, `pprops:notOnGUI` |
| `lv2:scalePoint` {`rdfs:label`, `rdf:value`} | names of values |
| `atom:bufferType atom:Sequence`, `atom:supports midi:MidiEvent` or `time:Position` | event ports |
| `lv2:designation` | `lv2:control` = main event port, `lv2:latency`, `lv2:freeWheeling`, `lv2:enabled` |
| `rsz:minimumSize` (extension `resize-port`) | smallest event buffer |

**Refuse a plugin whose required features we do not have, by its metadata.** Do not find out by starting it.

### 4.3 Running

The `.so` exports `lv2_descriptor(index)`; count up until the address matches, stop at null. (Rarely `lv2_lib_descriptor(folder, features)`.) The structure, in order [L1]:

| Field | Call |
|---|---|
| URI | compare with the plugin's id |
| `instantiate(descriptor, sample rate as f64, folder, features)` | main thread. Folder **with** a `/` at the end. Features: null-ended list of pointers to {address text, data}. Null = failed |
| `connect_port(handle, index, pointer)` | every port, before the first run. May be called again before each run. A control port points to one `f32` |
| `activate(handle)` | may be null. Main thread |
| `run(handle, frames)` | audio thread. Frames may be 0 |
| `deactivate`, `cleanup` | the first may be null |
| `extension_data(address)` | may be null. Gives the worker, state and options interfaces |

- A control value holds for a whole `run`. For Hum's exact changes **split the block** at each change; join changes nearer than 16 frames to keep it cheap.
- `run` also takes in-place buffers unless the plugin requires `lv2:inPlaceBroken`: simply always give separate ones.

Features to offer:

| Feature | Data | Need |
|---|---|---|
| `urid:map`, `urid:unmap` | {handle, function}: turns an address into a number that stays the same while Hum runs. Must work from any thread | nearly all plugins with events |
| `options:options` | list of {context, subject, key, size, type, value pointer}, ended by zeros: `bufsz:maxBlockLength`, `minBlockLength`, `nominalBlockLength`, `sequenceSize` (type `atom:Int`), `param:sampleRate` (`atom:Float`) | many |
| `bufsz:boundedBlockLength` | none | many. `fixedBlockLength` and `powerOf2BlockLength`: not offered, since we split blocks |
| `worker:schedule` | {handle, `schedule_work(handle, size, data)`} | samplers, convolvers |
| `log:log` | {handle, printf, vprintf} | a C function with variable arguments, awkward in Rust: leave out at first, it is optional |
| `state:loadDefaultState`, `makePath`, `mapPath`, `freePath` | | plugins with files |
| `lv2:isLive` | none | when playing live |

**Worker** (slow work away from the audio thread): `schedule_work` in `run` copies the message into a ring. A thread calls the plugin's `work`, one call at a time. Its
answers go into a second ring and are handed over by `work_response` in the audio thread after a later `run`, then `end_run` if there is one. When rendering to a file,
do the work at once.

### 4.4 Events ("atoms")

| Structure | Bytes |
|---|---|
| atom | u32 size (without this head), u32 type (number from the map) |
| sequence | atom head with type `atom:Sequence`, u32 unit (0 = frames), u32 0, then events |
| event | i64 frame, atom head, data; then padding to the next 8 bytes |
| object | atom head with type `atom:Object`, u32 id, u32 class, then properties: u32 key, u32 0, atom, padding to 8 |

- Input port: buffer aligned to 8 bytes; the size of the sequence is 8 plus the events. An empty sequence is still a valid sequence of size 8.
- Output port: before **every** run set type `atom:Chunk` and size = room in the buffer. After it, read the sequence.
- MIDI is an event of type `midi:MidiEvent` with 1 to 3 bytes, or longer for system messages.
- Song position is an object of class `time:Position`: `time:frame` (Long), `time:speed` (Float, 0 or 1), `time:bar` (Long), `time:barBeat` (Float),
  `time:beatUnit` (Int), `time:beatsPerBar` (Float), `time:beatsPerMinute` (Float). Send it at start, stop, jumps and tempo changes, and only to ports that support it.
- Newer plugins have parameters as `patch:writable` properties, set with a `patch:Set` object. Second step.

### 4.5 State

Control values, by port symbol. Plus, if the plugin has `state:interface`: `save(handle, store function, …)` calls back with key, value, size, type, flags. Keep only values
flagged 1 (plain data); write key and type as **address texts**, not numbers, for the numbers change with each start. `restore` asks for keys by number and must not run
together with `run`, unless the plugin offers `state:threadSafeRestore`.

### 4.6 Windows

Take UIs of class `ui:X11UI` only. Gtk and Qt windows would pull whole toolkits into Hum: show our own parameter list instead.

| Step | |
|---|---|
| 1 | the plugin's metadata names the UI (`ui:ui`), its file (`ui:binary`) and wishes |
| 2 | load, `lv2ui_descriptor(index)`: {URI, instantiate, cleanup, port_event, extension_data} |
| 3 | features: `ui:parent` (data = the X11 window number itself), `ui:resize` {handle, function}, `urid:map`, `urid:unmap`, `options:options` with `ui:scaleFactor` and `ui:updateRate`, `ui:portMap`, `ui:touch`, `ui:idleInterface` |
| 4 | instantiate with a write function: protocol 0 = one float for a control port; `atom:eventTransfer` = an event for an event port |
| 5 | send all current values with `port_event`; later only changes, about 30 times a second |
| 6 | call `idle()` at least 30 times a second. Not 0 = the user closed it |

A UI that has `instance-access` or `data-access` among its required features: the window wants the plugin's own memory. Offer both (simple, since we run in one process); they make it impossible
to move that plugin into another process.

### 4.7 Effort

Metadata 1 to 1.5 days, run with audio, controls and MIDI 1.5, worker, state and options 1 to 1.5, windows 1 to 1.5, tests with a small plugin of our own 0.5 to 1:
**5 to 7 days**.

---

## 5 VST2

| Question | Answer |
|---|---|
| State | Steinberg ended the VST2 kit in October 2018 and gives no new licences. Those who signed before may go on [S1] |
| Does the free VST3 licence help | no, it leaves VST2 out by name [V1] |
| Can a host be written without the original headers | yes, technically. LMMS wrote the "VeSTige" header from observation; Ardour, Carla and Qtractor have used it. It is GPL. Xaymar's [`vst2sdk`](https://github.com/Xaymar/vst2sdk) is a newer clean version under BSD, used by others [S2] |
| Is it safe | disputed. In 2018 Steinberg had copies of its header removed from GitHub [S3]. No case against a clean header is known here (**unconfirmed**) |
| Rust | crate `vst` 0.4.0 (MIT): declared dead by its makers. `vst2-sys` 0.2.0: 2021 |
| What would we gain | on Linux little: few plugins exist only as VST2. Windows ones can come in through yabridge, which offers a VST2 as VST2 only, so it does not help here |

**It is a bad idea to put it into Hum.** A small gain, an open legal question and a dead interface. If an old plugin is really missed, use a separate program
outside this project that shows VST2 plugins as CLAP or VST3 (Carla can hold VST2 plugins and is itself available as a plugin, LV2 or VST: **unconfirmed** in its present
state). Not legal advice.

---

## 6 Other formats

| Format | In a line | Verdict |
|---|---|---|
| LADSPA 1.1 [O1] | one C function `ladspa_descriptor(index)`, sound and control ports only, no notes, no windows, no state. Folders from `LADSPA_PATH`, else `/usr/lib/ladspa`, `/usr/local/lib/ladspa` (**unconfirmed** defaults) | **yes**, 0.5 to 1 day beside LV2: same port model, metadata in the structure |
| DSSI 1.0 [O2] | LADSPA plus notes as ALSA events, windows as separate programs over OSC messages | no, dead |
| JSFX [O3][O4] | Reaper's effects: text files in a small language, with their own drawing. The library [`ysfx`](https://github.com/jpcima/ysfx) (Apache 2, C++) runs them outside Reaper. The original rests since July 2022; [JoepVanlier's fork](https://github.com/JoepVanlier/ysfx) is alive (August 2026). It also builds as a VST3 plugin | first through its VST3, for free. A built-in one, with code editor, later: 3 to 5 days. A nice fit for a tracker |
| Windows VST2, VST3, CLAP | yabridge (GPL 3, a separate program) shows them as Linux plugins of the **same** format | free for CLAP today, for VST3 after part 3. Its last release, 5.1.1, wants Wine 9.21; for newer ones take a development build (see 1.6) |
| AU, AAX | macOS; closed | no |

LADSPA structure, in order: UniqueID, Label, Properties, Name, Maker, Copyright, PortCount, PortDescriptors, PortNames, PortRangeHints, ImplementationData, then the functions
instantiate, connect_port, activate, run, run_adding, set_run_adding_gain, deactivate, cleanup. Numbers are C `unsigned long` (64 bit here), samples `f32`. Port bits:
1 input, 2 output, 4 control, 8 audio. Hint bits: 1 has a minimum, 2 has a maximum, 4 switch, 8 range times sample rate, 0x10 logarithmic, 0x20 whole numbers. Default is in mask 0x3C0: 0x40 minimum,
0x80 low (a quarter of the way), 0xC0 middle, 0x100 high, 0x140 maximum, 0x200 = 0, 0x240 = 1, 0x280 = 100, 0x2C0 = 440. Save plugins by UniqueID **and** Label.

---

## 7 What to do, in which order

| # | Work | Days | Why here |
|---|---|---|---|
| 1 | prepare `plugin-host` (below) | 1 to 2 | every later format needs it; expensive to change once songs are saved |
| 2 | Buzz songs: importer with samples and placeholders | 3 to 4 | no foreign code runs, and it makes Hum the program that opens old songs |
| 3 | newer Buzz pattern data, mapping to Hum's sampler | 1 to 2 | makes those songs sound |
| 4 | VST3 | 8 to 10 | most plugins; and Windows ones through yabridge |
| 5 | **trial**: Wine + yabridge + BuzzBridge in Hum | 0.5 to 1 | tells for one day of work what 10 days of our own helper would bring |
| 6 | LV2, with LADSPA | 6 to 8 | free Linux effects |
| 7 | open machines from source, as separate CLAP files | 1 to 2, then 0.5 each | true Buzz sound without Wine. Licence of each to be checked |
| 8 | own Buzz helper under Wine | 10 to 15, windows 4 to 8 more | only if 5 was fun and its limits hurt. Main gain: machines see Hum's samples and tracks |
| 9 | JSFX built in | 3 to 5 | a wish, not a need |
| – | VST2, DSSI | – | not done |

All of 1 to 6: about **20 to 27 days**. If only one night is left: 1 and 2.

### What `crates/plugin-host` should prepare

The audio side is already right: `Device`, `Block`, `Event`, `Transport` and `Status` name no format. What is missing is on the main thread and in what is saved.

| # | Change | Reason |
|---|---|---|
| 1 | `enum Format { Clap, Vst3, Lv2, Ladspa, Buzz }` in `PluginInfo`; a key type `PluginKey { format, id }`; `Catalog::find(&PluginKey)`; catalog `VERSION` 2. **Songs save the key** | the same id can exist in two formats. Do this before the first song is saved |
| 2 | ids are texts: CLAP id, 32 hex digits, LV2 address, `UniqueID:Label`, DLL name | |
| 3 | a trait `Hosted` for the main-thread half: info, audio ports, note ports, parameters, value, text both ways, set value, save and load state, latency, tail, activate, deactivate, restart, editor, poll, fds, next timer. `clap::Plugin` implements it as it is now. `activate` returns `Box<dyn Device + Send>` | Hum then never names a format. Today `Plugin`, `Processor`, `PluginFile` are CLAP only |
| 4 | move `Notice`, `ParamChange`, `LogLevel`, `FdWatch` and the timers of `clap/watch.rs` out of `clap` | VST3's `IRunLoop` is exactly this: add and remove a timer, add and remove a descriptor. VST3 names them by handler object, so the watch needs a caller-chosen key |
| 5 | `find_files` per format: a CLAP is a file; a VST3 is a **folder** ending in `.vst3`; an LV2 is a folder with `manifest.ttl`. Do not search inside a folder already taken. Search paths per format | |
| 6 | `Stamp` must look at the files **inside** a folder (the `.so`, and `.ttl` for LV2) | the time of a folder does not change when a file in it is overwritten, so an updated plugin would not be scanned again |
| 7 | `ChildScan` passes the format to the child. LV2 needs no child: only text is read | |
| 8 | `ParamInfo`: add `steps: Option<u32>` and `scale` (linear, logarithmic); keep `min`, `max` plain | VST3 step counts, LV2 logarithmic ports |
| 9 | parameter ids stay `u32`, but a format may give a stable text to save beside it (LV2 symbol, Buzz name). `ParamInfo::key: Option<String>` | an LV2 port index can move between versions, its symbol cannot |
| 10 | state stays `Vec<u8>`, with one byte of version and format in front, inside the crate. VST3: two lengths and two streams. LV2: list of (symbol, value) and list of (key, type, bytes) | |
| 11 | a function that turns `Event::Midi` controllers into `ParamValue` by a table, per device | VST3 has no controllers |
| 12 | a splitter: runs an inner device in pieces, cut at parameter changes and at a largest length | LV2 and LADSPA (values per run), Buzz (256 frames, tick limits) |
| 13 | events for long MIDI messages: a small byte store in the block, the event holds a range | `Midi` holds 3 bytes; long messages exist in all formats |
| 14 | a `Placeholder` device with `PluginKey`, name, state bytes, parameter list and values. **It never loses the state bytes of a missing plugin** | songs move between computers. The Buzz importer needs the same thing |
| 15 | a rule for crashes: a device that answers `Failed` stays silent, gets a notice, and is offered "load again" | needed for helpers |
| 16 | room for a device in another process: nothing in `Hosted` or `Device` may hand out a pointer into the plugin | Buzz helper, and later unsafe plugins of any format |

Not needed: a common base for windows beyond "here is an X11 window number, tell me your size"; CLAP, VST3 and LV2 all fit `open_editor(window, scale)`.

---

## 8 Sources

Looked at on 27 December 2026 or, where a repository is named, in its state of that day.

| | Source |
|---|---|
| B1 | BuzzBridge: https://github.com/aleph-void/JeskolaBuzzVST. Readme, `src/buzz/*`, `src/bridge/BridgeIPC.h`, `machine-support_linux.txt`, `machine-support_windows.txt` |
| B2 | Buzz change list, builds 1351 to 1365: https://jeskola.net/buzz/beta/files/changelog.txt |
| B3 | Buzz machine loader of Buzztrax: https://github.com/Buzztrax/bml. Readme, to-do list, test notes |
| B4 | `MachineInterface.h`, version 15 in B3 and B6, version 66 in R1. The header names http://jeskola.net/buzz/beta/files/dev/MachineInterface.h as its home |
| B5 | Buzz developer page, in an old collection: https://discmaster.textfiles.com/file/12204/FreelogHS10.iso/Buzz/Buzz_Advanced_Pack.exe/{app}/Dev/index.html |
| B6 | Machine sources: https://github.com/Buzztrax/buzzmachines |
| B7 | https://github.com/Gimmeapill/buzz-revival-suite |
| R1 | ReBuzz: https://github.com/wasteddesign/ReBuzz. `ReBuzzEngine/`, `ReBuzz/FileOps/BMXFile.cs`, `WaveUnpack.cs`, `ModernPatternEditor/ModernPatternEditor.NET/PatternEditorUtils.cs` |
| F1 | `bmformat.txt` by Buzz's author, in the same collection as B5 |
| F2 | `bmformat_HotKey.txt`, in https://github.com/Buzztrax/buzztrax under `src/lib/core/songio/bsl/` |
| W1 | Wine 11.0 announcement: https://gitlab.winehq.org/wine/wine/-/blob/wine-11.0/ANNOUNCE.md |
| V1 | https://steinbergmedia.github.io/vst3_dev_portal/pages/VST+3+Licensing/VST3+License.html |
| V2 | crates.io pages of the crates named; sources of `vst3-host` 0.12.0 with its change list; https://github.com/RustAudio/vst3-sys |
| V3 | VST3 folders and bundle shape: https://steinbergmedia.github.io/vst3_dev_portal/pages/Technical+Documentation/Locations+Format/Index.html |
| V4 | Steinberg's own hosting code: https://github.com/steinbergmedia/vst3_public_sdk, `source/vst/hosting/` (`module_linux.cpp`, `plugprovider.cpp`) |
| V5 | https://github.com/steinbergmedia/vst3_pluginterfaces: `base/funknown.h`, `gui/iplugview.h`, `vst/ivsteditcontroller.h`, `vst/ivstaudioprocessor.h`, `vst/ivstprocesscontext.h` |
| V6 | Call sequence, on the same developer portal as V1: "Audio Processor Call Sequence" |
| V7 | State, same portal: "Persistence" in the FAQ |
| L1 | https://gitlab.com/lv2/lv2: `include/lv2/*`, `lv2/*.lv2/*.ttl` (ISC licence) |
| L2 | https://gitlab.com/lv2/lilv, `src/lilv_config.h` (ISC licence) |
| L3 | crate `oxttl` 0.2.6 on crates.io, https://github.com/wmedrano/livi-rs |
| S1 | https://forums.steinberg.net/t/vst-2-sdk-discontinued/201774 |
| S2 | https://github.com/Xaymar/vst2sdk, `LICENSE` and readme |
| S3 | https://lists.linuxaudio.org, linux-audio-dev, June 2018 |
| O1 | `ladspa.h` 1.1, https://www.ladspa.org |
| O2 | `dssi.h` 1.0, https://dssi.sourceforge.net |
| O3 | https://github.com/jpcima/ysfx and https://github.com/JoepVanlier/ysfx |
| O4 | https://www.reaper.fm/sdk/js/js.php |

yabridge: https://github.com/robbert-vdh/yabridge, readme, change list and `docs/architecture.md`.
