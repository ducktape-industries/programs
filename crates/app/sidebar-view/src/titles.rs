//! What the programs and their things are called. A thing goes by the title its pane's view wrote
//! while that shows it, else the one its program told (`said.rs`), else the one it told this device
//! before. One its program says nothing of goes by what its link reads as (`view::labels`). Until any is
//! in it is unread. What is kept is the program's own word: a thing nobody named is worded where it is
//! drawn, or two devices in two languages would rename it at each other. An app is called as the rail
//! calls it, with the icon and tint its manifest names.
use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use borsh::{BorshDeserialize, BorshSerialize};
use store::things::Thing;
use view::design;
use view::methods::{BlobManifest, SlotShowing};
use view::prelude::*;

use crate::model::{OpenItem, names_an_app};
use crate::render::Drawn;
use crate::resources::Picked;
use crate::{Mode, Sidebar, shape, words};

/// A program and what is named in it.
pub(crate) type Id = (String, String);

/// What the programs told last on this device of the entries of Folders: the title of each, with
/// nothing in it where nobody named the thing and none where its program says nothing of it, and which
/// go by `Nothing`. Each goes by it until its program tells it here again.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Known {
    titles: BTreeMap<Id, Option<String>>,
    nothing: BTreeSet<Id>,
}

/// What an entry goes by: a name, or `Nothing` where its program tells whoever asks that it left
/// every list, and not what it was called.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Called {
    Unread,
    Nothing,
    By(String),
}

impl Called {
    pub(crate) fn name(self) -> Option<String> {
        match self {
            Called::By(name) => Some(name),
            Called::Unread | Called::Nothing => None,
        }
    }
}

pub(crate) fn worded(title: &str) -> String {
    match title.is_empty() {
        true => words::UNTITLED.to_owned(),
        false => title.to_owned(),
    }
}

fn names_it_to_a_person(item: &str) -> bool {
    let is_a_number = item.bytes().all(|byte| byte.is_ascii_digit());
    !(is_a_number | design::is_made_up(item))
}

impl Known {
    /// How many of the folder tree's entries are this program's.
    pub(crate) fn entries_of(&self, program: &str) -> usize {
        self.titles.keys().filter(|(of, _)| of == program).count()
    }
}

impl Sidebar {
    /// The title its program says a thing has, with nothing in it where nobody named it. None where the
    /// program says nothing of it, of one that left every list unnamed, or where
    /// only the pane can tell the title.
    pub(crate) fn title_said(&self, program: &str, item: &str) -> Option<String> {
        let thing = self.desk.rows.said_of(program, item).flatten()?;
        let is_nameless = thing.leaves_lists & thing.title.is_empty();
        let title = || self.title_of(program, thing);
        (!is_nameless).then(title).flatten()
    }

    /// The title its pane's view wrote, which its program may not have been told yet, else the one its
    /// program says. Of a thing its program says nothing of no later answer would take a written title
    /// back, so that is no title of it here.
    fn title_here(&self, program: &str, item: &str) -> Option<String> {
        let id = (self.desk.rows.current(program).to_owned(), item.to_owned());
        let says_nothing = matches!(self.desk.rows.said_of(program, item), Some(None));
        let written = self.written.get(&id).filter(|_| !says_nothing);
        let said = || Some(worded(&self.title_said(program, item)?));
        written.cloned().or_else(said)
    }

    /// The title a row put on Desk keeps of a thing drawn as `drawn`: what its program said of it here,
    /// on this device before or in its list, and what it was drawn as only where that is nothing.
    pub(crate) fn title_kept(&self, program: &str, item: &str, drawn: &str) -> String {
        let listed = || {
            let is_it = |of: &str, thing: &Thing| (of == program) & (thing.path.join("/") == item);
            let mut things = self.list.things();
            let (of, thing) = things.find(|(of, thing)| is_it(of, thing))?;
            self.title_of(of, thing)
        };
        (self.title_said(program, item))
            .or_else(|| self.title_known(program, item))
            .or_else(listed)
            .unwrap_or_else(|| drawn.to_owned())
    }

    pub(crate) fn row_called(&self, row: &OpenItem) -> Option<String> {
        if let Some(title) = self.title_here(&row.program, &row.item) {
            return Some(title);
        }
        if !row.title.is_empty() {
            return Some(row.title.clone());
        }
        if row.is_an_app() {
            return Some(row.program.clone());
        }
        match self.desk.rows.said_of(&row.program, &row.item) {
            Some(Some(thing)) => Some(worded(&thing.title)),
            None if !self.was_asked(&row.program, &row.item) => None,
            Some(None) | None if names_it_to_a_person(&row.item) => Some(row.item.clone()),
            Some(None) | None => Some(self.rail_label(&row.program)),
        }
    }

