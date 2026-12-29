//! Splits a `text/event-stream` answer into its events as its pieces arrive: an event is its lines as
//! received, up to the blank line that ends it. One that grows past what a block carries is refused.
use abi::BLOCK_BYTES;
use borsh::{BorshDeserialize, BorshSerialize};

use crate::{Error, capacity};

#[derive(Debug, Default, BorshSerialize, BorshDeserialize)]
pub struct EventSplitter {
    buffer: Vec<u8>,
    line: usize,
    searched: usize,
}

enum Scan {
    Arriving,
    Ended,
}

impl EventSplitter {
    pub fn push(&mut self, piece: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
        self.buffer.extend_from_slice(piece);
        let events = self.split(Scan::Arriving);
        match self.buffer.len() > BLOCK_BYTES {
            true => Err(capacity(format!(
                "one event goes on past {BLOCK_BYTES} bytes, more than a block carries"
            ))),
            false => Ok(events),
        }
    }

    pub fn finish(mut self) -> Vec<Vec<u8>> {
        self.split(Scan::Ended)
    }

    fn split(&mut self, scan: Scan) -> Vec<Vec<u8>> {
        let mut events = Vec::new();
        let mut taken = 0;
        while let Some((at, after)) = self.terminator(&scan) {
            let blank = at == self.line;
            if blank {
                let lines = &self.buffer[taken..self.line];
                let an_event = !lines.is_empty();
                if an_event {
                    events.push(lines.to_vec());
                }
                taken = after;
            }
            self.line = after;
        }
        self.buffer.drain(..taken);
        self.line -= taken;
        self.searched -= taken;
        events
    }

    fn terminator(&mut self, scan: &Scan) -> Option<(usize, usize)> {
        let unread = &self.buffer[self.searched..];
        let ending = |byte: &u8| matches!(byte, b'\n' | b'\r');
        self.searched += unread.iter().position(ending).unwrap_or(unread.len());
        let at = self.searched;
        let width = match (&self.buffer[at..], scan) {
            ([], _) | ([b'\r'], Scan::Arriving) => return None,
            ([b'\r', b'\n', ..], _) => 2,
            _ => 1,
        };
        self.searched += width;
        Some((at, self.searched))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_split_at_blank_lines_whatever_ends_a_line_and_wherever_a_piece_does() {
        let mut split = EventSplitter::default();
        assert!(split.push(b"event: a\ndata: 1").unwrap().is_empty());
        let events = split.push(b"\n\nevent: b\r\n\r\n:").unwrap();
        let two = [b"event: a\ndata: 1\n".to_vec(), b"event: b\r\n".to_vec()];
        assert_eq!(events, two);
        let events = split.push(b" keep\n\n\nevent: c\r").unwrap();
        assert_eq!(events, [b": keep\n".to_vec()]);
        assert!(split.push(b"\n").unwrap().is_empty());
        let events = split.push(b"\rdata: tail").unwrap();
        assert_eq!(events, [b"event: c\r\n".to_vec()]);
        assert!(split.finish().is_empty());
    }

    #[test]
    fn a_line_that_goes_on_is_searched_once_however_small_its_pieces() {
        let mut split = EventSplitter::default();
        let line = b"data: a line that goes on";
        for (at, byte) in line.iter().enumerate() {
            assert!(split.push(&[*byte]).unwrap().is_empty());
            assert_eq!(split.searched, at + 1);
        }
        assert!(split.push(b"\r").unwrap().is_empty());
        assert_eq!(split.searched, line.len());
        assert!(split.push(b"\n\r").unwrap().is_empty());
        let events = split.push(b"\n:").unwrap();
        assert_eq!(events, [[line.as_slice(), b"\r\n"].concat()]);
        assert_eq!((split.buffer.len(), split.searched), (1, 1));
    }

    #[test]
    fn events_go_on_past_what_a_block_carries_and_one_event_does_not() {
        let mut split = EventSplitter::default();
        let half = [vec![b'a'; BLOCK_BYTES / 2], b"\n\n".to_vec()].concat();
        for _ in 0..3 {
            assert_eq!(split.push(&half).unwrap().len(), 1);
        }
        assert!(split.push(&vec![b'a'; BLOCK_BYTES]).unwrap().is_empty());
        let refusal = split.push(b"a").unwrap_err();
        assert_eq!(refusal.code, crate::code::CAPACITY);
    }
}
