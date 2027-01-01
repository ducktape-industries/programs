//! The pictures in files to choose one from, the newest first or those a name finds, and the way to the
//! ones on the person's computer. Only those asked for so far are read, a few lanes at a time.
use std::cmp::Reverse;
use std::collections::VecDeque;

use ::store::found;
use borsh_json::Interface;
use futures::future::try_join_all;
use grida_editor::paint_session::gradient::mode::PaintTarget;
use serde_json::Value;
use view::schema::{self, Unread};
use view::{Anchor, ListAlignment, ListScrollEvent, ListState};

use super::pictures::Source;
use super::*;
use crate::editor::photos::Place;

const FIND: &str = "canvas/picture-find";
const PICTURES: &str = "canvas/pictures";

const ACROSS: usize = 3;
const PICTURE: f32 = 112.;
const TALL: f32 = 84.;
/// What a card keeps round its picture, for the line that says where the keys are.
const RIM: view::Rems = design::space::XXS;
/// The lanes that are in sight at once.
const SEEN: [f32; 2] = [352., 340.];

/// What the names of pictures end in. A list of files keeps large letters from small, and cameras write
/// large ones; a search by name takes either for the other.
const ENDINGS: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];
const LARGE: [&str; 3] = ["PNG", "JPG", "JPEG"];

/// How many pictures are read at a time, more than are in sight.
const READ: usize = 24;

#[derive(Clone)]
struct Listed {
    path: String,
    /// None where whoever listed it names the path alone.
    file: Option<BlobId>,
    changed: Option<u64>,
}

/// A picture that can be chosen, with the blobs it is drawn from.
struct Offered {
    path: String,
    file: BlobId,
    blobs: Vec<String>,
}

/// The program in the role of files as it is asked what a name finds, in its own interface, since the
/// role knows no such question.
struct Finds {
    program: String,
    interface: Rc<Interface>,
}

/// Who finds a file by its name on this network.
#[derive(Clone)]
enum Finding {
    Unread,
    By(Rc<Finds>),
    Nobody,
}

/// How files are asked for, and where that goes on.
#[derive(Clone)]
enum Asked {
    Newest { after: Option<Vec<u8>> },
    Named { typed: String, after: Option<Value> },
}

/// The files whose names end alike, as far as they are read: the newest made first, or those a name
/// finds in the order they are found.
#[derive(Clone)]
struct Ending {
    ending: &'static str,
    asked: Asked,
    read: VecDeque<Listed>,
    is_over: bool,
}

/// All that is not offered yet, by what its names end in.
type Rest = Vec<Ending>;

fn all_of(typed: &str) -> Rest {
    let is_named = !typed.is_empty();
    let large = LARGE.into_iter().filter(|_| !is_named);
    let endings = ENDINGS.into_iter().chain(large).map(|ending| Ending {
        ending,
        asked: match is_named {
            true => Asked::Named {
                typed: typed.to_owned(),
                after: None,
            },
            false => Asked::Newest { after: None },
        },
        read: VecDeque::new(),
        is_over: false,
    });
    endings.collect()
}

impl Ending {
    fn is_unread(&self) -> bool {
        self.read.is_empty() & !self.is_over
    }

    async fn reads(&mut self, host: &Host, finding: &Finding) -> Result<(), Error> {
        while self.is_unread() {
            let (listed, goes_on) = match (&mut self.asked, finding) {
                (Asked::Newest { after }, _) => {
                    let listed = newest(host, self.ending, after).await?;
                    (listed, after.is_some())
                }
                (Asked::Named { typed, after }, Finding::By(finds)) => {
                    let listed = finds.found(host, typed, self.ending, after).await?;
                    (listed, after.is_some())
                }
                (Asked::Named { .. }, Finding::Unread | Finding::Nobody) => (Vec::new(), false),
            };
            self.read.extend(listed);
            self.is_over = !goes_on;
        }
        Ok(())
    }
}

