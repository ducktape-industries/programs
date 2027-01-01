//! How Crosspond reads on screen: the networks beside the one that is picked; on a phone, and where the two
//! do not fit, the list on its page and each network on one of its own. What a link is about to carry is a
//! page over its network in both, and a packet of it one over that.
mod apart;
mod connection;
mod door;
mod list;
mod request;
mod sheets;

use crosspond_contract::{Connection, NetworkId};
use setting_view::ui::{self, On};
use setting_view::{Keeps, Setting};
use view::design::{Kind, Ladder, Nav, Tone, space};
use view::prelude::*;
use view::{BackEvent, Div, Stateful};

use crate::link::OpenLink;
use crate::press::{Change, Of, Seen, asked_by};
use crate::reads::{Decides, Known, Stands};
use crate::{Links, Over, Place, asks_to_connect, crossing, switch, words};

const PAGE: &str = "crosspond-page";
const WAY: &str = "crosspond-way-page";
const PACKET: &str = "crosspond-packet-page";

pub(crate) type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What everything is drawn by, once it is read who decides here and which votes are open.
#[derive(Clone, Copy)]
struct Look<'a> {
    view: &'a Links,
    known: &'a Known,
    on: On<'a>,
}

impl<'a> Look<'a> {
    fn of(
        view: &'a Links,
        ladder: &'a Ladder,
        theme: &'a Theme,
        cx: &mut Context<Links>,
    ) -> Result<Self, Div> {
        let on = ui::on(view, ladder, theme, cx)?;
        let known = ui::read(&view.known, Links::reads_known, ladder, theme, cx)?;
        Ok(Self { view, known, on })
    }

    fn ladder(&self) -> &'a Ladder {
        self.on.ladder
    }

    fn theme(&self) -> &'a Theme {
        self.on.theme
    }

    /// What this network goes by.
    fn home(&self) -> &'a str {
        design::network_called(&self.on.setting.chain)
    }

    /// Of the roles asked for, those somebody here says yes or no to.
    fn asked_for(&self, roles: &[String]) -> Vec<String> {
        let apps = self.known.apps().map(|app| &app.role);
        let asked = apps.filter(|role| roles.contains(role));
        asked.cloned().collect()
    }

    /// What `network` and this one both have on; only what is on here until it has said what is on there.
    fn in_use(&self, network: &Connection) -> Vec<&'a str> {
        let apps = self.known.apps().filter(|app| {
            let theirs = network.theirs.as_ref();
            let is_on_there = theirs.is_none_or(|theirs| theirs.lets(&app.role));
            network.ours.lets(&app.role) & (is_on_there | app.one_sided)
        });
        apps.map(|app| app.role.as_str()).collect()
    }

    /// Why the reader changes nothing here, or what comes of a press where it starts a vote.
    fn comes_of_it(&self) -> Option<String> {
        if self.on.setting.reader.account.is_none() {
            return Some(vote_view::ui::NEEDS_AN_ACCOUNT.said().to_owned());
        }
        match &self.known.decides {
            Decides::Reader => None,
            Decides::Vote => Some(ui::comes_of_it(self.on)),
            Decides::Others(names) => Some(say!(only_names_decide, names = design::listed(names))),
        }
    }

    /// The same over a page of presses of which none is made.
    fn comes_of_each(&self) -> Option<String> {
        let comes = self.comes_of_it()?;
        let is_voted = self.on.setting.reader.account.is_some() & self.is_voted();
        let waits = is_voted & !self.on.voters.pass_at_once(self.on.open.needed);
        Some(match waits {
            true => say!(each_change_is_put_up).to_owned(),
            false => comes,
        })
    }

    fn is_voted(&self) -> bool {
        self.known.decides == Decides::Vote
    }

    /// Where a request of Crosspond's own is approved. An answer pressed here would put the same to a
    /// second vote.
    fn request(&self, approval: Option<u64>) -> Option<String> {
        let number = approval.filter(|_| self.is_voted())?.to_string();
        let approvals = self.known.approvals.as_ref()?;
        ducklink::mint(&self.on.setting.chain, approvals, &[&number])
    }
}

/// What a network goes by here.
pub(crate) fn named(network: &Connection) -> String {
    let named = network.called.as_ref().unwrap_or(&network.name);
    match named.is_empty() {
        true => words::short(&network.network),
        false => named.clone(),
    }
}

fn of(network: &Connection) -> Of {
    Of {
        network: network.network,
        name: named(network),
    }
}

