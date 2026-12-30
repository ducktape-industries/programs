//! What is asked before a folder is deleted: what becomes of everything in it, and whether that goes
//! with it or the folder alone. The hierarchy says both of each thing, with the ops that do it
//! (`Emptying`), so what is picked here is only which of the two is sent. A folder with nothing in it
//! that a person sees is deleted without a question. It is a sheet under a finger and, under a
//! pointer, a popover under the folder's line.
use std::collections::BTreeMap;

use hierarchy_contract::{Child, Fate, Leaving, Op, Sends};
use view::design::{self, Kind, Ladder, space};
use view::host::{Error, Host};
use view::methods::BulkStep;
use view::prelude::*;
use view::{Div, Edges, Point, bulk, labels};

use crate::menu::Over;
use crate::workspace::{refused_words, resource};
use crate::{Sidebar, resources, words};

const QUESTION: &str = "sidebar-delete";

type Listener = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A folder as it stood when its delete was pressed, and what is in it.
pub(crate) struct Deleting {
    folder: Pressed,
    leaving: Vec<Leaving>,
    held_back_by: Option<HeldBack>,
}

struct Pressed {
    name: String,
    /// The Personal Workspace it is within, whose top is where what stays goes.
    within: Option<String>,
    line: Bounds<Pixels>,
}

/// What would still stand after a Personal Workspace is gone, and would be read by everyone.
struct HeldBack {
    program: String,
    label: Option<String>,
    link: Option<String>,
}

#[derive(Clone, Copy)]
enum Takes {
    Everything,
    TheFolderAlone,
}

impl Takes {
    fn of(self, leaving: &Leaving) -> Option<&Vec<Sends>> {
        match self {
            Takes::Everything => leaving.with_all.as_ref(),
            Takes::TheFolderAlone => leaving.alone.as_ref(),
        }
    }
}

impl Deleting {
    pub(crate) fn title(&self) -> String {
        let name = &self.folder.name;
        match self.held_back_by {
            Some(_) => say!(you_cant_delete_name_yet, name),
            None => say!(delete_the_folder_name, name),
        }
    }

    fn things(&self) -> impl Iterator<Item = (&str, Fate)> {
        self.leaving
            .iter()
            .filter_map(|leaving| match &leaving.child {
                Child::Entry(address) => Some((address.as_str(), leaving.fate)),
                Child::Folder(_) => None,
            })
    }

    fn holds(&self, fates: &[Fate]) -> bool {
        self.things().any(|(_, fate)| fates.contains(&fate))
    }

    fn holds_folders(&self) -> bool {
        let is_folder = |leaving: &&Leaving| matches!(leaving.child, Child::Folder(_));
        self.leaving.iter().filter(is_folder).count() > 1
    }

    fn may(&self, takes: Takes) -> bool {
        self.leaving
            .iter()
            .all(|leaving| takes.of(leaving).is_some())
    }

    fn takes_something_away(&self) -> bool {
        self.holds(&[Fate::Gone, Fate::Ended])
    }

    fn shows_nothing(&self) -> bool {
        let is_seen = self.takes_something_away() | self.holds(&[Fate::Stays]);
        !(is_seen | self.holds_folders() | self.held_back_by.is_some())
    }

    /// How many things of each program are deleted, and how many ended.
    fn counted(&self) -> BTreeMap<(String, bool), u64> {
        let mut counted = BTreeMap::new();
        for (address, fate) in self.things() {
            let is_gone = match fate {
                Fate::Gone => true,
                Fate::Ended => false,
                Fate::OverAlready | Fate::Stays => continue,
            };
            if let Some((program, _)) = resource(address) {
                *counted.entry((program, is_gone)).or_default() += 1;
            }
        }
        counted
    }
}

