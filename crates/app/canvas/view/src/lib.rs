//! Canvas: the .grida canvases in files by folder and by name (`shelf`), one of them drawn as its file
//! has it (`paper`), and edited with Grida's own editor (`desk`), whose edits `saving` writes to the file.

#[macro_use(as_is, say)]
extern crate view as _;

mod aloud;
mod desk;
mod drawing;
mod drew;
mod editor;
mod paper;
mod saving;
mod shelf;
mod stage;
mod store;
mod talks;

use std::collections::BTreeMap;
use std::rc::Rc;

use canvas_contract::{At, Spot, canvas_at};
use canvas_document::{Area, document};
use canvas_files::EXTENSION;
use files_trait::{
    BLOB_KIND, BLOB_SIZE, BlobId, Change, Commit, Node, PageRequest, Snapshot, Which,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::host::Ended;
use view::prelude::*;
use view::{Div, Stateful};

use crate::desk::Desk;
use crate::document::{Document, Frame};
use crate::drawing::{Drawing, Drawn};
use crate::drew::Drew;
use crate::saving::Held;
use crate::shelf::Shelf;
use crate::stage::Stage;
use crate::store::{Found, Holding, Input, Kept, Store, Unshown};
use crate::talks::Talks;

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    /// The file of the canvas on the screen, none for the list of them.
    #[serde(default)]
    path: String,
    #[serde(skip)]
    visits: view::Visits,
    /// The frame of it that is looked at, none for the whole canvas.
    #[serde(default)]
    frame: Option<String>,
    #[serde(skip)]
    in_place: bool,
    /// Whether it stands in a card of somebody else's screen, which says what it is and leads on.
    #[serde(skip)]
    inline: bool,
    /// The account that reads, whose face heads a phone's first screen.
    #[serde(skip)]
    reader: Option<u64>,
    #[serde(default)]
    shelf: Shelf,
    #[serde(skip)]
    files: BTreeMap<String, Held>,
    #[serde(skip)]
    stage: Stage,
    /// Waits for the wheel that zooms the canvas to stand still.
    #[serde(skip)]
    turning: Option<Task<()>>,
    /// The ground under the paper, which a gesture on it scrolls.
    #[serde(skip)]
    scrolled: ScrollHandle,
    /// Where each frame of the scene on the paper stands.
    #[serde(skip)]
    areas: Vec<(String, Area)>,
    #[serde(skip)]
    drawn: Option<Drawn>,
    /// What the canvas is edited on, while it is.
    #[serde(skip)]
    desk: Option<Desk>,
    /// Where on the canvas a button last came up, which is where a file let go over it is.
    #[serde(skip)]
    let_go_at: Option<[f32; 2]>,
    #[serde(skip)]
    words: String,
    #[serde(skip)]
    told: design::Told,
    #[serde(skip)]
    drew: Drew,
    #[serde(skip)]
    talks: Talks,
    /// Whether the app sets the letters of a picture in its own faces.
    #[serde(skip)]
    sets_letters: bool,
}

