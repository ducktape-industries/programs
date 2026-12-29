//! What an agent hears a message say: its text as conversations flattens it, each link kept as
//! Markdown `[text](url)` and a bare link as its address.
use ::conversations_contract::{Block, Mark, Span};

pub(crate) fn heard_text(blocks: &[Block]) -> String {
    let linked: Vec<Block> = (blocks.iter().cloned())
        .map(|block| block.respanned(&mut |spans| linked_spans(spans)))
        .collect();
    ::conversations_contract::plain_text(&linked)
}

fn linked_spans(spans: Vec<Span>) -> Vec<Span> {
    let mut runs: Vec<(Option<String>, Vec<Span>)> = Vec::new();
    for span in spans {
        let link = link_of(&span);
        let last_link = runs.last().map(|(last, _)| last);
        let continues_the_link = link.is_some() && last_link == Some(&link);
        match runs.last_mut() {
            Some((_, run)) if continues_the_link => run.push(span),
            _ => runs.push((link, vec![span])),
        }
    }
    (runs.into_iter())
        .flat_map(|(link, run)| match link {
            Some(url) => vec![markdown_link(&url, &run)],
            None => run,
        })
        .collect()
}

fn link_of(span: &Span) -> Option<String> {
    span.marks.iter().find_map(|mark| match mark {
        Mark::Link(url) => Some(url.clone()),
        _ => None,
    })
}

fn markdown_link(url: &str, run: &[Span]) -> Span {
    let text: String = run.iter().map(|span| span.text.as_str()).collect();
    let is_typed_as_it_leads = text == url || typed_link::mail(&text).as_deref() == Some(url);
    match is_typed_as_it_leads {
        true => Span::plain(text),
        false => Span::plain(format!("[{text}]({url})")),
    }
}

#[cfg(test)]
mod tests;
