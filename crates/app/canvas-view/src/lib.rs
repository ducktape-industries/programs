//! Canvas: the .grida canvases in files, newest created first; Grida's editor as a web page, whose
//! room sockets this view serves as Grida's room server, each room's document kept whole as one
//! file in files; and a viewer of the same rooms.

#[macro_use(say)]
extern crate view as _;

mod aloud;
mod document;
mod protocol;
mod room;
mod viewer;

use std::collections::BTreeMap;

use files_contract::{BlobId, Change, Content, EntryRow, PageRequest};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::host::{Ended, Page};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::document::{Document, Frame};
use crate::protocol::Outbound;
use crate::room::{Command, Found, Input, Kept, Room, Unread, Unshown, Written};
use crate::viewer::{Asked, Told, VIEWS};

pub use canvas_files::{EXTENSION, room_at};

pub const ROOMS: &str = "wss://live.grida.co/room/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Editor,
    Viewer,
}

#[derive(Clone, Debug)]
struct Peer {
    piece: Piece,
    socket: u32,
    room: String,
}

/// The document a save put, as the chunks the node took it as: a file of those is that document.
#[derive(Clone)]
struct Sent {
    chunks: Vec<BlobId>,
    document: Document,
}

/// What a room has of its file before it reads it again.
#[derive(Clone, Default)]
struct Known {
    found: Option<Found>,
    sent: Option<Sent>,
}

#[derive(Default)]
struct Held {
    room: Room,
    sent: Option<Sent>,
    _read: Option<Task<()>>,
    _write: Option<Task<()>>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    room: String,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    frame: Option<String>,
    #[serde(skip)]
    viewing: bool,
    #[serde(skip)]
    in_place: bool,
    #[serde(skip)]
    shelf: Option<Paged<EntryRow, Canvas>>,
    #[serde(skip)]
    page: WebHandle,
    #[serde(skip)]
    viewer: WebHandle,
    #[serde(skip)]
    look: Theme,
    #[serde(skip)]
    rooms: BTreeMap<String, Held>,
    #[serde(skip)]
    peers: BTreeMap<u32, Peer>,
    #[serde(skip)]
    last_peer: u32,
    #[serde(skip)]
    stand: design::Stand,
    #[serde(skip)]
    words: String,
    #[serde(skip)]
    told: design::Told,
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
        Capability::Web,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);
    const OPENS: &'static [&'static str] = &[EXTENSION];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.look = *cx.global::<Theme>();
        cx.observe_global::<Theme>(Self::look).detach();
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
            Ok(session) if session.connected => view.try_again(cx),
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        match self.room.is_empty() {
            true => self.refresh(cx),
            false => self.read_aloud(),
        }
    }
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.room.is_empty() {
            return self.shelf(window, cx);
        }
        let viewer = web(
            format!("grida-viewer-{}", self.room),
            viewer::page(&self.room, &file_of(&self.room), window.touch(), &self.look),
        )
        .track(&self.viewer)
        .serves(
            [VIEWS],
            cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| {
                view.socket(Piece::Viewer, socket, cx)
            }),
        )
        .size_full();
        let viewer = div()
            .id("canvas/viewer")
            .size_full()
            .when(window.touch(), |viewer| {
                viewer.on_scroll_wheel(|_, _, _| {})
            })
            .child(viewer);
        if self.in_place {
            return self.in_place(viewer, cx);
        }
        let viewing = self.viewing || window.touch();
        if viewing {
            return self.viewing(viewer, window, cx);
        }
        let editor = web(
            format!("grida-{}", self.room),
            format!("https://grida.co/canvas?room={}", self.room),
        )
        .track(&self.page)
        .serves(
            [ROOMS],
            cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| {
                view.socket(Piece::Editor, socket, cx)
            }),
        )
        .size_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(editor))
            .children(self.kept(window, cx))
            .child(self.editing(window, cx))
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

pub fn room_of(url: &str) -> Option<String> {
    url.strip_prefix(ROOMS).and_then(room_named)
}

pub fn viewed_room_of(url: &str) -> Option<String> {
    url.strip_prefix(VIEWS).and_then(room_named)
}

