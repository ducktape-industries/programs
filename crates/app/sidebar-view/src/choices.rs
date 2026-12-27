//! What the person chose about the app itself, such as its language and its look, on each of their devices:
//! the app says its choices (`slot.choices`), the shared settings Desk keeps hold the account's under one
//! segment for each name (`segment_of`), and of one thing the later choice stands (`Choice::is_later_than`).
use files_sealed::settings::{self, Field, Kind, Shared, Value, Write};
use view::methods::{Choice, Hosted, Method as _, TakeChoices, WatchSlotChoices};
use view::prelude::*;

use crate::Sidebar;

const APP: &str = "app/";

pub(super) fn field() -> Field {
    settings::children(APP, Kind::TextList)
}

pub(super) fn is_choice(key: &str) -> bool {
    key.starts_with(APP)
}

fn segment_of(name: &str) -> String {
    name.replace('%', "%25").replace('/', "%2F")
}

fn name_of(segment: &str) -> String {
    segment.replace("%2F", "/").replace("%25", "%")
}

fn kept(shared: &Shared) -> Vec<Choice> {
    let keys = shared.keys(APP).into_iter();
    keys.filter_map(|key| {
        let said = shared.value::<Vec<String>>(&key)?;
        let [number, value] = <[String; 2]>::try_from(said).ok()?;
        Some(Choice {
            name: name_of(key.strip_prefix(APP)?),
            number: number.parse().ok()?,
            value,
        })
    })
    .collect()
}

fn field_of(choice: Choice) -> (String, Value) {
    let said = vec![choice.number.to_string(), choice.value];
    let name = format!("{APP}{}", segment_of(&choice.name));
    (name, Some(settings::encode(&said)))
}

fn later(of: &[Choice], than: &[Choice]) -> Vec<Choice> {
    let is_later = |choice: &&Choice| {
        let standing = than.iter().find(|standing| standing.name == choice.name);
        standing.is_none_or(|standing| choice.is_later_than(standing))
    };
    of.iter().filter(is_later).cloned().collect()
}

impl Sidebar {
    pub(super) fn follow_choices(&mut self, hosted: Option<&Hosted>, cx: &mut Context<Self>) {
        if !hosted.is_some_and(|hosted| hosted.has(WatchSlotChoices::KIND)) {
            return;
        }
        cx.follow::<WatchSlotChoices>((), |view, choices, cx| match choices {
            Ok(choices) => {
                view.slot.choices = Some(choices);
                view.settle_choices(cx);
            }
            Err(refused) => cx.log_refused("what the person chose about the app", &refused),
        })
        .detach();
    }

    pub(super) fn settle_choices(&mut self, cx: &mut Context<Self>) {
        let is_this_readers = self.desk_ready() & self.shared.settled();
        let Some(here) = self.slot.choices.as_ref().filter(|_| is_this_readers) else {
            return;
        };
        let kept = kept(&self.shared);
        let (tells, takes) = (later(&here.choices, &kept), later(&kept, &here.choices));
        if !takes.is_empty() {
            let choices = view::methods::Choices { choices: takes };
            cx.host().notify::<TakeChoices>(choices);
        }
        if !tells.is_empty() {
            let fields = tells.into_iter().map(field_of).collect();
            self.share_edits(vec![(Write::Edit, fields)], cx);
        }
    }
}
