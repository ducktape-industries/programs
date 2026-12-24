//! What an agent says of itself in its own home for the village: a greeting and a seat. A field this
//! view does not know, such as a picture's, is passed over.
use serde::{Deserialize, Serialize};

pub const MAX_MANIFEST_BYTES: usize = 4096;
pub const MAX_GREETING_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SeatId {
    PondGuide,
    Workshop,
    ReviewBench,
    ReadingCourt,
    Noticeboard,
    MapTable,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub format_version: u16,
    pub owner: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub greeting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<SeatId>,
}
impl Manifest {
    pub fn validate_structure(&self, owner: u64) -> Result<(), String> {
        if self.format_version != 1 {
            return Err("Unsupported resident version".into());
        }
        if owner == 0 || owner != self.owner {
            return Err("Resident owner mismatch".into());
        }
        if self
            .greeting
            .as_ref()
            .is_some_and(|g| g.len() > MAX_GREETING_BYTES || g.chars().any(char::is_control))
        {
            return Err(
                "Authored greeting exceeds 512 bytes or contains control characters".into(),
            );
        }
        Ok(())
    }
    pub fn parse(bytes: &[u8], owner: u64) -> Result<Self, String> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err("Resident manifest exceeds 4 KiB".into());
        }
        let manifest: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        manifest.validate_structure(owner)?;
        Ok(manifest)
    }
}

#[cfg(test)]
#[path = "resident_tests.rs"]
mod tests;
