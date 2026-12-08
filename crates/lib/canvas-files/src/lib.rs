//! Where a canvas lives in files: a Grida document's room, named by its path.
pub const FOLDER: &str = "/shared/grida/";
pub const EXTENSION: &str = "grida";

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
}
