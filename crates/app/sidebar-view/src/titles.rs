//! What the programs and their things are called. A thing goes by the title its pane's view wrote
//! while that shows it, else the one its program told, else the one it told this device before, else
//! its link's label, else its own name where its program is read to give it none; until one is in it
//! is unread. `slot.titled` names the programs heard to tell titles so far, and of one it leaves out
//! nobody knows yet whether it does. An end is held as a title is, told here or on this device
//! before. An app is called as the rail calls it, with the icon and tint its manifest names.
use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use borsh::{BorshDeserialize, BorshSerialize};
use view::design;
use view::methods::{
    BlobManifest, Endings, ListRow, SlotEndings, SlotShowing, SlotTitles, TitleAsk, TitleRead,
    Titles, refusal,
};
use view::prelude::*;

use crate::model::{OpenItem, names_an_app};
use crate::render::Drawn;
use crate::{Mode, Sidebar, shape};

/// A program and what is named in it.
pub(crate) type Id = (String, String);

/// What the programs told last on this device of the entries of Workspace: the title of each, none
/// where it was told to have none, and which had ended. Each goes by it until its program tells it
/// here again.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Known {
    titles: BTreeMap<Id, Option<String>>,
    pub(crate) ended: BTreeSet<Id>,
}

/// A program tells a title once for all of the sidebar, so a row made after that, by a notice, by the
/// label Desk begins with or by another device, takes it from here and is told none of its own.
pub(crate) fn name_as_told<'a>(
    told: &BTreeMap<Id, String>,
    rows: impl IntoIterator<Item = &'a mut OpenItem>,
) {
    for row in rows {
        let id = (row.program.clone(), row.item.clone());
        if let Some(title) = told.get(&id) {
            row.title.clone_from(title);
        }
    }
}

impl Sidebar {
    pub(crate) fn ask_titles(&mut self, cx: &mut Context<Self>) {
        let mut wanted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let opened =
            (self.desk.rows.open.values()).map(|item| (item.program.clone(), item.item.clone()));
        let filed = (self.workspace_entries().into_iter()).chain(self.trail_entries());
        for (program, item) in opened.chain(filed).filter(|(_, item)| !names_an_app(item)) {
            if self.slot.titled.contains(&program) {
                wanted.entry(program).or_default().insert(item);
            }
        }
        let wanted: BTreeMap<String, Vec<String>> = (wanted.into_iter())
            .map(|(program, items)| (program, items.into_iter().collect()))
            .collect();
        (self.item_asks).retain(|program, (items, _)| wanted.get(program) == Some(&*items));
        for (program, items) in wanted {
            if self.item_asks.contains_key(&program) {
                continue;
            }
            let ask = TitleAsk {
                program: program.clone(),
                items: items.clone(),
            };
            let heard = program.clone();
            let titles = cx.follow::<SlotTitles>(ask.clone(), move |view, titles, cx| {
                view.titles_heard(&heard, titles, cx)
            });
            let heard = program.clone();
            let endings = cx.follow::<SlotEndings>(ask, move |view, endings, cx| {
                view.endings_heard(&heard, endings, cx)
            });
            self.item_asks.insert(program, (items, [titles, endings]));
        }
    }

    pub(crate) fn ask_labels_of_what_no_program_titled(&mut self, cx: &mut Context<Self>) {
        let untold = (self.workspace_entries().into_iter())
            .chain(self.trail_entries())
            .filter(|id| !names_an_app(&id.1) & self.told_title(id).is_none());
        let links: BTreeSet<String> = untold
            .filter_map(|(program, item)| {
                let link = self.listed_link(&program, &item)?;
                let is_named_by_it = self.labels.heard(&link).is_some();
                let is_asked = is_named_by_it | !self.slot.titled.contains(&program);
                is_asked.then_some(link)
            })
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
        let titles = (entries.iter())
            .filter_map(|id| Some((id.clone(), self.told_title(id)?.cloned())))
            .collect();
        let ended = self.ended.intersection(&entries).cloned().collect();
        let known = Known { titles, ended };
        if known != *self.known {
            shape::keep_known(&cx.store(), &known);
            *self.known = known;
        }
    }

    fn told_title(&self, id: &Id) -> Option<Option<&String>> {
        let title = self.entry_titles.get(id);
        let is_told_here = title.is_some() | self.untitled.contains(id);
        match is_told_here {
            true => Some(title),
            false => self.known.titles.get(id).map(Option::as_ref),
        }
    }

    pub(crate) fn entry_title(&self, program: &str, item: &str) -> TitleRead {
        if names_an_app(item) {
            return TitleRead::Titled(self.rail_label(program));
        }
        match self.told_title(&(program.to_owned(), item.to_owned())) {
            Some(Some(title)) => TitleRead::Titled(title.clone()),
            Some(None) => TitleRead::Untitled,
            None => self.title_by_its_label(program, item),
        }
    }

