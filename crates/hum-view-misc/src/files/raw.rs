//! How the bytes of any file are to be read as sound.

use crate::form::{choice, Field, Form, Line, Value};
use hum_screen::input::{KeyEvent, MouseEvent};
use hum_screen::widgets::{Clipboard, NumberField, Reply};
use hum_screen::{Cells, Screen, Theme};
use sample_kit::raw::{RawEncoding, RawFormat};

const ENCODINGS: [RawEncoding; 5] =
    [RawEncoding::Int8, RawEncoding::Int16, RawEncoding::Int24, RawEncoding::Int32, RawEncoding::Float32];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Bits,
    Sign,
    Channels,
    Order,
    Rate,
    Skip,
}

pub struct RawForm {
    /// What the fields say.
    pub format: RawFormat,
    form: Form<Part>,
}

impl RawForm {
    /// Begins as the DOS tracker read unknown files: 8 bit, unsigned, one channel, 8363 frames a second.
    pub fn new() -> Self {
        let number = |value, min, max, step| Field::Number(NumberField::new(value, min, max).with_step(step));
        let form = Form::new(10, vec![
            Line::new(Part::Bits, "Bits", 32, choice(&["8", "16", "24", "32", "float"])),
            Line::new(Part::Sign, "Sign", 32, choice(&["signed", "unsigned"])),
            Line::new(Part::Channels, "Channels", 32, choice(&["mono", "stereo"])),
            Line::new(Part::Order, "Low byte", 32, choice(&["first", "last"])),
            Line::new(Part::Rate, "Rate", 12, number(8363.0, 100.0, 384_000.0, 100.0)),
            Line::new(Part::Skip, "Skip", 12, number(0.0, 0.0, 1e9, 1.0)),
        ]);
        let mut raw = Self { format: RawFormat { signed: false, ..RawFormat::default() }, form };
        raw.form.line(Part::Rate).note = "Hz".into();
        raw.form.line(Part::Skip).note = "bytes at the start".into();
        raw.show();
        raw
    }

    pub fn rows(&self) -> i32 {
        self.form.rows()
    }

    /// One line that says it all: "8 bit unsigned, mono, 8363 Hz".
    pub fn words(&self) -> String {
        let RawFormat { encoding, signed, channels, sample_rate, .. } = self.format;
        let bits = match encoding {
            RawEncoding::Float32 => "32 bit float".into(),
            _ => format!("{} bit {}", encoding.bytes() * 8, if signed { "signed" } else { "unsigned" }),
        };
        format!("{bits}, {}, {sample_rate} Hz", if channels > 1 { "stereo" } else { "mono" })
    }

    /// The next choice of a part, from anywhere in the screen.
    pub fn next(&mut self, part: Part) {
        let format = &mut self.format;
        match part {
            Part::Bits => {
                let at = ENCODINGS.iter().position(|encoding| *encoding == format.encoding).unwrap_or(0);
                format.encoding = ENCODINGS[(at + 1) % ENCODINGS.len()];
            }
            Part::Sign => format.signed = !format.signed,
            Part::Channels => format.channels = 3 - format.channels.clamp(1, 2),
            Part::Order => format.big_endian = !format.big_endian,
            Part::Rate | Part::Skip => {}
        }
        self.form.go_to(part);
        self.show();
    }

    /// `Changed` when the bytes have to be read anew.
    pub fn key(&mut self, event: &KeyEvent, clipboard: &mut dyn Clipboard) -> Reply<()> {
        let reply = self.form.key(event, clipboard);
        self.take(reply)
    }

    pub fn mouse(&mut self, event: &MouseEvent) -> Reply<()> {
        let reply = self.form.mouse(event);
        self.take(reply)
    }

    /// Ends typing.
    pub fn leave(&mut self) {
        if let Some(typed) = self.form.leave() {
            self.take(Reply::Changed(typed));
        }
    }

    pub fn draw(&mut self, screen: &mut Screen, theme: &Theme, cells: Cells, focused: bool) {
        self.form.draw(screen, theme, cells, focused);
    }

    fn take(&mut self, reply: Reply<(Part, Value)>) -> Reply<()> {
        let (part, value) = match reply {
            Reply::Changed(change) | Reply::Chosen(change) => change,
            Reply::Ignored => return Reply::Ignored,
            Reply::Used => return Reply::Used,
            Reply::Cancelled => return Reply::Cancelled,
        };
        let format = &mut self.format;
        match (part, value) {
            (Part::Bits, Value::Choice(at)) => format.encoding = ENCODINGS[at],
            (Part::Sign, Value::Choice(at)) => format.signed = at == 0,
            (Part::Channels, Value::Choice(at)) => format.channels = at + 1,
            (Part::Order, Value::Choice(at)) => format.big_endian = at == 1,
            (Part::Rate, Value::Number(rate)) => format.sample_rate = rate,
            (Part::Skip, Value::Number(skip)) => format.skip = skip as usize,
            _ => {}
        }
        Reply::Changed(())
    }

    fn show(&mut self) {
        let RawFormat { encoding, signed, big_endian, channels, sample_rate, skip } = self.format;
        let at = ENCODINGS.iter().position(|e| *e == encoding).unwrap_or(0);
        self.form.show(Part::Bits, Value::Choice(at));
        self.form.show(Part::Sign, Value::Choice(usize::from(!signed)));
        self.form.show(Part::Channels, Value::Choice(channels.clamp(1, 2) - 1));
        self.form.show(Part::Order, Value::Choice(usize::from(big_endian)));
        self.form.show(Part::Rate, Value::Number(sample_rate));
        self.form.show(Part::Skip, Value::Number(skip as f64));
    }
}
