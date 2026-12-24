//! A screen's questions: each stands on the reader's node while some place draws the screen, asked
//! as the reader by its program's own schema, its answer laid at its path of the screen's state, and
//! how they stand said in one line under it. What may leave the screen is the spec's to say, never
//! an answer's.
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use json_render_spec::{Question, misfit, queries, reads};
use serde_json::Value;
use view::design::wanted::Wanted;
use view::host::{Error, malformed, unheard};
use view::methods::{HostSession, Session};
use view::prelude::*;
use view::renamed::Names;
use view::{Host, Whence, Whose, design, schema};

use crate::expr::{self, Scope};
use crate::pointer;
use crate::spec::{Element, Spec};
use crate::surface::{Drawn, Surface, Surfaces, notify_all};

const NOT_VISIBLE: &str = "Not visible to you";
const NOT_READ_YET: &str = "Not read yet";
const NOT_READ: &str = "Not read";
const WAITS: &str = "…";
const UNREAD: &str = "–";

/// How the question at one path stands with this reader.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Heard {
    /// its answer is what the program answers now, as a node says
    Live,
    /// its answer is the last one heard, which no node has given since, and what has come instead
    Before(Option<String>),
    /// the reader may not read it
    Hidden,
    /// it has no answer, and why
    Refused(String),
}

/// What stands where an answer is read and none is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Absent {
    Waits,
    Unread,
    Hidden,
}

impl Absent {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Waits => WAITS,
            Self::Unread => UNREAD,
            Self::Hidden => NOT_VISIBLE,
        }
    }

    /// The same in the place of a name, which is heard as well as seen.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Waits => NOT_READ_YET,
            Self::Unread => NOT_READ,
            Self::Hidden => NOT_VISIBLE,
        }
    }
}

/// Who reads a view's screens, and whether their node is reached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Reader {
    account: Option<u64>,
    away: bool,
}

/// One query of one program and every path of the screen that takes a part of its answer.
struct Asked {
    spec: Rc<Spec>,
    program: String,
    query: Value,
    paths: Vec<(String, Question)>,
    me: Option<u64>,
}

#[derive(Debug, PartialEq)]
struct Answer {
    reply: Value,
    misfits: BTreeMap<String, String>,
}

/// The questions that stand for a screen now, by the spec and the account they were asked for.
struct Asking {
    spec: Rc<Spec>,
    me: Option<u64>,
    _standing: Vec<Task<()>>,
}

/// What one screen asks: how many places draw it, what stands for it, and what it heard.
#[derive(Default)]
pub(crate) struct Asks {
    places: Rc<Cell<usize>>,
    away: bool,
    standing: Option<Asking>,
    heard: BTreeMap<String, (Question, Heard)>,
}

impl Asks {
    /// What asks for a screen that starts over: drawn where it is, with nothing asked or heard.
    pub(crate) fn anew(&self) -> Self {
        Self {
            places: self.places.clone(),
            away: self.away,
            ..Self::default()
        }
    }

    fn let_go(&mut self) {
        self.standing = None;
        for (_, heard) in self.heard.values_mut() {
            if *heard == Heard::Live {
                *heard = Heard::Before(None);
            }
        }
    }
}

type Screens = BTreeSet<String>;

/// Asks what a view's screens ask, and hears which of them are drawn and who reads them.
pub(crate) struct Asker {
    drawn: Weak<RefCell<Drawn>>,
    whose: Whose,
    reader: Reader,
    told: Option<Task<()>>,
    _heard: Task<()>,
}

/// One place a screen is drawn in, for as long as it is.
struct Place {
    screen: String,
    places: Rc<Cell<usize>>,
    wanted: Wanted<Screens>,
}

