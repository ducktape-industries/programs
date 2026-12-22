//! A widget's data path: its file read and parsed, its source program's schema read from that
//! program's code, the query asked and the reply read as JSON, again on each block of the source
//! program, and of files for the file itself.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::BlobId;
use borsh_json::Interface;
use serde_json::Value;
use view::methods::{Call, NamedQuery};
use view::prelude::*;
use view::schema::Unread;
use view::{Host, Task};

use super::{
    Scope, Shape, Slot, TextSource, Widget, at, check, fill, next_beside, parse, put, with_me,
    with_room,
};
use crate::{Chat, words};

// Every widget the open room names, by file path, and what they read.
#[derive(Default)]
pub(crate) struct Widgets {
    pub(crate) files: BTreeMap<String, Live>,
    // the rooms whose pinned card the reader folded
    pub(crate) folded: BTreeSet<String>,
    // the desktop's side pane is open
    pub(crate) side: bool,
    // the chain's newest block time (ms), which `|ago` counts from
    pub(crate) now: Option<u64>,
    // the sections the reader folded or opened against the file's `fold`,
    // by file and value
    pub(crate) flipped: BTreeSet<(String, String)>,
    read_for: (Option<u64>, Option<String>),
    // the block time the minute last turned at, which a shown `|ago` was
    // drawn against
    ticked: Option<u64>,
}

// What `|ago` says no finer than once the time is past a minute: a new
// head redraws a widget only as the minute turns.
const MINUTE: u64 = 60_000;

impl Widgets {
    // Whether the reader sees section `value` of the file at `path` folded.
    pub(crate) fn folded(&self, path: &str, value: &str, shape: &Shape) -> bool {
        let flipped = self.flipped.contains(&(path.to_owned(), value.to_owned()));
        shape.fold.iter().any(|fold| fold == value) != flipped
    }
}

// The file object last read and what it parsed to.
type File = (BlobId, Result<Rc<Widget>, String>);

pub(crate) struct Live {
    pub(crate) shown: Shown,
    _following: Task<()>,
}

#[derive(Default)]
struct Kept {
    file: Option<File>,
    text: Option<(BlobId, Result<String, String>)>,
}

impl Live {
    // Whether what it shows fills a `|ago` otherwise at `now` than at `then`.
    fn ages(&self, then: u64, now: u64) -> bool {
        match &self.shown {
            Shown::Ready {
                widget,
                reply,
                rows,
                ..
            } => widget.view.ages(reply, rows, then, now),
            Shown::Loading | Shown::Failed { .. } => false,
        }
    }
}

#[derive(Default, Clone, PartialEq, Debug)]
pub(crate) enum Shown {
    #[default]
    Loading,
    Failed {
        title: Option<String>,
        why: String,
    },
    Ready {
        widget: Rc<Widget>,
        reply: Value,
        rows: Vec<Value>,
        text: Option<Text>,
    },
}

// What a widget's `[source.text]` read: the file's path, its object as read,
// and its text, or why it didn't read.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Text {
    pub(crate) path: String,
    pub(crate) object: Option<BlobId>,
    pub(crate) text: Result<String, String>,
}

impl Shown {
    pub(crate) fn title(&self) -> &str {
        match self {
            Shown::Ready { widget, .. } => &widget.title,
            Shown::Failed {
                title: Some(title), ..
            } => title,
            Shown::Loading | Shown::Failed { .. } => words::WIDGET,
        }
    }
}

impl Chat {
    // The file the open room's meta names for `slot`.
    pub(crate) fn widget_path(&self, slot: Slot) -> Option<&str> {
        let path = self.room_info()?.meta.get(slot.key())?.trim();
        (!path.is_empty()).then_some(path)
    }

    pub(crate) fn widget(&self, slot: Slot) -> Option<&Shown> {
        let path = self.widget_path(slot)?;
        Some(&self.widgets.files.get(path)?.shown)
    }

    pub(crate) fn widget_side_shown(&self) -> bool {
        self.widgets.side && self.widget_path(Slot::Side).is_some()
    }

    pub(crate) fn toggle_widget_side(&mut self, cx: &mut Context<Self>) {
        self.widgets.side = !self.widgets.side;
        if self.widgets.side {
            self.details = None;
            self.close_thread_beside(cx);
        }
        self.settle(crate::settle::Moved::PLACE, cx);
    }

    pub(crate) fn fold_widget(&mut self) {
        let Some(room) = &self.room else {
            return;
        };
        if !self.widgets.folded.remove(&room.id) {
            self.widgets.folded.insert(room.id.clone());
        }
    }

    // A section the reader folds or opens.
    pub(crate) fn flip_section(&mut self, path: &str, value: &str) {
        let key = (path.to_owned(), value.to_owned());
        if !self.widgets.flipped.remove(&key) {
            self.widgets.flipped.insert(key);
        }
    }

