//! A struct read from one map and, for each field that map lacks, from another: how a newer build
//! reads a state an older one wrote, its own defaults standing for what was added since.
use std::collections::BTreeSet;
use std::fmt;

use serde::Deserializer;
use serde::de::{DeserializeSeed, Error as _, IntoDeserializer, MapAccess, SeqAccess, Visitor};

use super::read::{Error, Reader};

pub(super) struct Filled<'r, 'de> {
    pub from: &'r mut Reader<'de>,
    pub defaults: &'r mut Reader<'de>,
}

impl<'de> Deserializer<'de> for Filled<'_, 'de> {
    type Error = Error;

    fn is_human_readable(&self) -> bool {
        self.from.is_human_readable()
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let Self { from, defaults } = self;
        from.deserialize_struct(name, fields, Fields { visitor, defaults })
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        let Self { from, defaults } = self;
        from.deserialize_map(Fields { visitor, defaults })
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.from.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.from.deserialize_option(visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.from.deserialize_unit_struct(name, visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.from.deserialize_newtype_struct(name, visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.from.deserialize_enum(name, variants, visitor)
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit seq
        tuple tuple_struct identifier ignored_any
    }
}

struct Fields<'r, 'de, V> {
    visitor: V,
    defaults: &'r mut Reader<'de>,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for Fields<'_, 'de, V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.visitor.expecting(formatter)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<V::Value, A::Error> {
        self.visitor.visit_seq(seq)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<V::Value, A::Error> {
        let Self { visitor, defaults } = self;
        let both = Both { visitor, map };
        defaults.deserialize_map(both).map_err(A::Error::custom)
    }
}

struct Both<V, A> {
    visitor: V,
    map: A,
}

impl<'de, V: Visitor<'de>, A: MapAccess<'de>> Visitor<'de> for Both<V, A> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.visitor.expecting(formatter)
    }

    fn visit_map<B: MapAccess<'de>>(self, defaults: B) -> Result<V::Value, B::Error> {
        let Self { visitor, map } = self;
        visitor.visit_map(Chained {
            map,
            defaults,
            named: BTreeSet::new(),
            in_defaults: false,
        })
    }
}

struct Chained<A, B> {
    map: A,
    defaults: B,
    named: BTreeSet<String>,
    in_defaults: bool,
}

impl<'de, A: MapAccess<'de>, B: MapAccess<'de>> Chained<A, B> {
    fn next_name(&mut self) -> Result<Option<String>, B::Error> {
        if !self.in_defaults {
            let name = self.map.next_key::<String>().map_err(B::Error::custom)?;
            if let Some(name) = name {
                self.named.insert(name.clone());
                return Ok(Some(name));
            }
            self.in_defaults = true;
        }
        while let Some(name) = self.defaults.next_key::<String>()? {
            if !self.named.contains(&name) {
                return Ok(Some(name));
            }
            self.defaults.next_value::<serde::de::IgnoredAny>()?;
        }
        Ok(None)
    }
}

impl<'de, A: MapAccess<'de>, B: MapAccess<'de>> MapAccess<'de> for Chained<A, B> {
    type Error = B::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, B::Error> {
        let name = self.next_name()?;
        name.map(|name| seed.deserialize(name.into_deserializer()))
            .transpose()
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, B::Error> {
        match self.in_defaults {
            true => self.defaults.next_value_seed(seed),
            false => self.map.next_value_seed(seed).map_err(B::Error::custom),
        }
    }
}
