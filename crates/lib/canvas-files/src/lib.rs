//! Where a canvas lives in files: a Grida document's room, named by its file's whole path in hex.
pub const EXTENSION: &str = "grida";

pub fn room_at(path: &str) -> Option<String> {
    let a_canvas = path.starts_with('/') && path.ends_with(&format!(".{EXTENSION}"));
    a_canvas.then(|| hex(path))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_canvas_is_named_by_its_path_wherever_it_lies() {
        assert_eq!(room_at("/a.grida").as_deref(), Some("2f612e6772696461"));
        assert_eq!(
            room_at("/shared/grida/x.grida").as_deref(),
            Some("2f7368617265642f67726964612f782e6772696461")
        );
        assert_eq!(room_at("/shared/grida/plan.json"), None);
        assert_eq!(room_at("shared/grida/plan.grida"), None);
    }
}
