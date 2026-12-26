//! What the plugin needs of whatever makes the sound: the engine, or in tests something that
//! writes down what it is told.

use string_engine::params::Values;
use string_engine::rig::Unit;
use string_engine::{Engine, Grooves, Patch, RigChange, Telemetry};

/// What has devices that are exchanged while it plays: see [`string_engine::rig::change`].
pub trait Devices {
    fn set_rig(&mut self, change: &mut RigChange) -> bool;
    fn retired(&mut self) -> Option<Unit>;
}

/// See [`Engine`], whose methods these are.
pub trait Sound: Devices {
    /// Allocates: not for the audio thread.
    fn load(&mut self, patch: &Patch);
    fn is_note(&self, key: u8) -> bool;
    fn set_values(&mut self, values: &Values);
    fn set_grooves(&mut self, grooves: &Grooves);
    fn note_on(&mut self, key: u8, velocity: f32);
    fn note_on_string(&mut self, key: u8, velocity: f32, string: u8);
    fn note_off(&mut self, key: u8);
    fn choke(&mut self, key: u8);
    fn all_notes_off(&mut self);
    fn all_off(&mut self);
    fn pitch_bend(&mut self, bend: f32);
    fn mod_wheel(&mut self, value: f32);
    fn pressure(&mut self, value: f32);
    fn kick(&mut self, place: u8, strength: f32);
    fn transport(&mut self, bpm: f64, beat: Option<f64>);
    fn process(&mut self, left: &mut [f32], right: &mut [f32]);
    fn reset(&mut self);
    fn telemetry(&self) -> Telemetry;
}

macro_rules! forward {
    ($($name:ident($($arg:ident: $ty:ty),*);)+) => {
        $(fn $name(&mut self, $($arg: $ty),*) { Engine::$name(self, $($arg),*) })+
    };
}

impl Devices for Engine {
    fn set_rig(&mut self, change: &mut RigChange) -> bool {
        Engine::set_rig(self, change)
    }
    fn retired(&mut self) -> Option<Unit> {
        Engine::retired(self)
    }
}

impl Sound for Engine {
    forward! {
        load(patch: &Patch);
        set_values(values: &Values);
        set_grooves(grooves: &Grooves);
        note_on(key: u8, velocity: f32);
        note_on_string(key: u8, velocity: f32, string: u8);
        note_off(key: u8);
        choke(key: u8);
        all_notes_off();
        all_off();
        pitch_bend(bend: f32);
        mod_wheel(value: f32);
        pressure(value: f32);
        kick(place: u8, strength: f32);
        transport(bpm: f64, beat: Option<f64>);
        process(left: &mut [f32], right: &mut [f32]);
        reset();
    }
    fn is_note(&self, key: u8) -> bool {
        Engine::is_note(self, key)
    }
    fn telemetry(&self) -> Telemetry {
        Engine::telemetry(self)
    }
}
