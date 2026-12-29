//! The message of a change's conversation that a link names. The conversations program says which line of the
//! conversation it was said under, the lines are read back as far as that one, its answers unfolded where the
//! message is one of them, and the page goes to it once. It goes there when all that stands on the page is
//! read, the names of who said each line and of what each link leads to among it: a line that comes in above
//! the message, or a link that wraps once it is named, would push the message away again. Each name not read is
//! asked for as it is looked for, so all are looked for at once.
use conversations_contract::MsgRow;
use view::Paged;
use view::prelude::*;

use crate::queries;
use crate::state::{Forge, Talk};
use crate::words;

pub(crate) enum Landing {
    Named(u64),
    Asked { _read: Task<()> },
    Under { root: u64, seq: u64 },
}

/// The message the page went to, and which of its goings that was: each brings the page there once.
#[derive(Clone, Copy)]
pub(crate) struct Landed {
    pub seq: u64,
    pub nth: u64,
}

enum Reach {
    Reading,
    Held,
    Without,
}

fn read_on_to(lines: &mut Paged<MsgRow, Forge>, seq: u64, cx: &mut Context<Forge>) -> Reach {
    if lines.rows().iter().any(|row| row.seq == seq) {
        return Reach::Held;
    }
    let is_refused = lines.failed().is_some() | lines.refused().is_some();
    let is_read_whole = !lines.is_loading() & !lines.goes_on();
    if is_refused | is_read_whole {
        return Reach::Without;
    }
    lines.more(cx);
    Reach::Reading
}

impl Forge {
    pub(crate) fn land_on_what_is_named(&mut self) {
        let named = self.named.as_ref();
        self.on_page.landing = named.map(|(_, seq)| Landing::Named(*seq));
    }

    pub(crate) fn settle_landing(&mut self, cx: &mut Context<Self>) {
        let Some(talk) = self.talk() else {
            return;
        };
        match self.on_page.landing {
            Some(Landing::Named(seq)) => self.ask_where_it_was_said(&talk, seq, cx),
            Some(Landing::Under { root, seq }) => self.land_under(&talk, root, seq, cx),
            Some(Landing::Asked { .. }) | None => {}
        }
    }

    fn ask_where_it_was_said(&mut self, talk: &Talk, seq: u64, cx: &mut Context<Self>) {
        let Some(link) = self.change_link(talk.n) else {
            if self.session_unread.is_some() {
                self.on_page.landing = None;
                cx.notify();
            }
            return;
        };
        let link = format!("{link}/{seq}");
        let asked = cx
            .host()
            .query(conversations_contract::ask::LinkedAt { link });
        let _read = cx.land(asked, |forge, said_at, cx| {
            let (landing, lost) = match said_at {
                Ok(Some((at, Some(seq)))) => {
                    let root = at.thread().unwrap_or(seq);
                    (Some(Landing::Under { root, seq }), None)
                }
                Ok(_) => (None, Some(words::NO_SUCH_MESSAGE.to_owned())),
                Err(refusal) => (None, Some(words::unfollowed(&refusal))),
            };
            forge.on_page.landing = landing;
            if let Some(lost) = lost {
                forge.on_page.lost_link = lost;
            }
            cx.notify();
        });
        self.on_page.landing = Some(Landing::Asked { _read });
    }

    fn land_under(&mut self, talk: &Talk, root: u64, seq: u64, cx: &mut Context<Self>) {
        let Some(lines) = self.messages.get_mut(talk) else {
            return;
        };
        let mut reached = read_on_to(lines, root, cx);
        let is_an_answer = seq != root;
        if is_an_answer & matches!(reached, Reach::Held) {
            self.unfold_answers(root, cx);
            let answers = self.on_page.answers_to.get_mut(&root);
            reached = answers.map_or(Reach::Reading, |lines| read_on_to(lines, seq, cx));
        }
        let is_reached = !matches!(reached, Reach::Reading);
        let is_still = self.is_page_read_around_the_landing() & self.is_what_was_said_named();
        if !(is_reached & is_still) {
            return;
        }
        self.on_page.landing = None;
        self.landings += 1;
        let nth = self.landings;
        self.on_page.landed = Some(Landed { seq, nth });
        cx.notify();
    }

    fn is_what_was_said_named(&self) -> bool {
        let Some((change, .., reviews)) = self.change() else {
            return true;
        };
        let reviews = reviews.items.iter().map(|review| &review.draft.body);
        let written = std::iter::once(&change.body).chain(reviews);
        let written = written.map(|words| ::markdown::parse(words));
        let lines = self.talk_lines().into_iter();
        let lines = lines.chain(self.on_page.answers_to.values());
        let lines: Vec<&MsgRow> = lines.flat_map(|lines| lines.rows()).collect();
        let said = lines.iter().map(|line| self.said(line));
        let unnamed = written
            .chain(said)
            .filter(|words| !self.are_links_named(words));
        let are_links_named = unnamed.count() == 0;
        self.are_named(lines.iter().map(|line| &line.author)) & are_links_named
    }

    pub(crate) fn landed_on(&self, seq: u64) -> Option<Landed> {
        self.on_page.landed.filter(|landed| landed.seq == seq)
    }

    pub(crate) fn fold_answers(&mut self, root: u64, cx: &mut Context<Self>) {
        let was_unfolded = self.on_page.answers_to.remove(&root).is_some();
        if !was_unfolded {
            self.unfold_answers(root, cx);
        }
        cx.notify();
    }

    pub(crate) fn read_answers_again(&mut self, root: u64, cx: &mut Context<Self>) {
        self.on_page.answers_to.remove(&root);
        self.unfold_answers(root, cx);
        cx.notify();
    }

    pub(crate) fn show_earlier_answers(&mut self, root: u64, cx: &mut Context<Self>) {
        if let Some(lines) = self.on_page.answers_to.get_mut(&root) {
            lines.more(cx);
        }
    }

    fn unfold_answers(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(talk) = self.talk() else {
            return;
        };
        if self.on_page.answers_to.contains_key(&root) {
            return;
        }
        let at = queries::change_conversation(self.program(), &talk);
        let viewer = self.viewer();
        let page = move |reading: &Reading, after| {
            queries::answers(reading.host(), at.clone(), root, viewer.clone(), after)
        };
        let lines = Paged::new(
            page,
            move |forge: &mut Forge| forge.on_page.answers_to.get_mut(&root),
            cx,
        );
        self.on_page.answers_to.insert(root, lines);
    }
}
