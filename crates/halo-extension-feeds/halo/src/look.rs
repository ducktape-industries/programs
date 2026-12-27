//! One look at an address. For a sample, the first things it lists beside every field they came
//! with; for a feed's beginning, its first page; and after that what is new or other than the feed
//! has, on as many pages as have any. A page of nothing but what the recipe leaves out counts as
//! none: the next one is read in its place. A look that is not whole brings nothing.
use feeds::recipe::{filled, hole_of, spelled};
use feeds::{
    FeedId, Field, Form, Got, Handed, LookFor, PageRequest, Part, Query, REMOVED, Reached, Recipe,
    Reply, Sample, Sampled, Thing, When, Why, host_of,
};
use program::Ctx;
use serde_json::Value;

use crate::calendar::Calendar;
use crate::fetch::{self, Opened, joined};
use crate::{broke_off, calendar, forms, hosted, items, moments, page};

const ASKED_AT_ONCE: usize = 100;
const LANDED_AT_ONCE: usize = 50;
const SHOWN: usize = 3;
const FIELDS: usize = 100;
const LETTERS: usize = 200;

pub(crate) async fn made(ctx: &Ctx, feed: FeedId, handed: &Handed) -> Vec<Got> {
    let looked = match (handed.look.is_for, &handed.recipe) {
        (LookFor::ASample, _) => sampled(ctx, feed, handed).await.map(|got| vec![got]),
        (_, Some(recipe)) => {
            let looked = Looked {
                ctx,
                feed,
                handed,
                recipe,
            };
            looked.followed().await
        }
        (_, None) => Err(Why::Unknown {
            host: host_of(&handed.address),
        }),
    };
    looked.unwrap_or_else(|why| vec![Got::Failed(why)])
}

/// An answer read by a recipe: its items, and how many more its recipe leaves out.
struct Page<'a> {
    recipe: &'a Recipe,
    opened: Opened,
    items: Vec<Value>,
    left_out: usize,
    /// The newest anything on it says it is, among it what its recipe leaves out: a list goes by
    /// that, so everything newer was on it.
    newest: Option<Newest>,
    whole: Value,
    calendar: Calendar,
    now: u64,
}

/// A thing as a page lists it, and whether it is an event nobody can go to any more.
struct Listed {
    thing: Thing,
    is_gone_by: bool,
}

