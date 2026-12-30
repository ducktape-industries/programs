//! The pictures a message's files are to the agent that hears it: each image and voice it attaches,
//! shown beside its text, which `heard_text` words.
use heard_text::{Attached, Shown};

use crate::pictures::{Picture, PictureSource};

fn picture(attached: &Attached) -> Option<Picture> {
    let path = attached.file.path.clone();
    let snapshot = attached.at();
    let is_image = attached.file.content_type.starts_with("image/");
    let source = match &attached.shown {
        Shown::Voice { sound } => PictureSource::Voice {
            path,
            snapshot,
            sound: sound.clone(),
        },
        Shown::File | Shown::Nothing if is_image => PictureSource::File { path, snapshot },
        Shown::File | Shown::Nothing => return None,
    };
    let name = attached.file.name.clone();
    Some(Picture { name, source })
}

pub(crate) fn shown_beside(attached: &[Attached]) -> Vec<Picture> {
    attached.iter().filter_map(picture).collect()
}
