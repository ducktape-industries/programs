//! The board in words, for whoever hears it: what an object is called, what a connection joins, what
//! is chosen, which tool is in hand, and what the strip over the paper says.
use crate::gesture::TOOLS;
use crate::*;
use design::Said;
use sketch_contract::{Change, End, Object, Reason};
use view::accounts::{Names, Principal};

const CONNECTS: &str = "Enter chooses its ends";
const PLACES: &str = "Enter places it";
pub const NOT_FOUND: &str = "Board not found";

/// The strip's own line: words of the view's, or whose change was opened, named when drawn.
pub enum Notice {
    Said(String),
    Change {
        number: u64,
        by: u64,
        deleted: Vec<String>,
    },
}

impl Notice {
    pub fn words(&self, names: &Names) -> String {
        match self {
            Notice::Said(words) => words.clone(),
            Notice::Change {
                number,
                by,
                deleted,
            } => {
                let deleted = match deleted.is_empty() {
                    true => String::new(),
                    false => format!("Deleted: {}", deleted.join(", ")),
                };
                in_a_line([format!("Change {number}"), called(*by, names), deleted])
            }
        }
    }
}

fn in_a_line(parts: [String; 3]) -> String {
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(" · ")
}

fn called(account: u64, names: &Names) -> String {
    names.member(&Principal::Account(account))
}

pub fn change(change: &Change, names: &Names) -> String {
    let did = match (&change.reason, &change.title) {
        (Reason::Undo(undone), _) => format!("Undid #{undone}"),
        (Reason::Redo(redone), _) => format!("Redid #{redone}"),
        (Reason::Edit, Some(title)) if change.objects == 0 => format!("Named it {title}"),
        (Reason::Edit, _) => {
            let objects = design::plural(change.objects, "object", "objects");
            format!("Edited {objects}")
        }
    };
    in_a_line([format!("#{}", change.number), called(change.by, names), did])
}

pub fn listed(object: &Object) -> String {
    let what = format!("{} {}", kind(object.kind), words(object));
    format!("#{} · {}", object.id, what.trim_end())
}

pub fn kind(kind: Kind) -> &'static str {
    let named = TOOLS.iter().find(|(tool, ..)| *tool == Tool::Draw(kind));
    match (kind, named) {
        (Kind::Stroke, _) => "Freehand",
        (_, Some((_, _, shortcut))) => shortcut.called(),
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
        let (tool, _, shortcut) = TOOLS.iter().find(|(tool, ..)| *tool == self.hand.tool)?;
        let does = match tool {
            Tool::Select => return None,
            Tool::Hand | Tool::Erase | Tool::Draw(Kind::Stroke) => "",
            Tool::Draw(kind) if kind.connector() => CONNECTS,
            Tool::Draw(_) => PLACES,
        };
        Some(design::heard([shortcut.called(), does].map(str::to_owned)))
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
        if let Some((_, why)) = e.rejected.last() {
            let words = self.conflict().map(|(_, words)| words);
            let refused = design::heard([why.clone(), words.unwrap_or_default()]);
            return Some(Said::alert(refused));
        }
        let is_joining = e.hand.join.is_some();
        let said = e.notice.as_ref();
        let said = said.map(|notice| notice.words(self.accounts.names()));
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