impl Place {
    fn new(screen: &str, asks: &Asks, spec: &Rc<Spec>, wanted: &Wanted<Screens>) -> Self {
        let places = asks.places.clone();
        places.set(places.get() + 1);
        let asked = asks.standing.as_ref();
        if !asked.is_some_and(|asking| Rc::ptr_eq(&asking.spec, spec)) {
            wanted.note(|screens| screens.insert(screen.to_owned()));
        }
        Self {
            screen: screen.to_owned(),
            places,
            wanted: wanted.clone(),
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.places.set(self.places.get() - 1);
        if self.places.get() == 0 {
            let screen = std::mem::take(&mut self.screen);
            self.wanted.note(|screens| screens.insert(screen));
        }
    }
}

impl Asker {
    pub(crate) fn new(
        drawn: Weak<RefCell<Drawn>>,
        wanted: &Wanted<Screens>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            drawn,
            whose: Whose::default(),
            reader: Reader::default(),
            told: None,
            _heard: cx.heed(wanted, Self::draws),
        }
    }

    fn draws(&mut self, screens: Screens, cx: &mut Context<Self>) {
        if self.told.is_none() {
            let told = cx.follow::<HostSession>((), |asker, session, cx| {
                if let Ok(session) = session {
                    asker.is_told(&session, cx);
                }
            });
            self.told = Some(told);
        }
        self.settle(|screen| screens.contains(screen), cx);
    }

    fn settle(&self, among: impl Fn(&str) -> bool, cx: &mut Context<Self>) {
        let Some(drawn) = self.drawn.upgrade() else {
            return;
        };
        let surfaces: Vec<Entity<Surface>> = {
            let drawn = drawn.borrow();
            let named = drawn.surfaces.iter().filter(|(screen, _)| among(screen));
            named.map(|(_, surface)| surface.clone()).collect()
        };
        let reader = self.reader;
        for surface in surfaces {
            surface.update(cx, |surface, cx| surface.settle_asks(reader, cx));
        }
    }

    fn is_told(&mut self, session: &Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(session);
        self.reader = Reader {
            account: self.whose.account(),
            away: !session.connected,
        };
        let drawn = self.drawn.upgrade().filter(|_| somebody_else);
        if let Some(drawn) = drawn {
            let before = std::mem::take(&mut drawn.borrow_mut().surfaces);
            notify_all(before.into_values().collect(), cx);
        }
        self.settle(|_| true, cx);
    }
}

impl Surfaces {
    /// `drawn`, holding the questions of its screen while it is drawn.
    pub(crate) fn asking(
        &self,
        screen: &str,
        surface: &Entity<Surface>,
        drawn: AnyElement,
    ) -> AnyElement {
        let spec = surface.get().spec();
        if spec.queries.is_empty() {
            return drawn;
        }
        let place = Place::new(screen, surface.get().asks(), &spec, &self.wanted());
        let place: Rc<dyn Any> = Rc::new(place);
        view::while_drawn(place, drawn).into_any_element()
    }
}

fn asked(spec: &Rc<Spec>, me: Option<u64>) -> Vec<Asked> {
    let mut asked: BTreeMap<(String, String), Asked> = BTreeMap::new();
    for (path, question) in &spec.queries {
        let Ok(question) = question else {
            continue;
        };
        if question.asks_for_its_reader() & me.is_none() {
            continue;
        }
        let same = (question.program.clone(), question.query.to_string());
        let asks = asked.entry(same).or_insert_with(|| Asked {
            spec: spec.clone(),
            program: question.program.clone(),
            query: question.asked(me),
            paths: Vec::new(),
            me,
        });
        asks.paths.push((path.clone(), question.clone()));
    }
    asked.into_values().collect()
}

async fn answer(host: Host, asked: Rc<Asked>) -> Result<Rc<Answer>, Error> {
    let now = Names::default().now(&host, &asked.program).await?;
    let program = now.unwrap_or_else(|| asked.program.clone());
    let interface = schema::read(&host, &program).await;
    let interface = interface.map_err(|unread| match unread {
        schema::Unread::Refused(refusal) => refusal,
        unread => malformed(design::unread(&program, &unread)),
    })?;
    let misfits = asked.paths.iter().filter_map(|(path, question)| {
        let why = misfit(&asked.spec, path, question, &interface, asked.me)?;
        Some((path.clone(), why))
    });
    let misfits: BTreeMap<String, String> = misfits.collect();
    let reply = match misfits.len() == asked.paths.len() {
        true => Value::Null,
        false => schema::ask(&host, &program, &interface, &asked.query).await?,
    };
    Ok(Rc::new(Answer { reply, misfits }))
}