    // The chain's newest block time: a frame when the minute turns and a
    // shown `|ago` reads otherwise than it did as the minute last turned.
    pub(crate) fn widgets_ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        self.widgets.now = Some(time);
        let ticked = self.widgets.ticked;
        if ticked.is_some_and(|ticked| ticked / MINUTE == time / MINUTE) {
            return;
        }
        self.widgets.ticked = Some(time);
        let ages = |live: &Live| ticked.is_none_or(|then| live.ages(then, time));
        if self.widgets.files.values().any(ages) {
            cx.notify();
        }
    }

    // A pressed row's target: a `duck://` or `https://` link opens through
    // the host, anything else is a room here.
    pub(crate) fn open_widget_target(&mut self, target: String, cx: &mut Context<Self>) {
        if target.starts_with("duck://") || target.starts_with("https://") {
            cx.host().open_link(&target);
            return;
        }
        self.choose(target, cx);
        cx.notify();
    }

    pub(crate) fn settle_widgets(&mut self, cx: &mut Context<Self>) {
        let room = self.room.as_ref().map(|room| room.id.clone());
        let read_for = (self.my_account(), room);
        if self.widgets.read_for != read_for {
            self.widgets.read_for = read_for;
            self.widgets.files.clear();
        }
        let named: BTreeSet<String> = Slot::ALL
            .into_iter()
            .filter_map(|slot| self.widget_path(slot).map(str::to_owned))
            .collect();
        self.widgets.files.retain(|path, _| named.contains(path));
        for path in named {
            if !self.widgets.files.contains_key(&path) {
                self.follow_widget(path, cx);
            }
        }
    }

    fn follow_widget(&mut self, path: String, cx: &mut Context<Self>) {
        let (me, room) = self.widgets.read_for.clone();
        let reader = Rc::new(Reader {
            me,
            room,
            kept: RefCell::default(),
        });
        let (asked, landing) = (path.clone(), path.clone());
        let following = cx.keep(
            move |_, reading| {
                let (host, path, reader) = (reading.host(), asked.clone(), reader.clone());
                async move { Ok(read(&host, &path, &reader).await) }
            },
            move |chat, shown, cx| {
                let live = chat.widgets.files.get_mut(&landing);
                if let (Some(live), Ok(shown)) = (live, shown) {
                    live.shown = shown;
                    cx.notify();
                }
            },
        );
        let live = Live {
            shown: Shown::Loading,
            _following: following,
        };
        self.widgets.files.insert(path, live);
    }
}

struct Reader {
    me: Option<u64>,
    room: Option<String>,
    kept: RefCell<Kept>,
}

async fn read(host: &Host, path: &str, reader: &Reader) -> Shown {
    let failed = |title: Option<String>, why: String| Shown::Failed { title, why };
    let object = match object_at(host, path).await {
        Ok(Some(object)) => object,
        Ok(None) => return failed(None, words::widget_not_a_file(path)),
        Err(why) => return failed(None, why),
    };
    let kept = reader.kept.borrow().file.clone();
    let parsed = match kept.filter(|(known, _)| *known == object) {
        Some((_, parsed)) => parsed,
        None => {
            let text = contents(host, &object).await;
            let parsed = text.and_then(|text| parse(&text)).map(Rc::new);
            reader.kept.borrow_mut().file = Some((object, parsed.clone()));
            parsed
        }
    };
    let widget = match parsed {
        Ok(widget) => widget,
        Err(why) => return failed(None, words::widget_unreadable(&why)),
    };
    let title = Some(widget.title.clone());
    let program = &widget.source.program;
    let interface = match interface(host, program).await {
        Ok(interface) => interface,
        Err(why) => return failed(title, why),
    };
    if let Err(why) = check(&widget, &interface) {
        return failed(title, words::widget_misfit(program, &why));
    }
    let (reply, rows) = match source(host, &interface, &widget, reader).await {
        Ok(answered) => answered,
        Err(why) => return failed(title, why),
    };
    let text = match &widget.source.text {
        Some(source) => beside(host, source, &rows, reader).await,
        None => None,
    };
    Shown::Ready {
        widget: widget.clone(),
        reply,
        rows,
        text,
    }
}

async fn object_at(host: &Host, path: &str) -> Result<Option<BlobId>, String> {
    let paths = vec![path.to_owned()];
    let entries = host.query(files_contract::ask::Entries { paths }).await;
    let entries = entries.map_err(|refusal| design::sentence(&refusal))?;
    let node = entries.into_iter().flatten().next().map(|entry| entry.node);
    Ok(match node {
        Some(files_contract::NodeRow::File { file, .. }) => Some(file),
        _ => None,
    })
}

async fn contents(host: &Host, object: &BlobId) -> Result<String, String> {
    let bytes = file_reads::bytes(host, object).await;
    let bytes = bytes.map_err(|refusal| design::sentence(&refusal))?;
    String::from_utf8(bytes).map_err(|_| words::WIDGET_NOT_TEXT.into())
}

