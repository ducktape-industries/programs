//! What a command writes, cut into its lines.
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Lines {
    read: u64,
    /// Where the line that was read last begins.
    begins: u64,
    line: Vec<u8>,
}

impl Lines {
    pub(crate) fn past(read: u64) -> Lines {
        Lines {
            read,
            ..Lines::default()
        }
    }

    pub(crate) fn begins(&self) -> u64 {
        self.begins
    }

    /// How much of it was read, up to the end of a line.
    pub(crate) fn read(&self) -> u64 {
        self.read
    }

    /// How many bytes of it were heard.
    pub(crate) fn heard(&self) -> u64 {
        self.read + self.line.len() as u64
    }

    /// Hears what it wrote past that many bytes, of which some may have been heard.
    pub(crate) fn hears(&mut self, past: u64, bytes: Vec<u8>) {
        let heard_before = (self.heard() - past) as usize;
        self.line.extend(bytes.into_iter().skip(heard_before));
    }

    /// The next line that is whole. Some agents write their log there, which says nothing in the protocol
    /// and is passed over.
    pub(crate) fn next(&mut self) -> Option<Value> {
        while let Some(end) = self.line.iter().position(|byte| *byte == b'\n') {
            let rest = self.line.split_off(end + 1);
            let line = std::mem::replace(&mut self.line, rest);
            self.begins = self.read;
            self.read += line.len() as u64;
            if let Ok(said) = serde_json::from_str(&String::from_utf8_lossy(&line)) {
                return Some(said);
            }
        }
        None
    }
}
