# Parameters that change, and long lists of them

**Audience:** an agent working in the OTAkit RUST source tree.
**Goal:** when a plugin renames, hides or shows parameters while it runs, OTAkit's menus, curves and
knobs follow; and in a list of 233 parameters the right one is quickly found.
**Reference plugins:** Growl (233 parameters in groups); the coming version of Upright, Offbeat, Wacka
and Roots, whose effects sit in a modular rack; the [probe](otakit-build104.md#how-this-was-measured),
which renames its parameters every 8 seconds.

Overview of all gaps: [otakit-build104.md](otakit-build104.md). The basics (ids, ranges, value texts,
curves) are in [otakit-automation.md](otakit-automation.md) and work.

![Grouped picker, search, and names that changed](otakit-build104/mock-courbe-groups.png)

---

## A. `rescan`: names that change

### Why

The next version of our four instruments has a rack: up to twelve devices (fuzz, amp, tape echo,
spring …), put together by the user. The knobs of each place in the rack are ordinary parameters with
fixed ids. What they are called depends on the device: place 3, knob 1 is *Fuzz: Drive* now and
*Three Heads: Repeats* a minute later. Unused places are hidden.

### Where build 104 stands (measured)

Probe Synth calls `rescan(INFO | TEXT | VALUES)` and `note_name.changed()`:

```
31.827 [synth] on_main_thread: names change (v1), rescan(INFO|TEXT|VALUES) and note names changed
31.827 [synth] note names asked
39.828 [synth] on_main_thread: names change (v2), rescan(INFO|TEXT|VALUES) and note names changed
39.828 [synth] note names asked
```

The key names are read again at once. The parameters are not: no `count`, no `get_info` ever follows.
The knob in the panel is still called *Drive* when the plugin calls it *Feedback*, and the parameter
that is no longer hidden does not appear.

### What to do

| flag | value | what changed | what to read again |
|---|---:|---|---|
| `CLAP_PARAM_RESCAN_VALUES` | 1 | the values | `get_value` of all |
| `CLAP_PARAM_RESCAN_TEXT` | 2 | how values are written | `value_to_text` of what is on screen |
| `CLAP_PARAM_RESCAN_INFO` | 4 | name, module, hidden, periodic. **Allowed while the plugin runs** | `get_info` of all |
| `CLAP_PARAM_RESCAN_ALL` | 8 | parameters came or went, ranges changed. Only while the plugin is not active | everything, from `count` on |

```rust
/// host_params.rescan, main thread.
fn rescan(&mut self, flags: u32) {
    if flags & (INFO | ALL) != 0 {
        let fresh = self.read_all_infos();                       // count + get_info
        for curve in self.curves_mut() {
            match fresh.by_id(curve.param_id) {                  // by id, never by index
                Some(p) if !p.hidden() => { curve.title = p.title(); curve.asleep = false }
                Some(_)                => curve.asleep = true,   // hidden: keep it, greyed
                None                   => curve.asleep = true,   // gone (only after ALL)
            }
        }
        self.params = fresh;
    }
    if flags & (VALUES | ALL) != 0 { self.read_values() }
    if flags & (TEXT | INFO | ALL) != 0 { self.redraw_value_texts() }
}
```

- **Never delete a curve because its parameter got hidden.** The user may take the device out and put
  it back. Show the curve greyed, with the last name it had, and send nothing while it sleeps.
- `rescan` may be called from inside `on_main_thread`, `state.load` or a GUI event: set a mark and
  read a moment later rather than calling back into the plugin at once.
- Several calls in a row are normal (dragging devices around): one reading per frame of the window is
  enough.
- A rename must not make the project "modified" by itself.
- `clear(param_id, CLAP_PARAM_CLEAR_AUTOMATIONS)` asks to delete the curves of one parameter. Ask the
  user first, or ignore it. We never call it.

---

## B. Groups in "+ Courbe"

Build 104 (measured): the list under "+ Courbe › Greffon" is flat; there is a search from 31
parameters on. The panel for plugins without an editor *does* group by module, so the information is
there.

Every parameter says where it belongs, in `clap_param_info.module`, with `/` between levels:

| Plugin | parameters | modules |
|---|---:|---|
| Growl | 233 | `Osc 1` … `Osc 3`, `Filter 1`, `Filter 2`, `LFO 1` … `LFO 4`, `Macros`, `Effects/Delay` … |
| Wacka | 116 | `Player`, `Pedals/Wah`, `Pedals/Fuzz`, `Desk/Spring` … |
| Pads | 72 | none: 64 of them are the 16 pads of the bank |

- Groups that fold, closed at first, in the order in which the plugin lists them. A group with a
  single entry is shown without a fold.
- Above them **Récents**: the last parameters that were moved in the plugin's window or got a curve.
  This is the quickest way in: *touch the knob, open "+ Courbe", it is on top*. The gestures needed
  for it already arrive (ÉCR. uses them).
- Search looks at the whole path: `delay time` finds `Effects › Delay › Time`.
- The title of a curve is the path when the name alone is ambiguous: *LFO 2 › Rate*.

---

## C. Eight knobs for a controller

The manual says that MIDI-learn offers the first 16 parameters of a plugin. In Growl those are 16
settings of the first oscillator; what one wants under the fingers are cutoff, wobble rate and the
macros.

`clap.remote-controls/2`: the plugin gives pages of eight parameter ids, with a section and a page
name ("Wobble", "Pedals").

```rust
struct clap_remote_controls_page {
    section_name: [c_char; 256], page_id: u32, page_name: [c_char; 256],
    param_ids: [u32; 8],          // CLAP_INVALID_ID = empty place
    is_for_preset: bool,
}
```

- In MIDI-learn: "Potentiomètre 1 … 8 de la page affichée", and two functions for "page suivante"
  and "page précédente".
- Without the extension, use the first 16 parameters as today.
- Until then a small step helps at once: let MIDI-learn take **any** parameter of the plugin, chosen
  from the list of part B.

Our plugins do not provide pages yet. We add them as soon as a host asks for `clap.remote-controls/2`;
tell us.

---

## How to verify

| # | Do | Expect |
|---|---|---|
| 1 | Probe Synth in a track, wait 8 s | after each `rescan` its log shows `param info 0 … 3`; the knob's name changes from *Drive* to *Feedback* and back; the third knob comes and goes |
| 2 | Draw a curve on the third parameter while it is called *Rate*; wait until it is hidden, and until it is back | the curve is greyed, then active again, with all its points |
| 3 | The menu "+ Courbe" open while names change | no crash; the new names at the latest when it is opened again |
| 4 | Growl, "+ Courbe" | groups; *Filter 1* has *Cutoff*; searching `delay` gives the delay's settings with their path |
| 5 | Move *Cutoff* in Growl's window, open "+ Courbe" | it is the first of "Récents" |
| 6 | Save with a sleeping curve, reopen | it is still there |
