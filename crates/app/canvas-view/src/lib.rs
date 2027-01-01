//! Canvas: the .grida canvases in files, newest created first, one of them drawn as its file has it
//! (`paper`), and edited with Grida's own editor (`desk`), whose edits `saving` writes to the file.

#[macro_use(as_is, say)]
extern crate view as _;

mod aloud;
mod desk;
mod drawing;
mod drew;
mod editor;
mod paper;
mod saving;
mod stage;
mod store;
mod talks;

use std::collections::BTreeMap;
use std::rc::Rc;

use canvas_contract::{At, Spot, canvas_at};
use canvas_document::{Area, document};
use canvas_files::EXTENSION;
use files_trait::{
    BLOB_KIND, BLOB_SIZE, BlobId, Change, Commit, EntryInfo, Node, PageRequest, Snapshot, Which,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::host::{Ended, Page};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::desk::Desk;
use crate::document::{Document, Frame};
use crate::drawing::{Drawing, Drawn};
use crate::drew::Drew;
use crate::saving::Held;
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
    #[serde(skip)]
    shelf: Option<Paged<EntryInfo, Canvas>>,
    #[serde(skip)]
    files: BTreeMap<String, Held>,
    #[serde(skip)]
    stage: Stage,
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
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    words: String,
    #[serde(skip)]
    told: design::Told,
    #[serde(skip)]
    drew: Drew,
    #[serde(skip)]
    talks: Talks,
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
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);
    const OPENS: &'static [&'static str] = &[EXTENSION];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        view::Visits::follow_links(
            cx,
            |view| &mut view.visits,
            |route| canvas_at(route).map(Some),
            Self::go_to,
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
                if session.connected {
                    view.try_again(cx);
                }
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        self.drew = Drew::follow(cx);
        self.follows_who_keeps_what_is_said(cx);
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
        if self.path.is_empty() {
            return self.shelf(window, cx);
        }
        if self.in_place {
            return self.in_place(window, cx);
        }
        match self.desk.is_some() {
            true => self.edits(window, cx),
            false => self.viewing(window, cx),
        }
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

fn canvas_row(entry: &EntryInfo, ladder: &design::Ladder, theme: &Theme) -> Stateful<Div> {
    let (folder, name) = entry.path.rsplit_once('/').unwrap_or_default();
    let folder = match folder {
        "" => "/",
        folder => folder,
    };
    let weight = match &entry.node {
        Node::File { size, .. } => Some(design::byte_size(*size)),
        _ => None,
    };
    let said = [name, folder, weight.as_deref().unwrap_or_default()];
    let said = design::heard(said.map(str::to_owned));
    let hovered = theme.surface;
    let glyph = design::icon("pen-tool", ladder.icon_row).text_color(theme.muted);
    let words = design::row_words(design::row_title(name.to_owned(), ladder, theme))
        .child(design::row_caption(folder.to_owned(), ladder, theme));
    design::row(canvas_id(&entry.path), ladder, theme)
        .min_h(ladder.row_tall)
        .hover(move |style| style.bg(hovered))
        .aria_label(said)
        .child(design::lead(glyph))
        .child(words)
        .children(weight.map(|weight| design::row_caption(weight, ladder, theme).flex_none()))
        .child(design::chevron(ladder, theme))
}

fn canvas_id(path: &str) -> ElementId {
    ElementId::Name(format!("canvas/at:{path}").into())
}

impl Canvas {
    fn go_to(&mut self, canvas: Option<(String, Option<At>)>, cx: &mut Context<Self>) {
        let Some((path, at)) = canvas else {
            return self.shelve(cx);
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
        if let Some(shelf) = &mut self.shelf {
            shelf.rest();
        }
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
        match self.visits.pops(1) {
            true => self.shelve(cx),
            false => self.visits.back(cx),
        }
    }

    fn show_canvases(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.shelve(cx);
    }

    fn shelve(&mut self, cx: &mut Context<Self>) {
        self.closes_the_desk(cx);
        self.stand = self.stand.goes_to(self.path.clone(), self.stand.at());
        self.leaves_the_file(cx);
        self.frame = None;
        self.refresh(cx);
        self.visits.replaces();
        self.name_place(cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        self.go_to(std::str::from_utf8(place).ok().and_then(canvas_at), cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        let path = &self.path;
        if path.is_empty() {
            return view::Stands::root();
        }
        let canvas = view::Stands::page(1, path.as_str());
        match &self.frame {
            Some(frame) => canvas.on(format!("{path}/{frame}")),
            None => canvas,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        match &mut self.shelf {
            Some(shelf) => shelf.reread(cx),
            None => {
                self.shelf = Some(Paged::new(
                    |reading, after| canvases(reading.host(), after),
                    |view: &mut Canvas| view.shelf.as_mut(),
                    cx,
                ))
            }
        }
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        if let Some(shelf) = &mut self.shelf {
            shelf.more(cx);
        }
    }

    fn shelf(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let failed = self.shelf.as_ref().and_then(Paged::failed);
        let shelf = self.shelf.as_ref().filter(|shelf| !shelf.is_loading());
        let body = match (failed, shelf) {
            (None, None) => {
                let reading = say!(reading_canvases_in_files);
                let reading = design::coming("canvas-reading", reading, &ladder, &theme);
                let reading = reading.rows(design::Lead::Icon, design::placeholder::PAGE);
                let (list, _) = self.canvases_list(&[], cx);
                list.child(reading.build()).into_any_element()
            }
            (Some(refusal), _) => {
                let retry =
                    cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.refresh(cx));
                design::refused(
                    "canvas/canvases",
                    design::sentence(refusal),
                    &ladder,
                    &theme,
                    retry,
                )
                .into_any_element()
            }
            (None, Some(shelf)) if shelf.rows().is_empty() => design::empty_state(
                "canvas/none",
                "pen-tool",
                say!(no_canvases_yet),
                say!(file_made_in_files, extension = EXTENSION),
                &ladder,
                &theme,
            )
            .into_any_element(),
            (None, Some(shelf)) => {
                let (list, made) = self.canvases_list(shelf.rows(), cx);
                let rows = shelf.rows().iter().enumerate().map(|(at, entry)| {
                    let row = canvas_row(entry, &ladder, &theme)
                        .when(made.is_lit(at), |row| row.bg(theme.surface));
                    made.option(at, row, false)
                });
                let rows: Vec<Stateful<Div>> = rows.collect();
                let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.more(cx));
                let names = ("canvas/more", say!(canvases_in_text));
                let more = design::show_more(shelf.further(), names, &ladder, &theme, press);
                div()
                    .flex()
                    .flex_col()
                    .child(list.flex().flex_col().children(rows))
                    .children(more)
                    .into_any_element()
            }
        };
        let rows = div()
            .id("canvas/rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(body);
        let nowhere = self
            .visits
            .led_nowhere(|view| &mut view.visits, &ladder, &theme, cx);
        if ladder.touch {
            let nav = design::Nav::Child;
            return design::page("canvas/page", say!(canvases), nav, &ladder, &theme)
                .over_content(nowhere)
                .child(rows)
                .into_any_element();
        }
        let head = div()
            .flex_none()
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(design::heading("canvas/heading", say!(canvases), 1, &theme));
        div()
            .id("canvas/canvases")
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .children(nowhere)
            .child(rows)
            .into_any_element()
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
                    view.keys_go_to_the_list(window);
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
            edit.enabled(
                self.on_screen()
                    .and_then(Store::document)
                    .is_some_and(|document| document.unknown == 0),
            )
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
            (true, take) => bar.child(said.h(ladder.control)).child(
                acts.id("canvas/acts")
                    .overflow_x_scroll()
                    .children(take)
                    .children([previous, next].map(|step| step.flex_none()))
                    .child(talk_button.flex_none())
                    .child(whole.flex_none())
                    .children(edit.map(|edit| edit.flex_none()))
                    .children(list.map(|list| list.flex_none())),
            ),
            (false, Some(take)) if compact => bar.child(acts.child(said.flex_1()).child(take)),
            (false, take) => bar.child(
                acts.children(list)
                    .child(previous)
                    .child(said.flex_1())
                    .children(take)
                    .child(talk_button)
                    .child(whole)
                    .child(next)
                    .children(edit),
            ),
        };
        let viewer = self.with_talk(viewer, &ladder, cx);
        if ladder.touch & !self.inline {
            let back = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.leave(cx));
            let nav = match self.visits.landed_on(1) {
                true => {
                    let show = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
                        view.show_canvases(cx)
                    });
                    design::Nav::landed(1, back, say!(canvases), show)
                }
                false => design::Nav::back(1, back),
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

async fn canvases(host: Host, after: Option<Vec<u8>>) -> Result<Page<EntryInfo>, Error> {
    let asked = files_trait::ask::List {
        which: Which::WithExtension(EXTENSION.to_owned()),
        at: None,
        page: PageRequest { after, limit: None },
    };
    let page = host.query(asked).await?;
    Ok((page.items, page.next))
}

export_view!(Canvas);

#[cfg(test)]
mod tests;

view::sentences!();