    /// Whether the question what a link belongs to came to an end, were it only a refusal.
    fn was_asked(&self, program: &str, item: &str) -> bool {
        let link = self.listed_link(program, item);
        link.is_some_and(|link| self.things.heard(&link).is_some())
    }

    pub(crate) fn row_title(&self, row: &OpenItem) -> String {
        let title = self.row_called(row);
        title.unwrap_or_else(|| words::READING.to_owned())
    }

    pub(crate) fn picked_row(&self, row: &OpenItem) -> Picked {
        Picked {
            program: row.program.clone(),
            item: row.item.clone(),
            title: self.row_title(row),
        }
    }

    pub(crate) fn entry_title(&self, program: &str, item: &str) -> Called {
        if names_an_app(item) {
            return Called::By(self.rail_label(program));
        }
        if let Some(title) = self.title_here(program, item) {
            return Called::By(title);
        }
        match self.desk.rows.said_of(program, item) {
            Some(Some(thing)) if self.may_be_local(program, thing) => {
                Called::By(self.title_shown(program, thing))
            }
            Some(Some(_)) => Called::Nothing,
            Some(None) => self.title_by_its_label(program, item),
            None => match self.title_known(program, item) {
                Some(title) => Called::By(worded(&title)),
                None if self.is_known_as_nothing(program, item) => Called::Nothing,
                None => self.title_by_its_label(program, item),
            },
        }
    }

    pub(crate) fn title_known(&self, program: &str, item: &str) -> Option<String> {
        let id = (program.to_owned(), item.to_owned());
        self.known.titles.get(&id).cloned().flatten()
    }

    fn is_known_as_nothing(&self, program: &str, item: &str) -> bool {
        let id = (program.to_owned(), item.to_owned());
        self.known.nothing.contains(&id)
    }

    fn title_by_its_label(&self, program: &str, item: &str) -> Called {
        let link = self.listed_link(program, item);
        let heard = link.filter(|link| self.labels.heard(link).is_some());
        heard.map_or(Called::Unread, |link| Called::By(self.labels.shown(&link)))
    }

    pub(crate) fn ask_labels_of_what_no_program_titles(&mut self, cx: &mut Context<Self>) {
        let goes_by_it = |id: &Id| match self.desk.rows.said_of(&id.0, &id.1) {
            Some(said) => said.is_none(),
            None => match self.known.titles.get(id) {
                Some(known) => known.is_none(),
                None => self.was_asked(&id.0, &id.1),
            },
        };
        let links: BTreeSet<String> = (self.workspace_entries().into_iter())
            .chain(self.trail_entries())
            .filter(|id| !names_an_app(&id.1) & goes_by_it(id))
            .filter_map(|(program, item)| self.listed_link(&program, &item))
            .collect();
        let chain = self.reader.chain.clone();
        (self.labels).show(&chain, links, store::LISTED, cx, |view| &mut view.labels);
    }

    pub(crate) fn remember_what_workspace_was_told(&mut self, cx: &mut Context<Self>) {
        let all_is_read = (self.mode == Mode::Workspace) & self.workspace.is_read();
        if !all_is_read {
            return;
        }
        let entries: BTreeSet<Id> = self.workspace_entries().into_iter().collect();
        let told = |id: &Id| {
            let known = || self.known.titles.get(id).cloned();
            match self.desk.rows.said_of(&id.0, &id.1) {
                Some(None) => Some(None),
                Some(Some(thing)) => {
                    let title = self.title_said(&id.0, &id.1).map(Some);
                    let local = title.is_none() && self.may_be_local(&id.0, thing);
                    title.or_else(|| known().filter(|_| local))
                }
                None => known(),
            }
        };
        let titles = (entries.iter())
            .filter_map(|id| Some((id.clone(), told(id)?)))
            .collect();
        let nothing = (entries.iter())
            .filter(|(program, item)| self.entry_title(program, item) == Called::Nothing)
            .cloned()
            .collect();
        let known = Known { titles, nothing };
        if known != *self.known {
            shape::keep_known(&cx.store(), &known);
            *self.known = known;
        }
    }

