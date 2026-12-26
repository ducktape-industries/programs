//! How far each of a program's walks over its older rows has come, under the walk's name. `moves`
//! keeps the place; a packed table reads the place of the walk that packs it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Map;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum MoveReached {
    Cursor(Vec<u8>),
    End,
}

pub const REACHED: Map<String, MoveReached> = Map::new(program::schema::WALKED);
