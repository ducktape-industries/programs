//! How Outside agents reads, alike on a desktop and a phone: a row a product with what it needs opened
//! right under it, the ones that cannot connect from here with why, then what is connected now.
use abi::open::Open;
use connect_contract::Connection;
use ducklink::ChainId;
use view::design::{Kind, Ladder, Nav, fonts, placeholder, space};
use view::prelude::*;
use view::{Div, FontWeight, Hsla, Stateful};

use crate::ways::{self, Here, Leads, Part, Product, Typed, Way, Why};
use crate::words::Words;
use crate::{Act, Opened, Outside};

const LINE: view::Rems = design::rem(160.);

struct Page<'a> {
    view: &'a Outside,
    words: &'static Words,
    touch: bool,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

fn row_id(product: Product) -> &'static str {
    match product {
        Product::Claude => "connect-claude",
        Product::ChatGpt => "connect-chatgpt",
        Product::ClaudeCode => "connect-claude-code",
        Product::Codex => "connect-codex",
        Product::Other => "connect-other",
    }
}

fn account_id(does: &str, account: u64) -> ElementId {
    ElementId::Name(format!("connect-{does}-{account}").into())
}

impl Page<'_> {
    fn quiet(&self, says: impl Into<SharedString>) -> Div {
        div()
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .child(says.into())
    }

    fn wrong(&self, act: Act, says: &'static str) -> Option<Stateful<Div>> {
        let said = div()
            .id("connect-wrong")
            .text_type(self.ladder.secondary)
            .text_color(self.theme.danger)
            .child(says);
        (self.view.failed == Some(act)).then(|| design::alerted(said))
    }

    fn block(&self) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .px(space::BLOCK)
            .py(space::LG)
            .border_b_1()
            .border_color(self.theme.border)
    }

    fn act(
        &self,
        id: ElementId,
        says: &'static str,
        named: String,
        color: Hsla,
        press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let act = div()
            .id(id)
            .flex_none()
            .min_h(self.ladder.hit)
            .min_w(self.ladder.hit)
            .flex()
            .items_center()
            .justify_end()
            .text_type(self.ladder.secondary)
            .font_weight(FontWeight::MEDIUM)
            .text_color(color)
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(named)
            .aria_busy(self.view.sending.is_some())
            .focusable()
            .on_click(press)
            .child(says);
        design::pressed(act, self.ladder)
    }

    fn products(&self, cx: &mut Context<Outside>) -> Div {
        let page = div().flex().flex_col();
        match self.view.here() {
            Here::Ways(ways) => page.children(self.offered(&ways, None, cx)),
            Here::Unled(why) => page.children(self.offered(&[], Some(why), cx)),
            Here::Nowhere(why) => page.child(self.nowhere(why, cx)),
            Here::Reading => page.child(self.reading()),
            Here::Unread => page.child(self.unread("connect-again", Outside::read_here_again, cx)),
        }
    }

    fn nowhere(&self, why: Why, cx: &mut Context<Outside>) -> Div {
        let said = self.block().child(self.quiet(self.words.nowhere(&why)));
        let Why::Votes(lacks, waits) = why else {
            return said;
        };
        let done = self.words.allowed;
        let vote = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| {
            view.vote(lacks.clone(), waits.clone(), done, cx);
        });
        said.child(self.allow(vote))
            .children(self.wrong(Act::Allow, self.words.not_allowed))
    }

    fn allow(&self, press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Div {
        let button = design::button(
            "connect-allow",
            self.words.allow,
            self.ladder,
            self.theme,
            press,
        );
        let busy = self.view.sending.is_some();
        div().flex().child(button.kind(Kind::Primary).busy(busy))
    }

    fn offered(&self, ways: &[Way], why: Option<Why>, cx: &mut Context<Outside>) -> Vec<Div> {
        let stands = self.view.part.ready().is_some_and(Part::stands);
        let offer = ways::offer(ways, stands, self.touch);
        let mut rows = Vec::new();
        for (product, way) in offer.able {
            rows.push(self.product(product, cx, |cx| self.needs(product, way, cx)));
        }
        for product in offer.asks {
            rows.push(self.product(product, cx, |cx| self.asks(product, offer.leads, cx)));
        }
        let terminal = match self.touch {
            true => Some(self.words.phone.to_owned()),
            false => why.map(|why| self.words.nowhere(&why)),
        };
        rows.extend(terminal.map(|says| self.barred(&ways::TERMINAL, says)));
        rows
    }

    fn product(
        &self,
        product: Product,
        cx: &mut Context<Outside>,
        under: impl FnOnce(&mut Context<Outside>) -> Div,
    ) -> Div {
        let open = self.view.is_open(product);
        let name = self.words.product(product);
        let press = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| {
            view.press(product, cx);
        });
        let title =
            design::row_title(name, self.ladder, self.theme).font_weight(FontWeight::MEDIUM);
        let row = design::row(row_id(product), self.ladder, self.theme)
            .role(Role::Button)
            .aria_label(name)
            .aria_expanded(open)
            .focusable()
            .cursor_pointer()
            .on_click(press)
            .child(design::row_words(title))
            .child(design::fold_mark(open, self.ladder.icon_row).text_color(self.theme.faint))
            .when(open, |row| row.border_b_0());
        let held = open.then(|| under(cx));
        div()
            .child(design::pressed(row, self.ladder))
            .child(design::unfolded(format!("{}-held", row_id(product)), held))
    }

    fn under(&self) -> Div {
        self.block().pt(space::XXS)
    }

    fn needs(&self, product: Product, way: &Way, cx: &mut Context<Outside>) -> Div {
        match way.node.slot {
            None => self.first(way, cx),
            Some(_) => self.gives(self.under(), product, &way.address, way.while_open, cx),
        }
    }

    fn first(&self, way: &Way, cx: &mut Context<Outside>) -> Div {
        let node = way.node.clone();
        let done = self.words.allowed;
        let allow = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| {
            view.allow(node.clone(), done, cx);
        });
        let opens = (!way.node.refuses.is_empty()).then(|| self.quiet(self.words.opens));
        self.under()
            .child(self.quiet(self.words.first))
            .children(opens)
            .child(self.allow(allow))
            .children(self.wrong(Act::Allow, self.words.not_allowed))
    }

    fn asks(&self, product: Product, leads: Leads<'_>, cx: &mut Context<Outside>) -> Div {
        let here = match leads {
            Leads::First(way) => return self.first(way, cx),
            Leads::Here(way) => Some(way),
            Leads::Home => None,
        };
        let typed = ways::typed(product, &self.view.address.text());
        let input = Input::new("connect-address", &self.view.address, self.words.address)
            .placeholder("https://")
            .autocorrect(false)
            .autocapitalize(Autocapitalize::None)
            .suggestions(false)
            .virtual_keyboard(VirtualKeyboard::Url);
        let field = design::field(input, self.ladder, self.theme).mono();
        let field = match &typed {
            Typed::Unfinished => field,
            Typed::Wrong(fault) => field.problem(self.words.fault(*fault)),
            Typed::At(_) => field.caption(self.words.unchecked),
        };
        let under = self
            .under()
            .child(self.quiet(self.words.leads(here.map(|way| way.reach))))
            .child(field);
        match (typed, here) {
            (Typed::At(address), here) => {
                let while_open = here.is_some_and(|way| way.while_open);
                self.gives(under, product, &address, while_open, cx)
            }
            (_, Some(way)) => under
                .child(self.quiet(self.words.tunnel(&way.address)))
                .child(self.line(connect_contract::issuer(""), cx)),
            (_, None) => under.child(self.quiet(self.words.tunnel_home)),
        }
    }

    fn gives(
        &self,
        under: Div,
        product: Product,
        address: &str,
        while_open: bool,
        cx: &mut Context<Outside>,
    ) -> Div {
        let Ok(network) = self.view.session.chain_id.parse::<ChainId>() else {
            return under.child(self.quiet(self.words.unread));
        };
        let given = ways::given(product, &network, address);
        let step = self.words.step(product);
        let while_open = while_open.then(|| self.quiet(self.words.while_open));
        under
            .child(self.line(given, cx))
            .children(step.as_ref().map(|step| self.quiet(step.says)))
            .children(while_open)
            .children(step.map(|step| {
                design::link(
                    "connect-page-of",
                    step.page,
                    step.href,
                    self.ladder,
                    self.theme,
                )
                .text_color(self.theme.foreground)
            }))
    }

    fn line(&self, given: String, cx: &mut Context<Outside>) -> Div {
        let answer = self.view.answers.of(&given, cx);
        let copied = given.clone();
        let copy = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| {
            view.copy(copied.clone(), cx);
        });
        let copy = design::button(
            "connect-copy",
            self.words.copy,
            self.ladder,
            self.theme,
            copy,
        );
        let said = design::AnswerWords {
            done: self.words.copied.into(),
            refused: self.words.uncopied.into(),
        };
        let shown = design::room(div().id("connect-line"), LINE)
            .py(space::XS)
            .font_family(fonts::FAMILY_MONO)
            .text_type(self.ladder.secondary)
            .child(given);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::SM)
            .pl(space::MD)
            .bg(self.theme.surface_raised)
            .child(shown)
            .child(copy.result(said, answer))
    }

    fn barred(&self, products: &[Product], says: String) -> Div {
        let names: Vec<&str> = (products.iter())
            .map(|product| self.words.product(*product))
            .collect();
        let named = div()
            .text_type(self.ladder.body)
            .text_color(self.theme.muted)
            .child(names.join(", "));
        self.block()
            .gap(space::XXS)
            .child(named)
            .child(self.quiet(says))
    }

    fn reading(&self) -> Stateful<Div> {
        let rows = (0..placeholder::ROWS).map(|_| {
            self.block().child(placeholder::line(
                self.ladder.body,
                placeholder::TITLE,
                self.theme.surface_raised,
            ))
        });
        placeholder::region("connect-reading", self.words.reading, div().children(rows))
    }

    fn unread(
        &self,
        id: &'static str,
        read: fn(&mut Outside, &mut Context<Outside>),
        cx: &mut Context<Outside>,
    ) -> Div {
        let again = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| read(view, cx));
        let again = design::button(id, self.words.again, self.ladder, self.theme, again);
        let unread = self
            .quiet(self.words.unread)
            .id(ElementId::Name(format!("{id}-why").into()));
        self.block()
            .child(design::announced(unread))
            .child(div().flex().child(again.kind(Kind::Outline)))
    }

    fn connected(&self, cx: &mut Context<Outside>) -> Option<Div> {
        let rows = match (self.view.connected.ready(), self.view.connected.failed()) {
            (Some(held), _) => (held.iter())
                .map(|connection| self.connection(connection, cx))
                .collect(),
            (None, Some(_)) => {
                vec![self.unread("connect-connected-again", Outside::read_connected_again, cx)]
            }
            (None, None) => Vec::new(),
        };
        let head = design::section_head(
            "connect-connected",
            self.words.connected,
            self.ladder,
            self.theme,
        );
        let section = div().flex().flex_col().pt(space::LG).child(head);
        (!rows.is_empty()).then(|| section.children(rows))
    }

    fn connection(&self, held: &Connection, cx: &mut Context<Outside>) -> Div {
        let account = held.account;
        let leaving = self.view.is_leaving(account);
        let mut through: Vec<String> = (held.products.iter())
            .filter_map(Open::read)
            .map(|product| product.name)
            .filter(|product| *product != held.name)
            .collect();
        through.dedup();
        let through = (!through.is_empty())
            .then(|| design::one_line(self.quiet(through.join(", ")), self.ladder));
        let connected = self.view.connected.ready().into_iter().flatten();
        let shared = connected.filter(|one| one.name == held.name).count() > 1;
        let name = match shared {
            true => format!("{} #{account}", held.name),
            false => held.name.clone(),
        };
        let disconnects = self.words.disconnects(&name);
        let done = self.words.disconnected(&name);
        let title =
            design::row_title(name, self.ladder, self.theme).font_weight(FontWeight::MEDIUM);
        let named = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_baseline()
            .gap_x(space::MD)
            .child(title)
            .children(through);
        let named = design::wraps(named, self.ladder);
        let (says, reads, next) = match leaving {
            true => (self.words.keep, self.words.keep.to_owned(), None),
            false => (self.words.disconnect, disconnects.clone(), Some(account)),
        };
        let press = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| {
            view.turn_to(next.map_or(Opened::Nothing, Opened::Leaving), cx);
        });
        let end = self.act(
            account_id("leave", account),
            says,
            reads,
            self.theme.foreground,
            press,
        );
        let row = design::row(account_id("account", account), self.ladder, self.theme);
        let row = row.flex_wrap().child(design::room(named, LINE)).child(end);
        if !leaving {
            return div().child(row);
        }
        let press = cx.listener(move |view: &mut Outside, _: &ClickEvent, _, cx| {
            view.disconnect(account, done.clone(), cx);
        });
        let does = self.act(
            account_id("disconnect", account),
            self.words.disconnect,
            disconnects,
            self.theme.danger,
            press,
        );
        let kept = self
            .quiet(self.words.stays)
            .id(account_id("stays", account));
        let kept = design::room(kept, LINE);
        let stays = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(space::MD)
            .child(design::announced(kept))
            .child(does);
        div().child(row.border_b_0()).child(
            self.block()
                .pt(space::HAIR)
                .child(stays)
                .children(self.wrong(Act::Disconnect(account), self.words.not_disconnected)),
        )
    }
}

impl Render for Outside {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = window.ladder();
        let words = Words::of(window);
        let page = Page {
            view: self,
            words,
            touch,
            ladder: &ladder,
            theme: &theme,
        };
        let body = div()
            .id("connect-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(page.products(cx))
            .children(page.connected(cx));
        div()
            .id("connect")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                design::page("connect-page", words.title, Nav::Child, &ladder, &theme).child(body),
            )
            .child(self.results.told(cx))
    }
}