impl View for Canvas {
    const NAME: &'static str = crate::sentences::canvas.english();
    const ICON: &'static str = "icons/pen-tool.svg";
    const ORDER: Option<u32> = Some(7);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
        Capability::Clock,
        Capability::Clipboard,
        Capability::File,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);
    const OPENS: &'static [&'static str] = &[EXTENSION];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        view::Visits::follow_links(
            cx,
            |view| &mut view.visits,
            place_of,
            |view, place, cx| {
                view.shelf.turns_to(String::new());
                view.go_to(place, cx);
            },
        );
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => view.placed(framing, cx),
            Err(refusal) => cx.log_refused("the frame it is drawn in", &refusal),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.is_seated(&session, cx);
                if view.reader != session.account {
                    view.reader = session.account;
                    cx.notify();
                }
                if session.connected {
                    view.try_again(cx);
                    view.asks_refused_covers_again(cx);
                }
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        self.learns_who_sets_letters(cx);
        self.follows_the_shelf(cx);
        self.drew = Drew::follow(cx);
        self.follows_who_keeps_what_is_said(cx);
        // The app's Copy link and its tab go by what is said here.
        cx.observe_self(|view, _, cx| {
            cx.set_title(file_of(&view.path));
            cx.set_showing(view.showing());
        })
        .detach();
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refusal) => cx.log_refused("the host's item asks", &refusal),
        })
        .detach();
        match self.path.is_empty() {
            true => self.refresh(cx),
            false => {
                self.follows_what_is_drawn(cx);
                self.focus(cx);
            }
        }
    }
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // In place it is a part of somebody else's page, which sizes it and keeps its own Back.
        if !self.path.is_empty() && self.in_place {
            return self.in_place(window, cx);
        }
        // The phone's Back is the view's while it has a level of its own to leave, so the app draws the
        // page under this one as a finger draws it off. Left to the window's history, a step back to a
        // folder shows an empty screen until it is taken.
        let back = self
            .visits
            .pops(self.depth())
            .then(|| cx.listener(|view: &mut Canvas, _: &BackEvent, _, cx| view.leaves(cx)));
        let drawn = match (self.path.is_empty(), self.desk.is_some()) {
            (true, _) => self.shelf(window, cx),
            (false, true) => self.edits(window, cx),
            (false, false) => self.viewing(window, cx),
        };
        div()
            .id("canvas/screen")
            .size_full()
            .flex()
            .flex_col()
            .when_some(back, |screen, back| screen.on_back(back))
            .child(drawn)
            .into_any_element()
    }
}

fn said(kept: Kept, file: &str) -> String {
    match kept {
        Kept::Unsaved(why) => say!(your_changes_arent_saved_why, why),
        Kept::Unsure => say!(your_changes_may_not_be).to_owned(),
        Kept::Unread(why) => say!(this_canvas_couldnt_be_read, why),
        Kept::Adrift { by, unsaved: true } => match by {
            Unshown::NoFile => say!(changes_not_saved_file_gone, file),
            Unshown::NoDocument | Unshown::Unread(_) => say!(changes_not_saved_no_canvas, file),
        },
        Kept::Adrift { by, unsaved: false } => match by {
            Unshown::NoFile => say!(file_was_moved_renamed_or, file),
            Unshown::NoDocument | Unshown::Unread(_) => {
                say!(file_holds_something_that_is, file)
            }
        },
    }
}

fn again(kept: Kept) -> Input {
    match kept {
        Kept::Adrift {
            by: Unshown::NoFile,
            unsaved: true,
        } => Input::PutBack,
        _ => Input::Again,
    }
}

fn file_of(path: &str) -> String {
    path.rsplit('/').next().unwrap_or_default().to_owned()
}

/// What a tab of this view holds: a canvas, whichever screen of it a link opens, and no item for a
/// list.
fn item_of(route: &str) -> String {
    let canvas = canvas_at(route);
    canvas.map_or_else(String::new, |(path, _)| {
        path.trim_start_matches('/').to_owned()
    })
}

/// What a link, or a step of the window's history, opens.
enum Place {
    /// The list of the canvases in a folder, or the first screen for none.
    Folder(String),
    Canvas(String, Option<At>),
}

impl Default for Place {
    fn default() -> Place {
        Place::Folder(String::new())
    }
}

fn place_of(route: &str) -> Option<Place> {
    if let Some((path, at)) = canvas_at(route) {
        return Some(Place::Canvas(path, at));
    }
    let path = route.trim_start_matches('/');
    let folder = path.strip_prefix("folder/")?.trim_matches('/');
    let folder = folder.replace("%2E", ".").replace("%25", "%");
    (!folder.is_empty()).then(|| Place::Folder(format!("/{folder}/")))
}

fn folder_route(folder: &str) -> String {
    let folder = folder.replace('%', "%25").replace('.', "%2E");
    format!("folder/{folder}")
}

impl Canvas {
    fn go_to(&mut self, place: Place, cx: &mut Context<Self>) {
        let (path, at) = match place {
            Place::Canvas(path, at) => (path, at),
            Place::Folder(folder) => {
                self.shelf.turns_to(folder);
                return self.shelve(cx);
            }
        };
        self.closes_the_desk(cx);
        let is_another = path != self.path;
        if is_another {
            self.leaves_the_file(cx);
        }
        self.path = path;
        if is_another {
            self.follows_what_is_drawn(cx);
            self.follows_what_is_said(cx);
        }
        self.shelf.rest();
        self.opens_at(at);
        self.focus(cx);
        self.name_place(cx);
    }