/// What stands at a question's path, of the whole answer of its program.
fn taken(question: &Question, reply: &Value) -> Result<Value, String> {
    let part = question.part(reply)?;
    let Some(each) = &question.each else {
        return Ok(part.clone());
    };
    let rows = part.as_array().map(Vec::as_slice).unwrap_or_default();
    let rows = rows.iter().enumerate().map(|(index, item)| {
        let row = Scope {
            item: Some(item.clone()),
            index: Some(index),
            ..Scope::default()
        };
        expr::resolve(each, &Value::Null, &row)
    });
    Ok(rows.collect())
}

impl Surface {
    fn settle_asks(&mut self, reader: Reader, cx: &mut Context<Self>) {
        let spec = self.spec();
        let asks = self.asks_mut();
        let turned = std::mem::replace(&mut asks.away, reader.away) != reader.away;
        let is_drawn = asks.places.get() > 0;
        let is_back = turned & !reader.away;
        if is_back | !is_drawn {
            asks.let_go();
        }
        if !is_drawn {
            return;
        }
        let me = reader.account;
        let standing = asks.standing.as_ref();
        let stands = standing.is_some_and(|it| Rc::ptr_eq(&it.spec, &spec) & (it.me == me));
        if !stands {
            self.give_back_unasked(&spec);
            let standing = asked(&spec, me).into_iter().map(|asked| {
                let asked = Rc::new(asked);
                let landing = asked.clone();
                cx.keep_with_whence(
                    move |_, reading| answer(reading.host(), asked.clone()),
                    move |surface: &mut Self, answer, whence, cx| {
                        surface.hears(&landing, answer, whence);
                        cx.notify();
                    },
                )
            });
            let standing = standing.collect();
            self.asks_mut().standing = Some(Asking {
                spec,
                me,
                _standing: standing,
            });
        }
        if turned | !stands {
            cx.notify();
        }
    }

    fn give_back_unasked(&mut self, spec: &Spec) {
        let heard = self.asks().heard.iter();
        let unasked = heard.filter(|(path, (asked, _))| {
            let now = spec.queries.get(*path).and_then(|now| now.as_ref().ok());
            now != Some(asked)
        });
        let unasked: Vec<String> = unasked.map(|(path, _)| path.clone()).collect();
        for path in unasked {
            self.asks_mut().heard.remove(&path);
            self.give_back(&path);
        }
    }

    fn give_back(&mut self, path: &str) {
        let written = expr::read(&self.spec().state, path);
        self.set(path, written);
    }

    fn hears(&mut self, asked: &Asked, answer: Result<Rc<Answer>, Error>, whence: Whence) {
        for (path, question) in &asked.paths {
            let heard = match &answer {
                Ok(answer) => self.lands(path, question, answer, whence),
                Err(refusal) => self.is_refused(path, refusal),
            };
            let heard = (question.clone(), heard);
            self.asks_mut().heard.insert(path.clone(), heard);
        }
    }

    fn lands(&mut self, path: &str, question: &Question, answer: &Answer, whence: Whence) -> Heard {
        let taken = match answer.misfits.get(path) {
            Some(why) => Err(why.clone()),
            None => taken(question, &answer.reply),
        };
        let laid = taken.and_then(|value| self.lay(path, value));
        match (laid, whence) {
            (Ok(()), Whence::Node) => Heard::Live,
            (Ok(()), Whence::Memory) => Heard::Before(None),
            (Err(why), _) => {
                self.give_back(path);
                Heard::Refused(why)
            }
        }
    }

    fn is_refused(&mut self, path: &str, refusal: &Error) -> Heard {
        let words = design::sentence(refusal);
        let before = self.asks().heard.get(path).map(|(_, heard)| heard.clone());
        match before {
            Some(Heard::Hidden) if unheard(refusal) => Heard::Hidden,
            Some(Heard::Live | Heard::Before(_)) if unheard(refusal) => Heard::Before(Some(words)),
            _ if refusal.code == ::error::code::UNAUTHORIZED => {
                self.set(path, Value::Null);
                Heard::Hidden
            }
            _ => {
                self.give_back(path);
                Heard::Refused(words)
            }
        }
    }

