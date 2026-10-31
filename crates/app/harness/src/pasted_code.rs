//! Agent chat posts cite code by a forge link to its lines rather than paste a long block of it.
use ::program::{Error, invalid};
use chat::Block;

const LONGEST_CODE_BLOCK_LINES: usize = 10;
const DRAWN_AS_SPECS: [&str; 2] = ["spec", "json-render"];

pub(crate) fn validate(payload: &[u8]) -> Result<(), Error> {
    let blocks = match abi::decode::<chat::Op>(payload) {
        Ok(chat::Op::PostMessage { blocks, .. } | chat::Op::EditMessage { blocks, .. }) => blocks,
        _ => return Ok(()),
    };
    let longest = chat::every_block(&blocks)
        .filter_map(|block| match block {
            Block::Code { lang, text } => {
                let spec = lang
                    .as_deref()
                    .is_some_and(|lang| DRAWN_AS_SPECS.contains(&lang.trim()));
                (!spec).then(|| text.lines().count())
            }
            _ => None,
        })
        .max()
        .unwrap_or(0);
    if longest > LONGEST_CODE_BLOCK_LINES {
        return Err(invalid(format!(
            "not posted: a code block of {longest} lines; a block holds at most {LONGEST_CODE_BLOCK_LINES}. Cite code by a link to its lines instead: duck://<network-label>-<salt>/forge/<repo>/blob/<commit>/<path>/L<first>-L<last>, with the full commit id from a forge read. It opens the file at those lines, and chat draws it as a card of them. Put long output in a file and link it."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(text: &str) -> Vec<u8> {
        abi::encode(&chat::Op::PostMessage {
            channel_id: "j-740".into(),
            message_id: "m".into(),
            blocks: chat::parse_message(text),
            thread: None,
        })
    }

    fn fenced(lang: &str, lines: usize) -> String {
        let body: Vec<String> = (1..=lines).map(|line| format!("line {line}")).collect();
        format!("Here:\n```{lang}\n{}\n```", body.join("\n"))
    }

    #[test]
    fn a_code_block_over_ten_lines_is_refused_naming_the_line_link() {
        assert!(validate(&post(&fenced("rust", 10))).is_ok());
        let refused = validate(&post(&fenced("rust", 11))).unwrap_err();
        assert!(
            refused.message.contains("a code block of 11 lines"),
            "{}",
            refused.message
        );
        assert!(
            refused
                .message
                .contains("/forge/<repo>/blob/<commit>/<path>/L<first>-L<last>")
        );
    }

    #[test]
    fn a_spec_block_and_plain_text_post_at_any_length() {
        assert!(validate(&post(&fenced("spec", 40))).is_ok());
        let lines: Vec<String> = (1..=40).map(|line| format!("line {line}")).collect();
        assert!(validate(&post(&lines.join("\n"))).is_ok());
    }

    #[test]
    fn a_code_block_folded_in_details_is_held_to_the_same_length() {
        let folded = format!("Done.\n<details>\n{}\n</details>", fenced("rust", 11));
        let refused = validate(&post(&folded)).unwrap_err();
        assert!(refused.message.contains("a code block of 11 lines"));
    }
}
