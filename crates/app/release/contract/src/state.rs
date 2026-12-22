use crate::{Answered, Arrival, Follow, LinkId, Note, Published};
use store::{Map, Set};

pub const PUBLISHED: Map<(String, u64), Published> = Map::new("published/");
pub const SUBSCRIBERS: Set<(String, LinkId)> = Set::new("subscribers/");
pub const ANSWERS: Map<(String, LinkId, String), Answered> = Map::new("answers/");

pub const FOLLOWS: Map<(LinkId, String), Follow> = Map::new("follows/");
pub const SOURCES: Map<String, (LinkId, String)> = Map::new("sources/");
pub const ARRIVALS: Map<u64, Arrival> = Map::new("arrivals/");
pub const LATEST: Map<String, u64> = Map::new("latest/");

pub const NOTES: Map<Vec<u8>, Note> = Map::new("notes/");
