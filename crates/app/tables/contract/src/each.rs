//! A list whose things may gain fields and kinds after a reader of it was built: each is sent and kept
//! in an `Open` of its own, so that a reader passes over the ones it can't read and goes on. One that
//! writes the list back writes whatever it left alone as it came, with all that it can't read in it.
use std::collections::BTreeMap;
use std::io::{Read, Write};

use abi::open::Open;
use borsh::schema::{Declaration, Definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone)]
pub struct Each<T> {
    read: Vec<T>,
    /// All of them as they came, those this reader was built too early to read among them.
    came: Vec<Open<T>>,
}

impl<T: BorshDeserialize> Each<T> {
    /// The ones it can't read, by their places.
    fn unread(&self) -> impl Iterator<Item = (usize, &Open<T>)> {
        let came = self.came.iter().enumerate();
        came.filter(|(_, open)| open.read().is_none())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Each<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.read.fmt(f)
    }
}

impl<T: BorshDeserialize + PartialEq> PartialEq for Each<T> {
    fn eq(&self, other: &Each<T>) -> bool {
        self.read == other.read && self.unread().eq(other.unread())
    }
}

impl<T: BorshDeserialize + Eq> Eq for Each<T> {}

impl<T> Default for Each<T> {
    fn default() -> Each<T> {
        Each::from(Vec::new())
    }
}

impl<T> From<Vec<T>> for Each<T> {
    fn from(read: Vec<T>) -> Each<T> {
        let came = Vec::new();
        Each { read, came }
    }
}

impl<T> FromIterator<T> for Each<T> {
    fn from_iter<I: IntoIterator<Item = T>>(of: I) -> Each<T> {
        Each::from(Vec::from_iter(of))
    }
}

impl<T> std::ops::Deref for Each<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        &self.read
    }
}

impl<T> std::ops::DerefMut for Each<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.read
    }
}

impl<T> IntoIterator for Each<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.read.into_iter()
    }
}

impl<'e, T> IntoIterator for &'e Each<T> {
    type Item = &'e T;
    type IntoIter = std::slice::Iter<'e, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.read.iter()
    }
}

impl<T: BorshSerialize + BorshDeserialize + PartialEq> BorshSerialize for Each<T> {
    fn serialize<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        let came = self.came.iter().map(|open| (open.read(), open));
        let came: Vec<(Option<T>, &Open<T>)> = came.collect();
        let goes = self.read.iter().map(|value| {
            let mut left_alone = came.iter().filter(|(read, _)| read.as_ref() == Some(value));
            let as_it_came = left_alone.next().map(|(_, open)| Open::clone(open));
            as_it_came.unwrap_or_else(|| Open::of(value))
        });
        let mut goes: Vec<Open<T>> = goes.collect();
        for (place, unread) in self.unread() {
            goes.insert(place.min(goes.len()), unread.clone());
        }
        goes.serialize(writer)
    }
}

impl<T: BorshDeserialize> BorshDeserialize for Each<T> {
    fn deserialize_reader<R: Read>(reader: &mut R) -> std::io::Result<Each<T>> {
        let came = Vec::<Open<T>>::deserialize_reader(reader)?;
        let read = came.iter().filter_map(Open::read).collect();
        Ok(Each { read, came })
    }
}

impl<T: BorshSchema> BorshSchema for Each<T> {
    fn add_definitions_recursively(definitions: &mut BTreeMap<Declaration, Definition>) {
        Vec::<Open<T>>::add_definitions_recursively(definitions);
    }

    fn declaration() -> Declaration {
        Vec::<Open<T>>::declaration()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Column, Kind};

    #[derive(BorshSerialize)]
    struct GrownColumn {
        column: Column,
        made_here: Option<u64>,
    }

    fn named(name: &str) -> Column {
        Column {
            name: name.into(),
            kind: Kind::Link,
            ..Column::default()
        }
    }

    /// What a later build sends: a column as it was, one with a field more and one of a new kind.
    fn sent() -> Vec<Open<Column>> {
        let grown = GrownColumn {
            column: named("Phone"),
            made_here: Some(3),
        };
        vec![
            Open::carried(vec![1, 0]),
            Open::of(&named("Name")),
            Open::carried(abi::encode(&grown)),
        ]
    }

    #[test]
    fn a_reader_built_earlier_goes_past_a_new_field_and_past_one_it_cannot_read() {
        let read: Each<Column> = abi::decode(&abi::encode(&sent())).unwrap();
        assert_eq!(*read, [named("Name"), named("Phone")]);
        let own: Each<Column> = vec![named("Name")].into();
        assert_eq!(
            abi::decode::<Each<Column>>(&abi::encode(&own)).unwrap(),
            own
        );
    }

    #[test]
    fn what_a_writer_left_alone_goes_back_as_it_came() {
        let mut read: Each<Column> = abi::decode(&abi::encode(&sent())).unwrap();
        assert_eq!(abi::encode(&read), abi::encode(&sent()));
        read[0].name = "Customer".into();
        read.push(named("Website"));
        let mut goes = sent();
        goes[1] = Open::of(&named("Customer"));
        goes.push(Open::of(&named("Website")));
        assert_eq!(abi::encode(&read), abi::encode(&goes));
    }
}