impl<'a> Page<'a> {
    fn read(recipe: &'a Recipe, opened: Opened, now: u64) -> Result<Page<'a>, Why> {
        let listed = forms::listed(&recipe.form, &opened.text(), now);
        let listed = listed.map_err(|said| Why::Unreadable {
            host: host_of(&opened.at),
            said,
        })?;
        let newest = newest(recipe, &listed.items);
        let is_left_out = |item: &Value| {
            let skip = recipe.skip.as_deref();
            skip.is_some_and(|place| items::holds_something(item, place))
        };
        let (left_out, items): (Vec<Value>, Vec<Value>) =
            listed.items.into_iter().partition(is_left_out);
        Ok(Page {
            recipe,
            opened,
            items,
            left_out: left_out.len(),
            newest,
            whole: listed.whole,
            calendar: listed.calendar,
            now,
        })
    }

    fn host(&self) -> String {
        host_of(&self.opened.at)
    }

    fn is_all_left_out(&self) -> bool {
        self.items.is_empty() && self.left_out > 0
    }

    fn is_a_calendar(&self) -> bool {
        self.recipe.form == Form::Calendar
    }

    fn when(&self, item: &Value, place: &str) -> Option<When> {
        if place.is_empty() {
            return None;
        }
        match self.is_a_calendar() {
            true => {
                let value = items::found(item, place).into_iter().next()?;
                self.calendar.when(item, place, value)
            }
            false => items::part(item, place).map(|said| moments::read(&said)),
        }
    }

    fn listed(&self, item: &Value) -> Listed {
        let parts = &self.recipe.parts;
        let said = |place: &str| items::part(item, place).unwrap_or_default();
        let plain = |place: &str| items::plain(&said(place));
        let is_over = |over: &feeds::Over| {
            let says = said(&over.at);
            over.says
                .iter()
                .any(|word| word.eq_ignore_ascii_case(&says))
        };
        let thing = Thing {
            id: said(&parts.id),
            title: plain(&parts.title),
            words: plain(&parts.words),
            who: plain(&parts.who),
            at: self.when(item, &parts.at),
            created: self.when(item, &parts.created),
            changed: self.when(item, &parts.changed),
            state: said(&parts.state),
            over: self.recipe.over.as_ref().is_some_and(is_over),
            link: said(&parts.link),
        }
        .kept();
        let is_past = thing.at.as_ref().is_some_and(|at| at.is_before(self.now));
        let may_be_gone_by = self.is_a_calendar() && !calendar::may_fall_again(item);
        Listed {
            thing,
            is_gone_by: is_past && may_be_gone_by,
        }
    }

    /// Its things, without what has no id to know it by the next time. A calendar lists its events in
    /// no order, so they stand as they come: the soonest first.
    fn things(&self) -> Vec<Listed> {
        let listed = self.items.iter().map(|item| self.listed(item));
        let mut listed: Vec<Listed> = listed.filter(|one| !one.thing.id.is_empty()).collect();
        if self.is_a_calendar() {
            let comes = |one: &Listed| one.thing.at.as_ref().and_then(When::stands_at);
            listed.sort_by_key(|one| comes(one).unwrap_or(u64::MAX));
        }
        listed
    }

    fn has(&self, item: &Value, part: Part) -> bool {
        let place = self.recipe.parts.at(part);
        let is_said_wherever_it_is = match part {
            Part::Id | Part::Title | Part::At | Part::Changed => true,
            Part::Words | Part::Who | Part::Created | Part::State | Part::Link => false,
        };
        match self.recipe.form.says_what_is_empty() {
            true => items::has(item, place),
            false => is_said_wherever_it_is && items::part(item, place).is_some(),
        }
    }

    /// The parts every one of its things has.
    fn always(&self) -> Vec<Part> {
        let has_items = !self.items.is_empty();
        let parts = Part::ALL.into_iter().filter(|part| {
            let is_read = !self.recipe.parts.at(*part).is_empty();
            is_read && self.items.iter().all(|item| self.has(item, *part))
        });
        parts.filter(|_| has_items).collect()
    }

    /// The first of these parts that none of its things has any more.
    fn lacks(&self, always: &[Part]) -> Option<Part> {
        let has_items = !self.items.is_empty();
        let mut always = always.iter().copied().filter(|_| has_items);
        always.find(|part| !self.items.iter().any(|item| self.has(item, *part)))
    }
}

/// When something changed last, in its service's own words, and where that stands among others.
struct Newest {
    at: u64,
    said: String,
}

impl Newest {
    fn read(said: String) -> Option<Newest> {
        let at = moments::read(&said).stands_at()?;
        Some(Newest { at, said })
    }
}

/// The newest that any of these items says of when it was changed, or made where it says only that.
fn newest(recipe: &Recipe, items: &[Value]) -> Option<Newest> {
    let place = match recipe.parts.changed.as_str() {
        "" => &recipe.parts.created,
        changed => changed,
    };
    let said = items.iter().filter_map(|item| items::part(item, place));
    said.filter_map(Newest::read).max_by_key(|newest| newest.at)
}

/// When a thing was last touched, as far as it says.
fn touched(thing: &Thing) -> Option<u64> {
    let said = thing.changed.as_ref().or(thing.created.as_ref());
    said.and_then(When::stands_at)
}

/// The address a recipe reads for a feed, asked only for what changed after `since` where the
/// recipe can.
fn address_of(handed: &Handed, recipe: &Recipe, since: Option<&str>) -> Result<String, Why> {
    let held = |named: &str| hole_of(&handed.holes, named);
    let read = filled(&recipe.read, held).ok_or_else(|| Why::Unreadable {
        host: host_of(&handed.address),
        said: "its recipe reads an address this one does not fill".into(),
    })?;
    let narrowed = since
        .zip(recipe.since.as_deref())
        .and_then(|(changed, since)| {
            filled(since, |named| match named {
                "changed" => Some(page::encoded(changed)),
                named => held(named),
            })
        });
    Ok(match (narrowed, read.contains('?')) {
        (Some(narrowed), true) => format!("{read}&{narrowed}"),
        (Some(narrowed), false) => format!("{read}?{narrowed}"),
        (None, _) => read,
    })
}

/// The recipe an address reads by from what it answers, or from the feed its page says it has.
async fn recognised(ctx: &Ctx, handed: &Handed) -> Result<(Recipe, Opened), Why> {
    let now = handed.look.since;
    let by_its_answer = |opened: &Opened| {
        let kind = opened.header("content-type").unwrap_or_default();
        forms::recognised(kind, &opened.at, &opened.text())
    };
    let opened = fetch::whole(ctx, &handed.address, &[], now).await?;
    if let Some(recipe) = by_its_answer(&opened) {
        return Ok((recipe, opened));
    }
    let unknown = Why::Unknown {
        host: host_of(&handed.address),
    };
    let Some(beside) = forms::beside(&opened.text()) else {
        return Err(unknown);
    };
    let read = spelled(&joined(&opened.at, &beside));
    let opened = fetch::whole(ctx, &read, &[], now).await?;
    let recipe = by_its_answer(&opened).ok_or(unknown)?;
    Ok((Recipe { read, ..recipe }, opened))
}

async fn sampled(ctx: &Ctx, feed: FeedId, handed: &Handed) -> Result<Got, Why> {
    let now = handed.look.since;
    let (recipe, opened) = match &handed.recipe {
        Some(recipe) => {
            let address = address_of(handed, recipe, None)?;
            let opened = fetch::whole(ctx, &address, &recipe.headers, now).await?;
            (recipe.clone(), opened)
        }
        None => recognised(ctx, handed).await?,
    };
    let looked = Looked {
        ctx,
        feed,
        handed,
        recipe: &recipe,
    };
    let first = address_of(handed, &recipe, None)?;
    let page = looked.listed(first, opened).await?.page;
    let host = page.host();
    let mut shown: Vec<(Listed, &Value)> = page
        .items
        .iter()
        .map(|item| (page.listed(item), item))
        .filter(|(listed, _)| !listed.thing.id.is_empty())
        .collect();
    if page.items.is_empty() {
        return Err(Why::Empty { host });
    }
    if shown.is_empty() {
        return Err(Why::Unreadable {
            host,
            said: format!("nothing it lists has an id at {}", recipe.parts.id),
        });
    }
    if page.is_a_calendar() {
        shown.sort_by_key(|(listed, _)| {
            let at = listed.thing.at.as_ref().and_then(When::stands_at);
            (listed.is_gone_by, at.map(|at| at.abs_diff(now)))
        });
    }
    let shown = shown.into_iter().take(SHOWN);
    let things = shown.map(|(listed, item)| Sampled {
        thing: listed.thing,
        fields: fields(&page, item),
    });
    let sample = Sample {
        host,
        things: things.collect(),
        came: u32::try_from(page.items.len()).unwrap_or(u32::MAX),
    };
    Ok(Got::Sample {
        recipe: Box::new(recipe),
        sample,
    })
}

/// Every field an item came with, those its recipe reads first.
fn fields(page: &Page, item: &Value) -> Vec<Field> {
    let read: Vec<&str> = Part::ALL
        .into_iter()
        .flat_map(|part| page.recipe.parts.at(part).split(['|', '{', '}']))
        .collect();
    let places = items::places(item);
    let (first, others): (Vec<_>, Vec<_>) = places
        .into_iter()
        .partition(|(at, _)| read.contains(&at.as_str()));
    let fields = first.into_iter().chain(others).take(FIELDS);
    let field = |(at, said): (String, String)| {
        let words: Vec<&str> = said.split_whitespace().collect();
        let when = page.when(item, &at).filter(|when| when.clock.is_some());
        Field {
            at,
            said: words.join(" ").chars().take(LETTERS).collect(),
            when,
        }
    };
    fields.map(field).collect()
}

struct Looked<'a> {
    ctx: &'a Ctx,
    feed: FeedId,
    handed: &'a Handed,
    recipe: &'a Recipe,
}