    fn heard(&self, path: &str, question: &Question) -> Option<&Heard> {
        let (asked, heard) = self.asks().heard.get(path)?;
        (asked == question).then_some(heard)
    }

    fn is_written(&self, path: &str) -> bool {
        let written = pointer::get(&self.spec().state, path).cloned();
        written.is_some_and(|written| !written.is_null())
    }

    /// Each path that holds no value to draw, and what stands there.
    pub(crate) fn absent(&self) -> Vec<(String, Absent)> {
        let spec = self.spec();
        let absent = spec.queries.iter().filter_map(|(path, question)| {
            let heard = question.as_ref().ok().map(|it| self.heard(path, it));
            let absent = match heard {
                Some(Some(Heard::Live | Heard::Before(_))) => return None,
                Some(Some(Heard::Hidden)) => Absent::Hidden,
                _ if self.is_written(path) => return None,
                Some(None) => Absent::Waits,
                Some(Some(Heard::Refused(_))) | None => Absent::Unread,
            };
            Some((path.clone(), absent))
        });
        absent.collect()
    }

    /// How a screen that asks stands, under it: one word for all of it where all stand the same, and
    /// otherwise what is not live and why.
    pub(crate) fn standing(&self, written: Option<u64>) -> Option<String> {
        let spec = self.spec();
        if spec.queries.is_empty() {
            return None;
        }
        let as_written = match written {
            Some(at) => format!("As written · {}", design::date(at)),
            None => "As written".to_owned(),
        };
        let mut said: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut why: BTreeSet<String> = BTreeSet::new();
        for (path, question) in &spec.queries {
            let heard = question.as_ref().map(|it| self.heard(path, it));
            let words = match heard {
                Ok(Some(Heard::Live)) if !self.asks().away => "Live".to_owned(),
                Ok(Some(Heard::Live)) => "As last read".to_owned(),
                Ok(Some(Heard::Before(refusal))) => {
                    why.extend(refusal.clone());
                    "As last read".to_owned()
                }
                Ok(Some(Heard::Hidden)) => NOT_VISIBLE.to_owned(),
                _ if self.is_written(path) => as_written.clone(),
                Ok(None) => NOT_READ_YET.to_owned(),
                Ok(Some(Heard::Refused(_))) | Err(_) => NOT_READ.to_owned(),
            };
            match heard {
                Ok(Some(Heard::Refused(refusal))) => why.extend([refusal.clone()]),
                Err(fault) => why.extend([queries::named(path, fault)]),
                Ok(_) => {}
            }
            said.entry(words).or_default().push(path.clone());
        }
        let one = said.len() == 1;
        let is_live_in_part = said.remove("Live").is_some_and(|_| !one);
        let mut line = Vec::new();
        match (one, is_live_in_part) {
            (true, _) if said.is_empty() => line.push("Live".to_owned()),
            (true, _) => line.extend(said.into_keys()),
            (false, live) => {
                line.extend(live.then(|| "Live in part".to_owned()));
                let parts = said.into_iter();
                line.extend(parts.map(|(words, paths)| {
                    let titles = paths.iter().map(|path| title_of(&spec, path));
                    let titles: BTreeSet<String> = titles.collect();
                    let titles: Vec<String> = titles.into_iter().collect();
                    format!("{}: {words}", titles.join(", "))
                }));
            }
        }
        line.extend(why);
        Some(line.join(" · "))
    }
}

/// What a reader knows the place at `path` by: the title of what reads it, or its name in the state.
fn title_of(spec: &Spec, path: &str) -> String {
    let title = |element: &Element| {
        let named = ["title", "label"].iter();
        let mut named = named.filter_map(|prop| element.props.get(*prop)?.as_str());
        named.next().map(str::to_owned)
    };
    let mut reading = (spec.elements.values()).filter(|element| reads(element, path));
    let titled = reading.find_map(title);
    titled.unwrap_or_else(|| path.trim_start_matches('/').replace('/', " "))
}
