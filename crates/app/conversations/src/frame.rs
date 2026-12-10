//! What a conversation's view and the view framing it say through the embed, in borsh: `Given`,
//! `ThreadOpen` answered `ThreadOpened`, `Shown`, and `RowsAsk` answered `Rows`, a page of rows
//! with the place it `reached` in the embedder's order; a field is only appended, read by prefix.
use borsh::io::{Read, Result, Write};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::Address;

pub fn decode<T: BorshDeserialize>(body: &[u8]) -> Option<T> {
    T::deserialize(&mut &body[..]).ok()
}

pub fn encode<T: BorshSerialize>(body: &T) -> Vec<u8> {
    borsh::to_vec(body).expect("a frame body writes to memory")
}

fn each<T: BorshSerialize>(items: &[T]) -> Vec<Vec<u8>> {
    items.iter().map(encode).collect()
}

fn known<T: BorshDeserialize>(each: Vec<Vec<u8>>) -> Vec<T> {
    each.iter().map(Vec::as_slice).filter_map(decode).collect()
}

pub const THREAD_OPEN: &str = "conversations.thread.open";

pub const SHOWN: &str = "conversations.shown";

pub const ROWS: &str = "conversations.rows";

#[derive(BorshSerialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub entry: Option<u64>,
    pub rows: Option<u64>,
}

impl BorshDeserialize for Given {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let entry = Option::<u64>::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let rows = decode::<Option<u64>>(&rest).flatten();
        Ok(Given { entry, rows })
    }
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct ThreadOpen {
    pub at: Address,
    pub root: u64,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadOpened {
    Opened,
    Below,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub at: Address,
    pub read_to: Option<u64>,
    pub threads: Vec<(u64, u64)>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct RowsAsk {
    pub since: Option<u64>,
    pub after: Option<Vec<u8>>,
    pub limit: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub items: Vec<Row>,
    pub next: Option<Vec<u8>>,
    pub reached: Option<u64>,
}

impl BorshSerialize for Rows {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        each(&self.items).serialize(writer)?;
        self.next.serialize(writer)?;
        self.reached.serialize(writer)
    }
}

impl BorshDeserialize for Rows {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let items = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        let next = Option::<Vec<u8>>::deserialize_reader(reader)?;
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest)?;
        let reached = decode::<Option<u64>>(&rest).flatten();
        Ok(Rows {
            items,
            next,
            reached,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub time: u64,
    pub actors: Vec<u64>,
    pub pieces: Vec<Piece>,
    pub link: Option<String>,
    pub details: Vec<Vec<Piece>>,
}

impl BorshSerialize for Row {
    fn serialize<W: Write>(&self, writer: &mut W) -> Result<()> {
        self.key.serialize(writer)?;
        self.time.serialize(writer)?;
        self.actors.serialize(writer)?;
        each(&self.pieces).serialize(writer)?;
        self.link.serialize(writer)?;
        let details: Vec<Vec<Vec<u8>>> = self.details.iter().map(Vec::as_slice).map(each).collect();
        details.serialize(writer)
    }
}

impl BorshDeserialize for Row {
    fn deserialize_reader<R: Read>(reader: &mut R) -> Result<Self> {
        let key = String::deserialize_reader(reader)?;
        let time = u64::deserialize_reader(reader)?;
        let actors = Vec::<u64>::deserialize_reader(reader)?;
        let pieces = known(Vec::<Vec<u8>>::deserialize_reader(reader)?);
        let link = Option::<String>::deserialize_reader(reader)?;
        let details = Vec::<Vec<Vec<u8>>>::deserialize_reader(reader)?;
        let details = details.into_iter().map(known).collect();
        Ok(Row {
            key,
            time,
            actors,
            pieces,
            link,
            details,
        })
    }
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Strong(String),
    State { text: String, tone: Tone },
    Count { n: u64, label: String, tone: Tone },
    Grid(Vec<(String, Tone)>),
    Link { text: String, href: String },
    Account(u64),
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Good,
    Warning,
    Danger,
    Quiet,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_given_from_before_rows_reads_with_none_and_one_with_rows_reads_whole() {
        let before = borsh::to_vec(&Some(7u64)).unwrap();
        let read = decode::<Given>(&before).unwrap();
        assert_eq!(
            read,
            Given {
                entry: Some(7),
                rows: None
            }
        );
        let now = Given {
            entry: None,
            rows: Some(3),
        };
        assert_eq!(decode::<Given>(&encode(&now)), Some(now));
    }

    #[test]
    fn a_reader_of_entry_alone_reads_a_given_with_rows() {
        let now = encode(&Given {
            entry: Some(2),
            rows: Some(9),
        });
        assert_eq!(decode::<Option<u64>>(&now), Some(Some(2)));
    }

    #[test]
    fn a_row_or_piece_its_reader_cannot_read_is_skipped_and_an_appended_field_left_unread() {
        let later_piece = vec![200, 1, 2, 3];
        let text = encode(&Piece::Text("known".into()));
        let details: Vec<Vec<Vec<u8>>> = Vec::new();
        let fields = (
            "a".to_string(),
            5u64,
            Vec::<u64>::new(),
            vec![later_piece, text],
            None::<String>,
            details,
        );
        let mut row = encode(&fields);
        row.extend_from_slice(&[9, 9]);
        let later_row = vec![1, 2, 3];
        let rows = encode(&(vec![row, later_row], None::<Vec<u8>>));
        let read = decode::<Rows>(&rows).expect("the rows read");
        let known = Row {
            key: "a".into(),
            time: 5,
            pieces: vec![Piece::Text("known".into())],
            ..Row::default()
        };
        assert_eq!(read.items, [known]);
    }

    #[test]
    fn rows_go_and_come_back_whole() {
        let rows = Rows {
            items: vec![Row {
                key: "checks@dd75c25".into(),
                time: 9,
                actors: vec![37],
                pieces: vec![
                    Piece::Strong("programs #1606".into()),
                    Piece::Count {
                        n: 3,
                        label: "passed".into(),
                        tone: Tone::Good,
                    },
                    Piece::Grid(vec![("crates".into(), Tone::Danger)]),
                ],
                link: Some("duck://duckpond-725bcad1/forge/programs/change/1606".into()),
                details: vec![vec![Piece::Text("crates: failed".into())]],
            }],
            next: Some(vec![1]),
            reached: Some(4),
        };
        assert_eq!(decode::<Rows>(&encode(&rows)), Some(rows));
    }

    #[test]
    fn rows_from_before_reached_read_with_none_and_a_reader_before_it_reads_them_whole() {
        let rows = Rows {
            items: Vec::new(),
            next: Some(vec![2]),
            reached: Some(5),
        };
        let before = encode(&(Vec::<Vec<u8>>::new(), Some(vec![2u8])));
        assert_eq!(
            decode::<Rows>(&before),
            Some(Rows {
                reached: None,
                ..rows.clone()
            })
        );
        type Before = (Vec<Vec<u8>>, Option<Vec<u8>>);
        let old = decode::<Before>(&encode(&rows));
        assert_eq!(old, Some((Vec::new(), Some(vec![2]))));
    }
}