    /// A pane gives Desk the title. Where the program itself knows one, keep what it says across
    /// devices and draw the pane's newer wording only here until the program says it too.
    pub(crate) fn titled_as_known(&mut self, opened: SlotShowing) -> SlotShowing {
        let is_written = opened.retitled & !opened.title.is_empty() & !names_an_app(&opened.item);
        if is_written {
            let program = self.desk.rows.current(&opened.program).to_owned();
            let id = (program, opened.item.clone());
            if self.written.get(&id) != Some(&opened.title) {
                self.written.insert(id, opened.title.clone());
            }
        }
        match self.title_said(&opened.program, &opened.item) {
            Some(title) => SlotShowing { title, ..opened },
            None => opened,
        }
    }

    pub(crate) fn let_go_of_what_no_pane_shows(&mut self) {
        let shown: BTreeSet<Id> = (self.slot.panes())
            .map(|pane| {
                let program = self.desk.rows.current(&pane.program);
                (program.to_owned(), pane.item.clone())
            })
            .collect();
        if !self.written.keys().all(|id| shown.contains(id)) {
            self.written.retain(|id, _| shown.contains(id));
        }
    }

    pub(crate) fn name_apps_as_the_rail_does(&mut self) {
        let named: Vec<(String, String)> = (self.desk.rows.open.iter())
            .filter(|(_, row)| row.is_an_app())
            .filter_map(|(key, row)| {
                let label = &self.slot.on_rail(&row.program)?.label;
                (*label != row.title).then(|| (key.clone(), label.clone()))
            })
            .collect();
        for (key, label) in named {
            if let Some(row) = self.desk.rows.open.get_mut(&key) {
                row.title = label;
            }
        }
    }

    pub(crate) fn read_icons(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.icons,
            |view, reading| icons_of(reading.host(), view.slot.faceless()),
            Self::read_icons,
            Self::icons_landed,
        );
    }

    fn icons_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refused) = self.icons.failed().or(self.icons.refused()) {
            cx.log_refused("the programs' icons", refused);
        }
    }

    pub(crate) fn drawn(&self, program: &str) -> Drawn {
        let told = (self.slot.on_rail(program)).and_then(|row| row.face.as_ref());
        let (icon, tint) = match told {
            Some(face) => (face.icon.as_str(), face.tint),
            None => (self.icons.ready())
                .and_then(|icons| icons.get(program))
                .map_or(("", Tint::None), |(icon, tint)| (icon.as_str(), *tint)),
        };
        Drawn {
            icon: (!icon.is_empty()).then(|| icon.to_owned()),
            tint,
        }
    }

    pub(crate) fn icon(&self, program: &str) -> Option<String> {
        self.drawn(program).icon
    }
}

async fn icons_of(
    host: Host,
    wanted: BTreeSet<String>,
) -> Result<BTreeMap<String, (String, Tint)>, Error> {
    if wanted.is_empty() {
        return Ok(BTreeMap::new());
    }
    let (_, running, views) = host.query(programs_role::ask::Roster).await?;
    let codes: BTreeMap<String, BlobId> = (running.into_iter())
        .map(|entry| (entry.program, entry.code))
        .chain(views.into_iter().map(|view| (view.name, view.view)))
        .collect();
    let mut asks = Vec::new();
    for program in wanted {
        let ask = (codes.get(&program)).map(|code| host.ask::<BlobManifest>(blob_name(code)));
        asks.push((program, ask));
    }
    let mut icons = BTreeMap::new();
    for (program, ask) in asks {
        let manifested = match ask {
            Some(ask) => match ask.await {
                Err(unreached) if view::host::unreached(&unreached) => return Err(unreached),
                Err(refusal) => {
                    host.log(format!("Sidebar: {program}'s manifest: {refusal}"));
                    None
                }
                Ok(manifested) => manifested,
            },
            None => None,
        };
        let carried = manifested.and_then(|manifested| manifested.view);
        let manifest = carried.and_then(|carried| carried.manifest);
        icons.insert(
            program,
            (manifest.map(|manifest| (manifest.icon, manifest.tint))).unwrap_or_default(),
        );
    }
    Ok(icons)
}

fn blob_name(code: &BlobId) -> String {
    let hash = match code {
        BlobId::Sha256(_) => "sha256",
        BlobId::Sha1(_) => "sha1",
    };
    format!("{hash}:{}", abi::hex(code.digest()))
}
