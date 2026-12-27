//! What stands in a song file and no part of a song asks for: a key of a later Hum, or one that was misspelled by hand.
//!
//! serde passes over such keys without a word. The [`Reader`] stands between it and the text, hands everything on as it
//! is, and notes the keys whose values are only skipped.

use serde::de::value::StringDeserializer;
use serde::de::{Deserialize, DeserializeSeed, Deserializer, EnumAccess, Error, MapAccess, SeqAccess, VariantAccess, Visitor};
use std::fmt;

/// Letters of a key that are shown.
const SHOWN: usize = 40;

/// What a song that was read lost on the way, for this Hum does not know it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unknown {
    pub keys: usize,
    /// The first of them, and where it stands.
    pub first: Option<String>,
    /// The format of the file, if a later Hum wrote it.
    pub format: Option<u32>,
}

impl Unknown {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `3 keys of the file are not known here (the first: "mutted" in machines 2)`.
impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(format) = self.format {
            write!(f, "the file was written by a newer Hum (format {format}, this one knows {})", crate::FORMAT)?;
            f.write_str(if self.keys > 0 { "; " } else { "" })?;
        }
        let first = self.first.as_deref().unwrap_or_default();
        match self.keys {
            0 => Ok(()),
            1 => write!(f, "1 key of the file is not known here: {first}"),
            keys => write!(f, "{keys} keys of the file are not known here (the first: {first})"),
        }
    }
}

enum Step {
    Key(String),
    /// Counted from 0.
    Entry(usize),
}

#[derive(Default)]
pub(crate) struct Notes {
    /// Where the reader is.
    path: Vec<Step>,
    pub unknown: Unknown,
}

impl Notes {
    fn skipped(&mut self) {
        self.unknown.keys += 1;
        if self.unknown.first.is_none() {
            self.unknown.first = Some(self.place());
        }
    }

    /// `"mutted" in patterns 1, tracks 3`: entries of lists count from 1, as in the messages about broken songs.
    fn place(&self) -> String {
        let mut names: Vec<String> = Vec::new();
        for step in &self.path {
            match (step, names.last_mut()) {
                (Step::Key(key), _) => names.push(key.chars().filter(|c| !c.is_control()).take(SHOWN).collect()),
                (Step::Entry(at), Some(name)) => *name += &format!(" {}", at + 1),
                (Step::Entry(at), None) => names.push((at + 1).to_string()),
            }
        }
        let key = names.pop().unwrap_or_default();
        if names.is_empty() { format!("\"{key}\"") } else { format!("\"{key}\" in {}", names.join(", ")) }
    }

    fn within<T>(&mut self, step: Step, read: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(step);
        let read = read(self);
        self.path.pop();
        read
    }
}

/// Reads a value and notes what is skipped in it.
pub(crate) fn read<'de, T: Deserialize<'de>, D: Deserializer<'de>>(inner: D, notes: &mut Notes) -> Result<T, D::Error> {
    T::deserialize(Reader { inner, notes })
}

struct Reader<'n, T> {
    inner: T,
    notes: &'n mut Notes,
}