async fn what_is_in(
    host: Host,
    chain: String,
    folder: u64,
    by: u64,
) -> Result<(Vec<Leaving>, Option<HeldBack>), Error> {
    let emptying = |page| hierarchy_contract::ask::Emptying { folder, by, page };
    let leaving = host.query_all(emptying).await?;
    let holds_back = |leaving: &Leaving| match &leaving.child {
        Child::Entry(address) if leaving.with_all.is_none() => resource(address),
        Child::Entry(_) | Child::Folder(_) => None,
    };
    let Some((program, item)) = leaving.iter().find_map(holds_back) else {
        return Ok((leaving, None));
    };
    let tail: Vec<&str> = item.split('/').collect();
    let link = ducklink::mint(&chain, &program, &tail);
    let parsed = (link.as_ref()).and_then(|link| ducklink::Link::parse(link).ok());
    let label = match parsed {
        Some(link) => labels::of_link::<labels::Named>(&host, &link).await,
        None => None,
    };
    let held_back = HeldBack {
        program,
        label,
        link,
    };
    Ok((leaving, Some(held_back)))
}

impl Sidebar {
    pub(crate) fn follow_who_keeps_what_ends(&mut self, cx: &mut Context<Self>) {
        cx.follow_seat(
            self,
            tasks_trait::NAME,
            |view| &mut view.keeps_tasks,
            |_, _| {},
        );
        cx.follow_seat(
            self,
            rooms_trait::NAME,
            |view| &mut view.keeps_rooms,
            |_, _| {},
        );
    }

    pub(crate) fn delete_folder(&mut self, folder: u64, cx: &mut Context<Self>) {
        let Some(by) = self.reader.account else {
            return self.send_op(Op::DeleteFolder { folder }, cx);
        };
        let line = self.carrying.drawn(&resources::folder_id(folder));
        let pressed = Pressed {
            name: self.folder_name(folder),
            within: (self.kept_over(folder)).map(|kept| self.folder_name(kept)),
            line: line.unwrap_or_default(),
        };
        self.workspace.refused.clear();
        let begun = self.workspace.begins();
        let reading = what_is_in(cx.host(), self.reader.chain.clone(), folder, by);
        let asking = cx.land(reading, move |view, read, cx| {
            view.workspace.out.remove(&begun);
            match read {
                Ok((leaving, held_back_by)) => {
                    let deleting = Deleting {
                        folder: pressed,
                        leaving,
                        held_back_by,
                    };
                    view.ask_or_delete(deleting, cx);
                }
                Err(refused) => view.workspace.refuses(design::sentence(&refused)),
            }
            cx.notify();
        });
        self.workspace.out.insert(begun, asking);
    }

    fn folder_name(&self, folder: u64) -> String {
        let row = self.folder_row(folder);
        row.map(|row| row.name.clone()).unwrap_or_default()
    }

    fn ask_or_delete(&mut self, deleting: Deleting, cx: &mut Context<Self>) {
        if deleting.shows_nothing() {
            return self.send_each(&deleting, Takes::Everything, cx);
        }
        let is_writing = self.over.naming().is_some();
        if !is_writing {
            self.over = Over::Deleting(deleting);
        }
    }

    pub(crate) fn leave_the_folder(&mut self, cx: &mut Context<Self>) {
        self.over.close_deleting();
        cx.notify();
    }

    fn delete_so(&mut self, takes: Takes, cx: &mut Context<Self>) {
        if let Some(deleting) = self.over.close_deleting() {
            self.send_each(&deleting, takes, cx);
        }
        cx.notify();
    }

