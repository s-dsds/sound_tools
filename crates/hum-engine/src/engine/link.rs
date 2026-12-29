//! What the rest of Hum asks of the engine.

use super::*;

impl Link for Engine {
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn set_song(&mut self, song: &Arc<Song>) {
        self.rack.follow(song, &mut self.world);
        self.settle();
        self.route();
    }

    fn capture(&mut self, song: &mut Song) {
        self.settle();
        self.rack.capture(song, &mut self.world.news);
    }

    fn not_captured(&self) -> Vec<MachineId> {
        self.rack.not_captured()
    }

    fn plugins(&self) -> Vec<PluginChoice> {
        self.world.finder.choices()
    }

    fn rescan(&mut self) -> Result<usize> {
        let (count, wrong) = self.world.finder.search();
        self.world.news.extend(wrong.into_iter().map(Happened::Message));
        self.rack.retry(&mut self.world);
        self.settle();
        Ok(count)
    }

    fn template(&mut self, format: &str, id: &str) -> Result<Template> {
        self.world.finder.template(format, id)
    }

    fn param_text(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
        self.rack.plugin(target.machine)?.param_text(target.param, plain)
    }

    fn sounds(&mut self, machine: MachineId) -> Vec<(String, String)> {
        let sounds = self.rack.plugin(machine).map_or(&[][..], |plugin| plugin.sounds());
        sounds.iter().map(|sound| (sound.group.clone(), sound.name.clone())).collect()
    }

    fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<()> {
        self.rack.load_sound(machine, index)?;
        self.settle();
        Ok(())
    }

    fn has_editor(&self, machine: MachineId) -> bool {
        self.rack.plugin(machine).is_some_and(|plugin| plugin.has_embedded_editor())
    }

    fn open_editor(&mut self, machine: MachineId) -> Result<()> {
        let song = self.rack.song().cloned();
        let name = song.as_ref().and_then(|song| song.machine(machine)).map_or("", |machine| &machine.name);
        let plugin = self.rack.plugin_mut(machine).ok_or("this machine is no plugin that runs")?;
        self.world.windows.open(machine, name, plugin)
    }

    fn close_editor(&mut self, machine: MachineId) {
        if let Some(plugin) = self.rack.plugin_mut(machine) {
            self.world.windows.close(machine, plugin);
        }
    }

    fn status(&self) -> Status {
        let place = self.place();
        let Place { playing, beat, pattern } = place;
        let stats = self.card.as_ref().map(Card::stats).unwrap_or_default();
        Status {
            running: self.playback.is_none(),
            playing,
            beat,
            ahead: self.ahead(&place),
            tempo: self.rack.dial().tempo(),
            pattern,
            sample_rate: self.how.sample_rate as u32,
            load: stats.load.average,
            underruns: u32::try_from(stats.underruns).unwrap_or(u32::MAX),
            recording: self.recording.as_ref().map(|recording| (recording.point, recording.recorder.frames())),
        }
    }

    fn play(&mut self, what: Play) {
        self.settle();
        let place = self.place();
        let song = self.rack.song().cloned();
        let soon = match what {
            Play::Song { from } => (self.rack.play_song_as_from_its_start(from), Place { playing: true, beat: from.max(0.0), pattern: None }),
            Play::Pattern { pattern, from_row, looped } => {
                let Some((song, found)) = song.as_ref().and_then(|song| Some((song, song.pattern(pattern)?))) else { return };
                let row = f64::from(from_row % found.rows.max(1));
                let beat = row / f64::from(song.lpb_of(found).max(1));
                if place.pattern.is_none() {
                    self.song_beat = place.beat;
                }
                let order = self.rack.play_pattern(pattern, from_row, looped);
                (order, Place { playing: true, beat, pattern: Some((pattern, row)), ..place })
            }
        };
        self.begun = Some((Instant::now(), soon.1.beat));
        self.soon = Some(soon);
        self.started = true;
    }

    fn stop(&mut self) {
        let place = self.place();
        self.started = false;
        let order = self.rack.order(Order::Stop);
        let beat = if place.pattern.is_some() { self.song_beat } else { place.beat };
        self.soon = Some((order, Place { playing: false, beat, pattern: None }));
        self.settle();
    }