pub fn file_and_frame(route: &str) -> (&str, Option<String>) {
    let file_end = format!(".{EXTENSION}/");
    match route.find(&file_end) {
        Some(at) => {
            let (path, part) = route.split_at(at + file_end.len() - 1);
            let frame = part.trim_start_matches('/');
            (
                path,
                Some(frame.to_owned()).filter(|frame| !frame.is_empty()),
            )
        }
        None => (route, None),
    }
}

/// The room of the canvas a route names, and the frame of it.
fn canvas_at(route: &str) -> Option<(String, Option<String>)> {
    let (path, frame) = file_and_frame(route.trim());
    Some((room_at(path)?, frame))
}

fn room_named(tail: &str) -> Option<String> {
    let room = tail.split(['?', '#']).next()?.trim_end_matches('/');
    unhex(room).map(|_| room.to_owned())
}

pub fn path_of(room: &str) -> String {
    unhex(room).unwrap_or_default()
}

fn file_of(room: &str) -> String {
    let path = path_of(room);
    path.rsplit('/').next().unwrap_or_default().to_owned()
}

fn unhex(room: &str) -> Option<String> {
    let reads_in_pairs = room.is_ascii() && room.len().is_multiple_of(2);
    if !reads_in_pairs {
        return None;
    }
    let pairs = (0..room.len()).step_by(2);
    let bytes: Option<Vec<u8>> = pairs
        .map(|at| u8::from_str_radix(&room[at..at + 2], 16).ok())
        .collect();
    let path = String::from_utf8(bytes?).ok()?;
    (room_at(&path)? == room).then_some(path)
}