    /// The ops of a page of things go in one act, and the next page's once those applied, so that a
    /// folder of any size is emptied before it goes.
    fn send_each(&mut self, deleting: &Deleting, takes: Takes, cx: &mut Context<Self>) {
        let of_a_page = |page: &[Leaving]| -> Vec<BulkStep> {
            let sends = page
                .iter()
                .filter_map(|leaving| takes.of(leaving))
                .flatten();
            sends.map(step).collect()
        };
        let pages = deleting.leaving.chunks(store::LISTED as usize);
        let acts: Vec<_> = pages.map(of_a_page).filter(|act| !act.is_empty()).collect();
        let host = cx.host();
        let sending = async move {
            for act in acts {
                let sent = bulk::send(&host, act).await;
                let refused = refused_words(&sent.map(|sent| sent.submitted()));
                if refused.is_some() {
                    return refused;
                }
            }
            None
        };
        self.workspace.refused.clear();
        let begun = self.workspace.begins();
        let sending = cx.hear(sending, move |view, refused: Option<String>, cx| {
            view.workspace.out.remove(&begun);
            if let Some(refused) = refused {
                view.workspace.refuses(refused);
            }
            cx.notify();
        });
        self.workspace.out.insert(begun, sending);
    }

    /// What goes of the person's own, worded as each app words its things where it is one the
    /// sidebar knows, else by the app's name.
    fn what_goes(&self, deleting: &Deleting) -> Vec<String> {
        let mut counted = deleting.counted();
        let mut take = |program: &str, is_gone| counted.remove(&(program.to_owned(), is_gone));
        let pages = take(&self.reader.pages_runs_as, true);
        let pages = pages.map(|count| say!(deleted_pages, count));
        let tasks = self.keeps_tasks.program();
        let tasks = tasks.and_then(|program| take(program, false));
        let tasks = tasks.map(|count| say!(cancelled_tasks, count));
        let channels = self.keeps_rooms.program();
        let channels = channels.and_then(|program| take(program, false));
        let channels = channels.map(|count| say!(closed_channels, count));
        let known = [pages, tasks, channels].into_iter().flatten();
        let mut said: Vec<String> = known.collect();
        said.extend(counted.into_iter().map(|((program, is_gone), count)| {
            let app = self.rail_label(&program);
            match is_gone {
                true => say!(deleted_in_app, count, app),
                false => say!(ended_in_app, count, app),
            }
        }));
        said
    }

    fn said_before_deleting(&self, deleting: &Deleting, ladder: &Ladder) -> Div {
        let says = |words: String| div().text_type(ladder.body).child(words);
        let body = div().flex().flex_col().gap(space::SM);
        if let Some(held_back) = &deleting.held_back_by {
            let app = || self.rail_label(&held_back.program);
            let name = held_back.label.clone().unwrap_or_else(app);
            let why = say!(name_cant_go_with_the_workspace, name);
            let first = say!(move_it_to_another_first).to_owned();
            return body.child(says(why)).child(says(first));
        }
        let within = deleting.folder.within.as_ref();
        let takes_something_away = deleting.takes_something_away();
        let folders = deleting.holds_folders().then(|| {
            says(match takes_something_away {
                true => say!(the_folders_go_with_either).to_owned(),
                false => say!(the_folders_go).to_owned(),
            })
        });
        let everything = takes_something_away.then(|| {
            let stays = deleting.holds(&[Fate::Stays]).then(|| match within {
                Some(workspace) => say!(what_stays_goes_to_the_top_of, workspace),
                None => say!(what_stays_goes_to_ungrouped).to_owned(),
            });
            let lines = self.what_goes(deleting).into_iter().chain(stays);
            let lines = lines.map(|line| says(line).pl(space::LG));
            let first = says(say!(if_you_delete_everything).to_owned());
            let list = div().flex().flex_col().gap(space::XS);
            list.child(first).children(lines)
        });
        let moves = deleting.may(Takes::TheFolderAlone)
            & deleting.holds(&[Fate::Gone, Fate::Ended, Fate::Stays]);
        let alone = moves.then(|| {
            says(match within {
                Some(workspace) => say!(what_is_in_it_goes_to_the_top_of, workspace),
                None => say!(what_is_in_it_goes_to_ungrouped).to_owned(),
            })
        });
        body.children(folders).children(everything).children(alone)
    }

