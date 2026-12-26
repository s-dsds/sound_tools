//! The plugins on this machine. Left out unless asked for, since what is there is not ours to know:
//! `cargo test -p plugin-host --test installed -- --ignored --nocapture`

mod common;

use common::{example, host, Rig, RATE};
use plugin_host::*;
use std::path::PathBuf;
use std::time::Duration;

const BLOCK: usize = 512;

fn try_out(info: &PluginInfo) -> Result<String> {
    let mut plugin = PluginFile::open(&info.path)?.load(&info.id, &host())?;
    let channels = |ports: &[AudioPort]| ports.iter().map(|port| port.channels).collect::<Vec<_>>();
    let (ins, outs) = (channels(plugin.audio_inputs()), channels(plugin.audio_outputs()));
    let notes = (plugin.note_inputs().len(), plugin.note_outputs().len());
    let params = plugin.params().len();
    let bad = plugin.params().iter().filter(|param| {
        let value = plugin.param_value(param.id).unwrap_or(f64::NAN);
        !(param.min..=param.max).contains(&value) || plugin.param_text(param.id, value).is_none()
    });
    let bad = bad.count();

    let mut rig = Rig::with(plugin.activate(RATE, BLOCK)?, &ins, &outs, BLOCK);
    let (mut loudest, mut played, mut failed) = (0.0f32, 0, 0);
    for block in 0..(RATE as usize / BLOCK) {
        let beat = [36, 40, 43, 48, 60, 64].into_iter();
        let events: Vec<_> = match block % 24 {
            0 => beat.map(|key| Event::note_on(100, key, 0.8)).collect(),
            18 => beat.map(|key| Event::note_off(100, key)).collect(),
            _ => Vec::new(),
        };
        // Something for the effects to work on.
        for (port, channels) in ins.iter().enumerate() {
            for channel in 0..*channels {
                for (n, sample) in rig.inputs.channel_mut(port, channel).iter_mut().enumerate() {
                    *sample = (((played + n) as f32 * 0.03).sin() * 0.3) * f32::from(block % 24 < 12);
                }
            }
        }
        failed += usize::from(rig.block(BLOCK, &events) == Status::Failed);
        played += BLOCK;
        let heard = rig.outputs.ports().iter().flat_map(|port| port.iter()).flat_map(|channel| channel.iter());
        loudest = heard.fold(loudest, |loudest, sample| if sample.is_finite() { loudest.max(sample.abs()) } else { f32::INFINITY });
        plugin.poll();
    }
    let (latency, tail) = (plugin.latency(), plugin.tail());
    let state = plugin.save_state()?;
    plugin.load_state(&state)?;
    let again = plugin.save_state()?;
    rig.processor.stop();
    plugin.deactivate(rig.processor)?;
    plugin.poll();

    let mut other = PluginFile::open(&info.path)?.load(&info.id, &host())?;
    other.load_state(&state)?;
    let differ = plugin.params().iter().filter(|param| {
        let (a, b) = (plugin.param_value(param.id), other.param_value(param.id));
        !matches!((a, b), (Some(a), Some(b)) if (a - b).abs() <= 1e-6 * (param.max - param.min).abs())
    });
    let differ = differ.count();
    let line = format!(
        "{:<9} {:?}: audio {ins:?} -> {outs:?}, notes {notes:?}, {params} parameters, {} key names, latency {latency}, tail {tail:?}, \
         peak {loudest:.3}, state {} bytes{}, editor {}",
        info.name, info.kind, plugin.note_names().len(), state.len(), if state == again { "" } else { " (not the same twice)" },
        plugin.has_embedded_editor(),
    );
    // A sampler may well be empty.
    let line = if loudest == 0.0 { line + " (SILENT)" } else { line };
    let fine = bad == 0 && differ == 0 && failed == 0 && loudest.is_finite();
    Ok(if fine { line } else { format!("{line}\n  BAD: {bad} parameters out of range, {differ} not restored, {failed} blocks failed") })
}

#[test]
#[ignore = "needs plugins in ~/.clap"]
fn the_plugins_of_this_machine_load_play_and_remember() {
    let folder = PathBuf::from(std::env::var_os("HOME").unwrap()).join(".clap");
    let files = find_files(&[folder]);
    let child = ChildScan { program: example("scan"), args: Vec::new(), timeout: Duration::from_secs(20) };
    let mut catalog = Catalog::new();
    println!("{} files", catalog.update(&files, |path| child.scan(path)));
    let failures: Vec<_> = catalog.failures().collect();
    let results: Vec<_> = catalog.plugins().map(|info| try_out(info).unwrap_or_else(|e| format!("{} BAD: {e}", info.name))).collect();
    results.iter().for_each(|line| println!("{line}"));
    assert!(failures.is_empty(), "{failures:?}");
    assert!(!results.is_empty());
    assert!(results.iter().all(|line| !line.contains("BAD")));
}
