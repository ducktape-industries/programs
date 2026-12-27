//! A file a person picked, as it goes up to files: the blobs its chunks are put as, what the host
//! counts of them as it sends, and the name it takes in a folder.
use unicode_normalization::UnicodeNormalization;
use view::methods::{BlobBody, NewBlob};

const FALLBACK: &str = "file";

/// A chunk blob for each `files_contract::CHUNK_SIZE` of the held file, in order, each read by the
/// host from the file and never through the view.
pub fn chunks(file: u64, size: u64) -> Vec<NewBlob> {
    slices(size)
        .map(|(offset, len)| NewBlob {
            kind: files_contract::CHUNK.into(),
            body: BlobBody::Picked { file, offset, len },
        })
        .collect()
}

/// The bytes the host sends for a file of `size`: each chunk behind its frame
/// (`<kind> <len>\0<body>`), as its progress counts them.
pub fn framed(size: u64) -> u64 {
    slices(size)
        .map(|(_, len)| format!("{} {len}\0", files_contract::CHUNK).len() as u64 + len)
        .sum()
}

fn slices(size: u64) -> impl Iterator<Item = (u64, u64)> {
    (0..size.div_ceil(files_contract::CHUNK_SIZE)).map(move |index| {
        let offset = index * files_contract::CHUNK_SIZE;
        (offset, files_contract::chunk_len(size, index))
    })
}

/// The device's name as files spells a segment of a path (NFC), or `file` where it makes none; one
/// `taken` already gets a number.
pub fn named(original: &str, taken: &[&str]) -> String {
    let name: String = original.nfc().collect();
    let one_segment = !name.is_empty() && !name.contains('/');
    let name = match one_segment && files_contract::paths::change_path(&format!("/{name}")).is_ok()
    {
        true => name,
        false => FALLBACK.to_owned(),
    };
    if !taken.contains(&name.as_str()) {
        return name;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, Some(extension)),
        _ => (name.as_str(), None),
    };
    (2..)
        .map(|number| match extension {
            Some(extension) => format!("{stem} ({number}).{extension}"),
            None => format!("{stem} ({number})"),
        })
        .find(|candidate| !taken.contains(&candidate.as_str()))
        .unwrap_or(name)
}

/// Whether `text` says no more than where `files` stand, as a folder's window writes beside the files
/// it copies: every line of it ends in one's name. Cells copied from a sheet bring a picture of
/// themselves beside words that are the reader's.
pub fn only_names(text: &str, files: &[&str]) -> bool {
    let names: Vec<String> = files.iter().map(|name| name.nfc().collect()).collect();
    let is_a_name = |line: &str| {
        let line: String = line.trim().nfc().collect();
        names.iter().any(|name| line.ends_with(name.as_str()))
    };
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .all(is_a_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_its_nfc_and_a_second_of_one_name_is_numbered() {
        assert_eq!(named("e\u{301}te\u{301}.png", &[]), "\u{e9}t\u{e9}.png");
        assert_eq!(named("image.png", &["image.png"]), "image (2).png");
        let taken = ["image.png", "image (2).png"];
        assert_eq!(named("image.png", &taken), "image (3).png");
        assert_eq!(named("README", &["README"]), "README (2)");
        assert_eq!(named(".profile", &[".profile"]), ".profile (2)");
        for unnamed in ["", "a/b", ".", ".."] {
            assert_eq!(named(unnamed, &[]), "file", "{unnamed:?}");
        }
    }

    #[test]
    fn a_text_beside_files_is_words_unless_each_line_ends_in_a_files_name() {
        let files = ["\u{e9}t\u{e9}.png", "b.png"];
        assert!(only_names("", &files));
        assert!(only_names(
            "/Users/kim/e\u{301}te\u{301}.png\n\nb.png\n",
            &files
        ));
        assert!(!only_names("b.png\nwhat it shows", &files));
        assert!(!only_names("12\t30", &["image.png"]));
    }

    #[test]
    fn progress_is_of_the_framed_bytes_the_host_counts() {
        assert_eq!(framed(0), 0);
        assert_eq!(framed(3), "chunk 3\0".len() as u64 + 3);
        let whole = files_contract::CHUNK_SIZE;
        let first = format!("chunk {whole}\0").len() as u64 + whole;
        assert_eq!(framed(whole + 1), first + "chunk 1\0".len() as u64 + 1);
        let slices: Vec<(u64, u64)> = chunks(4, whole + 1)
            .iter()
            .map(|blob| match blob.body {
                BlobBody::Picked {
                    file: 4,
                    offset,
                    len,
                } => (offset, len),
                ref other => panic!("a slice of the held file: {other:?}"),
            })
            .collect();
        assert_eq!(slices, [(0, whole), (whole, 1)]);
    }
}