/// The next page of the files whose names end in `ending`, `after` where the page after it begins.
async fn newest(
    host: &Host,
    ending: &str,
    after: &mut Option<Vec<u8>>,
) -> Result<Vec<Listed>, Error> {
    let page = files_trait::ask::List {
        which: Which::WithExtension(ending.to_owned()),
        at: None,
        page: PageRequest::resume(after.take(), READ as u64),
    };
    let page = host.query(page).await?;
    *after = page.next;
    let files = page.items.into_iter().filter_map(|entry| match entry.node {
        Node::File { file, .. } => Some((entry.path, file)),
        _ => None,
    });
    let files: Vec<(String, BlobId)> = files.collect();
    let changed = crate::shelf::changed(host, &files).await?;
    let listed = files.into_iter().zip(changed);
    let listed = listed.map(|((path, file), changed)| Listed {
        path,
        file: Some(file),
        changed,
    });
    Ok(listed.collect())
}

impl Finding {
    async fn read(host: &Host) -> Result<Finding, Error> {
        let Some(program) = host.seated(files_trait::NAME).await? else {
            return Ok(Finding::Nobody);
        };
        let interface = match schema::read_for(host, &program, found::QUERY).await {
            Ok(interface) => interface,
            Err(Unread::Refused(refusal)) => return Err(refusal),
            Err(_) => return Ok(Finding::Nobody),
        };
        let is_asked = interface.encode_query(&found::query("", None, 1)).is_ok();
        Ok(match is_asked {
            true => Finding::By(Rc::new(Finds { program, interface })),
            false => Finding::Nobody,
        })
    }
}

impl Finds {
    /// The next page of the files that have `typed` and `ending` in their names, `after` where the page
    /// after it begins.
    async fn found(
        &self,
        host: &Host,
        typed: &str,
        ending: &str,
        after: &mut Option<Value>,
    ) -> Result<Vec<Listed>, Error> {
        let ending = format!(".{ending}");
        let text = format!("{typed} {ending}");
        let query = found::query(&text, after.take().as_ref(), READ as u64);
        let reply = schema::ask(host, &self.program, &self.interface, &query).await?;
        let page = found::page(&reply).unwrap_or_default();
        *after = page.next;
        let paths = page
            .links
            .iter()
            .filter_map(|link| self.path(&link.address));
        let pictures = paths.filter(|path| path.to_lowercase().ends_with(&ending));
        let listed = pictures.map(|path| Listed {
            path,
            file: None,
            changed: None,
        });
        Ok(listed.collect())
    }

    /// The path a link of this program leads to.
    fn path(&self, address: &str) -> Option<String> {
        let (program, steps) = ducklink::parts(address)?;
        (program == self.program).then(|| format!("/{}", steps.join("/")))
    }
}

/// The next of `rest`: of the first of each ending the one changed last, so each has to have its first
/// one read.
async fn next_of(host: &Host, finding: &Finding, rest: &mut Rest) -> Result<Vec<Listed>, Error> {
    let mut found = Vec::new();
    while found.len() < READ {
        let unread = rest.iter_mut().filter(|ending| ending.is_unread());
        try_join_all(unread.map(|ending| ending.reads(host, finding))).await?;
        rest.retain(|ending| !ending.read.is_empty());
        let next = rest
            .iter_mut()
            .min_by_key(|ending| Reverse(ending.read.front().map(|listed| listed.changed)));
        let Some(listed) = next.and_then(|ending| ending.read.pop_front()) else {
            break;
        };
        found.push(listed);
    }
    Ok(found)
}

async fn file_at(host: &Host, path: &str) -> Result<Option<BlobId>, Error> {
    let asked = files_trait::ask::Stands {
        path: path.to_owned(),
    };
    let stood = host.query(asked).await?;
    Ok(stood.entry.and_then(|entry| match entry.node {
        Node::File { file, .. } => Some(file),
        _ => None,
    }))
}

/// `listed` as it can be shown: none where it is gone by now, or sealed, which only the devices of its
/// people open.
async fn offered(host: &Host, listed: Listed) -> Result<Option<Offered>, Error> {
    let Listed { path, file, .. } = listed;
    let file = match file {
        Some(file) => Some(file),
        None => file_at(host, &path).await?,
    };
    let Some(file) = file else {
        return Ok(None);
    };
    let held = host.query(files_trait::ask::Held { file }).await?;
    Ok(held.filter(|held| !held.sealed).map(|held| {
        let blobs = held.pieces.iter();
        let blobs = blobs.map(|piece| view::pictures::blob_get_id(&piece.blob));
        Offered {
            path,
            file,
            blobs: blobs.collect(),
        }
    }))
}

