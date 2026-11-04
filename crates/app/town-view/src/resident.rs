//! Authenticated resident metadata. This consumer uses only greeting and placement.
//! The image descriptor remains part of the stored format; no image is read.
use serde::{Deserialize, Serialize};

pub const RIG: &str = "town-192-96-v1";
const MAX_FRAME_BYTES: u32 = 1_048_576;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRef {
    pub sha256: String,
    pub bytes: u32,
}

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Resident,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Still,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format_version: u16,
    pub owner: u64,
    pub role: Role,
    pub mode: Mode,
    pub rig: String,
    pub idle_down: FrameRef,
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
        if self.rig != RIG {
            return Err("Unsupported resident rig".into());
        }
        if self.idle_down.sha256.len() != 64
            || !self
                .idle_down
                .sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("Invalid resident content ID".into());
        }
        if self.idle_down.sha256.bytes().all(|b| b == b'0') {
            return Err("Empty resident content ID".into());
        }
        if !(8..=MAX_FRAME_BYTES).contains(&self.idle_down.bytes) {
            return Err("Resident frame length out of bounds".into());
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
