//! What a notice says of a part, made as the part is and encrypted by itself, so that whoever shows one
//! needs none of the whole.
use crate::Text;

/// The most of a text a notice says, in bytes. A phone is handed a notice whole or not at all, and what
/// is encrypted is not cut on the way.
const MOST: usize = 800;
const CODE: &str = "```";

/// The words of a message without its code and the marks of its form.
fn words(text: &str) -> String {
    let mut said: Vec<String> = Vec::new();
    let mut in_code = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with(CODE) {
            in_code = !in_code;
            continue;
        }
        let line = line.trim_start_matches(['#', '>', ' ']).replace("**", "");
        let line = line.replace('`', "");
        if !(in_code | line.is_empty()) {
            said.push(line);
        }
    }
    said.join("\n")
}

fn cut(text: &str) -> String {
    if text.len() <= MOST {
        return text.to_owned();
    }
    let end = (0..=MOST).rev().find(|at| text.is_char_boundary(*at));
    format!("{}…", &text[..end.unwrap_or_default()])
}

/// What a notice of the part `item` says, for a device to encrypt beside it.
pub fn notice(item: &str, text: &str) -> Text {
    let words = thing_keys::Words {
        by: None,
        text: cut(&words(text)),
    };
    Text {
        item: thing_keys::notice_of(item),
        bytes: words.to_plain(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> String {
        let notice = notice("21/7/0", text);
        assert_eq!(notice.item, "21/7/0/notice");
        thing_keys::Words::of_plain(&notice.bytes).unwrap().text
    }

    #[test]
    fn a_notice_says_the_words_without_code_and_marks() {
        let text =
            "## Done\n\nThe **invoice** is in `Accounts`:\n\n```sh\nls\n```\n\n> Pay it by Friday.";
        let words = "Done\nThe invoice is in Accounts:\nPay it by Friday.";
        assert_eq!(said(text), words);
    }

    #[test]
    fn a_long_text_is_cut_between_two_letters() {
        let long = "영".repeat(1000);
        let said = said(&long);
        assert!(said.ends_with('…'));
        assert!(said.len() <= MOST + '…'.len_utf8());
    }
}