macro_rules! hand_on {
    ($($name:ident($($arg:ident: $type:ty),*);)*) => {
        $(fn $name<V: Visitor<'de>>(self, $($arg: $type,)* visitor: V) -> Result<V::Value, D::Error> {
            self.inner.$name($($arg,)* Reader { inner: visitor, notes: self.notes })
        })*
    };
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Reader<'_, D> {
    type Error = D::Error;

    hand_on! {
        deserialize_any();
        deserialize_bool();
        deserialize_i8();
        deserialize_i16();
        deserialize_i32();
        deserialize_i64();
        deserialize_i128();
        deserialize_u8();
        deserialize_u16();
        deserialize_u32();
        deserialize_u64();
        deserialize_u128();
        deserialize_f32();
        deserialize_f64();
        deserialize_char();
        deserialize_str();
        deserialize_string();
        deserialize_bytes();
        deserialize_byte_buf();
        deserialize_option();
        deserialize_unit();
        deserialize_unit_struct(name: &'static str);
        deserialize_newtype_struct(name: &'static str);
        deserialize_seq();
        deserialize_tuple(len: usize);
        deserialize_tuple_struct(name: &'static str, len: usize);
        deserialize_map();
        deserialize_struct(name: &'static str, fields: &'static [&'static str]);
        deserialize_enum(name: &'static str, variants: &'static [&'static str]);
        deserialize_identifier();
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        self.notes.skipped();
        self.inner.deserialize_ignored_any(visitor)
    }

    fn is_human_readable(&self) -> bool {
        self.inner.is_human_readable()
    }
}

macro_rules! see {
    ($($name:ident($type:ty);)*) => {
        $(fn $name<E: Error>(self, value: $type) -> Result<V::Value, E> {
            self.inner.$name(value)
        })*
    };
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Reader<'_, V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.inner.expecting(f)
    }

    see! {
        visit_bool(bool);
        visit_i8(i8);
        visit_i16(i16);
        visit_i32(i32);
        visit_i64(i64);
        visit_i128(i128);
        visit_u8(u8);
        visit_u16(u16);
        visit_u32(u32);
        visit_u64(u64);
        visit_u128(u128);
        visit_f32(f32);
        visit_f64(f64);
        visit_char(char);
        visit_str(&str);
        visit_borrowed_str(&'de str);
        visit_string(String);
        visit_bytes(&[u8]);
        visit_borrowed_bytes(&'de [u8]);
        visit_byte_buf(Vec<u8>);
    }

    fn visit_none<E: Error>(self) -> Result<V::Value, E> {
        self.inner.visit_none()
    }

    fn visit_unit<E: Error>(self) -> Result<V::Value, E> {
        self.inner.visit_unit()
    }

    fn visit_some<D: Deserializer<'de>>(self, inner: D) -> Result<V::Value, D::Error> {
        self.inner.visit_some(Reader { inner, notes: self.notes })
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, inner: D) -> Result<V::Value, D::Error> {
        self.inner.visit_newtype_struct(Reader { inner, notes: self.notes })
    }

    fn visit_seq<A: SeqAccess<'de>>(self, inner: A) -> Result<V::Value, A::Error> {
        self.inner.visit_seq(Entries { inner, notes: self.notes, at: 0 })
    }

    fn visit_map<A: MapAccess<'de>>(self, inner: A) -> Result<V::Value, A::Error> {
        self.inner.visit_map(Fields { inner, notes: self.notes, key: String::new() })
    }

    fn visit_enum<A: EnumAccess<'de>>(self, inner: A) -> Result<V::Value, A::Error> {
        self.inner.visit_enum(Reader { inner, notes: self.notes })
    }
}

impl<'de, S: DeserializeSeed<'de>> DeserializeSeed<'de> for Reader<'_, S> {
    type Value = S::Value;

    fn deserialize<D: Deserializer<'de>>(self, inner: D) -> Result<S::Value, D::Error> {
        self.inner.deserialize(Reader { inner, notes: self.notes })
    }
}

struct Entries<'n, A> {
    inner: A,
    notes: &'n mut Notes,
    at: usize,
}

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for Entries<'_, A> {
    type Error = A::Error;

    fn next_element_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, A::Error> {
        let (inner, at) = (&mut self.inner, self.at);
        self.at += 1;
        self.notes.within(Step::Entry(at), |notes| inner.next_element_seed(Reader { inner: seed, notes }))
    }

    fn size_hint(&self) -> Option<usize> {
        self.inner.size_hint()
    }
}

struct Fields<'n, A> {
    inner: A,
    notes: &'n mut Notes,
    /// The one whose value is next.
    key: String,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Fields<'_, A> {
    type Error = A::Error;

    fn next_key_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<Option<S::Value>, A::Error> {
        let Some(key) = self.inner.next_key::<String>()? else { return Ok(None) };
        self.key.clone_from(&key);
        seed.deserialize(StringDeserializer::<A::Error>::new(key)).map(Some)
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, A::Error> {
        let (inner, key) = (&mut self.inner, std::mem::take(&mut self.key));
        self.notes.within(Step::Key(key), |notes| inner.next_value_seed(Reader { inner: seed, notes }))
    }

    fn size_hint(&self) -> Option<usize> {
        self.inner.size_hint()
    }
}

impl<'de, 'n, A: EnumAccess<'de>> EnumAccess<'de> for Reader<'n, A> {
    type Error = A::Error;
    type Variant = Reader<'n, A::Variant>;

    fn variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<(S::Value, Self::Variant), A::Error> {
        let (value, inner) = self.inner.variant_seed(seed)?;
        Ok((value, Reader { inner, notes: self.notes }))
    }
}

impl<'de, A: VariantAccess<'de>> VariantAccess<'de> for Reader<'_, A> {
    type Error = A::Error;

    fn unit_variant(self) -> Result<(), A::Error> {
        self.inner.unit_variant()
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value, A::Error> {
        self.inner.newtype_variant_seed(Reader { inner: seed, notes: self.notes })
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, A::Error> {
        self.inner.tuple_variant(len, Reader { inner: visitor, notes: self.notes })
    }

    fn struct_variant<V: Visitor<'de>>(self, fields: &'static [&'static str], visitor: V) -> Result<V::Value, A::Error> {
        self.inner.struct_variant(fields, Reader { inner: visitor, notes: self.notes })
    }
}