/// Reads on till there are enough to fill what is seen, or no more.
async fn reads_on(
    host: Host,
    mut finding: Finding,
    mut rest: Rest,
) -> Result<(Vec<Offered>, Rest), Error> {
    let is_named = |ending: &Ending| matches!(ending.asked, Asked::Named { .. });
    let is_by_name = rest.iter().any(is_named);
    if is_by_name & matches!(finding, Finding::Unread) {
        finding = Finding::read(&host).await?;
    }
    let mut found = Vec::new();
    while (found.len() < READ / 2) & !rest.is_empty() {
        let listed = next_of(&host, &finding, &mut rest).await?;
        let listed = listed.into_iter().map(|listed| offered(&host, listed));
        found.extend(try_join_all(listed).await?.into_iter().flatten());
    }
    Ok((found, rest))
}

/// A picture being chosen, for `place`.
pub struct Chooser {
    place: Place,
    /// Where it was asked for, none for over the tools.
    at: Option<view::Point<Pixels>>,
    typed: TextField,
    finding: Finding,
    /// Reads `finding` as this opens.
    learns: Option<Task<()>>,
    offered: Vec<Offered>,
    rest: Rest,
    /// Whether what is read next takes the place of what is offered.
    is_anew: bool,
    reading: Option<Task<()>>,
    refused: Option<Error>,
    /// The one the arrows are on.
    lit: Option<usize>,
    drawn: ListState,
}

struct Look {
    ladder: design::Ladder,
    theme: Theme,
    items: design::Items,
}

fn lanes(pictures: usize) -> usize {
    pictures.div_ceil(ACROSS)
}

impl Chooser {
    fn of(place: Place, at: Option<view::Point<Pixels>>) -> Chooser {
        Chooser {
            place,
            at,
            typed: TextField::default(),
            finding: Finding::Unread,
            learns: None,
            offered: Vec::new(),
            rest: all_of(""),
            is_anew: true,
            reading: None,
            refused: None,
            lit: None,
            drawn: ListState::new(0, ListAlignment::Top, px(TALL)),
        }
    }

    fn typed(&self) -> String {
        self.typed.text().trim().to_owned()
    }

    fn takes(&mut self, read: Result<(Vec<Offered>, Rest), Error>) {
        self.reading = None;
        let (offered, rest) = match read {
            Ok(read) => read,
            Err(refusal) => {
                self.refused = Some(refusal);
                return;
            }
        };
        self.rest = rest;
        if std::mem::take(&mut self.is_anew) {
            self.lit = None;
            self.offered = offered;
            self.drawn.reset(lanes(self.offered.len()));
            return;
        }
        let was = self.offered.len();
        self.offered.extend(offered);
        // The last lane may have had room for more.
        let whole = was / ACROSS;
        let to = lanes(self.offered.len()) - whole;
        self.drawn.splice(whole..lanes(was), to);
    }