    fn leaves_the_file(&mut self, cx: &mut Context<Self>) {
        let left = std::mem::take(&mut self.path);
        self.forgets(&left);
        self.lay_out(cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.depth()) {
            true => self.shelve(cx),
            false => self.visits.back(cx),
        }
    }

    /// One level back from wherever the view stands, as the Back of its title row takes it.
    fn leaves(&mut self, cx: &mut Context<Self>) {
        match self.path.is_empty() {
            true => self.leaves_the_folder(cx),
            false => self.leave(cx),
        }
    }

    fn show_canvases(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.shelve(cx);
    }

    fn shelve(&mut self, cx: &mut Context<Self>) {
        self.closes_the_desk(cx);
        if !self.path.is_empty() {
            self.shelf.stands_on(&self.path);
        }
        self.leaves_the_file(cx);
        self.frame = None;
        self.refresh(cx);
        self.visits.replaces();
        self.name_place(cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        let place = std::str::from_utf8(place).ok().and_then(place_of);
        match place.unwrap_or_default() {
            Place::Folder(folder) if folder == self.shelf.folder() => self.shelve(cx),
            place => self.go_to(place, cx),
        }
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn depth(&self) -> usize {
        shelf::depth(self.shelf.folder()) + usize::from(!self.path.is_empty())
    }

    fn where_it_stands(&self) -> view::Stands {
        if self.path.is_empty() {
            let folder = self.shelf.folder().trim_matches('/');
            return match folder.is_empty() {
                true => view::Stands::root(),
                false => view::Stands::page(self.depth(), folder_route(folder)),
            };
        }
        let path = self.path.as_str();
        let canvas = view::Stands::page(self.depth(), path);
        match &self.frame {
            Some(frame) => canvas.on(format!("{path}/{frame}")),
            None => canvas,
        }
    }

    /// What is on the screen, as a link to it has it: the canvas and the screen of it looked at, the
    /// folder listed, or nothing at the top.
    fn showing(&self) -> String {
        if self.path.is_empty() {
            let folder = self.shelf.folder().trim_matches('/');
            return match folder.is_empty() {
                true => String::new(),
                false => folder_route(folder),
            };
        }
        let path = self.path.trim_start_matches('/');
        match &self.frame {
            Some(frame) => format!("{path}/{frame}"),
            None => path.to_owned(),
        }
    }

    fn placed(&mut self, framing: view::methods::Framing, cx: &mut Context<Self>) {
        self.inline = view::Given::of(&framing.given).inline;
        let was = std::mem::replace(&mut self.in_place, framing.hears);
        if was != self.in_place {
            self.goes_to_the_frame(cx);
        }
        cx.notify();
    }

    fn in_place(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let document = self.on_screen().and_then(Store::document);
        let wanted = self.frame.as_deref();
        let is_gone = match (document, wanted) {
            (Some(_), Some(id)) => !self.frames().iter().any(|frame| frame.id == id),
            _ => false,
        };
        if is_gone {
            let said = say!(this_frame_is_no_longer, file = file_of(&self.path));
            return div()
                .id("canvas/gone")
                .w_full()
                .p(design::space::MD)
                .child(design::quiet(said, &theme))
                .into_any_element();
        }
        let ratio = (document.zip(wanted)).and_then(|(document, id)| document.frame_ratio(id));
        let viewer = self.viewer(window, cx);
        let shown = div().absolute().inset_0().child(viewer);
        let placed = div().id("canvas/in-place").role(Role::Group);
        let mut placed = placed.aria_label(self.words.clone()).relative().w_full();
        placed = placed.child(shown);
        match ratio {
            Some(ratio) => placed.style().aspect_ratio = Some(ratio),
            None => placed = placed.h_full(),
        }
        placed.into_any_element()
    }

    /// The canvas on its paper, or what is said in its place while there is none to draw.
    fn viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let shown = match self.stead(window, cx) {
            Some(stead) => stead,
            None => self.paper(cx),
        };
        div().id("canvas/viewer").size_full().child(shown)
    }

    fn stead(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let file = file_of(&self.path);
        let shown = match self.on_screen().map(Store::holding) {
            Some(Holding::Canvas) => return None,
            None | Some(Holding::Unasked) => {
                let reading = say!(reading_file, file);
                let shape = design::placeholder::bar(theme.surface_raised).size_full();
                return Some(
                    design::placeholder::region("canvas/reading", reading, shape)
                        .size_full()
                        .into_any_element(),
                );
            }
            Some(Holding::NoCanvas(Unshown::Unread(why))) => {
                let said = say!(this_canvas_couldnt_be_read, why);
                self.refused(said, window, cx).into_any_element()
            }
            Some(Holding::NoCanvas(unshown)) => {
                let (head, why) = match unshown {
                    Unshown::NoFile => (
                        say!(file_is_not_in_files, file),
                        say!(it_was_moved_renamed_or),
                    ),
                    Unshown::NoDocument | Unshown::Unread(_) => (
                        say!(file_holds_no_canvas, file),
                        say!(its_contents_are_not_canvas),
                    ),
                };
                design::empty_state("canvas/none-here", "pen-tool", head, why, &ladder, &theme)
                    .into_any_element()
            }
        };
        let middle = div().size_full().flex().items_center().justify_center();
        Some(middle.child(shown).into_any_element())
    }

    /// Whether the file keeps all it has when it is written here.
    fn can_be_edited(&self) -> bool {
        let document = self.on_screen().and_then(Store::document);
        document.is_some_and(|document| document.unknown == 0)
    }

    fn viewing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let viewer = self.viewer(window, cx);
        let kept = match self.on_screen().and_then(Store::document) {
            None => None,
            Some(_) => self.kept(window, cx),
        };
        let frames = self.frames();
        let at =
            (self.frame.as_ref()).and_then(|id| frames.iter().position(|frame| frame.id == *id));
        let said = match at {
            Some(at) => aloud::place_of(at, frames),
            None => file_of(&self.path),
        };
        let told = design::Said::polite(design::heard([said.clone()]));
        let told = self.told.tells("canvas/frame-told", Some(told), cx);
        let step = |id: &'static str, glyph: &'static str, name: &'static str, by: isize| {
            let press = cx
                .listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| view.step_frame(by, cx));
            design::icon_button(
                id,
                design::icon(glyph, ladder.icon),
                name,
                &ladder,
                &theme,
                press,
            )
            .enabled(!frames.is_empty())
        };
        let list = (!ladder.touch).then(|| {
            let shelve = cx.listener(|view: &mut Canvas, event: &ClickEvent, window, cx| {
                view.shelve(cx);
                if matches!(event, ClickEvent::Keyboard(_)) {
                    view.keys_go_back(window);
                }
            });
            design::icon_button(
                "canvas/list",
                design::icon("layout-list", ladder.icon),
                say!(canvases),
                &ladder,
                &theme,
                shelve,
            )
        });
        let whole = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.frame = None;
            view.focus(cx);
            cx.notify();
        });
        let edit = (!window.touch()).then(|| {
            let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, window, cx| {
                view.opens_the_desk(window, cx);
            });
            let glyph = design::icon("pencil", ladder.icon);
            let edit =
                design::icon_button("canvas/edit", glyph, say!(edit), &ladder, &theme, press);
            edit.enabled(self.can_be_edited())
        });
        let whole = design::icon_button(
            "canvas/whole",
            design::icon("maximize", ladder.icon),
            say!(whole_canvas),
            &ladder,
            &theme,
            whole,
        );
        let talk_button = self.talk_button(&ladder, cx);
        let previous = step("canvas/previous", "chevron-left", say!(previous_frame), -1);
        let next = step("canvas/next", "chevron-right", say!(next_frame), 1);
        let (said, take) = self.caption(said, &ladder, cx);
        // A page's title row names the canvas, so the bar under it names only a frame or a draw.
        let is_titled = ladder.touch & !self.inline;
        let repeats = is_titled && at.is_none() && take.is_none();
        let said = (!repeats).then_some(said);
        let acts = div()
            .flex()
            .items_center()
            .min_h(ladder.control)
            .gap(design::space::XS);
        let bar = div()
            .px(design::space::MD)
            .py(design::space::SM)
            .border_t_1()
            .border_color(theme.border);
        let rem = window.rem_size();
        let width = cx.measure(move |size| design::width_class(size.width, rem));
        let compact = ladder.touch || width == design::WidthClass::Compact;
        let bar = match (ladder.narrow, take) {
            (true, take) => bar.children(said.map(|said| said.h(ladder.control))).child(
                acts.id("canvas/acts")
                    .overflow_x_scroll()
                    .children(take)
                    .children([previous, next].map(|step| step.flex_none()))
                    .child(talk_button.flex_none())
                    .child(whole.flex_none())
                    .children(edit.map(|edit| edit.flex_none()))
                    .children(list.map(|list| list.flex_none())),
            ),
            (false, Some(take)) if compact => {
                bar.child(acts.children(said.map(|said| said.flex_1())).child(take))
            }
            // Side by side the two arrows read as steps, where one alone at the edge reads as Back.
            (false, None) if repeats => bar.child(
                acts.child(previous)
                    .child(next)
                    .child(div().flex_1())
                    .child(talk_button)
                    .child(whole),
            ),
            (false, take) => bar.child(
                acts.children(list)
                    .child(previous)
                    .children(said.map(|said| said.flex_1()))
                    .children(take)
                    .child(talk_button)
                    .child(whole)
                    .child(next)
                    .children(edit),
            ),
        };
        let viewer = self.with_talk(viewer, &ladder, cx);
        if is_titled {
            let back = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.leave(cx));
            let depth = self.depth();
            let over = self.shelf.screens_over() + 1;
            let nav = match self.visits.landed_on(depth) {
                true => {
                    let show = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
                        view.show_canvases(cx)
                    });
                    design::Nav::landed(over, back, say!(canvases), show)
                }
                false => design::Nav::back(over, back),
            };
            let file = file_of(&self.path);
            return design::page("canvas/page", file, nav, &ladder, &theme)
                .child(viewer)
                .children(kept)
                .child(bar)
                .child(told)
                .into_any_element();
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(viewer)
            .children(kept)
            .child(bar)
            .child(told)
            .into_any_element()
    }

    fn kept(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let said = said(self.on_screen()?.kept()?, &file_of(&self.path));
        let refused = self.refused(said, window, cx);
        Some(
            refused
                .flex_none()
                .px(design::space::MD)
                .py(design::space::SM),
        )
    }

    /// `said`, with a press that does again what did not go.
    fn refused(&self, said: String, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = *cx.global::<Theme>();
        let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            let path = view.path.clone();
            let kept = view.on_screen().and_then(Store::kept);
            let input = kept.map_or(Input::Again, again);
            view.step(&path, input, cx);
        });
        design::refused("canvas/kept", said, &window.ladder(), &theme, press)
    }

    fn frames(&self) -> &[Frame] {
        self.on_screen().map_or(&[], Store::frames)
    }

    fn step_frame(&mut self, by: isize, cx: &mut Context<Self>) {
        let frames = self.frames();
        if frames.is_empty() {
            return;
        }
        let at =
            (self.frame.as_ref()).and_then(|id| frames.iter().position(|frame| frame.id == *id));
        let count = frames.len() as isize;
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(count),
            None => match by < 0 {
                true => count - 1,
                false => 0,
            },
        };
        let next = frames[next as usize].id.clone();
        self.frame = Some(next);
        self.focus(cx);
        cx.notify();
    }

    fn focus(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.step(&path, Input::Looked, cx);
        if self.drawn.is_none() {
            self.lay_out(cx);
        }
        self.read_aloud();
        self.goes_to_the_frame(cx);
        cx.notify();
    }

    /// Takes what is shown of the canvas now, others' edits among it.
    fn shows_anew(&mut self, cx: &mut Context<Self>) {
        self.read_aloud();
        match self.desk.is_some() {
            true => self.takes_in(),
            false => self.lay_out(cx),
        }
    }
}

export_view!(Canvas);

#[cfg(test)]
mod tests;

view::sentences!();
