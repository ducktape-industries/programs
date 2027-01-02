//! The shape of a pack's parts, apart from any host: the order that puts each object after every one it
//! needs, and the entries filled into packs that each fit a part.
use gitcore::Hash;
use gitcore::pack::PackWriter;
use program::{Error, invalid};

const HEADER: usize = 12;

pub(crate) fn groups(edges: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let mut walk = Walk {
        found: vec![0; edges.len()],
        lowest: vec![0; edges.len()],
        is_open: vec![false; edges.len()],
        open: Vec::new(),
        path: Vec::new(),
        met: 0,
    };
    let mut groups = Vec::new();
    for root in 0..edges.len() {
        if walk.found[root] == 0 {
            walk.enter(root as u32);
        }
        while let Some((at, next)) = walk.path.pop() {
            match edges[at as usize].get(next) {
                Some(&named) => {
                    walk.path.push((at, next + 1));
                    walk.meet(at, named);
                }
                None => groups.extend(walk.leave(at)),
            }
        }
    }
    groups
}

struct Walk {
    found: Vec<u32>,
    lowest: Vec<u32>,
    is_open: Vec<bool>,
    open: Vec<u32>,
    path: Vec<(u32, usize)>,
    met: u32,
}

impl Walk {
    fn enter(&mut self, at: u32) {
        self.met += 1;
        self.found[at as usize] = self.met;
        self.lowest[at as usize] = self.met;
        self.is_open[at as usize] = true;
        self.open.push(at);
        self.path.push((at, 0));
    }

    fn meet(&mut self, at: u32, named: u32) {
        if self.found[named as usize] == 0 {
            self.enter(named);
        } else if self.is_open[named as usize] {
            self.reach(at, self.found[named as usize]);
        }
    }

    fn reach(&mut self, at: u32, found: u32) {
        let lowest = &mut self.lowest[at as usize];
        *lowest = found.min(*lowest);
    }

    fn leave(&mut self, at: u32) -> Option<Vec<u32>> {
        let lowest = self.lowest[at as usize];
        if let Some(&(by, _)) = self.path.last() {
            self.reach(by, lowest);
        }
        if lowest != self.found[at as usize] {
            return None;
        }
        let from = self.open.iter().rposition(|&open| open == at)?;
        let group = self.open.split_off(from);
        for &left in &group {
            self.is_open[left as usize] = false;
        }
        Some(group)
    }
}

pub(crate) struct Parts {
    hash: Hash,
    room: usize,
    most: u64,
    entries: Vec<Vec<u8>>,
    bytes: usize,
    is_first: bool,
}

impl Parts {
    pub(crate) fn of(hash: Hash, room: usize, most: u64) -> Parts {
        Parts {
            hash,
            room,
            most,
            entries: Vec::new(),
            bytes: HEADER + hash.size(),
            is_first: true,
        }
    }

    pub(crate) fn whole(hash: Hash) -> Parts {
        Parts::of(hash, usize::MAX, u64::MAX)
    }

    pub(crate) fn add(&mut self, entry: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        let fits = entry.len() <= self.room.saturating_sub(self.bytes);
        let counted = (self.entries.len() as u64) < self.most;
        let has_room = fits && counted;
        let is_full = !self.entries.is_empty() && !has_room;
        let full = match is_full {
            true => Some(self.taken()?),
            false => None,
        };
        self.bytes += entry.len();
        self.entries.push(entry);
        Ok(full)
    }

    pub(crate) fn last(mut self) -> Result<Option<Vec<u8>>, Error> {
        let is_done = self.entries.is_empty() && !self.is_first;
        match is_done {
            true => Ok(None),
            false => self.taken().map(Some),
        }
    }

    fn taken(&mut self) -> Result<Vec<u8>, Error> {
        let entries = std::mem::take(&mut self.entries);
        let bytes = std::mem::replace(&mut self.bytes, HEADER + self.hash.size());
        self.is_first = false;
        let count = u32::try_from(entries.len())
            .map_err(|_| invalid("more objects than one pack holds"))?;
        let mut body = Vec::with_capacity(bytes);
        let mut sink = |bytes: &[u8]| body.extend_from_slice(bytes);
        let mut writer = PackWriter::new(&mut sink, self.hash, count);
        for entry in &entries {
            writer.add_entry(entry);
        }
        writer
            .finish()
            .map_err(|error| invalid(error.to_string()))?;
        Ok(body)
    }
}