    pub fn drawn(
        &self,
        over_tools: view::Point<Pixels>,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Canvas>,
    ) -> AnyElement {
        let changed = cx.listener(|view: &mut Canvas, _: &view::wire::TextChange, _, cx| {
            if let Some(chooser) = view.chooser() {
                chooser.rest = all_of(&chooser.typed());
                chooser.is_anew = true;
            }
            view.reads_pictures(cx);
        });
        let submit = cx.listener(|view: &mut Canvas, _: &(), window, cx| {
            let chooser = view.chooser();
            if let Some(chooser) = chooser.filter(|chooser| !chooser.offered.is_empty()) {
                chooser.lit = chooser.lit.or(Some(0));
                window.focus(PICTURES);
                cx.notify();
            }
        });
        let named = say!(find_a_picture);
        let find = view::Input::new(FIND, &self.typed, named)
            .placeholder(named)
            .on_change(changed)
            .on_submit(submit);
        let find = design::field(find, ladder, theme).lead("search");
        let is_found_by_name = !matches!(self.finding, Finding::Nobody);
        let find = is_found_by_name.then_some(find);
        let computer = cx.listener(|view: &mut Canvas, _: &ClickEvent, window, cx| {
            if let Some(place) = view.chooser().map(|chooser| chooser.place.clone()) {
                view.shuts_the_popup(window, cx);
                view.picks_on_the_computer(place, cx);
            }
        });
        let computer = design::button(
            "canvas/picture-from-computer",
            say!(from_this_computer),
            ladder,
            theme,
            computer,
        );
        let [wide, high] = SEEN.map(px);
        let shown = div().w(wide).h(high).flex().flex_col();
        let chooser = div()
            .id(MENU)
            .role(Role::Dialog)
            .aria_label(say!(choose_a_picture))
            .focusable()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .p(design::space::SM)
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .shadow_lg()
            .occlude()
            .children(find)
            .child(shown.child(self.pictures(ladder, theme, cx)))
            .child(div().flex().child(computer));
        let (anchor, at) = match self.at {
            Some(at) => (Anchor::TopLeft, at),
            None => (Anchor::BottomCenter, over_tools),
        };
        view::anchored()
            .anchor(anchor)
            .position(at)
            .snap_to_window_with_margin(view::Edges::all(design::space::SM))
            .child(chooser)
            .into_any_element()
    }

    fn pictures(
        &self,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Canvas>,
    ) -> AnyElement {
        if let Some(refusal) = &self.refused {
            let again = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
                view.reads_pictures(cx);
            });
            let why = design::sentence(refusal);
            return design::refused(PICTURES, why, ladder, theme, again).into_any_element();
        }
        if self.offered.is_empty() {
            if self.reading.is_some() {
                let picture = |_| {
                    let picture = design::placeholder::bar(theme.surface_raised);
                    picture.w(px(PICTURE)).h(px(TALL))
                };
                let lane = |_| {
                    let lane = div().flex().gap(design::space::SM);
                    lane.children((0..ACROSS).map(picture))
                };
                let to_come = div().flex().flex_col().gap(design::space::XL);
                let to_come = to_come.children((0..ACROSS).map(lane));
                let reading = say!(reading_pictures_in_files);
                return design::placeholder::region("canvas/pictures-reading", reading, to_come)
                    .into_any_element();
            }
            let typed = self.typed();
            let said = match typed.is_empty() {
                true => say!(no_pictures_yet).to_owned(),
                false => say!(no_results_for_text, text = typed),
            };
            return design::quiet(said, theme).into_any_element();
        }
        let moved = cx.processor(|view: &mut Canvas, lit: usize, _, cx| {
            if let Some(chooser) = view.chooser() {
                chooser.lit = Some(lit);
                chooser.drawn.scroll_to_reveal_item(lit / ACROSS);
                cx.notify();
            }
        });
        let chosen = cx.listener(|view: &mut Canvas, press: &design::Press, window, cx| {
            view.takes_offered(press.index, window, cx);
        });
        let pictures = design::composite(PICTURES, Role::ListBox, say!(pictures))
            .grid(ACROSS)
            .active(self.lit.unwrap_or_default(), self.offered.len())
            .on_move(moved)
            .on_press(chosen);
        let look = Look {
            ladder: *ladder,
            theme: *theme,
            items: pictures.items().goes_on(!self.rest.is_empty()),
        };
        let lane = cx.processor(move |view: &mut Canvas, at: usize, _, _| {
            let lane = view.chooser().map(|chooser| chooser.lane(at, &look));
            lane.unwrap_or_else(|| div().into_any_element())
        });
        let lane = move |at: usize, window: &mut Window, app: &mut App| lane(at, window, app);
        let lanes = view::list("canvas/picture-lanes", self.drawn.clone(), lane);
        // As much further out as a card keeps round its picture.
        let pictures = pictures.build().m(-RIM);
        let pictures = pictures.flex_1().min_h_0().flex().flex_col();
        pictures.child(lanes.flex_1().min_h_0()).into_any_element()
    }

    fn lane(&self, at: usize, look: &Look) -> AnyElement {
        let first = at * ACROSS;
        let pictures = self.offered.iter().enumerate();
        let pictures = pictures.skip(first).take(ACROSS).map(|(place, picture)| {
            let card = picture.card(self.lit == Some(place), look);
            look.items.item(place, card, Role::ListBoxOption)
        });
        div()
            .id(("canvas/picture-lane", at))
            .flex()
            .children(pictures)
            .into_any_element()
    }
}