fn canvas_row(entry: &EntryRow, ladder: &design::Ladder, theme: &Theme) -> Stateful<Div> {
    let (folder, name) = entry.path.rsplit_once('/').unwrap_or_default();
    let folder = match folder {
        "" => "/",
        folder => folder,
    };
    let weight = match &entry.node {
        files_contract::NodeRow::File { size, .. } => Some(design::byte_size(*size)),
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
    fn go_to(&mut self, canvas: Option<(String, Option<String>)>, cx: &mut Context<Self>) {
        let Some((room, frame)) = canvas else {
            return self.shelve(cx);
        };
        let elsewhere = room != self.room || !self.viewing;
        if elsewhere {
            self.forget_pieces(cx);
        }
        self.room = room;
        if let Some(shelf) = &mut self.shelf {
            shelf.rest();
        }
        self.frame = frame;
        self.viewing = true;
        self.focus(cx);
        cx.notify();
        self.name_place(cx);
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
        self.stand = self.stand.goes_to(path_of(&self.room), self.stand.at());
        self.forget_pieces(cx);
        self.room.clear();
        self.frame = None;
        self.viewing = false;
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

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        let place = match (self.room.is_empty(), &self.frame) {
            (true, _) => String::new(),
            (false, Some(frame)) => format!("{}/{frame}", path_of(&self.room)),
            (false, None) => path_of(&self.room),
        };
        (usize::from(!self.room.is_empty()), place.into_bytes())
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
        self.in_place = framing.hears;
        cx.notify();
    }

    fn in_place(&self, viewer: Stateful<Div>, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let document = self.on_screen().and_then(Room::document);
        let wanted = self.frame.as_deref();
        let gone = match (document, wanted) {
            (Some(_), Some(id)) => !self.frames().iter().any(|frame| frame.id == id),
            _ => false,
        };
        if gone {
            let said = say!(this_frame_is_no_longer, room = file_of(&self.room));
            return div()
                .id("canvas/gone")
                .w_full()
                .p(design::space::MD)
                .child(design::quiet(said, &theme))
                .into_any_element();
        }
        let ratio = (document.zip(wanted)).and_then(|(document, id)| document.frame_ratio(id));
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

    fn forget_pieces(&mut self, cx: &mut Context<Self>) {
        let peers: Vec<(Piece, u32)> = (self.peers.values())
            .map(|peer| (peer.piece, peer.socket))
            .collect();
        for (piece, socket) in peers {
            self.closed(piece, socket, cx);
        }
    }

    fn viewing(
        &self,
        viewer: Stateful<Div>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let page_says_it = self.on_screen().is_some_and(|room| {
            let is_adrift = matches!(room.kept(), Some(Kept::Adrift { unsaved: false, .. }));
            room.never_read() | is_adrift
        });
        let kept = match page_says_it {
            true => None,
            false => self.kept(window, cx),
        };
        let frames = self.frames();
        let at =
            (self.frame.as_ref()).and_then(|id| frames.iter().position(|frame| frame.id == *id));
        let said = match at {
            Some(at) => aloud::place_of(at, frames),
            None => file_of(&self.room),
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
            let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
                view.forget_pieces(cx);
                view.viewing = false;
                cx.notify();
            });
            let glyph = design::icon("pencil", ladder.icon);
            design::icon_button("canvas/edit", glyph, say!(edit), &ladder, &theme, press)
        });
        let whole = design::icon_button(
            "canvas/whole",
            design::icon("maximize", ladder.icon),
            say!(whole_canvas),
            &ladder,
            &theme,
            whole,
        );
        let previous = step("canvas/previous", "chevron-left", say!(previous_frame), -1);
        let next = step("canvas/next", "chevron-right", say!(next_frame), 1);
        let said = div().min_w_0().child(design::quiet(said, &theme));
        let acts = div().flex().items_center().gap(design::space::XS);
        let bar = div()
            .px(design::space::MD)
            .py(design::space::SM)
            .border_t_1()
            .border_color(theme.border);
        let bar = match ladder.narrow {
            true => bar.child(said).child(
                acts.id("canvas/acts")
                    .overflow_x_scroll()
                    .children([previous, next].map(|step| step.flex_none()))
                    .child(whole.flex_none())
                    .children(edit.map(|edit| edit.flex_none()))
                    .children(list.map(|list| list.flex_none())),
            ),
            false => bar.child(
                acts.children(list)
                    .child(previous)
                    .child(said.flex_1().truncate())
                    .child(whole)
                    .child(next)
                    .children(edit),
            ),
        };
        let viewer = self.drawn(viewer, cx).flex_1().min_h_0();
        if ladder.touch {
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
            let file = file_of(&self.room);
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

    fn editing(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.forget_pieces(cx);
            view.viewing = true;
            cx.notify();
        });
        let file = design::quiet(file_of(&self.room), &theme);
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .px(design::space::MD)
            .py(design::space::SM)
            .border_t_1()
            .border_color(theme.border)
            .child(div().flex_1().min_w_0().truncate().child(file))
            .child(design::button("canvas/done", say!(done), &ladder, &theme, press).small())
    }

    fn kept(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let said = said(self.on_screen()?.kept()?, &file_of(&self.room));
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            let room = view.room.clone();
            let kept = view.on_screen().and_then(Room::kept);
            let input = kept.map_or(Input::Again, again);
            view.step(&room, input, cx);
        });
        let refused = design::refused("canvas/kept", said, &ladder, &theme, press);
        Some(
            refused
                .flex_none()
                .px(design::space::MD)
                .py(design::space::SM),
        )
    }

    fn on_screen(&self) -> Option<&Room> {
        self.rooms.get(&self.room).map(|held| &held.room)
    }

    fn frames(&self) -> &[Frame] {
        self.on_screen().map_or(&[], Room::frames)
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
        let frames = self.frames();
        let frame =
            (self.frame.as_ref()).and_then(|id| frames.iter().find(|frame| frame.id == *id));
        self.tell_viewers(&Told::focus(frame));
        self.read_aloud();
        cx.notify();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let look = *cx.global::<Theme>();
        if self.look != look {
            self.look = look;
            self.tell_viewers(&Told::look(&look));
            cx.notify();
        }
    }

    fn tell_viewers(&self, told: &Told) {
        let told = told.text();
        for peer in self.peers.values() {
            if peer.piece == Piece::Viewer && peer.room == self.room {
                self.viewer.send(peer.socket, &told);
            }
        }
    }

    fn socket(&mut self, piece: Piece, socket: &PageSocket, cx: &mut Context<Self>) {
        match &socket.event {
            SocketEvent::Opened { url } => self.opened(piece, socket.socket, url, cx),
            SocketEvent::Text(text) => self.heard(piece, socket.socket, text, cx),
            SocketEvent::Closed => self.closed(piece, socket.socket, cx),
        }
    }

    fn handle(&self, piece: Piece) -> &WebHandle {
        match piece {
            Piece::Editor => &self.page,
            Piece::Viewer => &self.viewer,
        }
    }

    fn peer_of(&self, piece: Piece, socket: u32) -> Option<(u32, String)> {
        (self.peers.iter())
            .find(|(_, peer)| peer.piece == piece && peer.socket == socket)
            .map(|(at, peer)| (*at, peer.room.clone()))
    }

    fn opened(&mut self, piece: Piece, socket: u32, url: &str, cx: &mut Context<Self>) {
        let named = match piece {
            Piece::Editor => room_of(url),
            Piece::Viewer => viewed_room_of(url),
        };
        let on_screen = |room: &String| *room == self.room;
        let Some(room) = named.filter(on_screen) else {
            self.handle(piece).close(socket);
            cx.notify();
            return;
        };
        self.handle(piece).accept(socket);
        if piece == Piece::Viewer {
            self.viewer.send(socket, Told::look(&self.look).text());
        }
        cx.notify();
        self.last_peer += 1;
        let at = self.last_peer;
        let peer = Peer {
            piece,
            socket,
            room: room.clone(),
        };
        self.peers.insert(at, peer);
        let input = match piece {
            Piece::Editor => Input::Opened(at),
            Piece::Viewer => Input::Viewed(at),
        };
        self.step(&room, input, cx);
    }

    fn heard(&mut self, piece: Piece, socket: u32, text: &str, cx: &mut Context<Self>) {
        let Some((at, room)) = self.peer_of(piece, socket) else {
            self.handle(piece).close(socket);
            cx.notify();
            return;
        };
        if piece == Piece::Viewer {
            if let Ok(Asked::Again) = serde_json::from_str(text) {
                self.step(&room, Input::Again, cx);
            }
            return;
        }
        match protocol::parse(text) {
            Ok(message) => self.step(&room, Input::Message(at, message), cx),
            Err(_) => {
                let said = Outbound::error("invalid_message", say!(message_did_not_parse));
                self.send(at, &said, cx);
            }
        }
    }

    fn closed(&mut self, piece: Piece, socket: u32, cx: &mut Context<Self>) {
        let Some((at, room)) = self.peer_of(piece, socket) else {
            return;
        };
        self.peers.remove(&at);
        self.step(&room, Input::Closed(at), cx);
    }

    fn try_again(&mut self, cx: &mut Context<Self>) {
        let rooms: Vec<String> = self.rooms.keys().cloned().collect();
        for room in rooms {
            self.step(&room, Input::Again, cx);
        }
    }

    fn step(&mut self, room: &str, input: Input, cx: &mut Context<Self>) {
        let stepped = &mut self.rooms.entry(room.to_owned()).or_default().room;
        let file = file_of(room);
        let shown = |room: &Room| (room.holds(), room.kept().map(|kept| said(kept, &file)));
        let before = shown(stepped);
        let commands = stepped.step(input);
        if shown(stepped) != before {
            cx.notify();
        }
        self.run(room, commands, cx);
        let is_quiet = (self.rooms.get(room)).is_some_and(|held| held.room.is_quiet());
        if is_quiet {
            self.rooms.remove(room);
        }
    }

    fn run(&mut self, room: &str, commands: Vec<Command>, cx: &mut Context<Self>) {
        for command in commands {
            match command {
                Command::Send(at, message) => self.send(at, &message, cx),
                Command::Close(at) => {
                    if let Some(peer) = self.peers.remove(&at) {
                        self.handle(peer.piece).close(peer.socket);
                        cx.notify();
                    }
                }
                Command::Show(at, document) => self.show(at, &document, cx),
                Command::Refuse(at, unshown) => self.refuse(room, at, unshown, cx),
                Command::Read => self.read(room, cx),
                Command::Write {
                    write,
                    document,
                    over,
                } => self.write(room, write, document, over, cx),
            }
        }
    }

    fn send(&mut self, at: u32, message: &Outbound, cx: &mut Context<Self>) {
        let Some(peer) = self.peers.get(&at) else {
            return;
        };
        match message.text() {
            Ok(text) => {
                self.handle(peer.piece).send(peer.socket, text);
                cx.notify();
            }
            Err(_) => cx.host().log(format!(
                "Canvas: socket {}: a message did not encode",
                peer.socket
            )),
        }
    }

    fn show(&mut self, at: u32, document: &Document, cx: &mut Context<Self>) {
        let Some(socket) = self.peers.get(&at).map(|peer| peer.socket) else {
            return;
        };
        self.viewer.send(socket, Told::show(document).text());
        let frames = self.frames();
        let focused =
            (self.frame.as_ref()).and_then(|id| frames.iter().find(|frame| frame.id == *id));
        self.viewer.send(socket, Told::focus(focused).text());
        self.read_aloud();
        cx.notify();
    }

    fn refuse(&mut self, room: &str, at: u32, unshown: Unshown, cx: &mut Context<Self>) {
        if let Some(peer) = self.peers.get(&at) {
            let told = Told::refused(&file_of(room), unshown).text();
            self.viewer.send(peer.socket, told);
            cx.notify();
        }
    }

    fn read(&mut self, room: &str, cx: &mut Context<Self>) {
        let named = room.to_owned();
        let asked = named.clone();
        let path = path_of(room);
        let task = cx.keep(
            move |view: &mut Canvas, reading| {
                let known = view.rooms.get(&asked).map(Held::known);
                read_room(reading.host(), path.clone(), known.unwrap_or_default())
            },
            move |view: &mut Canvas, found, cx| {
                let read = match found {
                    Ok(Ok(found)) => Ok(found),
                    Ok(Err(why)) => Err(Unread::NoDocument(why)),
                    Err(refusal) => Err(Unread::Failed(design::sentence(&refusal))),
                };
                view.step(&named, Input::Read(read), cx);
            },
        );
        if let Some(held) = self.rooms.get_mut(room) {
            held._read = Some(task);
        }
    }

    fn write(
        &mut self,
        room: &str,
        write: u64,
        document: Document,
        over: Option<BlobId>,
        cx: &mut Context<Self>,
    ) {
        let named = room.to_owned();
        let taking = take(cx.host(), path_of(room), document.clone());
        let task = cx.land(taking, move |view: &mut Canvas, taken, cx| {
            let why = match taken {
                Ok(Some((size, chunks))) => {
                    let content = Content::Chunks {
                        size,
                        chunks: chunks.clone(),
                    };
                    if let Some(held) = view.rooms.get_mut(&named) {
                        held.sent = Some(Sent { chunks, document });
                    }
                    return view.save(&named, write, content, over, cx);
                }
                Ok(None) => say!(node_took_none_of_it).to_owned(),
                Err(refusal) => design::sentence(&refusal),
            };
            let written = Written::Unsent(why);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes(room, task);
    }

    fn save(
        &mut self,
        room: &str,
        write: u64,
        content: Content,
        over: Option<BlobId>,
        cx: &mut Context<Self>,
    ) {
        let named = room.to_owned();
        let saving = save_room(cx.host(), path_of(room), content, over);
        let task = cx.land(saving, move |view: &mut Canvas, written, cx| {
            let unsent = |refusal| Written::Unsent(design::sentence(&refusal));
            let written = written.unwrap_or_else(unsent);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes(room, task);
    }

    fn writes(&mut self, room: &str, task: Task<()>) {
        if let Some(held) = self.rooms.get_mut(room) {
            held._write = Some(task);
        }
    }
}

impl Held {
    fn known(&self) -> Known {
        Known {
            found: self.room.known().cloned(),
            sent: self.sent.clone(),
        }
    }
}

async fn canvases(host: Host, after: Option<Vec<u8>>) -> Result<Page<EntryRow>, Error> {
    let asked = files_contract::ask::WithExtension {
        extension: EXTENSION.to_owned(),
        page: PageRequest { after, limit: None },
    };
    let page = host.query(asked).await?;
    Ok((page.items, page.next))
}

async fn read_room(host: Host, path: String, known: Known) -> Result<Result<Found, String>, Error> {
    let paths = vec![path.clone()];
    let entries = host.query(files_contract::ask::Entries { paths }).await?;
    let object = match entries.into_iter().flatten().next().map(|entry| entry.node) {
        None => {
            return Ok(Ok(Found {
                object: None,
                document: Document::default(),
            }));
        }
        Some(files_contract::NodeRow::File { file, .. }) => file,
        Some(_) => return Ok(Err(say!(path_is_no_file, path))),
    };
    let found = known.found.unwrap_or_default();
    let is_read = found.object == Some(object);
    if is_read {
        return Ok(Ok(found));
    }
    let spans = file_reads::whole(&host, &object).await?;
    let chunks = file_reads::blobs(&spans);
    let sent = known.sent.filter(|sent| sent.chunks == chunks);
    let document = match sent {
        Some(sent) => sent.document,
        None => {
            let file = file_reads::held(&host, &spans).await?;
            let Ok(document) = Document::read(&file, &found.document) else {
                return Ok(Err(say!(path_holds_no_canvas_document, path)));
            };
            document
        }
    };
    Ok(Ok(Found {
        object: Some(object),
        document,
    }))
}

async fn take(
    host: Host,
    path: String,
    document: Document,
) -> Result<Option<(u64, Vec<BlobId>)>, Error> {
    let bytes = serde_json::to_vec(&document)
        .map_err(|_| view::host::malformed(say!(path_document_did_not_encode, path)))?;
    let blobs = (bytes.chunks(files_contract::CHUNK_SIZE as usize))
        .map(|chunk| NewBlob {
            kind: files_contract::CHUNK.into(),
            body: BlobBody::Bytes(chunk.to_vec()),
        })
        .collect();
    let mut putting = host.subscribe::<OpPut>(PutBlobs { blobs });
    let chunks = loop {
        match putting.next().await {
            Some(Ok(Putting::Held(chunks))) => break chunks,
            Some(Ok(Putting::Sent(_))) => {}
            Some(Err(refusal)) => return Err(refusal),
            None => return Ok(None),
        }
    };
    let chunks = chunks.into_iter().map(BlobId::Sha256).collect();
    Ok(Some((bytes.len() as u64, chunks)))
}

fn put(path: String, content: Content) -> Change {
    Change::Put {
        path,
        exec: false,
        meta: BTreeMap::new(),
        content,
    }
}

async fn commit(
    host: &Host,
    base: Option<BlobId>,
    message: String,
    changes: Vec<Change>,
) -> Written {
    let commit = files_contract::Op::Commit {
        base,
        message,
        changes,
    };
    let answer = host.ask::<Submit<files_contract::Contract>>(commit).await;
    match host.ended(files_contract::PROGRAM, answer).await {
        Ended::Applied(_) => Written::Landed,
        Ended::Refused(refusal) if refusal.code == "stale" => Written::Overtaken,
        Ended::Refused(refusal) => Written::Refused(design::sentence(&refusal)),
        Ended::Lost => Written::Lost,
        Ended::Unsent(refusal) => Written::Unsent(design::sentence(&refusal)),
        Ended::Unknown => Written::Unknown,
    }
}

async fn save_room(
    host: Host,
    path: String,
    content: Content,
    over: Option<BlobId>,
) -> Result<Written, Error> {
    let stat = files_contract::ask::Stat {
        path: path.clone(),
        at: None,
    };
    let (base, entry) = host.query(stat).await?;
    let stands = match entry.map(|entry| entry.node) {
        Some(files_contract::Node::File { file, .. }) => Some(file),
        _ => None,
    };
    if stands != over {
        return Ok(Written::Overtaken);
    }
    let message = say!(canvas_path, path);
    let ended = commit(&host, base, message, vec![put(path, content)]).await;
    Ok(ended)
}

export_view!(Canvas);

#[cfg(test)]
mod tests;

view::sentences!();
