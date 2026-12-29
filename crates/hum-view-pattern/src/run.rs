//! Carries out the commands of the table.

use crate::commands::Command;
use crate::popup::Popup;
use crate::PatternView;
use hum_link::{Play, Point};
use hum_song::{Note, PatternId};
use hum_ui::{Action, Ctx, Deed, FileRequest, RenderTo, RenderWhat, Session};

impl PatternView {
    pub(crate) fn run(&mut self, ctx: &mut Ctx, command: Command) {
        use Command::*;
        match command {
            NoteOff => self.end_note(ctx, Note::Off),
            NoteCut => self.end_note(ctx, Note::Cut),
            NoteFade => self.end_note(ctx, Note::Fade),
            ClearField => self.clear_field(ctx),
            Again => self.again(ctx),
            PickUp => self.pick_up(ctx),
            Mask => self.switch_mask(ctx),
            Glide => self.switch_glide(ctx),
            Present => self.write_present(ctx),
            InsertRow(span) => self.shift_rows(ctx, span, true),
            DeleteRow(span) => self.shift_rows(ctx, span, false),
            Back | NextTrack | PreviousTrack | Beside(_) | Bar(_) | FirstRow | LastRow | Home | End | Row(_) => self.go(ctx, command),
            GoToRow => self.ask_row(ctx),
            Octave(by) => {
                let octave = ctx.session.octave.saturating_add_signed(by).min(Session::MAX_OCTAVE);
                ctx.session.octave = octave;
            }
            Instrument(by) => self.next_instrument(ctx, by),
            ChooseInstrument => self.ask_instrument(ctx),
            Step(step) => ctx.session.step = step,
            ChooseStep => self.ask_step(ctx),
            TakeInstrument => {
                self.keep_instrument = !self.keep_instrument;
                let what = if self.keep_instrument { "The instrument stays when the cursor changes tracks" } else { "Entering a track takes its instrument" };
                ctx.say(what);
                self.take_instrument(ctx);
            }
            Record => ctx.session.record = !ctx.session.record,
            Follow => {
                ctx.session.follow = !ctx.session.follow;
                (self.loose, self.stay) = (false, None);
            }
            BlockStart | BlockEnd | MarkBar | MarkMore | MarkAll | Unmark => self.mark(ctx, command),
            Copy | Cut | PasteOver | PasteInsert | PasteMixed | ClearBlock | Transpose(_) | SetInstrument | SetVolume | Ramp
            | RampEffect | Scale | Stretch | Shrink => self.edit_block(ctx, command),
            ByHand(kind) => {
                if self.open(ctx).is_some() {
                    self.open_feel(kind);
                }
            }
            PlayPattern | PlayFromCursor => {
                let Some((_, pattern)) = self.open(ctx) else { return };
                let from_row = if command == PlayPattern { 0 } else { self.cursor.row };
                ctx.link().play(Play::Pattern { pattern, from_row, looped: true });
            }
            Stop => ctx.link().stop(),
            PlayRow => self.play_row(ctx),
            PlayNote => self.play_note(ctx),
            Render | RenderFile => {
                let Some((_, id)) = self.open(ctx) else { return };
                self.render(ctx, id, command == RenderFile);
            }
            SmallRows => self.small = !self.small,
            Menu => self.popup = Some(Popup::menu(None)),
            _ => self.shape(ctx, command),
        }
    }

    /// To a new sample of the pattern's name, or to a file that the user is asked for.
    pub(crate) fn render(&self, ctx: &mut Ctx, id: PatternId, to_file: bool) {
        let name = ctx.song().pattern(id).map_or(String::new(), |pattern| pattern.name.clone());
        let (what, point, tail) = (RenderWhat::Pattern(id), Point::Master, 0.0);
        if to_file {
            ctx.act(Action::Ask(FileRequest::RenderFile { what, point, tail }));
        } else {
            ctx.perform(Deed::Render { what, point, to: RenderTo::Sample(name), tail });
        }
    }

    fn go(&mut self, ctx: &mut Ctx, command: Command) {
        let Some((song, id)) = self.open(ctx) else { return };
        let Some(pattern) = song.pattern(id) else { return };
        let before = self.cursor;
        let bar = i64::from(song.lpb_of(pattern)) * i64::from(song.beats_per_bar.max(1));
        let cursor = &mut self.cursor;
        match command {
            Command::Back => {
                cursor.stop = cursor.stop.start();
                cursor.down(pattern, -i64::from(ctx.session.step));
            }
            Command::NextTrack => cursor.next_track(pattern),
            Command::PreviousTrack => cursor.previous_track(pattern),
            Command::Beside(by) => cursor.beside(pattern, by),
            Command::Bar(by) => cursor.page(pattern, by * bar),
            Command::FirstRow => cursor.row = 0,
            Command::LastRow => cursor.row = pattern.rows.saturating_sub(1),
            Command::Home => cursor.home(pattern),
            Command::End => cursor.end(pattern),
            Command::Row(by) => cursor.down(pattern, by),
            _ => {}
        }
        self.moved(ctx, before);
    }

    /// The next one in the song's list, or the one before; none beyond the ends.
    fn next_instrument(&mut self, ctx: &mut Ctx, by: i8) {
        let song = ctx.song().clone();
        let numbers = song.instruments.iter().map(|instrument| instrument.number);
        let now = ctx.session.instrument;
        let next = if by > 0 { numbers.filter(|n| *n > now).min() } else { numbers.filter(|n| *n < now).max() };
        if let Some(number) = next {
            self.choose_instrument(ctx, number);
        }
    }
}