/// A list as far as it was read: the page it came to, the address of each page, its first one's tag,
/// and the newest any said.
struct List<'a> {
    page: Page<'a>,
    read: Vec<String>,
    tag: Option<String>,
    newest: Option<Newest>,
}

impl<'a> Looked<'a> {
    fn now(&self) -> u64 {
        self.handed.look.since
    }

    async fn ask(&self, query: Query) -> Result<Reply, Why> {
        let reply = hosted::ask(self.ctx, &query).await;
        reply.map_err(|error| broke_off(self.handed, &error.message))
    }

    async fn opened(&self, address: &str) -> Result<Opened, Why> {
        fetch::whole(self.ctx, address, &self.recipe.headers, self.now()).await
    }

    /// The list whose first page came, read as far as the first page that holds more than what its
    /// recipe leaves out.
    async fn listed(&self, first: String, opened: Opened) -> Result<List<'a>, Why> {
        let mut page = Page::read(self.recipe, opened, self.now())?;
        let mut list = List {
            tag: page.opened.header("etag").map(str::to_owned),
            newest: page.newest.take(),
            read: vec![first],
            page,
        };
        while list.page.is_all_left_out() {
            if !self.turned(&mut list).await? {
                break;
            }
        }
        Ok(list)
    }

    /// The list as anyone reads it, not asked only for what changed.
    async fn whole_list(&self) -> Result<List<'a>, Why> {
        let first = address_of(self.handed, self.recipe, None)?;
        let opened = self.opened(&first).await?;
        self.listed(first, opened).await
    }

    /// Turns a list to its next page. False where it ends, or names a page that was read already.
    async fn turned(&self, list: &mut List<'a>) -> Result<bool, Why> {
        let turned = u32::try_from(list.read.len() - 1).unwrap_or(u32::MAX);
        let from = &list.page;
        let next =
            self.recipe.next.as_ref().and_then(|next| {
                page::after(next, &list.read[0], &from.opened, &from.whole, turned)
            });
        let Some(next) = next.filter(|next| !list.read.contains(next)) else {
            return Ok(false);
        };
        let mut page = Page::read(self.recipe, self.opened(&next).await?, self.now())?;
        let newest = list.newest.take().into_iter().chain(page.newest.take());
        list.newest = newest.max_by_key(|newest| newest.at);
        list.page = page;
        list.read.push(next);
        Ok(true)
    }

    async fn followed(&self) -> Result<Vec<Got>, Why> {
        match self.handed.look.is_for {
            LookFor::WhatMoved => self.what_moved().await,
            LookFor::ASample | LookFor::ItsBeginning => self.its_beginning().await,
        }
    }

    async fn its_beginning(&self) -> Result<Vec<Got>, Why> {
        let list = self.whole_list().await?;
        let listed = list.page.things().into_iter();
        let ahead = listed.filter(|listed| !listed.is_gone_by);
        let reached = Reached {
            newest: list.newest.map(|newest| newest.said),
            tag: list.tag,
            always: list.page.always(),
        };
        Ok(carried(ahead.map(|listed| listed.thing).collect(), reached))
    }

    async fn what_moved(&self) -> Result<Vec<Got>, Why> {
        let since = self.handed.newest.as_deref();
        let is_a_calendar = self.recipe.form == Form::Calendar;
        // A calendar's repeating events move on by themselves, so one that did not change is read too.
        let tag = self.handed.tag.as_deref().filter(|_| !is_a_calendar);
        let first = address_of(self.handed, self.recipe, since)?;
        let headers = &self.recipe.headers;
        let opened = match fetch::opened(self.ctx, &first, headers, tag, self.now()).await? {
            fetch::Page::Whole(opened) => opened,
            fetch::Page::AsItWas => {
                let reached = Reached {
                    tag: self.handed.tag.clone(),
                    ..Reached::default()
                };
                return Ok(carried(Vec::new(), reached));
            }
        };
        let mut list = self.listed(first, opened).await?;
        let mut is_narrowed = since.is_some() && self.recipe.since.is_some();
        let is_too_few_to_judge = is_narrowed && list.page.lacks(&self.handed.always).is_some();
        if is_too_few_to_judge {
            is_narrowed = false;
            list = self.whole_list().await?;
        }
        if let Some(part) = list.page.lacks(&self.handed.always) {
            return Err(Why::PartGone {
                host: list.page.host(),
                part,
            });
        }
        let mut things = match is_a_calendar {
            true => self.removed(&list.page).await?,
            false => Vec::new(),
        };
        let mut is_further_back = false;
        loop {
            let moved = self.others(&list.page, is_further_back).await?;
            let may_have_more = !moved.is_empty() || (is_narrowed && list.page.left_out > 0);
            things.extend(moved);
            let goes_on = may_have_more && self.turned(&mut list).await?;
            if !goes_on {
                break;
            }
            is_further_back = true;
        }
        let reached = Reached {
            newest: list.newest.map(|newest| newest.said),
            tag: list.tag,
            always: Vec::new(),
        };
        Ok(carried(things, reached))
    }

    /// What a page has that the feed has otherwise or not at all. Past the page a look began on, one the
    /// feed has not is no news unless it was touched since the last look: it is only further back.
    async fn others(&self, page: &Page<'_>, is_further_back: bool) -> Result<Vec<Thing>, Why> {
        let last = self.handed.newest.clone().and_then(Newest::read);
        let is_touched = |thing: &Thing| match (touched(thing), &last) {
            (Some(touched), Some(last)) => touched >= last.at,
            _ => false,
        };
        let is_carried = |listed: &Listed, held: Option<&Thing>| match held {
            Some(held) => *held != listed.thing,
            None if is_further_back => is_touched(&listed.thing),
            None => !listed.is_gone_by,
        };
        let mut others = Vec::new();
        for listed in page.things().chunks(ASKED_AT_ONCE) {
            let ids = listed.iter().map(|one| one.thing.id.clone()).collect();
            let feed = self.feed;
            let known = match self.ask(Query::Known { feed, ids }).await? {
                Reply::Known(known) => known,
                reply => return Err(self.unexpected("Known", &reply)),
            };
            let known = known.iter().map(|held| held.as_ref()?.read());
            let beside = listed.iter().zip(known);
            let carried = beside.filter(|(listed, held)| is_carried(listed, held.as_ref()));
            others.extend(carried.map(|(listed, _)| listed.thing.clone()));
        }
        Ok(others)
    }

    /// The events ahead that a calendar lists no more. One past the last it lists may only be too far
    /// off for it.
    async fn removed(&self, page: &Page<'_>) -> Result<Vec<Thing>, Why> {
        let listed = page.things();
        let dates = listed
            .iter()
            .filter_map(|listed| listed.thing.at.as_ref()?.stands_at());
        let Some(last) = dates.max() else {
            return Ok(Vec::new());
        };
        let is_removed = |thing: &Thing| {
            let at = thing.at.as_ref().and_then(When::stands_at);
            let is_listed = || listed.iter().any(|one| one.thing.id == thing.id);
            at.is_some_and(|at| at < last) && !is_listed()
        };
        let mut removed = Vec::new();
        let mut after = None;
        loop {
            let ahead = Query::Ahead {
                feed: self.feed,
                from: self.now(),
                page: PageRequest::resume(after, ASKED_AT_ONCE as u64),
            };
            let held = match self.ask(ahead).await? {
                Reply::Things(held) => held,
                reply => return Err(self.unexpected("Ahead", &reply)),
            };
            let gone = held
                .items
                .iter()
                .filter_map(|held| Some(held.read()?.thing));
            removed.extend(gone.filter(is_removed).map(|thing| Thing {
                state: REMOVED.to_owned(),
                over: true,
                ..thing
            }));
            match held.next {
                Some(next) => after = Some(next),
                None => return Ok(removed),
            }
        }
    }

    fn unexpected(&self, query: &str, reply: &Reply) -> Why {
        broke_off(self.handed, &hosted::unexpected(query, reply).message)
    }
}

/// What a look brings, some things at a time, its end with the last ones. What a list starts with lands
/// last: a feed shows what came to it last first, and tells of it last.
fn carried(mut things: Vec<Thing>, reached: Reached) -> Vec<Got> {
    things.reverse();
    let mut carried: Vec<Vec<Thing>> = things.chunks(LANDED_AT_ONCE).map(<[_]>::to_vec).collect();
    let last = Got::Things {
        things: carried.pop().unwrap_or_default(),
        end: Some(reached),
    };
    let before = carried
        .into_iter()
        .map(|things| Got::Things { things, end: None });
    before.chain([last]).collect()
}