    fn seek(&mut self, beat: f64) {
        let place = self.place();
        let order = self.rack.seek(beat);
        if place.pattern.is_none() {
            self.soon = Some((order, Place { beat: beat.max(0.0), ..place }));
            self.begun = Some((Instant::now(), beat.max(0.0)));
        } else {
            // The pattern is not disturbed.
            self.song_beat = beat.max(0.0);
        }
        self.settle();
    }

    fn note_on(&mut self, instrument: u8, key: u8, velocity: f32) {
        self.note_off(instrument, key);
        let song = self.rack.song().cloned();
        let Some(played) = song.as_ref().and_then(|song| song.instrument(instrument)) else { return };
        let sounding = i16::from(key) + i16::from(played.transpose);
        if !(0..=127).contains(&sounding) {
            return;
        }
        let machine = played.machine;
        self.notes = (self.notes + 1) % (1 << 20);
        let note = NoteAddress { id: FIRST_LIVE_NOTE + self.notes, ..NoteAddress::key(sounding) };
        self.held.insert((instrument, key), (machine, note));
        let velocity = Some(f64::from(velocity.clamp(0.0, 1.0)));
        self.rack.order(Order::Note { machine, note, velocity, played: Played { instrument, key } });
    }

    fn note_off(&mut self, instrument: u8, key: u8) {
        if let Some((machine, note)) = self.held.remove(&(instrument, key)) {
            self.release(Played { instrument, key }, machine, note);
        }
    }

    fn hush(&mut self) {
        // Let go first: a note that was struck a moment ago may only get to its machine after this.
        for ((instrument, key), (machine, note)) in std::mem::take(&mut self.held) {
            self.release(Played { instrument, key }, machine, note);
        }
        self.rack.order(Order::Hush);
    }

    fn follow(&mut self, instrument: u8) {
        self.devices.followed = Some(instrument);
        self.route();
    }

    fn set_param(&mut self, target: ParamTarget, plain: f64) {
        self.rack.set(target, plain);
        self.settle();
    }

    fn param_now(&self, target: ParamTarget) -> Option<f64> {
        self.rack.value(target)
    }

    fn level(&mut self, point: Point) -> (f32, f32) {
        let place = tap_point(self.rack.song(), point);
        let remote = self.rack.remote();
        let peak = match place {
            TapPoint::Cable(cable) => remote.cable_peak(cable),
            TapPoint::Output { node, port } => remote.output_peak(node, port),
        };
        peak.map_or((0.0, 0.0), |[left, right]| (left, right))
    }

    fn watch(&mut self, slot: usize, point: Option<Point>) {
        let place = point.map(|point| (point, tap_point(self.rack.song(), point)));
        let Some(watch) = self.watches.get_mut(slot) else { return };
        if watch.as_ref().map(|(point, _)| *point) != point {
            *watch = place.and_then(|(point, place)| Some((point, self.rack.remote().tap(place, self.how.sample_rate as usize)?)));
        }
    }

    fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>) {
        let Some(Some((_, tap))) = self.watches.get_mut(slot) else { return };
        let start = out.len();
        out.resize(start + tap.available(), [0.0; 2]);
        let got = tap.read(&mut out[start..]);
        out.truncate(start + got);
    }

    fn scope_lost(&self, slot: usize) -> u64 {
        self.watches.get(slot).and_then(Option::as_ref).map_or(0, |(_, tap)| tap.lost())
    }

    fn notes_seen(&mut self, cable: CableId, out: &mut Vec<NoteSeen>) {
        let tap = match self.seen.iter().position(|(seen, _)| *seen == cable) {
            Some(at) => self.seen.remove(at).1,
            None => {
                self.seen.drain(..(self.seen.len() + 1).saturating_sub(SEEN));
                let Some(tap) = self.rack.remote().tap_notes(wiring::key(cable), 1024) else { return };
                tap
            }
        };
        self.seen.push((cable, tap));
        let dial = self.rack.dial();
        let Some((_, tap)) = self.seen.last_mut() else { return };
        while let Some(passed) = tap.read() {
            let (note, velocity) = match passed.kind {
                EventKind::NoteOn { note, velocity } => (note, velocity as f32),
                EventKind::NoteOff { note, .. } => (note, 0.0),
                _ => continue,
            };
            let beat = dial.beat_at(passed.time, self.how.sample_rate);
            out.extend(u8::try_from(note.key).ok().map(|key| NoteSeen { key, velocity, beat }));
        }
    }

    fn happened(&mut self, out: &mut Vec<Happened>) {
        self.watch_card();
        self.watch_devices();
        self.watch_recording();
        self.rack.tend(&mut self.world);
        self.rack.sounds_arrived(&mut self.world);
        self.hear();
        out.append(&mut self.world.news);
    }

    fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>> {
        let song = self.rack.song()?.clone();
        self.world.pool.data(song.sample(sample)?)
    }

    fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>> {
        let song = self.rack.song()?.clone();
        self.world.pool.peaks(song.sample(sample)?)
    }

    fn audition(&mut self, sound: Arc<SampleData>, frames: Range<usize>, looped: bool) {
        let voice = Voice::new(sound, frames, looped, self.how.sample_rate);
        self.rack.order(Order::Audition(voice.map(Box::new)));
    }

    fn audition_stop(&mut self) {
        self.rack.order(Order::Audition(None));
    }

    fn render(&mut self, what: &Render, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered> {
        render::render(what, &mut self.world, progress)
    }

    /// The file is a stereo WAV of 32-bit floats. It begins as much later as the point is late, so that its first frame is
    /// the sound of the beat that [`record_stop`](Link::record_stop) tells.
    fn record_start(&mut self, point: Point, file: &Path) -> Result<()> {
        if self.recording.is_some() {
            return Err("something is being recorded already".to_owned());
        }
        if let Some(song) = self.rack.song() {
            render::check(song, point)?;
        }
        let sample_rate = self.how.sample_rate as u32;
        let place = tap_point(self.rack.song(), point);
        let tap = self.rack.remote().tap(place, recorder::SPARE * sample_rate as usize).ok_or("there are too many listeners")?;
        let recorder = Recorder::start(file, tap, self.rack.latency(point) as usize, sample_rate)?;
        self.marks += 1;
        self.rack.order(Order::Mark(self.marks));
        self.recording = Some(Recording { recorder, point, sample_rate, mark: self.marks, at: None });
        Ok(())
    }

    /// A recording that broke off by itself is a recording as well, as far as its file is whole.
    fn record_stop(&mut self) -> Result<Recorded> {
        self.hear();
        self.watch_recording();
        let Some(Recording { mut recorder, sample_rate, at, .. }) = self.recording.take() else {
            return Err("nothing is being recorded".to_owned());
        };
        let was_told = recorder.has_ended();
        if let Err(why) = recorder.finish() {
            if recorder.whole() == 0 {
                return Err(why);
            }
            if !was_told {
                self.world.news.push(Happened::Message(format!("the end of the recording is missing: {why}")));
            }
        }
        let beat_at = |frame: u64| {
            let (marked, beat, tempo) = at?;
            Some(beat? + (frame as f64 - marked as f64) / f64::from(sample_rate) * tempo / 60.0)
        };
        let started_at = recorder.began().and_then(beat_at);
        Ok(Recorded { file: recorder.file.clone(), frames: recorder.whole(), sample_rate, started_at })
    }

    fn outputs(&self) -> Vec<(String, String)> {
        card::devices()
    }

    fn output(&self) -> Output {
        self.output.clone()
    }

    fn open_output(&mut self, device: &str, sample_rate: u32, period_frames: u32) -> Result<()> {
        // First, for it may be the same one, which plays for one at a time.
        self.close_card();
        if self.playback.is_none() {
            return Err("something else than a sound card plays the song".to_owned());
        }
        if device.is_empty() {
            self.stop();
            return Ok(());
        }
        // From here on somebody listens, and nothing is to wait for a file.
        self.world.pool.read_in_background();
        self.audition_stop();
        let mut card = match Card::open(device, sample_rate, period_frames) {
            Ok(card) => card,
            Err(why) => {
                self.stop();
                self.output.trouble = Some(why.clone());
                return Err(why);
            }
        };
        let agreed = card.negotiated();
        let rate = f64::from(agreed.sample_rate);
        if rate != self.how.sample_rate {
            self.start_over(rate);
        }
        if let Some(mut playback) = self.playback.take() {
            playback.skip_midi();
            card.play(playback);
        }
        self.card = Some(card);
        let (sample_rate, period_frames) = (agreed.sample_rate, agreed.period_frames);
        self.output = Output { device: device.to_owned(), sample_rate, period_frames, trouble: None };
        Ok(())
    }

    /// None before [`open_midi`](Engine::open_midi).
    fn sources(&self) -> Vec<Source> {
        self.devices.sources()
    }

    fn connect_source(&mut self, id: u32, on: bool) {
        self.devices.connect(id, on);
    }
}