    fn ways_to_delete(
        &self,
        deleting: &Deleting,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let button = |name: &str, label: String, click: Listener| {
            design::button(format!("{QUESTION}/{name}"), label, ladder, theme, click).wraps()
        };
        let leave = |cx: &mut Context<Self>| -> Listener {
            Box::new(cx.listener(|view, _: &ClickEvent, _, cx| view.leave_the_folder(cx)))
        };
        let delete = |takes: Takes, cx: &mut Context<Self>| -> Listener {
            Box::new(cx.listener(move |view, _: &ClickEvent, _, cx| view.delete_so(takes, cx)))
        };
        let mut presses = Vec::new();
        if let Some(held_back) = &deleting.held_back_by {
            if let Some(link) = held_back.link.clone() {
                let opens = link.clone();
                let open: Listener = Box::new(cx.listener(move |view, _: &ClickEvent, _, cx| {
                    view.leave_the_folder(cx);
                    cx.host().open_link(&opens);
                }));
                let open = button("open", words::OPEN.to_owned(), open);
                presses.push(open.leads_to(Some(link)));
            }
            let close = button("close", say!(close).to_owned(), leave(cx));
            presses.push(close.kind(Kind::Quiet));
        } else {
            if deleting.takes_something_away() {
                let everything = say!(delete_everything_in_it).to_owned();
                let everything = button("all", everything, delete(Takes::Everything, cx));
                presses.push(everything.kind(Kind::Danger));
            }
            if deleting.may(Takes::TheFolderAlone) {
                let alone = say!(delete_the_folder_only).to_owned();
                presses.push(button("folder", alone, delete(Takes::TheFolderAlone, cx)));
            }
            let cancel = button("cancel", say!(cancel).to_owned(), leave(cx));
            presses.push(cancel.kind(Kind::Quiet));
        }
        match ladder.touch {
            true => div().flex().flex_col().gap(space::SM).children(presses),
            false => div().flex().flex_wrap().gap(space::XS).children(
                presses
                    .into_iter()
                    .map(|press| div().max_w_full().child(press)),
            ),
        }
    }

    pub(crate) fn delete_popover(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let deleting = self.over.deleting()?;
        let line = deleting.folder.line;
        let beside = space::SM.to_pixels(cx.rem_size());
        let title = format!("{QUESTION}/title");
        let frame = div()
            .id(QUESTION)
            .flex()
            .flex_col()
            .gap(space::LG)
            .p(space::BLOCK)
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.background)
            .text_color(theme.foreground)
            .shadow_lg()
            .occlude()
            .child(design::heading(title, deleting.title(), 2, theme))
            .child(self.said_before_deleting(deleting, ladder))
            .child(self.ways_to_delete(deleting, ladder, theme, cx));
        let frame = match self.slot.holds_this() {
            true => frame.w(design::widths::DETAIL),
            false => frame.w((line.size.width - beside * 2.).max(Pixels::ZERO)),
        };
        let under_the_line = anchored()
            .position(Point {
                x: line.origin.x + beside,
                y: line.bottom(),
            })
            .snap_to_window_with_margin(Edges::all(space::SM))
            .child(frame);
        Some(under_the_line.into_any_element())
    }

    pub(crate) fn delete_sheet(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let deleting = self.over.deleting()?;
        let out = cx.listener(|view, _: &(), _, cx| view.leave_the_folder(cx));
        let title = deleting.title();
        let head = design::sheet_title(format!("{QUESTION}/head"), title.clone(), ladder, theme);
        let body = div()
            .flex()
            .flex_col()
            .gap(space::BLOCK)
            .px(space::BLOCK)
            .pb(space::BLOCK)
            .child(self.said_before_deleting(deleting, ladder))
            .child(self.ways_to_delete(deleting, ladder, theme, cx));
        let sheet = design::sheet(QUESTION, title, ladder, theme)
            .on_dismiss(out)
            .child(div().flex().flex_col().child(head).child(body));
        Some(sheet.into_any_element())
    }
}

fn step(sends: &Sends) -> BulkStep {
    BulkStep {
        target: sends.program.clone(),
        body: sends.payload.clone(),
        fills: Vec::new(),
    }
}
