//! The board in words, for whoever hears it: what an object is called, what a connection joins, what
//! is chosen, which tool is in hand, and what the strip over the paper says.
use crate::gesture::TOOLS;
use crate::*;
use design::Said;
use sketch_contract::{End, Object};

const CONNECTS: &str = "Enter chooses its ends";
const PLACES: &str = "Enter places it";
pub const NOT_FOUND: &str = "Board not found";

fn kind(kind: Kind) -> &'static str {
    let named = TOOLS.iter().find(|(tool, ..)| *tool == Tool::Draw(kind));
    match (kind, named) {
        (Kind::Stroke, _) => "Freehand",
        (_, Some((_, _, name, _))) => name,
        (_, None) => "Object",
    }
}

fn words(object: &Object) -> String {
    let words: Vec<&str> = object.text().split_whitespace().collect();
    words.join(" ")
}

impl Paper {
    fn named(&self, id: u64) -> String {
        let Some(object) = self.scene.objects.get(&id) else {
            return "something removed".to_owned();
        };
        let words = words(object);
        match words.is_empty() {
            true => kind(object.kind).to_owned(),
            false => words,
        }
    }

    fn joined(&self, end: &End) -> String {
        match end.bound() {
            Some(id) => self.named(id),
            None => "open paper".to_owned(),
        }
    }

    pub fn called(&self, id: u64) -> String {
        let Some(object) = self.scene.objects.get(&id) else {
            return String::new();
        };
        let ends: Vec<String> = object.ends().map(|end| self.joined(end)).collect();
        let kind = kind(object.kind);
        let what = match ends.as_slice() {
            [from, to] => format!("{kind} from {from} to {to}"),
            _ => kind.to_owned(),
        };
        design::heard([what, words(object)])
    }
}

impl Editor {
    fn held(&self) -> Option<String> {
        let (tool, _, name, _) = TOOLS.iter().find(|(tool, ..)| *tool == self.hand.tool)?;
        let does = match tool {
            Tool::Select => return None,
            Tool::Hand | Tool::Erase | Tool::Draw(Kind::Stroke) => "",
            Tool::Draw(kind) if kind.connector() => CONNECTS,
            Tool::Draw(_) => PLACES,
        };
        Some(design::heard([(*name).to_owned(), does.to_owned()]))
    }

    pub fn stands_said(&self) -> String {
        if let Some(held) = self.held() {
            return held;
        }
        let mut chosen = self.selected.iter();
        match (chosen.next(), chosen.len()) {
            (None, _) => "Nothing chosen".to_owned(),
            (Some(id), 0) => self.paper.called(*id),
            (Some(_), more) => format!("{} objects chosen", more + 1),
        }
    }

    pub fn listed_said(&self, id: u64) -> String {
        let chosen = match self.selected.contains(&id) {
            true => "Chosen",
            false => "",
        };
        let number = match self.paper.is_saved(id) {
            true => format!("Number {id}"),
            false => String::new(),
        };
        design::heard([self.paper.called(id), chosen.to_owned(), number])
    }

    pub fn paper_said(&self) -> String {
        let count = self.paper.scene.objects.len();
        let count = match count {
            1 => "1 object".to_owned(),
            count => format!("{count} objects"),
        };
        design::heard(["Drawing".to_owned(), count])
    }
}

impl Sketches {
    pub fn notice_said(&self) -> Option<Said> {
        let e = &self.editor;
        if e.head.is_none() & e.board.is_missing() {
            return Some(Said::alert(NOT_FOUND));
        }
        let refused = self.elsewhere.as_ref().map(|(_, text)| text.as_str());
        let refused = refused.or(self.unread().map(|(_, why)| why));
        if let Some(refused) = refused {
            return Some(Said::alert(refused.to_owned()));
        }
        if let Some(under) = self.under_what_came_back() {
            return Some(Said::polite(under));
        }
        if let Some((_, why)) = e.rejected.last() {
            let (label, words) = self.conflict().unzip();
            let words = words.unwrap_or_default();
            let under = label.and_then(|label| self.stands_under(label, &words));
            let refused = design::heard([why.clone(), words, under.unwrap_or_default()]);
            return Some(Said::alert(refused));
        }
        let is_joining = e.hand.join.is_some();
        let said = e.notice.clone();
        let is_sent = e.question.opened.is_some();
        let said = said.or(is_sent.then(|| "Question sent".to_owned()));
        let said = said.or(is_joining.then(|| "Choose the other end".to_owned()));
        said.map(Said::polite)
    }

    pub fn shelf_said(&self) -> Option<Said> {
        let mine = self.mine.as_ref();
        let refused = match &self.creating {
            Creating::Refused(why) => Some(why.clone()),
            Creating::No | Creating::Sent(_) => None,
        };
        let seed = self.session.seed.failed();
        let refused = refused.or(seed.map(|refusal| refusal.message.clone()));
        let list = mine.and_then(|mine| mine.failed().or(mine.refused()));
        let refused = refused.or(list.map(|refusal| refusal.message.clone()));
        let refused = refused.or(self.elsewhere.as_ref().map(|(_, text)| text.clone()));
        refused.map(Said::alert)
    }
}
