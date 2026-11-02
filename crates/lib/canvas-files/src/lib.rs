//! Where a canvas lives in files: a Grida document's room, named by its path, and the previews its
//! viewer keeps of each frame, a picture and an index the canvas view writes and chat reads.
use serde::{Deserialize, Serialize};

pub const FOLDER: &str = "/shared/grida/";
pub const EXTENSION: &str = "grida";
pub const PREVIEWS: &str = "/shared/grida/.previews/";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Previews {
    pub clock: u64,
    pub frames: Vec<Preview>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub id: String,
    pub name: String,
    pub scene: String,
    pub picture: Option<String>,
    #[serde(default)]
    pub stamp: String,
}

pub fn room_at(path: &str) -> Option<String> {
    let suffix = format!(".{EXTENSION}");
    let stem = (path.strip_prefix(FOLDER)).and_then(|name| name.strip_suffix(suffix.as_str()));
    let plain = |stem: &str| {
        let named = !stem.is_empty() && !stem.starts_with('_');
        named && (stem.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    match stem {
        Some(stem) if plain(stem) => Some(stem.to_owned()),
        _ => (path.starts_with('/') && path.ends_with(suffix.as_str()))
            .then(|| format!("_{}", hex(path))),
    }
}

pub fn index_of(room: &str) -> String {
    format!("{PREVIEWS}{room}.json")
}

pub fn picture_of(room: &str, frame: &str) -> String {
    format!("{PREVIEWS}{room}/{}.png", hex(frame))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_the_folder_is_its_stem_and_any_other_its_path_in_hex() {
        assert_eq!(room_at("/shared/grida/plan.grida").as_deref(), Some("plan"));
        assert_eq!(room_at("/a.grida").as_deref(), Some("_2f612e6772696461"));
        assert_eq!(
            room_at("/shared/grida/_x.grida").as_deref(),
            Some("_2f7368617265642f67726964612f5f782e6772696461")
        );
        assert_eq!(room_at("/shared/grida/plan.json"), None);
        assert_eq!(room_at("shared/grida/plan.grida"), None);
    }

    #[test]
    fn a_rooms_previews_sit_under_the_previews_folder() {
        assert_eq!(index_of("plan"), "/shared/grida/.previews/plan.json");
        assert_eq!(
            picture_of("plan", "1:2"),
            "/shared/grida/.previews/plan/313a32.png"
        );
    }

    #[test]
    fn an_index_reads_back_as_written() {
        let index = Previews {
            clock: 3,
            frames: vec![Preview {
                id: "f".into(),
                name: "Home".into(),
                scene: "s".into(),
                picture: Some(picture_of("plan", "f")),
                stamp: "1".into(),
            }],
        };
        let text = serde_json::to_string(&index).unwrap();
        assert_eq!(serde_json::from_str::<Previews>(&text).unwrap(), index);
    }
}
