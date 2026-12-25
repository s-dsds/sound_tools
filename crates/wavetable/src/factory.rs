use crate::table::{Wavetable, FRAME};
use std::sync::Arc;
#[derive(Clone, Copy, Debug)]
pub struct FactoryTable { pub key: &'static str, pub name: &'static str, pub category: &'static str }
static TABLES: [FactoryTable; 1] = [FactoryTable { key: "saw_square", name: "Saw to Square", category: "Analog" }];
pub fn factory_tables() -> &'static [FactoryTable] { &TABLES }
pub fn factory(key: &str) -> Option<Arc<Wavetable>> {
    let t = TABLES.iter().find(|t| t.key == key)?;
    let s: Vec<f32> = (0..FRAME).map(|i| (i as f32 / FRAME as f32 * std::f32::consts::TAU).sin()).collect();
    Some(Arc::new(Wavetable::new(t.name, &s)))
}
