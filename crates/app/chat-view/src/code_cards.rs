//! A forge link to lines of a file at a commit draws as a card: the file, its lines and its
//! repository over those lines as forge reads them at that commit, three shut until Show all.
use std::collections::{BTreeMap, BTreeSet};

use chat::Block;
use forge::{CodeLink, Content, FileLines, LineRead, PageRequest, Query, Reply};
use view::FontWeight;
use view::design::Ladder;
use view::methods::Query as ProgramQuery;
use view::prelude::*;

use crate::{Chat, Pane};

const SHUT_LINES: usize = 3;
const READING: &str = "Reading these lines…";
const IN_FORGE: &str = "Open the file in Forge to read these lines.";
const NO_SUCH_LINES: &str = "The file has no such lines at this commit.";

#[derive(Default)]
pub(crate) struct CodeCards {
    read: BTreeMap<CodeLink, Read>,
    asking: bool,
    open: BTreeSet<String>,
}

/// Where the read of one link's lines has got to.
#[derive(Clone, PartialEq)]
pub(crate) enum Read {
    /// Forge has been asked.
    Asking,
    /// Forge's answer.
    Lines(FileLines),
    /// Forge has no such file there, refused, or could not be asked.
    Failed,
}

impl Chat {
    pub(crate) fn settle_code_cards(&mut self, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.clone();
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        let shown: Vec<String> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .flat_map(|pane| self.shown(pane))
            .map(|row| format!("chat-message-{}-", row.message_id))
            .collect();
        self.code_cards
            .open
            .retain(|key| shown.iter().any(|under| key.starts_with(under)));
        let wanted: BTreeSet<CodeLink> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .filter(|_| !sealed)
            .flat_map(|pane| self.shown(pane))
            .flat_map(|row| &row.blocks)
            .flat_map(|block| crate::markup::code_links(block, &chain))
            .map(|(_, link)| link)
            .collect();
        self.code_cards.read.retain(|link, _| wanted.contains(link));
        if self.code_cards.asking {
            return;
        }
        let unread: Vec<CodeLink> = wanted
            .into_iter()
            .filter(|link| !self.code_cards.read.contains_key(link))
            .collect();
        if unread.is_empty() {
            return;
        }
        for link in &unread {
            self.code_cards.read.insert(link.clone(), Read::Asking);
        }
        self.code_cards.asking = true;
        let host = cx.host();
        let limit = self.screenful() as u64;
        let reads: Vec<LineRead> = unread.iter().map(CodeLink::read).collect();
        cx.land(
            async move { Ok(read_lines(host, reads, limit).await) },
            move |chat, answered, cx| {
                chat.code_cards.asking = false;
                let answered = answered.ok().flatten().unwrap_or_default();
                for link in &unread {
                    let Some(read) = chat.code_cards.read.get_mut(link) else {
                        continue;
                    };
                    *read = match answered.get(&link.read()) {
                        Some(lines) => Read::Lines(lines.clone()),
                        None => Read::Failed,
                    };
                }
                cx.notify();
            },
        )
        .detach();
    }

    pub(crate) fn code_cards_seen(
        &self,
        message_id: &str,
        blocks: &[Block],
    ) -> (Vec<Option<Read>>, Vec<String>) {
        let chain = &self.session.chain_id;
        let reads = blocks
            .iter()
            .flat_map(|block| crate::markup::code_links(block, chain))
            .map(|(_, link)| self.code_cards.read.get(&link).cloned())
            .collect();
        let under = format!("chat-message-{message_id}-");
        let open = self
            .code_cards
            .open
            .iter()
            .filter(|key| key.starts_with(&under))
            .cloned()
            .collect();
        (reads, open)
    }

    pub(crate) fn toggle_code_card(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.code_cards.open.remove(&key) {
            self.code_cards.open.insert(key);
        }
        cx.notify();
    }
}

async fn read_lines(
    host: view::Host,
    reads: Vec<LineRead>,
    limit: u64,
) -> Option<BTreeMap<LineRead, FileLines>> {
    let mut after = None;
    let mut answered = BTreeMap::new();
    let mut cursors = BTreeSet::new();
    loop {
        let query = Query::Lines {
            reads: reads.clone(),
            page: PageRequest {
                after: after.clone(),
                limit: Some(limit),
            },
        };
        let reply = host.ask::<ProgramQuery<forge::Forge>>(query).await.ok()?;
        let Reply::Lines { page, .. } = reply else {
            return None;
        };
        answered.extend(
            page.items
                .into_iter()
                .filter_map(|(read, lines)| Some((read, lines?))),
        );
        let Some(next) = page.next else {
            return Some(answered);
        };
        if !cursors.insert(next.clone()) {
            return None;
        }
        after = Some(next);
    }
}

pub(crate) fn card(
    chat: &Chat,
    key: &str,
    (url, link): (&str, &CodeLink),
    touch: bool,
    cx: &mut Context<Chat>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let lines = match link.first == link.last {
        true => format!("L{}", link.first),
        false => format!("L{}–L{}", link.first, link.last),
    };
    let opened = url.to_owned();
    let opens =
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_pressed(opened.clone(), cx));
    let header = div()
        .id(format!("{key}-source"))
        .role(view::Role::Link)
        .aria_label(format!("Open {} at {lines} in Forge", link.path))
        .focusable()
        .consumes_keys(["enter", "space"])
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .underline()
        .child(format!("{} · {lines} · {}", link.path, link.repo))
        .on_click(opens)
        .consumes_click();
    let read = chat.code_cards.read.get(link);
    let every: Vec<&str> = match read {
        Some(Read::Lines(file)) if file.content == Content::Text => {
            file.lines.iter().map(String::as_str).collect()
        }
        _ => Vec::new(),
    };
    let said = match read {
        Some(Read::Asking) => READING,
        Some(Read::Lines(file)) if file.content == Content::Text => NO_SUCH_LINES,
        Some(Read::Lines(_) | Read::Failed) | None => IN_FORGE,
    };
    let open = chat.code_cards.open.contains(key);
    let cut = match open {
        true => every.len(),
        false => every.len().min(SHUT_LINES),
    };
    let text = every[..cut].join("\n");
    let name = link.path.rsplit('/').next().unwrap_or(&link.path);
    let lines_key = format!("{key}-lines");
    let body = match (every.is_empty(), touch) {
        (true, _) => div().text_color(theme.muted).child(said).into_any_element(),
        (false, true) => markdown::phone::code_box(&lines_key, name, &text, ladder, theme),
        (false, false) => markdown::desktop::code(&lines_key, name, &text, theme),
    };
    let toggled = key.to_owned();
    let toggle =
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.toggle_code_card(toggled.clone(), cx));
    let said = match open {
        true => "Show less",
        false => "Show all",
    };
    let more = (every.len() > SHUT_LINES).then(|| {
        design::button(format!("{key}-more"), said, ladder, theme, toggle)
            .kind(design::Kind::Quiet)
            .small()
    });
    div()
        .id(key.to_owned())
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .border_l_2()
        .border_color(theme.border_strong)
        .pl_2()
        .child(header)
        .child(body)
        .children(more)
        .into_any_element()
}
