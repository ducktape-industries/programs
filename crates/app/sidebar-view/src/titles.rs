//! What the programs and their things are called: the title and the end of each item Desk,
//! Workspace or a trail names, asked of its program while anything here names it, the label the
//! rail gives each app named there, and the icon and tint each program's view manifest names.
use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use view::methods::{BlobManifest, Endings, SlotEndings, SlotTitles, TitleAsk, Titles, refusal};
use view::prelude::*;

use crate::Sidebar;
use crate::model::names_an_app;
use crate::render::Drawn;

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

    /// What an entry of Workspace or a trail is called: an app as the rail calls it, a thing in one
    /// by its program's title, or by its own name until that is told.
    pub(crate) fn entry_title(&self, program: &str, item: &str) -> String {
        if names_an_app(item) {
            return self.rail_label(program);
        }
        let titled = (self.entry_titles).get(&(program.to_owned(), item.to_owned()));
        titled.cloned().unwrap_or_else(|| item.to_owned())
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

    fn endings_heard(
        &mut self,
        program: &str,
        endings: Result<Endings, Error>,
        cx: &mut Context<Self>,
    ) {
        match endings {
            Ok(endings) => {
                let told: BTreeSet<&String> = endings.items.iter().collect();
                let held = (self.ended.iter()).filter(|(of, _)| of == program);
                let moved = !held.map(|(_, item)| item).eq(told);
                if moved {
                    self.ended.retain(|(ended, _)| ended != program);
                    let ended = endings.items.iter().cloned();
                    self.ended
                        .extend(ended.map(|item| (program.to_owned(), item)));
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
        match titles {
            Ok(titles) => {
                let asked = (self.item_asks.get(program))
                    .map_or(&[] as &[String], |(items, _)| items.as_slice());
                let is_asked = |item: &String| asked.binary_search(item).is_ok();
                let mut titled: BTreeMap<&String, &String> = (self.entry_titles.iter())
                    .filter(|((of, item), _)| (of == program) & is_asked(item))
                    .map(|((_, item), title)| (item, title))
                    .collect();
                titled.extend(titles.rows.iter().map(|row| (&row.item, &row.title)));
                let held = (self.entry_titles.iter()).filter(|((of, _), _)| of == program);
                let moved = !held
                    .map(|((_, item), title)| (item, title))
                    .eq(titled.clone());
                if moved {
                    let titled: Vec<_> = (titled.into_iter())
                        .map(|(item, title)| ((program.to_owned(), item.clone()), title.clone()))
                        .collect();
                    self.entry_titles.retain(|(of, _), _| of != program);
                    self.entry_titles.extend(titled);
                    cx.notify();
                }
                let writes = self.desk.rows.titled(program, &titles.rows);
                self.write(writes, cx);
            }
            Err(refused) => cx.log_refused("a program's titles", &refused),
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