/// A press, after which the keys stand where the page it led to begins, or on what had led to the one it
/// left.
pub(crate) fn clicked(
    cx: &mut Context<Links>,
    does: impl Fn(&mut Links, &mut Context<Links>) + 'static,
) -> Click {
    Box::new(
        cx.listener(move |view: &mut Links, _: &ClickEvent, window, cx| {
            let stood = view.stood();
            does(view, cx);
            view.keys_follow(stood, window, cx);
        }),
    )
}

impl Links {
    fn stood(&self) -> (Place, Option<u64>) {
        let packet = self.open.as_ref().and_then(|open| {
            let open = open.get();
            let packet = open.packet.as_ref()?;
            Some(packet.get().packet.seq)
        });
        (self.place, packet)
    }

    fn keys_follow(
        &self,
        (place, packet): (Place, Option<u64>),
        window: &mut Window,
        cx: &Context<Self>,
    ) {
        let (now, open) = self.stood();
        let has_moved = (now, open) != (place, packet);
        if window.touch() | !has_moved {
            return;
        }
        let is_beside = !design::one_page(design::widths::SIDE, cx);
        let stop: ElementId = match (packet, open) {
            (_, Some(_)) => format!("{PACKET}-back").into(),
            (Some(seq), None) if now == place => crossing::packet_key(seq),
            _ if now.depth() < place.depth() => list::row_id(place),
            _ if matches!(now, Place::Way(_)) => format!("{WAY}-back").into(),
            _ if is_beside => return,
            _ => format!("{PAGE}-back").into(),
        };
        window.focus(stop);
    }
}

/// The button that does `change`.
fn verb(
    look: Look,
    label: impl Into<SharedString>,
    change: Change,
    cx: &mut Context<Links>,
) -> design::Button<Click> {
    let id = change.id();
    let setting = look.on.setting;
    let may = look.view.may(&change) & !setting.is_busy();
    let is_busy = setting.is_busy_with(&id);
    let press = clicked(cx, move |view, cx| view.does(change.clone(), cx));
    design::button(id, label, look.ladder(), look.theme(), press)
        .kind(Kind::Outline)
        .enabled(may)
        .busy(is_busy)
}

/// The button that lays `over` over the page, for whoever could have it done.
fn opens(
    look: Look,
    (id, label): (&'static str, &'static str),
    over: Over,
    may: bool,
    cx: &mut Context<Links>,
) -> design::Button<Click> {
    let press = clicked(cx, move |view, cx| view.opens(over, cx));
    design::button(id, label, look.ladder(), look.theme(), press)
        .kind(Kind::Outline)
        .enabled(may)
}

/// The button that opens a request in Approvals.
fn opens_approvals(look: Look, id: impl Into<ElementId>, link: String) -> design::Button<Click> {
    let label = say!(open_approvals);
    design::open_button(id, label, link, look.ladder(), look.theme())
}

fn verbs(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .children(buttons)
}

/// Words under a title that are read whole, on as many lines as they take.
fn about_it(words: impl Into<SharedString>, look: Look) -> Div {
    div()
        .text_type(look.ladder().secondary)
        .text_color(look.theme().muted)
        .child(words.into())
}

fn quiet(words: impl Into<SharedString>, look: Look) -> Div {
    div()
        .text_type(look.ladder().secondary)
        .text_color(look.theme().muted)
        .child(words.into())
}

fn heading(id: &'static str, words: impl Into<SharedString>, look: Look) -> Stateful<Div> {
    ui::heading(id, words, look.on)
}

fn section(look: Look) -> Div {
    design::section(look.theme())
}

/// Why the last press came to nothing, where no sheet says it.
fn problems(look: Look) -> Vec<Stateful<Div>> {
    let is_the_sheets = look.view.over.is_some();
    let problems = (!is_the_sheets).then(|| said(look.on.setting, look));
    problems.unwrap_or_default()
}

fn said(setting: &Setting, look: Look) -> Vec<Stateful<Div>> {
    ui::problems(setting, look.ladder(), look.theme())
}

/// The votes that are open about the network `seen`, or about who can connect at all, by what they do.
fn votes(look: Look, seen: Option<Seen>) -> Vec<AnyElement> {
    let apps = look.known.every_app();
    let votes = look.on.open.votes.iter().filter_map(|vote| {
        let does = asked_by(vote, seen);
        let does: Vec<String> = does.iter().map(|change| change.says(apps)).collect();
        let is_about_it = !does.is_empty();
        is_about_it.then(|| section(look).child(ui::vote(look.on, does.join(". "), vote)))
    });
    votes.map(IntoElement::into_any_element).collect()
}