impl Offered {
    fn card(&self, is_lit: bool, look: &Look) -> Stateful<Div> {
        let Look { ladder, theme, .. } = look;
        let name = file_of(&self.path);
        let edge = match is_lit {
            true => theme.foreground,
            false => theme.border,
        };
        let hovered = theme.border_strong;
        let picture = div()
            .w_full()
            .h(px(TALL))
            .overflow_hidden()
            .bg(theme.surface)
            .border_1()
            .border_color(edge)
            .when(!is_lit, |picture| {
                picture.group_hover(PICTURES, move |style| style.border_color(hovered))
            })
            .child(view::blob_img(self.blobs.clone()).size_full());
        let said = div()
            .pt(design::space::XXS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .truncate()
            .child(name.clone());
        div()
            .id(ElementId::Name(
                format!("canvas/picture:{}", self.path).into(),
            ))
            .group(PICTURES)
            .aria_label(name)
            .aria_selected(false)
            .w(view::relative(1. / ACROSS as f32))
            .min_w_0()
            .p(RIM)
            .flex()
            .flex_col()
            .child(picture)
            .child(said)
    }
}

impl Canvas {
    fn chooser(&mut self) -> Option<&mut Chooser> {
        match &mut self.desk.as_mut()?.popup {
            Some(Popup::Picture(chooser)) => Some(chooser),
            _ => None,
        }
    }

    /// Opens the pictures to choose one from that goes to `place`: where it was asked for, or over
    /// the tools.
    pub fn chooses_a_picture(
        &mut self,
        place: Place,
        at: Option<view::Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut chooser = Chooser::of(place, at);
        let scrolled = cx.listener(|view: &mut Canvas, event: &ListScrollEvent, _, cx| {
            if event.visible_range.end + 1 >= event.count {
                view.reads_more_pictures(cx);
            }
        });
        chooser.drawn.set_scroll_handler(scrolled);
        let host = cx.host();
        let finding = async move { Finding::read(&host).await };
        chooser.learns = Some(cx.land(finding, |view: &mut Canvas, read, cx| {
            if let (Some(chooser), Ok(finding)) = (view.chooser(), read) {
                chooser.finding = finding;
                cx.notify();
            }
        }));
        self.opens_popup(Popup::Picture(Box::new(chooser)), 0, window, cx);
        window.focus(FIND);
        self.reads_pictures(cx);
    }

    /// Opens them for one that takes the place of a picture the chosen nodes show.
    pub fn replaces_a_picture(
        &mut self,
        target: PaintTarget,
        index: usize,
        at: view::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(desk) = &self.desk else {
            return;
        };
        let place = Place::Instead {
            nodes: desk.editing.editor.selection().to_vec(),
            target,
            index,
        };
        self.chooses_a_picture(place, Some(at), window, cx);
    }

    /// Reads on from what is offered, or anew where something else was asked for.
    fn reads_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(chooser) = self.chooser() else {
            return;
        };
        chooser.refused = None;
        let reading = reads_on(cx.host(), chooser.finding.clone(), chooser.rest.clone());
        chooser.reading = Some(cx.land(reading, |view: &mut Canvas, read, cx| {
            if let Some(chooser) = view.chooser() {
                chooser.takes(read);
                cx.notify();
            }
        }));
        cx.notify();
    }

    fn reads_more_pictures(&mut self, cx: &mut Context<Self>) {
        let is_waiting = |chooser: &mut Chooser| {
            chooser.reading.is_none() & chooser.refused.is_none() & !chooser.rest.is_empty()
        };
        if self.chooser().is_some_and(is_waiting) {
            self.reads_pictures(cx);
        }
    }

    fn takes_offered(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chooser) = self.chooser() else {
            return;
        };
        let Some(offered) = chooser.offered.get(at) else {
            return;
        };
        let place = chooser.place.clone();
        let source = Source::Files {
            path: offered.path.clone(),
            file: offered.file,
        };
        self.shuts_the_popup(window, cx);
        self.gives(vec![source], place, cx);
    }
}