// The file `source` names for the first row, read again only once its
// object moved; none without a row or with an empty path.
async fn beside(host: &Host, source: &TextSource, rows: &[Value], reader: &Reader) -> Option<Text> {
    let scope = Scope {
        me: reader.me,
        names: None,
        count: None,
        now: None,
        room: reader.room.as_deref(),
    };
    let path = fill(&source.path, rows.first()?, &scope);
    if path.trim().is_empty() {
        return None;
    }
    // a folder written with or without its last `/` names one file either way
    let path = match path.strip_prefix('/') {
        Some(rest) => {
            let steps: Vec<&str> = rest.split('/').filter(|step| !step.is_empty()).collect();
            format!("/{}", steps.join("/"))
        }
        None => path,
    };
    let read = |object: Option<BlobId>, text: Result<String, String>| Text {
        path: path.clone(),
        object,
        text,
    };
    let object = match object_at(host, &path).await {
        Ok(Some(object)) => object,
        Ok(None) => return Some(read(None, Err(words::widget_no_text(&path)))),
        Err(why) => return Some(read(None, Err(why))),
    };
    let kept = reader.kept.borrow().text.clone();
    let text = match kept.filter(|(known, _)| *known == object) {
        Some((_, text)) => text,
        None => {
            let text = contents(host, &object).await;
            reader.kept.borrow_mut().text = Some((object, text.clone()));
            text
        }
    };
    Some(read(Some(object), text))
}

// The source's reply and the rows it lists: every page of them when the
// source names a cursor.
async fn source(
    host: &Host,
    interface: &Rc<Interface>,
    widget: &Widget,
    reader: &Reader,
) -> Result<(Value, Vec<Value>), String> {
    let source = &widget.source;
    let query = with_room(&with_me(&source.query, reader.me), reader.room.as_deref());
    let Some(cursor) = source.cursor.clone() else {
        let reply = ask(host, interface, &source.program, query)
            .await
            .map_err(|refusal| said(&refusal))?;
        let rows = rows_of(&reply, &source.rows).map_err(|why| words::widget_reply(&why))?;
        return Ok((reply, rows));
    };
    let next = next_beside(&source.rows);
    let first: Rc<RefCell<Option<Value>>> = Rc::default();
    let pages = view::host::all_pages(|after: Option<Vec<u8>>| {
        let (host, interface, first) = (host.clone(), interface.clone(), first.clone());
        let (program, rows, next) = (source.program.clone(), source.rows.clone(), next.clone());
        let mut query = query.clone();
        let cursor = cursor.clone();
        async move {
            let bad = |why: String| view::host::malformed(words::widget_reply(&why));
            if let Some(after) = &after {
                let after: Value = serde_json::from_slice(after).map_err(|e| bad(e.to_string()))?;
                put(&mut query, &cursor, after).map_err(bad)?;
            }
            let reply = ask(&host, &interface, &program, query).await?;
            let more = match at(&reply, &next) {
                None => return Err(bad(words::widget_no_next(&next))),
                Some(Value::Null) => None,
                Some(next) => Some(serde_json::to_vec(next).map_err(|e| bad(e.to_string()))?),
            };
            let listed = rows_of(&reply, &rows).map_err(bad)?;
            if after.is_none() {
                *first.borrow_mut() = Some(reply);
            }
            Ok((listed, more))
        }
    })
    .await
    .map_err(|refusal| said(&refusal))?;
    let reply = first.take().unwrap_or(Value::Null);
    Ok((reply, pages))
}

// The list at `path` in the reply, the one row an object there is, or none
// for null; the empty path names the reply itself, which need not be a list
// (a stat reads it whole).
fn rows_of(reply: &Value, path: &str) -> Result<Vec<Value>, String> {
    match at(reply, path) {
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(_) if path.is_empty() => Ok(Vec::new()),
        Some(Value::Null) => Ok(Vec::new()),
        Some(row @ Value::Object(_)) => Ok(vec![row.clone()]),
        Some(_) => Err(words::widget_not_a_list(path)),
        None => Err(words::widget_nothing_at(path)),
    }
}

// One question to `program`, written from JSON and answered as JSON by its
// schema.
async fn ask(
    host: &Host,
    interface: &Interface,
    program: &str,
    query: Value,
) -> Result<Value, view::host::Error> {
    let fault = |fault: borsh_json::Fault| view::host::malformed(fault.to_string());
    let body = interface.encode_query(&query).map_err(fault)?;
    let call = Call {
        target: program.to_owned(),
        body,
    };
    let asked = |refusal| view::host::malformed(words::widget_asked(program, &said(&refusal)));
    let bytes = host.ask::<NamedQuery>(call).await.map_err(asked)?;
    interface.decode_reply(&bytes).map_err(fault)
}

// A refusal as the card says it.
fn said(refusal: &view::host::Error) -> String {
    design::sentence(refusal)
}

async fn interface(host: &Host, program: &str) -> Result<Rc<Interface>, String> {
    view::schema::read(host, program)
        .await
        .map_err(|unread| match unread {
            Unread::Refused(refusal) => {
                words::widget_code_unread(program, &design::sentence(&refusal))
            }
            Unread::NoProgram => words::widget_no_program(program),
            Unread::NoCode => words::widget_no_code(program),
            Unread::NoSchema => words::widget_no_schema(program),
            Unread::BadSchema => words::widget_bad_schema(program),
        })
}