    fn title_by_its_label(&self, program: &str, item: &str) -> TitleRead {
        let link = self.listed_link(program, item);
        let heard = link.and_then(|link| self.labels.heard(&link).map(Option::<&String>::cloned));
        match heard {
            None => TitleRead::Unread,
            Some(Some(label)) => TitleRead::Titled(label),
            Some(None) if design::is_made_up(item) => TitleRead::Titled(self.rail_label(program)),
            Some(None) => TitleRead::Titled(item.to_owned()),
        }
    }

    fn asked_of(&self, program: &str) -> BTreeSet<Id> {
        let asked = self.item_asks.get(program).into_iter();
        (asked.flat_map(|(items, _)| items))
            .map(|item| (program.to_owned(), item.clone()))
            .collect()
    }

    /// `opened` by the name Desk takes it in under. What its own view wrote is its title from here
    /// on; a thing only opened keeps the title its program told, so opening renames nothing.
    pub(crate) fn titled_as_known(&mut self, opened: SlotShowing) -> SlotShowing {
        if !self.slot.titled.contains(&opened.program) {
            return opened;
        }
        let id = (opened.program.clone(), opened.item.clone());
        let is_written = opened.retitled & !opened.title.is_empty() & !names_an_app(&opened.item);
        let held = self.entry_titles.get(&id).cloned();
        if !is_written {
            let title = held.unwrap_or_else(|| opened.title.clone());
            return SlotShowing { title, ..opened };
        }
        if held.as_ref() != Some(&opened.title) {
            self.entry_titles.insert(id.clone(), opened.title.clone());
        }
        self.written.insert(id);
        opened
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

    pub(crate) fn has_ended(&self, program: &str, item: &str) -> bool {
        self.ended.contains(&(program.to_owned(), item.to_owned()))
    }

    fn endings_heard(
        &mut self,
        program: &str,
        endings: Result<Endings, Error>,
        cx: &mut Context<Self>,
    ) {
        match endings {
            Ok(endings) => {
                let asked = self.asked_of(program);
                let told = (endings.items.iter()).map(|item| (program.to_owned(), item.clone()));
                let ended: BTreeSet<Id> = (self.ended.iter())
                    .filter(|id| !asked.contains(*id))
                    .cloned()
                    .chain(told)
                    .collect();
                if ended != *self.ended {
                    *self.ended = ended;
                    cx.notify();
                }
                let writes = self.desk.rows.ended(program, &endings.items);
                self.write(writes, cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("a program's endings", &refused),
        }
    }

    fn titles_heard(
        &mut self,
        program: &str,
        titles: Result<Titles, Error>,
        cx: &mut Context<Self>,
    ) {
        let titles = match titles {
            Ok(titles) => titles,
            Err(refused) => return cx.log_refused("a program's titles", &refused),
        };
        let id = |item: &String| (program.to_owned(), item.clone());
        let shown: BTreeSet<Id> = (self.slot.panes())
            .map(|pane| (pane.program.clone(), pane.item.clone()))
            .collect();
        self.written.retain(|written| shown.contains(written));
        self.only_here_heard(program, &titles.rows, cx);
        let told: Vec<ListRow> = (titles.rows.into_iter())
            .filter(|row| !self.written.contains(&id(&row.item)))
            .collect();
        let asked = self.asked_of(program);
        let held = || (self.entry_titles.iter()).filter(|((of, _), _)| of == program);
        let mut titled: BTreeMap<Id, String> = held()
            .filter(|(of, _)| asked.contains(*of) | self.written.contains(*of))
            .map(|(of, title)| (of.clone(), title.clone()))
            .collect();
        titled.extend(told.iter().map(|row| (id(&row.item), row.title.clone())));
        let untitled: BTreeSet<Id> = (asked.into_iter())
            .filter(|asked| !titled.contains_key(asked))
            .collect();
        if !held().eq(titled.iter()) {
            self.entry_titles.retain(|(of, _), _| of != program);
            self.entry_titles.extend(titled);
            cx.notify();
        }
        let held = (self.untitled.iter()).filter(|(of, _)| of == program);
        if !held.eq(untitled.iter()) {
            self.untitled.retain(|(of, _)| of != program);
            self.untitled.extend(untitled);
            cx.notify();
        }
        let writes = self.desk.rows.titled(program, &told);
        self.write(writes, cx);
    }

    fn only_here_heard(&mut self, program: &str, told: &[ListRow], cx: &mut Context<Self>) {
        let asked = self.asked_of(program);
        let mut only_here = (*self.only_here).clone();
        only_here.retain(|id| (id.0 != program) | asked.contains(id));
        for row in told {
            let id = (program.to_owned(), row.item.clone());
            match row.only_here {
                true => only_here.insert(id),
                false => only_here.remove(&id),
            };
        }
        if *self.only_here != only_here {
            *self.only_here = only_here;
            cx.notify();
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
    let (_, running, views) = host.query(programs_contract::ask::Roster).await?;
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
