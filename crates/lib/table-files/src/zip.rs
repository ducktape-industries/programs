//! The packed folder an Excel file is: its files by name, read one at a time and written.
use std::collections::BTreeMap;
use std::io::{Read, Write};

use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};

const END: &[u8] = b"PK\x05\x06";
const END_LEN: usize = 22;
const LISTED: &[u8] = b"PK\x01\x02";
const LISTED_LEN: usize = 46;
const FILE: &[u8] = b"PK\x03\x04";
const FILE_LEN: usize = 30;
const AS_IT_IS: u16 = 0;
const DEFLATED: u16 = 8;
/// Names are UTF-8.
const NAMES: u16 = 0x0800;
/// 1 January 1980, the first day a packed file can say.
const NO_DAY: u16 = 0x0021;

struct Packed<'a> {
    method: u16,
    bytes: &'a [u8],
}

pub(crate) struct Folder<'a> {
    files: BTreeMap<String, Packed<'a>>,
}

fn small(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn large(bytes: &[u8], at: usize) -> Option<usize> {
    let bytes = bytes.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(u32::from_le_bytes(bytes)).ok()
}

impl<'a> Folder<'a> {
    pub(crate) fn read(bytes: &'a [u8]) -> Option<Folder<'a>> {
        let ends = bytes.windows(END.len()).rposition(|four| four == END)?;
        let end = bytes.get(ends..ends + END_LEN)?;
        let count = small(end, 10)?;
        let mut at = large(end, 16)?;
        let mut files = BTreeMap::new();
        for _ in 0..count {
            let listed = bytes.get(at..)?;
            if !listed.starts_with(LISTED) {
                return None;
            }
            let method = small(listed, 10)?;
            let len = large(listed, 20)?;
            let of_name = usize::from(small(listed, 28)?);
            let more = usize::from(small(listed, 30)?) + usize::from(small(listed, 32)?);
            let name = listed.get(LISTED_LEN..LISTED_LEN + of_name)?;
            let file = bytes.get(large(listed, 42)?..)?;
            if !file.starts_with(FILE) {
                return None;
            }
            let head = FILE_LEN + usize::from(small(file, 26)?) + usize::from(small(file, 28)?);
            let packed = Packed {
                method,
                bytes: file.get(head..head + len)?,
            };
            files.insert(String::from_utf8_lossy(name).to_lowercase(), packed);
            at += LISTED_LEN + of_name + more;
        }
        Some(Folder { files })
    }

    /// A file's words, by its name in any case.
    pub(crate) fn words(&self, name: &str) -> Option<String> {
        let file = self.files.get(&name.to_lowercase())?;
        let mut bytes = Vec::new();
        match file.method {
            AS_IT_IS => bytes.extend_from_slice(file.bytes),
            DEFLATED => {
                DeflateDecoder::new(file.bytes)
                    .read_to_end(&mut bytes)
                    .ok()?;
            }
            _ => return None,
        }
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
        String::from_utf8(bytes.to_vec()).ok()
    }
}

/// The files, packed in this order.
pub(crate) fn packed(files: &[(&str, String)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut listed = Vec::new();
    for (name, words) in files {
        let mut crc = Crc::new();
        crc.update(words.as_bytes());
        let mut deflated = DeflateEncoder::new(Vec::new(), Compression::fast());
        let written = deflated.write_all(words.as_bytes());
        let bytes = written.and_then(|()| deflated.finish());
        let bytes = bytes.expect("a packer that writes to memory");
        let mut about = Vec::new();
        for short in [20, NAMES, DEFLATED, 0, NO_DAY] {
            about.extend_from_slice(&short.to_le_bytes());
        }
        for long in [crc.sum(), bytes.len() as u32, words.len() as u32] {
            about.extend_from_slice(&long.to_le_bytes());
        }
        for short in [name.len() as u16, 0] {
            about.extend_from_slice(&short.to_le_bytes());
        }
        let stands = out.len() as u32;
        out.extend_from_slice(FILE);
        out.extend_from_slice(&about);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&bytes);
        listed.extend_from_slice(LISTED);
        listed.extend_from_slice(&20u16.to_le_bytes());
        listed.extend_from_slice(&about);
        listed.extend_from_slice(&[0; 10]);
        listed.extend_from_slice(&stands.to_le_bytes());
        listed.extend_from_slice(name.as_bytes());
    }
    let (count, start) = (files.len() as u16, out.len() as u32);
    out.extend_from_slice(&listed);
    out.extend_from_slice(END);
    for short in [0, 0, count, count] {
        out.extend_from_slice(&short.to_le_bytes());
    }
    for long in [listed.len() as u32, start] {
        out.extend_from_slice(&long.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}
