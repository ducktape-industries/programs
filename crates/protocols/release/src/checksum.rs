//! A release's checksum: the sha256 of the lines naming its files, the network that issued it, that
//! network's validators then and its source, so whoever has the lines and the files works it out again.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::{Digest, Sha256};

use crate::Released;

/// A release's checksum with what it is made of: the release's files, the network that issued it,
/// that network's validators as it was published, and the source it was built from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Checksum {
    pub sum: [u8; 32],
    pub files: Vec<BlobId>,
    pub network: String,
    pub validators: Vec<Vec<u8>>,
    pub source: Option<String>,
}

impl Checksum {
    pub fn of(released: &Released, network: &str, mut validators: Vec<Vec<u8>>) -> Self {
        validators.sort();
        let files = released.what.blobs().iter().map(|code| code.blob).collect();
        let mut made = Self {
            sum: [0; 32],
            files,
            network: one_line(network),
            validators,
            source: released.source.as_deref().map(one_line),
        };
        made.sum = made.worked_out();
        made
    }

    pub fn worked_out(&self) -> [u8; 32] {
        Sha256::digest(self.lines()).into()
    }

    pub fn text(&self) -> String {
        format!("checksum {}\n{}", abi::hex(&self.sum), self.lines())
    }

    pub fn read(text: &str) -> Result<Self, String> {
        let (mut sum, mut network, mut source) = (None, None, None);
        let (mut files, mut validators) = (Vec::new(), Vec::new());
        let mut words = text.split_whitespace();
        while let Some(name) = words.next() {
            let value = match name {
                "source" => words.by_ref().collect::<Vec<_>>().join(" "),
                _ => words.next().unwrap_or_default().to_owned(),
            };
            let unread = || format!("this is no line of a checksum: {name} {value}");
            let is_repeated = match name {
                "checksum" => sum.replace(digest(&value).ok_or_else(unread)?).is_some(),
                "network" => network.replace(value).is_some(),
                "source" => source.replace(value).is_some(),
                "file" => {
                    files.push(file(&value).ok_or_else(unread)?);
                    false
                }
                "validator" => {
                    validators.push(unhex(&value).ok_or_else(unread)?);
                    false
                }
                _ => return Err(unread()),
            };
            if is_repeated {
                return Err(format!("this checksum names its {name} twice"));
            }
        }
        Ok(Self {
            sum: sum.ok_or("this text has no checksum line")?,
            files,
            network: network.ok_or("this checksum names no network")?,
            validators,
            source,
        })
    }

    fn lines(&self) -> String {
        let files = self.files.iter().map(|id| ("file", abi::hex(id.digest())));
        let network = [("network", self.network.clone())];
        let validators = self
            .validators
            .iter()
            .map(|key| ("validator", abi::hex(key)));
        let source = self.source.iter().map(|source| ("source", source.clone()));
        files
            .chain(network)
            .chain(validators)
            .chain(source)
            .map(|(name, value)| format!("{name} {value}\n"))
            .collect()
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn file(value: &str) -> Option<BlobId> {
    let bytes = unhex(value)?;
    let sha256 = <[u8; 32]>::try_from(bytes.as_slice()).map(BlobId::Sha256);
    let sha1 = <[u8; 20]>::try_from(bytes.as_slice()).map(BlobId::Sha1);
    sha256.or(sha1).ok()
}

fn digest(value: &str) -> Option<[u8; 32]> {
    unhex(value)?.try_into().ok()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.chars().map(|digit| Some(digit.to_digit(16)? as u8));
    let digits = digits.collect::<Option<Vec<_>>>()?;
    let bytes = digits.chunks(2).map(|pair| match pair {
        [high, low] => Some((high << 4) | low),
        _ => None,
    });
    bytes.collect()
}
