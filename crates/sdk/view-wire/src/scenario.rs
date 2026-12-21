//! The view-wire's scenarios (`scenarios/*.txt`): host inputs, the items a host sends a seat and the
//! calls a seat makes, in order, at the host level they hold from. A view replays one on its fake
//! host and the app's host replays the same file on itself; the README's Scenarios gives the grammar.
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::methods::{self, Method};

pub const ALL: &[(&str, &str)] = &[
    ("slot-close", include_str!("../scenarios/slot-close.txt")),
    (
        "slot-close-showing",
        include_str!("../scenarios/slot-close-showing.txt"),
    ),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub name: String,
    pub level: u32,
    pub until: Option<u32>,
    pub methods: Vec<(Seat, Vec<String>)>,
    pub lines: Vec<Line>,
}

impl Scenario {
    pub fn holds_at(&self, level: u32) -> bool {
        self.level <= level && self.until.is_none_or(|until| level < until)
    }

    pub fn hosted(&self, seat: Seat) -> Option<methods::Hosted> {
        let (_, kinds) = self
            .methods
            .iter()
            .find(|(recorded, _)| *recorded == seat)?;
        Some(methods::Hosted {
            level: self.level,
            kinds: kinds.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Seat {
    Slot,
    Pane { window: u32, pane: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Open {
        window: u32,
        pane: u32,
        program: String,
    },
    Front {
        window: u32,
    },
    Item {
        seat: Seat,
        kind: &'static Kind,
        item: Value,
    },
    Call {
        seat: Seat,
        kind: &'static Kind,
        request: Value,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Each,
    State,
    Asked,
}

pub type Number<'a> = &'a dyn Fn(u32) -> u32;

pub struct Kind {
    pub kind: &'static str,
    pub feed: Feed,
    request: fn(&Value) -> Result<Vec<u8>, String>,
    item: fn(&Value, Number<'_>) -> Result<Vec<u8>, String>,
    heard: fn(&[u8], Number<'_>) -> Result<Value, String>,
}

impl Kind {
    pub fn request(&self, request: &Value) -> Result<Vec<u8>, String> {
        (self.request)(request)
    }

    pub fn item(&self, item: &Value, number: &dyn Fn(u32) -> u32) -> Result<Vec<u8>, String> {
        (self.item)(item, number)
    }

    pub fn heard(&self, bytes: &[u8], number: &dyn Fn(u32) -> u32) -> Result<Value, String> {
        (self.heard)(bytes, number)
    }
}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.kind)
    }
}

impl PartialEq for Kind {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

pub trait Windows {
    fn renumber(&mut self, _number: &dyn Fn(u32) -> u32) {}
}

impl Windows for () {}
impl Windows for String {}
impl Windows for methods::SlotItem {}

impl Windows for methods::SlotOpened {
    fn renumber(&mut self, number: &dyn Fn(u32) -> u32) {
        self.window = number(self.window);
    }
}

impl Windows for methods::SlotShowing {
    fn renumber(&mut self, number: &dyn Fn(u32) -> u32) {
        self.window = number(self.window);
    }
}

impl Windows for methods::SlotWindows {
    fn renumber(&mut self, number: &dyn Fn(u32) -> u32) {
        self.here = number(self.here);
        self.front = self.front.map(number);
        for window in &mut self.windows {
            window.window = number(window.window);
        }
    }
}

fn request_of<M: Method>(request: &Value) -> Result<Vec<u8>, String>
where
    M::Request: DeserializeOwned,
{
    let request: M::Request =
        serde_json::from_value(request.clone()).map_err(|error| format!("{}: {error}", M::KIND))?;
    Ok(M::encode_request(&request))
}

fn item_of<M: Method>(item: &Value, number: &dyn Fn(u32) -> u32) -> Result<Vec<u8>, String>
where
    M::Reply: DeserializeOwned + Windows,
{
    let mut item: M::Reply =
        serde_json::from_value(item.clone()).map_err(|error| format!("{}: {error}", M::KIND))?;
    item.renumber(number);
    Ok(M::encode_reply(&item))
}

fn heard_of<M: Method>(bytes: &[u8], number: &dyn Fn(u32) -> u32) -> Result<Value, String>
where
    M::Reply: Serialize + Windows,
{
    let mut item = M::decode_reply(bytes)?;
    item.renumber(number);
    serde_json::to_value(&item).map_err(|error| format!("{}: {error}", M::KIND))
}

macro_rules! kinds {
    ($($method:ty => $feed:expr),* $(,)?) => {
        static KINDS: &[Kind] = &[$(Kind {
            kind: <$method as Method>::KIND,
            feed: $feed,
            request: request_of::<$method>,
            item: item_of::<$method>,
            heard: heard_of::<$method>,
        }),*];
    };
}

kinds! {
    methods::WatchSlotWindows => Feed::State,
    methods::WatchSlotOpened => Feed::Each,
    methods::WatchSlotShowing => Feed::Each,
    methods::CloseSlotItem => Feed::Asked,
    methods::HostShowing => Feed::Asked,
}

pub fn kind(name: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.kind == name)
}

pub fn read(name: &str) -> Result<Scenario, String> {
    let (_, text) = ALL
        .iter()
        .find(|(named, _)| *named == name)
        .ok_or_else(|| format!("no scenario `{name}`"))?;
    parse(name, text)
}

pub fn all() -> Result<Vec<Scenario>, String> {
    ALL.iter().map(|(name, text)| parse(name, text)).collect()
}

pub fn parse(name: &str, text: &str) -> Result<Scenario, String> {
    let mut said = text
        .lines()
        .enumerate()
        .map(|(at, line)| (at + 1, line.trim()))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'))
        .peekable();
    let refused = |at: usize, why: String| format!("{name}:{at}: {why}");
    let (at, first) = said.next().ok_or_else(|| format!("{name}: empty"))?;
    let (level, until) = levels(first).map_err(|why| refused(at, why))?;
    let mut methods = Vec::new();
    while let Some((at, line)) = said.next_if(|(_, line)| word(line).0 == "methods") {
        let recorded = recorded(word(line).1, &methods).map_err(|why| refused(at, why))?;
        methods.push(recorded);
    }
    let mut panes = Vec::new();
    let mut lines = Vec::new();
    for (at, line) in said {
        lines.push(parsed_line(line, &mut panes).map_err(|why| refused(at, why))?);
    }
    if let Some((seat, _)) = methods.iter().find(|(seat, _)| !opened(*seat, &panes)) {
        return Err(format!(
            "{name}: `methods` records {seat:?}, which no input opens"
        ));
    }
    Ok(Scenario {
        name: name.to_owned(),
        level,
        until,
        methods,
        lines,
    })
}

fn levels(line: &str) -> Result<(u32, Option<u32>), String> {
    let number = |word: &str| {
        word.parse::<u32>()
            .map_err(|_| format!("`{word}` is no level"))
    };
    match line.split_whitespace().collect::<Vec<_>>().as_slice() {
        ["level", level] => Ok((number(level)?, None)),
        ["level", level, "until", until] => {
            let (level, until) = (number(level)?, number(until)?);
            if until <= level {
                return Err(format!("level {level} ends at {until}, before it starts"));
            }
            Ok((level, Some(until)))
        }
        _ => Err("the first line is `level N` or `level N until M`".into()),
    }
}

fn recorded(rest: &str, methods: &[(Seat, Vec<String>)]) -> Result<(Seat, Vec<String>), String> {
    let (first, kinds) = word(rest);
    let seat = seat(first)?;
    if methods.iter().any(|(recorded, _)| *recorded == seat) {
        return Err(format!("`methods {first}` is recorded already"));
    }
    let kinds: Vec<String> =
        serde_json::from_str(kinds).map_err(|error| format!("methods {first}: {error}"))?;
    Ok((seat, kinds))
}

fn opened(seat: Seat, panes: &[(u32, u32)]) -> bool {
    match seat {
        Seat::Slot => panes.iter().any(|(window, _)| *window == 1),
        Seat::Pane { window, pane } => panes.contains(&(window, pane)),
    }
}

fn parsed_line(line: &str, panes: &mut Vec<(u32, u32)>) -> Result<Line, String> {
    let (first, rest) = word(line);
    if first == "input" {
        return input(rest, panes);
    }
    let seat = seat(first)?;
    if !opened(seat, panes) {
        return Err(format!("`{first}` names no pane an input opened"));
    }
    let (arrow, rest) = word(rest);
    let (name, payload) = word(rest);
    let kind = kind(name).ok_or_else(|| format!("`{name}` is not a kind scenarios know"))?;
    let payload: Value =
        serde_json::from_str(payload).map_err(|error| format!("{}: {error}", kind.kind))?;
    match arrow {
        "->" => {
            kind.request(&payload)?;
            Ok(Line::Call {
                seat,
                kind,
                request: payload,
            })
        }
        "<-" if kind.feed == Feed::Asked => Err(format!(
            "`{}` is an ask: its answer is not a line",
            kind.kind
        )),
        "<-" => {
            kind.item(&payload, &|window| window)?;
            Ok(Line::Item {
                seat,
                kind,
                item: payload,
            })
        }
        other => Err(format!("`{other}` is neither -> nor <-")),
    }
}

fn input(rest: &str, panes: &mut Vec<(u32, u32)>) -> Result<Line, String> {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let number = |word: &str| {
        word.parse::<u32>()
            .map_err(|_| format!("`{word}` is no number"))
    };
    let (window, pane, program) = match words.as_slice() {
        ["open", "window", window, "pane", pane, program] => (*window, *pane, *program),
        ["front", "window", window] => {
            let window = number(window)?;
            if !panes.iter().any(|(open, _)| *open == window) {
                return Err(format!("window {window} is not open"));
            }
            return Ok(Line::Front { window });
        }
        _ => {
            return Err(format!(
                "`input {rest}` is neither `input open window M pane N PROGRAM` nor `input front window M`"
            ));
        }
    };
    let (window, pane) = (number(window)?, number(pane)?);
    if window == 0 {
        return Err("windows count from 1".into());
    }
    if panes.contains(&(window, pane)) {
        return Err(format!("window {window} pane {pane} is open already"));
    }
    panes.push((window, pane));
    Ok(Line::Open {
        window,
        pane,
        program: program.to_owned(),
    })
}

fn seat(word: &str) -> Result<Seat, String> {
    if word == "slot" {
        return Ok(Seat::Slot);
    }
    let pane = word
        .strip_prefix('w')
        .and_then(|rest| rest.split_once('p'))
        .and_then(|(window, pane)| {
            Some(Seat::Pane {
                window: window.parse().ok()?,
                pane: pane.parse().ok()?,
            })
        });
    pane.ok_or_else(|| format!("`{word}` is neither `slot` nor `wMpN`"))
}

fn word(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    match line.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim_start()),
        None => (line, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scenario_reads_at_a_level_this_wire_reaches() {
        let read = all().expect("every scenario reads");
        assert_eq!(read.len(), ALL.len());
        assert!(
            read.iter()
                .all(|scenario| scenario.level <= crate::WIRE_LEVEL)
        );
    }

    #[test]
    fn every_kind_a_scenario_records_is_one_a_host_of_this_wire_answers() {
        for scenario in all().expect("every scenario reads") {
            for (seat, kinds) in &scenario.methods {
                let answered =
                    |kind: &str| methods::ALL.contains(&kind) && !methods::RETIRED.contains(&kind);
                let unanswered: Vec<&String> =
                    kinds.iter().filter(|kind| !answered(kind)).collect();
                assert!(
                    unanswered.is_empty(),
                    "{}: `methods {seat:?}` records {unanswered:?}, which no host of this wire answers",
                    scenario.name
                );
            }
        }
    }

    #[test]
    fn a_scenario_holds_until_its_successor_level_and_records_each_seats_host() {
        let text = "level 3 until 5\nmethods slot [\"slot.close\"]\ninput open window 1 pane 0 a\n";
        let read = parse("t", text).expect("it reads");
        let holds: Vec<u32> = (1..7).filter(|level| read.holds_at(*level)).collect();
        assert_eq!(holds, [3, 4]);
        let hosted = read
            .hosted(Seat::Slot)
            .expect("the slot's answer is recorded");
        assert_eq!(
            (hosted.level, hosted.kinds),
            (3, vec!["slot.close".to_owned()])
        );
        assert_eq!(read.hosted(Seat::Pane { window: 1, pane: 0 }), None);
    }

    #[test]
    fn a_line_that_does_not_read_names_where_and_why() {
        let refused = |text: &str| parse("t", text).unwrap_err();
        let opened = "level 1\ninput open window 1 pane 0 a\n";
        assert_eq!(
            refused("input open window 1 pane 0 a"),
            "t:1: the first line is `level N` or `level N until M`"
        );
        assert!(refused("level 4 until 4").contains("before it starts"));
        let twice = format!(
            "level 1\nmethods slot []\nmethods slot []\n{}",
            &opened[8..]
        );
        assert!(refused(&twice).starts_with("t:3: `methods slot` is recorded already"));
        let unopened = format!("level 1\nmethods w2p0 []\n{}", &opened[8..]);
        assert!(refused(&unopened).contains("which no input opens"));
        assert!(
            refused("level 1\nslot -> slot.opened null").starts_with("t:2: `slot` names no pane")
        );
        let ask = format!("{opened}slot <- slot.close {{\"program\":\"a\",\"item\":\"b\"}}");
        assert!(refused(&ask).contains("is an ask"));
        assert!(refused(&format!("{opened}slot -> slot.nothing null")).contains("not a kind"));
        let mistyped = refused(&format!("{opened}w1p0 -> host.showing 7"));
        assert!(mistyped.starts_with("t:3: host.showing:"), "{mistyped}");
    }

    #[test]
    fn a_hosts_window_numbers_map_to_the_scenarios_own_and_back() {
        let windows = kind(methods::WatchSlotWindows::KIND).expect("slot.windows is a kind");
        let item = serde_json::json!({
            "here": 1,
            "front": 2,
            "windows": [{"window": 2, "panes": [], "front_pane": 0}],
        });
        let hosted = windows
            .item(&item, &|window| window + 40)
            .expect("it encodes");
        let read: methods::SlotWindows = methods::decode(&hosted).expect("it decodes");
        assert_eq!(
            (read.here, read.front, read.windows[0].window),
            (41, Some(42), 42)
        );
        assert_eq!(windows.heard(&hosted, &|window| window - 40), Ok(item));
    }
}