/// The votes that are open about a network, which parting with is called `parts`.
fn votes_of(look: Look, network: &Connection, parts: fn(Of) -> Change) -> Vec<AnyElement> {
    let asks = network.asks.as_ref();
    let asks = asks.map(|asked| (asked.asked, look.asked_for(&asked.roles)));
    let sharing = look
        .view
        .uses
        .ready()
        .and_then(|uses| uses.sharing.as_ref());
    let seen = Seen {
        of: &of(network),
        link: network.link,
        asks: asks
            .as_ref()
            .map(|(asked, roles)| (*asked, roles.as_slice())),
        wish: sharing.and_then(|sharing| sharing.wish.as_ref()),
        parts,
    };
    votes(look, Some(seen))
}

/// A network's whole id, on lines two people can read to each other, with its press to copy.
fn whole_id(look: Look, id: &'static str, network: NetworkId, cx: &mut Context<Links>) -> Div {
    let (ladder, theme) = (look.ladder(), look.theme());
    let hex = abi::hex(&network);
    let on_a_line = if ladder.touch | ladder.narrow { 8 } else { 16 };
    let lines = network.chunks(on_a_line);
    let lines = lines.map(|line| design::mono(words::in_fours(line)));
    let block = div()
        .id(format!("{id}-block"))
        .flex()
        .flex_col()
        .gap(space::XXS)
        .children(lines);
    let lines = design::read_as(block, design::spelled(&hex));
    let copy = clicked(cx, move |_, cx| {
        design::copies(hex.clone(), id, |view| &mut view.answers, cx);
    });
    let answer = look.view.answers.of(id, cx);
    let glyph = design::done_icon("copy", say!(copied), answer, ladder.icon, theme);
    let copy = design::icon_button(id, glyph, say!(copy_the_id), ladder, theme, copy);
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(space::SM)
        .px(space::LG)
        .py(space::SM)
        .bg(theme.code)
        .child(lines)
        .child(copy)
}

/// One page of the pane: a network, or who can connect.
struct Pane {
    title: String,
    has_a_mark: bool,
    stands: Option<(String, Option<Tone>)>,
    blocks: Vec<AnyElement>,
}

fn scrolls(blocks: Vec<AnyElement>) -> Stateful<Div> {
    div()
        .id("crosspond-pane")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(blocks)
}

impl Pane {
    /// Beside the list, under a head of its own.
    fn beside(self, look: Look) -> AnyElement {
        let (ladder, theme) = (look.ladder(), look.theme());
        let title = design::heading("crosspond-title", self.title.clone(), 2, theme);
        let title = title.text_type(ladder.title);
        let stands = self.stands.map(|(stands, tone)| match tone {
            Some(tone) => design::status("crosspond-stands", stands, tone, theme)
                .text_type(ladder.secondary)
                .into_any_element(),
            None => quiet(stands, look).into_any_element(),
        });
        let mark = self.has_a_mark.then(|| {
            let network = design::Network {
                name: &self.title,
                logo: None,
            };
            design::network_tile(network, design::size::AVATAR_LG, theme)
        });
        let words = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(space::HAIR)
            .child(title)
            .children(stands);
        let head = div()
            .flex()
            .items_center()
            .gap(space::MD)
            .children(mark)
            .child(words);
        let head = section(look).child(head).into_any_element();
        let blocks = [head].into_iter().chain(self.blocks).collect();
        scrolls(blocks).into_any_element()
    }

    fn on_its_page(self, look: Look, cx: &mut Context<Links>) -> AnyElement {
        let nav = nav(look, cx);
        design::page(PAGE, self.title, nav, look.ladder(), look.theme())
            .when_some(self.stands, |page, (stands, _)| page.caption(stands))
            .child(scrolls(self.blocks))
            .into_any_element()
    }
}

/// Back of a page over the list, and beside it the way to the page under it where Back leads past that.
fn nav(look: Look, cx: &mut Context<Links>) -> Nav {
    let view = look.view;
    let depth = view.place.depth();
    let back = clicked(cx, Links::back);
    if !view.visits.landed_on(depth) {
        return Nav::back(depth, back);
    }
    let under = clicked(cx, Links::steps_under);
    let name = way_name(view).filter(|_| matches!(view.place, Place::Way(_)));
    let name = name.unwrap_or_else(|| say!(crosspond).to_owned());
    Nav::landed(depth, back, name, under)
}

/// The network whose link is open.
fn way_name(view: &Links) -> Option<String> {
    let open = view.open.as_ref()?.get();
    let link = open.row.ready()?.as_ref()?;
    Some(link.name.clone())
}

