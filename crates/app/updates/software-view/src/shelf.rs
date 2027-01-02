//! What the page lists, put together from its parts, each a read of its own: what the node offers,
//! what the network runs, what the networks it follows sent, what is planned for all of it, and how
//! what runs stands on a node (README).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::join_all;
use release_contract::LinkId;
use releaser::Releaser;
use schedule_view::{Offered, Reader};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::channel::{Channels, Origins, Release, Sent, Update};
use crate::own::Providers;
use crate::pack::{Asked, Before, Checked, Offers, Pack, Runs, Stands};
use crate::picked::Shown;
use crate::place::{Group, Place};
use crate::senders::Senders;
use crate::{names, pack, web_app};

/// What the connected node offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub apps: Vec<Offered>,
    pub web: Option<Offered>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roster {
    pub runs: BTreeMap<String, Runs>,
    pub renames: BTreeMap<String, String>,
    pub roles: Vec<(String, String)>,
}

/// What the plan is made over: what the node offers, what runs, and what came from others where a
/// program fills release's role.
#[derive(Clone, Debug)]
pub struct Parts {
    pub catalog: Catalog,
    pub roster: Roster,
    pub sent: Option<Sent>,
    /// Whether both said what they offer: where one could not be read, it stands above as offering nothing.
    pub is_read: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub pack: Pack,
    pub channels: Option<Channels>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Offering {
    Apps,
    Nothing,
    /// The node does not tell this reader, so asking again answers the same.
    Untold,
    Unread(Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    pub pack: Pack,
    pub channels: Option<Channels>,
    pub senders: Option<Senders>,
    pub offering: Offering,
    pub sent_unread: Option<Error>,
    pub senders_unread: Option<Error>,
    #[serde(default)]
    pub not_allowed: BTreeSet<String>,
    #[serde(default)]
    pub on_no_node: BTreeSet<String>,
}

impl Roster {
    pub fn releaser(&self) -> Option<Releaser> {
        Releaser::among(&self.roles)
    }
}

impl Catalog {
    /// Whether the node still has each of `codes` to put on the network.
    pub fn offers_all(&self, codes: &[String]) -> bool {
        let has = |code: &String| {
            let mut offered = self.apps.iter().chain(&self.web);
            offered.any(|offered| offered.code == *code)
        };
        codes.iter().all(has)
    }
}

impl Parts {
    fn offers(self, origins: &Origins) -> (Roster, Offers, Option<Channels>) {
        let Self {
            catalog,
            roster,
            sent,
            is_read,
        } = self;
        let ids = catalog.apps.iter().map(|app| app.id.clone());
        let sent_here = sent.iter().flat_map(Sent::names);
        let providers =
            is_read.then(|| Providers::of(&ids.chain(sent_here).collect(), &roster.renames));
        let Some(sent) = sent else {
            let offers = Offers {
                providers,
                apps: catalog.apps.into_iter().chain(catalog.web).collect(),
                brought: None,
                turned_back: BTreeSet::new(),
            };
            return (roster, offers, None);
        };
        let brought = sent.beside(&roster.runs, &roster.renames, origins);
        let here = brought.here();
        let mut apps = brought.over(catalog.apps, &roster.runs, &roster.renames);
        apps.splice(0..0, brought.rows);
        let offers = Offers {
            apps,
            brought: Some(here),
            turned_back: BTreeSet::new(),
            providers,
        };
        (roster, offers, Some(brought.channels))
    }

    pub async fn plan(self, host: Host, reader: Reader) -> Result<Plan, Error> {
        let origins = match &self.sent {
            Some(sent) => sent.origins(&host, &self.roster).await,
            None => Origins::new(),
        };
        let (roster, offers, channels) = self.offers(&origins);
        let pack = pack::read(&host, &reader, roster, offers).await?;
        Ok(Plan {
            channels: channels.map(|channels| channels.beside(&pack)),
            pack,
        })
    }

    pub fn unplanned(self, refusal: Error) -> Plan {
        let (roster, offers, channels) = self.offers(&Origins::new());
        let pack = Pack::unplanned(roster, offers, refusal);
        Plan {
            channels: channels.map(|channels| channels.beside(&pack)),
            pack,
        }
    }
}

impl Shelf {
    pub fn offers_apps(&self) -> bool {
        self.offering == Offering::Apps
    }

    pub fn is_allowed(&self, app: &str) -> bool {
        !self.not_allowed.contains(app)
    }

    pub fn needs_a_node(&self, app: &str) -> bool {
        self.on_no_node.contains(app)
    }

    fn group(&self, app: &str) -> Group {
        if self.pack.is_own(app) {
            return Group::Own;
        }
        let is_view = self.pack.offer(app).is_some_and(|offer| offer.view);
        let is_new = self.is_update(app) || self.changes_otherwise(app);
        match (is_new, self.runs(app), is_view) {
            (true, ..) => Group::Updates,
            (false, true, _) if !self.is_allowed(app) => Group::NotAllowed,
            (false, true, _) => Group::Running,
            (false, false, false) => Group::ToAdd,
            (false, false, true) => Group::Views,
        }
    }

    pub fn grouped(&self) -> Vec<(Group, Vec<Place>)> {
        let of = |group: Group| {
            let rows = self.rows().into_iter();
            let rows = rows.filter(|row| self.group(row) == group);
            let rows = rows.map(|row| Place::App(row.to_owned()));
            (group, rows.collect())
        };
        let apps = [
            Group::Updates,
            Group::NotAllowed,
            Group::Running,
            Group::ToAdd,
            Group::Views,
        ];
        let nodes = (Group::Nodes, vec![Place::Core, Place::Halo]);
        let first = [of(Group::Own), nodes].into_iter();
        first.chain(apps.map(of)).collect()
    }

    fn channels_read(&self) -> Option<&Channels> {
        let channels = self.channels.as_ref();
        channels.filter(|_| self.sent_unread.is_none())
    }

    pub fn follows_nothing(&self) -> bool {
        let channels = self.channels_read();
        channels.is_some_and(|channels| !channels.follows)
    }

    pub fn awaits_a_link(&self) -> bool {
        let channels = self.channels_read();
        channels.is_some_and(|channels| channels.awaits_a_link)
    }

    pub fn runs(&self, id: &str) -> bool {
        self.pack.runs.contains_key(id)
    }

    pub fn title<'a>(&'a self, id: &'a str) -> &'a str {
        self.pack.title(id)
    }

    pub fn summary(&self, id: &str) -> String {
        self.pack.words(id).summary.to_owned()
    }

    pub fn released(&self, id: &str) -> Option<&Update> {
        self.channels.as_ref()?.update(id)
    }

    pub fn codes(&self, id: &str) -> Vec<(&'static str, &str)> {
        let pack = &self.pack;
        let live = pack.runs.get(id).map(|runs| &runs.code);
        let before = pack.may_go_back(id).map(|before| &before.code);
        let released = self.released(id).map(|update| &update.code);
        let offered = pack.offer(id).map(|offer| &offer.code);
        let codes = [
            (say!(live_code_in_text), live),
            (say!(code_before_in_text), before),
            (say!(new_code_in_text), released),
            (say!(new_code_in_text), offered),
        ];
        let codes = codes.into_iter();
        let codes = codes.filter_map(|(which, code)| Some((which, code?.as_str())));
        codes.collect()
    }

    pub fn sender(&self, link: LinkId, channel: &str) -> Option<String> {
        self.senders.as_ref()?.title(link, channel)
    }

    pub fn release(&self, code: &str) -> Option<&Release> {
        self.channels.as_ref()?.releases.get(code)
    }

    pub fn goes_on_by_itself(&self, update: &Update) -> bool {
        let roles = self.pack.roles.iter().cloned().collect();
        let is_the_votes = programs_role::the_votes_alone(&roles, &update.app);
        let goes_by_vote = is_the_votes || self.pack.web(&update.app).is_some();
        let senders = self.senders.as_ref();
        let is_automatic =
            senders.is_some_and(|senders| senders.is_automatic(update.link, &update.channel));
        is_automatic && !goes_by_vote && self.pack.takes_on(&update.app).is_empty()
    }

    pub fn may_be_older(&self, id: &str) -> bool {
        self.released(id).is_some_and(|update| update.may_be_older)
    }

    pub fn is_all_that_was_asked(&self, checked: &Checked, shown: Option<&Shown>) -> bool {
        let was_told = matches!(checked.asked, Asked::App(_));
        let shown = shown.filter(|_| was_told);
        let is_news = |id: &String| self.may_be_older(id) || !self.pack.takes_on(id).is_empty();
        let brings_news = checked.apps.iter().any(is_news);
        let was_told_for_good = shown.is_some_and(|shown| shown.for_good.is_some());
        let stays_for_good = !checked.for_good.is_empty() && !was_told_for_good;
        let told = shown.map(|shown| shown.every_link.clone());
        let opens_untold = !told.unwrap_or_default().says_all_of(&checked.every_link);
        let has_news = stays_for_good || opens_untold || (brings_news && !was_told);
        self.pack.is_all_that_was_asked(checked) && !has_news
    }

    pub fn packed(&self, id: &str) -> Option<Stands> {
        let is_here = self.released(id).is_none_or(|update| update.is_here);
        let stands = self.pack.stands(id);
        let has_nothing_new = [
            Stands::Same,
            Stands::NotOffered,
            Stands::Unread,
            Stands::OtherwiseNamed,
        ];
        let is_new = !has_nothing_new.contains(&stands);
        (is_here && is_new && self.pack.runs.contains_key(id)).then_some(stands)
    }

    pub fn is_update(&self, id: &str) -> bool {
        self.released(id).is_some() || self.packed(id).is_some()
    }

    /// Whether what runs under `id` is to change by something this page does not offer.
    pub fn changes_otherwise(&self, id: &str) -> bool {
        self.runs(id) && self.packed(id).is_none() && self.pack.coming(id).is_some()
    }

    /// Everything offered or released here, and every program that runs, offered by anyone or not.
    pub fn rows(&self) -> Vec<&str> {
        let offered = self.pack.offered.iter().map(|app| app.id.as_str());
        let released = self.channels.iter().flat_map(|channels| &channels.updates);
        let released = released.map(|update| update.app.as_str());
        let runs = self.pack.runs.keys().map(String::as_str);
        let mut listed = BTreeSet::new();
        let each = offered.chain(released).chain(runs);
        each.filter(|id| listed.insert(*id)).collect()
    }

    /// Whether an app without a row is one nobody runs or offers here: nothing the rows are made of
    /// was refused.
    pub fn lists_all(&self) -> bool {
        let is_offering_read = matches!(self.offering, Offering::Apps | Offering::Nothing);
        is_offering_read && self.sent_unread.is_none() && self.pack.unread.is_none()
    }

    /// How many apps have a newer version: whoever looks after one this network made has it already.
    pub fn updates(&self) -> usize {
        let rows = self.rows().into_iter();
        let rows = rows.filter(|id| !self.pack.is_own(id));
        rows.filter(|id| self.is_update(id)).count()
    }

    /// Whether `id` runs the newest version of it that this network knows of.
    pub fn is_newest(&self, id: &str) -> bool {
        let stands = self.pack.stands(id) == Stands::Same;
        let runs = self.pack.runs.get(id);
        let is_known = match &self.channels {
            None => self.pack.offer(id).is_some() && self.pack.unread.is_none(),
            Some(channels) => runs.is_some_and(|runs| channels.releases.contains_key(&runs.code)),
        };
        stands && is_known && !self.pack.is_own(id)
    }

    pub fn outdated(&self) -> Vec<String> {
        let rows = self.rows().into_iter();
        let rows = rows.filter(|id| !self.pack.is_own(id));
        rows.filter(|id| self.packed(id) == Some(Stands::Differs))
            .map(str::to_owned)
            .collect()
    }
}

pub async fn catalog(host: Host) -> Result<Catalog, Error> {
    Ok(Catalog {
        apps: schedule_view::offered(&host).await?,
        web: web_app::offered(&host).await?,
    })
}

pub async fn roster(host: Host, shown: Option<&Pack>) -> Result<Roster, Error> {
    let (height, programs, views) = host.query(programs_role::ask::Roster).await?;
    let programs = programs.into_iter();
    let programs = programs.map(|entry| (entry.program, entry.code, entry.params, false));
    let views = views.into_iter();
    let views = views.map(|view| (view.name, view.view, Vec::new(), true));
    let reading = &host;
    let listed = programs
        .chain(views)
        .map(|(id, code, params, is_view)| async move {
            let runs = schedule_view::code_id(&code);
            let same = shown.and_then(|pack| pack.runs.get(&id));
            let same = same.filter(|before| before.code == runs);
            let introduction = match same.and_then(|before| before.introduction.as_ref()) {
                Some(known) => known.clone(),
                None => names::introduction(reading, &id, code).await,
            };
            let entry = Runs {
                code: runs,
                params,
                before: None,
                introduction: Some(introduction),
                is_view,
            };
            (id, entry)
        });
    let listed = join_all(listed).await;
    let mut runs: BTreeMap<String, Runs> = listed.into_iter().collect();
    let names: Vec<String> = runs.keys().cloned().collect();
    let told = schedule_view::all_of_each(&host, &names).await?;
    for (runs, name) in runs.values_mut().zip(told) {
        let before = name.and_then(|name| name.before);
        runs.before = before.map(|before| Before {
            code: schedule_view::code_id(&before.code),
            time: before.time,
            undone: before.undone,
        });
    }
    Ok(Roster {
        runs,
        renames: names::renames(&host, height).await?,
        roles: schedule_view::roles(&host).await?,
    })
}

pub async fn read_again(host: &Host, reader: &Reader, shown: Pack) -> Result<Pack, Error> {
    let roster = roster(host.clone(), Some(&shown)).await?;
    let offers = Offers {
        apps: shown.as_the_node_offers(),
        brought: shown.brought,
        turned_back: shown.turned_back,
        providers: shown
            .providers
            .map(|they| they.with_renames(&roster.renames)),
    };
    let mut pack = pack::read(host, reader, roster, offers).await?;
    pack.chooses(shown.chosen);
    Ok(pack)
}
