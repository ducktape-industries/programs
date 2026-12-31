//! A ZIP archive put together of what is packed already. The zip crate reads ours like any other,
//! but packs whatever it writes itself, and a draw is to pack no more than what it touched.
use std::io;

use super::parts::Packed;

/// The first version of the format there is a packed file in.
const VERSION: u16 = 20;
const AS_IT_IS: u16 = 0;
const DEFLATED: u16 = 8;
/// The names are UTF-8.
const NAMED: u16 = 1 << 11;
/// Midnight, the first of January 1980, which the format counts from.
const UNDATED: [u8; 4] = [0, 0, 0x21, 0];

#[derive(Default)]
pub(super) struct Archive {
    bytes: Vec<u8>,
    /// What stands at the end and says where each file is.
    listed: Vec<u8>,
    files: u16,
}

fn told(count: usize) -> io::Result<[u8; 4]> {
    let count = u32::try_from(count).map_err(|_| {
        let most = "a canvas's file is less than four gigabytes long";
        io::Error::other(most)
    })?;
    Ok(count.to_le_bytes())
}

impl Archive {
    /// Puts a file in as it is.
    pub fn keeps(&mut self, path: &str, bytes: &[u8]) -> io::Result<()> {
        self.adds(path, AS_IT_IS, crc32fast::hash(bytes), bytes.len(), bytes)
    }

    pub fn takes(&mut self, path: &str, packed: &Packed) -> io::Result<()> {
        let Packed { bytes, crc, size } = packed;
        self.adds(path, DEFLATED, *crc, *size, bytes)
    }

    fn adds(
        &mut self,
        path: &str,
        method: u16,
        crc: u32,
        size: usize,
        packed: &[u8],
    ) -> io::Result<()> {
        let named = u16::try_from(path.len()).map_err(io::Error::other)?;
        // The same before the file itself and in the list at the end.
        let said = [
            &VERSION.to_le_bytes()[..],
            &NAMED.to_le_bytes(),
            &method.to_le_bytes(),
            &UNDATED,
            &crc.to_le_bytes(),
            &told(packed.len())?,
            &told(size)?,
            &named.to_le_bytes(),
            // Nothing more of it.
            &[0; 2],
        ]
        .concat();
        let at = told(self.bytes.len())?;
        self.listed.extend(b"PK\x01\x02");
        self.listed.extend(VERSION.to_le_bytes());
        self.listed.extend(&said);
        // No remark, on the first disk, and nothing a system would set of a file.
        self.listed.extend([0; 10]);
        self.listed.extend(at);
        self.listed.extend(path.as_bytes());
        self.bytes.extend(b"PK\x03\x04");
        self.bytes.extend(said);
        self.bytes.extend(path.as_bytes());
        self.bytes.extend(packed);
        self.files = (self.files.checked_add(1))
            .ok_or_else(|| io::Error::other("a canvas's file holds less than 65,536 others"))?;
        Ok(())
    }

    pub fn finish(mut self) -> io::Result<Vec<u8>> {
        let (at, long) = (told(self.bytes.len())?, told(self.listed.len())?);
        self.bytes.extend(self.listed);
        self.bytes.extend(b"PK\x05\x06");
        // All of it is on one disk.
        self.bytes.extend([0; 4]);
        self.bytes.extend(self.files.to_le_bytes());
        self.bytes.extend(self.files.to_le_bytes());
        self.bytes.extend(long);
        self.bytes.extend(at);
        self.bytes.extend([0; 2]);
        Ok(self.bytes)
    }
}