fn way(look: Look, cx: &mut Context<Links>) -> AnyElement {
    let (view, ladder, theme) = (look.view, look.ladder(), look.theme());
    let Some(open) = &view.open else {
        return div().into_any_element();
    };
    let open = open.get();
    if let Some(packet) = &open.packet {
        let (title, packet) = crossing::packet(&packet.get(), ladder, theme);
        let closes = clicked(cx, |view, cx| view.in_open(cx, OpenLink::close_packet));
        let nav = Nav::back(view.place.depth() + 1, closes);
        return design::page(PACKET, title, nav, ladder, theme)
            .child(packet)
            .into_any_element();
    }
    let name = way_name(view);
    let title = match &name {
        Some(name) => say!(on_its_way_to, name),
        None => say!(on_its_way).to_owned(),
    };
    let nav = nav(look, cx);
    design::page(WAY, title, nav, ladder, theme)
        .child(crossing::page(view, &open, name, ladder, theme, cx))
        .into_any_element()
}

fn network(look: Look, cx: &mut Context<Links>) -> Pane {
    let view = look.view;
    let known = view.place != Place::List;
    if !known & view.first.is_none() {
        return list::nobody(look);
    }
    match (view.stands.ready(), view.stands.failed()) {
        (Some(Stands::Between(between)), _) => match between.link {
            None if asks_to_connect(between) => request::pane(look, between, cx),
            None => apart::pane(look, between, cx),
            Some(link) => connection::pane(look, between, link, cx),
        },
        (Some(Stands::KeptOut(name)), _) => apart::kept_out(look, name, cx),
        (Some(Stands::Nothing), _) => apart::nothing(look, cx),
        (None, Some(refusal)) => {
            let again = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
                view.reads_shown(cx);
            });
            let why = design::sentence(refusal);
            let refused =
                design::refused("crosspond-stands", why, look.ladder(), look.theme(), again);
            unnamed(refused.into_any_element())
        }
        (None, None) => {
            let reading = design::coming(
                "crosspond-stands-reading",
                say!(reading_networks),
                look.ladder(),
                look.theme(),
            );
            let rows = reading.rows(design::Lead::Icon, design::placeholder::ROWS);
            unnamed(rows.build().into_any_element())
        }
    }
}

fn unnamed(block: AnyElement) -> Pane {
    Pane {
        title: say!(crosspond).to_owned(),
        has_a_mark: false,
        stands: None,
        blocks: vec![block],
    }
}

fn beside(look: Look, pane: AnyElement, cx: &mut Context<Links>) -> AnyElement {
    let side = div()
        .w(design::widths::SIDE)
        .flex_none()
        .min_h_0()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(look.theme().border)
        .child(list::page(look, true, cx));
    let pane = div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .child(pane);
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(side)
        .child(pane)
        .into_any_element()
}

fn shown(look: Look, is_one_page: bool, cx: &mut Context<Links>) -> AnyElement {
    let place = look.view.place;
    let is_beside = !is_one_page;
    let pane = match place {
        Place::Way(_) => {
            let way = way(look, cx);
            return if is_beside {
                beside(look, way, cx)
            } else {
                way
            };
        }
        Place::List if is_one_page => return list::page(look, false, cx),
        Place::Door => door::pane(look, cx),
        Place::List | Place::Network(_) => network(look, cx),
    };
    match is_beside {
        true => {
            let pane = pane.beside(look);
            beside(look, pane, cx)
        }
        false => pane.on_its_page(look, cx),
    }
}

pub(crate) fn render(view: &Links, window: &mut Window, cx: &mut Context<Links>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = window.ladder();
    if view.switch.is_some() {
        return switch::render(view, &ladder, &theme, cx);
    }
    let is_one_page = design::one_page(design::widths::SIDE, cx);
    let told = (view.open.as_ref()).map(|open| open.get().results.told(cx));
    let root = div()
        .id("crosspond")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground);
    let root = match Look::of(view, &ladder, &theme, cx) {
        Ok(look) => {
            let sheet = sheets::over(look, cx);
            root.child(shown(look, is_one_page, cx)).children(sheet)
        }
        Err(waits) => {
            let page = design::page(PAGE, say!(crosspond), Nav::Child, &ladder, &theme);
            let over = view.over_content(&ladder, &theme, cx);
            root.child(
                page.over_content(over)
                    .child(design::section(&theme).child(waits)),
            )
        }
    };
    let back = cx.listener(|view: &mut Links, _: &BackEvent, _, cx| view.back(cx));
    root.when(view.pops(is_one_page), |root| root.on_back(back))
        .child(view.setting.results.told(cx))
        .children(told.map(|told| div().id("crosspond-way-told").child(told)))
        .into_any_element()
}
