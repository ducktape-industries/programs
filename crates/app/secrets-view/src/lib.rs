//! Secrets: the reader's secrets, each one's value as the vault keeps it, where it may be used and
//! the asks waiting for its owner, answered here once, always or not; and a secret asked for and
//! opened on this device. A value typed here leaves it only sealed to the vault's node.
mod act;
mod read;
mod sealing;
#[cfg(test)]
mod tests;
mod words;

use std::collections::BTreeMap;
use std::future::Future;

use serde::{Deserialize, Serialize};
use view::methods::{ClipboardWrite, HostRoute};
use view::prelude::*;
use view::{Div, FontWeight};

use read::{Detail, Here, Mine, Waiting};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) enum Route {
    #[default]
    List,
    Ask(u64),
}

pub(crate) fn route_of(route: &str) -> Route {
    let parts: Vec<&str> = route.split('/').filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        ["ask", id] => id.parse().map_or(Route::List, Route::Ask),
        _ => Route::List,
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Secrets {
    route: Route,
    account: Option<u64>,
    selected: Option<String>,
    mine: Reread<Option<Mine>>,
    detail: Reread<Option<Detail>>,
    making: bool,
    name: TextField,
    label: TextField,
    putting: bool,
    service: TextField,
    slot: TextField,
    failed: Option<String>,
    #[serde(skip)]
    value: TextField,
    #[serde(skip)]
    busy: Option<Task<()>>,
    #[serde(skip)]
    names: BTreeMap<u64, Option<String>>,
    #[serde(skip)]
    shown: Option<(u64, String)>,
}

impl View for Secrets {
    const NAME: &'static str = words::NAME;
    const DESCRIPTION: &'static str =
        "Your secrets: put a value in the vault, say where it may be used, and answer who asks.";
    const ICON: &'static str = "icons/lock.svg";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Link,
        // the X25519 key this device opens a delivered value with, kept as a view secret
        Capability::Store,
        // a delivered value copied
        Capability::Clipboard,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open(route_of(&route), cx),
            Err(refused) => cx.log_refused("the route", &refused),
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.account = session.account;
                view.reread(cx);
                cx.notify();
            }
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<Changes<secrets::Secrets>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refused) => cx.log_refused("secrets' changes", &refused),
        })
        .detach();
        self.reread(cx);
    }
}

export_view!(Secrets);

impl Secrets {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.mine,
            |view, cx| read::mine(cx.host(), view.account),
            Self::reread,
        );
        cx.reread(
            self,
            |view| &mut view.detail,
            |view, cx| read::detail(cx.host(), view.account, view.selected.clone()),
            Self::reread,
        );
    }

    fn open(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        self.failed = None;
        cx.notify();
    }

    fn select(&mut self, name: String, cx: &mut Context<Self>) {
        self.route = Route::List;
        self.selected = Some(name);
        self.putting = false;
        self.making = false;
        self.failed = None;
        self.shown = None;
        *self.detail = Loadable::Idle;
        self.reread(cx);
        cx.notify();
    }

    fn mine(&self) -> Option<&Mine> {
        match &*self.mine {
            Loadable::Ready(Some(mine)) | Loadable::Reloading(Some(mine), _) => Some(mine),
            _ => None,
        }
    }

    fn shown_detail(&self) -> Option<&Detail> {
        match &*self.detail {
            Loadable::Ready(Some(detail)) | Loadable::Reloading(Some(detail), _) => Some(detail),
            _ => None,
        }
    }

    fn act(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = act::Done> + 'static,
        after: fn(&mut Self),
    ) {
        if self.busy.is_some() {
            return;
        }
        self.failed = None;
        let work = async move { work.await.map_err(|said| Error::new("refused", said)) };
        self.busy = Some(cx.land(work, move |view, done, cx| {
            view.busy = None;
            match done {
                Ok(()) => {
                    after(view);
                    view.reread(cx);
                }
                Err(refused) => view.failed = Some(design::sentence(&refused)),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn make(&mut self, cx: &mut Context<Self>) {
        let name = self.name.text().trim().to_owned();
        let label = self.label.text().trim().to_owned();
        if name.is_empty() {
            return;
        }
        self.selected = Some(name.clone());
        let work = act::make(cx.host(), name, label);
        self.act(cx, work, |view| {
            view.making = false;
            view.name.reset("");
            view.label.reset("");
        });
    }

    fn put(&mut self, name: String, cx: &mut Context<Self>) {
        let value = self.value.text().to_owned();
        if value.is_empty() {
            return;
        }
        let work = act::put(cx.host(), name, value);
        self.act(cx, work, |view| {
            view.putting = false;
            view.value.reset("");
        });
    }

    fn approve(&mut self, id: u64, cx: &mut Context<Self>) {
        let work = act::approve(cx.host(), id);
        self.act(cx, work, |_| {});
    }

    fn decline(&mut self, id: u64, cx: &mut Context<Self>) {
        let work = act::decline(cx.host(), id);
        self.act(cx, work, |_| {});
    }

    fn always(&mut self, waiting: Waiting, cx: &mut Context<Self>) {
        let (Some(owner), Some(asker)) = (self.account, waiting.asker) else {
            return;
        };
        let work = act::always(cx.host(), owner, waiting.name, waiting.id, asker);
        self.act(cx, work, |_| {});
    }

    fn add_service(&mut self, cx: &mut Context<Self>) {
        let service = self.service.text().trim().to_owned();
        let Some(detail) = self.shown_detail().cloned() else {
            return;
        };
        if service.is_empty() {
            return;
        }
        let work = act::add_service(cx.host(), detail, service);
        self.act(cx, work, |view| view.service.reset(""));
    }

    fn add_compute(&mut self, cx: &mut Context<Self>) {
        let Some(detail) = self.shown_detail().cloned() else {
            return;
        };
        let work = act::add_compute(cx.host(), detail);
        self.act(cx, work, |_| {});
    }

    fn remove_use(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(detail) = self.shown_detail().cloned() else {
            return;
        };
        let work = act::remove_use(cx.host(), detail, at);
        self.act(cx, work, |_| {});
    }

    fn trust(&mut self, cx: &mut Context<Self>) {
        let label = self.slot.text().trim().to_owned();
        let Some(detail) = self.shown_detail().cloned() else {
            return;
        };
        if label.is_empty() {
            return;
        }
        let work = act::trust(cx.host(), detail, label);
        self.act(cx, work, |view| view.slot.reset(""));
    }

    fn untrust(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(detail) = self.shown_detail().cloned() else {
            return;
        };
        let work = act::untrust(cx.host(), detail, at);
        self.act(cx, work, |_| {});
    }

    fn ask_here(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(owner) = self.account else {
            return;
        };
        let work = act::ask_here(cx.host(), owner, name);
        self.act(cx, work, |_| {});
    }

    fn done(&mut self, id: u64, cx: &mut Context<Self>) {
        let work = act::close(cx.host(), id);
        self.act(cx, work, |view| view.shown = None);
    }

    fn show(&mut self, id: u64, sealed: Vec<u8>, copy: bool, cx: &mut Context<Self>) {
        let opening = act::open(cx.host(), sealed);
        let opening = async move { opening.await.map_err(|said| Error::new("refused", said)) };
        cx.land(opening, move |view, opened, cx| {
            match opened {
                Ok(value) if copy => cx.host().notify::<ClipboardWrite>(value),
                Ok(value) => view.shown = Some((id, value)),
                Err(refused) => view.failed = Some(design::sentence(&refused)),
            }
            cx.notify();
        })
        .detach();
    }

    fn named(&mut self, account: u64, cx: &mut Context<Self>) -> String {
        if let Some(name) = self.names.get(&account) {
            return words::account(account, name.as_deref());
        }
        self.names.insert(account, None);
        let read = cx.host().query(identity::ask::Profile { number: account });
        cx.land(read, move |view, profile, cx| {
            let name = profile.ok().flatten().map(|profile| profile.name);
            view.names.insert(account, name);
            cx.notify();
        })
        .detach();
        words::account(account, None)
    }
}

fn field(id: &'static str, text: &TextField, hint: &str, theme: &Theme) -> Input {
    Input::new(id, text, hint)
        .h(design::size::CONTROL)
        .px(design::space::SM)
        .border_1()
        .border_color(theme.border_strong)
}

impl Render for Secrets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let touch = window.touch();
        let body = match (self.route, self.mine().cloned()) {
            (_, None) => design::quiet(words::READING, &theme).into_any_element(),
            (Route::Ask(id), Some(mine)) => self.ask_pane(id, &mine, ladder, &theme, cx),
            (Route::List, Some(mine)) => {
                let detail = self.detail_pane(&mine, ladder, &theme, cx);
                let showing_detail = self.selected.is_some();
                match (touch, showing_detail) {
                    (true, true) => detail,
                    (true, false) => self.list_pane(&mine, ladder, &theme, cx),
                    (false, _) => div()
                        .size_full()
                        .flex()
                        .child(self.list_pane(&mine, ladder, &theme, cx))
                        .child(div().flex_1().min_w_0().child(detail))
                        .into_any_element(),
                }
            }
        };
        let failed = self.failed.clone().map(|said| {
            div()
                .px(design::space::BLOCK)
                .py(design::space::XS)
                .text_color(theme.danger)
                .child(said)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .children(failed)
            .child(body)
    }
}

impl Secrets {
    fn list_pane(
        &mut self,
        mine: &Mine,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut list = div()
            .id("secrets-list")
            .flex()
            .flex_col()
            .w(design::widths::SIDE)
            .h_full()
            .bg(theme.sidebar)
            .child(design::section_head(
                "secrets-yours",
                words::YOURS,
                ladder,
                theme,
            ));
        if mine.listed.is_empty() {
            list = list.child(design::quiet(words::NONE_YET_HINT, theme).px(design::space::BLOCK));
        }
        for listed in &mine.listed {
            let name = listed.name.clone();
            let pick = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                view.select(name.clone(), cx)
            });
            let selected = self.selected.as_deref() == Some(listed.name.as_str());
            let row = design::row(
                SharedString::from(format!("secret-{}", listed.name)),
                ladder,
                theme,
            )
            .when(selected, |row| row.bg(theme.sidebar_raised))
            .on_click(pick)
            .child(design::row_title(listed.name.clone(), ladder, theme))
            .child(design::row_caption(listed.label.clone(), ladder, theme));
            list = list.child(row);
        }
        if mine.more {
            list = list.child(design::quiet(words::MORE, theme).px(design::space::BLOCK));
        }
        let new = match self.making {
            true => {
                let make = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.make(cx));
                div()
                    .flex()
                    .flex_col()
                    .gap(design::space::XS)
                    .p(design::space::BLOCK)
                    .child(field("secret-new-name", &self.name, words::NEW_NAME, theme))
                    .child(field(
                        "secret-new-label",
                        &self.label,
                        words::NEW_LABEL,
                        theme,
                    ))
                    .child(
                        design::button("secret-make", words::MAKE, ladder, theme, make)
                            .kind(design::Kind::Primary)
                            .busy(self.busy.is_some()),
                    )
            }
            false => {
                let start = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| {
                    view.making = true;
                    cx.notify();
                });
                div().p(design::space::BLOCK).child(
                    design::button("secret-new", words::NEW, ladder, theme, start)
                        .kind(design::Kind::Outline),
                )
            }
        };
        list.child(div().flex_1()).child(new).into_any_element()
    }

    fn detail_pane(
        &mut self,
        mine: &Mine,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(detail) = self.shown_detail().cloned() else {
            return match self.selected {
                None => design::empty_state(
                    "secrets-none",
                    "lock",
                    words::NONE_YET,
                    words::NONE_YET_HINT,
                    ladder,
                    theme,
                )
                .into_any_element(),
                Some(_) => design::quiet(words::READING, theme).into_any_element(),
            };
        };
        let busy = self.busy.is_some();
        let (kept, tone, soft) = match detail.kept {
            true => (words::KEPT, theme.success, theme.success_soft),
            false => (words::NO_VALUE, theme.warning, theme.warning_soft),
        };
        let mut pane = div()
            .id("secret-detail")
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .p(design::space::BLOCK)
            .child(design::heading(
                "secret-name",
                detail.name.clone(),
                1,
                theme,
            ))
            .child(design::quiet(detail.label.clone(), theme))
            .child(design::badge("secret-kept", kept, ladder, tone, soft));
        pane = pane.child(self.value_box(&detail.name, false, busy, ladder, theme, cx));
        pane = pane.child(design::section_head(
            "secret-uses",
            words::USES,
            ladder,
            theme,
        ));
        if detail.uses.is_empty() {
            pane = pane.child(design::quiet(words::NO_USES, theme));
        }
        for (at, (dest, pin)) in detail.uses.iter().enumerate() {
            let remove = cx
                .listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.remove_use(at, cx));
            let note = match pin {
                Some(_) => words::PINNED,
                None => words::UNPINNED,
            };
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::SM)
                    .child(design::mono(dest.clone()).flex_1())
                    .child(design::quiet(note, theme))
                    .child(
                        design::button(
                            SharedString::from(format!("secret-use-{at}-remove")),
                            words::REMOVE,
                            ladder,
                            theme,
                            remove,
                        )
                        .kind(design::Kind::Quiet)
                        .small(),
                    ),
            );
        }
        let add_service =
            cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.add_service(cx));
        let add_compute =
            cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.add_compute(cx));
        pane = pane.child(
            div()
                .flex()
                .gap(design::space::XS)
                .child(field("secret-service", &self.service, words::SERVICE, theme).flex_1())
                .child(
                    design::button(
                        "secret-add-service",
                        words::ADD_SERVICE,
                        ladder,
                        theme,
                        add_service,
                    )
                    .kind(design::Kind::Outline)
                    .busy(busy),
                )
                .child(
                    design::button(
                        "secret-add-compute",
                        words::ADD_COMPUTE,
                        ladder,
                        theme,
                        add_compute,
                    )
                    .kind(design::Kind::Outline)
                    .busy(busy),
                ),
        );
        let mut labels = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::XS)
            .child(design::quiet(words::TRUSTED, theme));
        if detail.trusted.is_empty() {
            labels = labels.child(design::quiet(words::NO_TRUSTED, theme));
        }
        for (at, label) in detail.trusted.iter().enumerate() {
            let untrust =
                cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.untrust(at, cx));
            labels = labels.child(
                design::badge(
                    SharedString::from(format!("secret-trusted-{at}")),
                    label.clone(),
                    ladder,
                    theme.agent,
                    theme.agent_soft,
                )
                .on_click(untrust),
            );
        }
        let trust = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.trust(cx));
        pane = pane.child(labels).child(
            div()
                .flex()
                .gap(design::space::XS)
                .child(field("secret-slot", &self.slot, words::LABEL, theme).flex_1())
                .child(
                    design::button("secret-trust", words::ADD_LABEL, ladder, theme, trust)
                        .kind(design::Kind::Outline)
                        .busy(busy),
                ),
        );
        let waiting: Vec<Waiting> = (mine.waiting.iter())
            .filter(|waiting| waiting.name == detail.name)
            .cloned()
            .collect();
        if !waiting.is_empty() {
            pane = pane.child(design::section_head(
                "secret-waiting",
                words::WAITING,
                ladder,
                theme,
            ));
        }
        for waiting in waiting {
            pane = pane.child(self.ask_card(waiting, ladder, theme, cx));
        }
        pane = pane.child(design::section_head(
            "secret-here",
            words::HERE,
            ladder,
            theme,
        ));
        pane = pane.child(self.here_box(&detail.name, mine, ladder, theme, cx));
        pane.into_any_element()
    }

    fn value_box(
        &mut self,
        name: &str,
        lost: bool,
        busy: bool,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let putting = self.putting | lost;
        if !putting {
            let start = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| {
                view.putting = true;
                cx.notify();
            });
            return div().child(
                design::button("secret-put-new", words::PUT_NEW, ladder, theme, start)
                    .kind(design::Kind::Outline),
            );
        }
        let named = name.to_owned();
        let put = cx
            .listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.put(named.clone(), cx));
        let named = name.to_owned();
        let submit =
            cx.listener(move |view: &mut Secrets, _: &(), _, cx| view.put(named.clone(), cx));
        let cancel = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| {
            view.putting = false;
            view.value.reset("");
            cx.notify();
        });
        let mut row = div()
            .flex()
            .gap(design::space::XS)
            .child(
                field("secret-value", &self.value, words::VALUE, theme)
                    .secure(true)
                    .flex_1()
                    .disabled(busy)
                    .on_submit(submit),
            )
            .child(
                design::button("secret-put", words::PUT, ladder, theme, put)
                    .kind(design::Kind::Primary)
                    .busy(busy),
            );
        if !lost {
            row = row.child(
                design::button("secret-put-cancel", words::CANCEL, ladder, theme, cancel)
                    .kind(design::Kind::Quiet),
            );
        }
        row
    }

    fn ask_card(
        &mut self,
        waiting: Waiting,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = waiting.id;
        let busy = self.busy.is_some();
        let who = waiting
            .asker
            .map(|asker| self.named(asker, cx))
            .unwrap_or_default();
        let title = match (waiting.lost, &waiting.dest) {
            (true, _) => words::put_again(&waiting.name),
            (false, Some(_)) => words::asks(&who, &waiting.name),
            (false, None) => words::asks_here(&who, &waiting.name),
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .p(design::space::SM)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title));
        if let Some(dest) = &waiting.dest {
            card = card.child(design::mono(words::at(dest)).text_color(theme.muted));
        }
        let decline =
            cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.decline(id, cx));
        let decline = design::button(
            SharedString::from(format!("ask-{id}-decline")),
            words::DECLINE,
            ladder,
            theme,
            decline,
        )
        .kind(design::Kind::Quiet)
        .busy(busy);
        if waiting.lost {
            let name = waiting.name.clone();
            return card
                .child(design::badge(
                    SharedString::from(format!("ask-{id}-lost")),
                    words::LOST,
                    ladder,
                    theme.warning,
                    theme.warning_soft,
                ))
                .child(self.value_box(&name, true, busy, ladder, theme, cx))
                .child(decline);
        }
        let once =
            cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.approve(id, cx));
        let mut verbs = div().flex().flex_wrap().gap(design::space::XS).child(
            design::button(
                SharedString::from(format!("ask-{id}-once")),
                words::ONCE,
                ladder,
                theme,
                once,
            )
            .kind(design::Kind::Primary)
            .busy(busy),
        );
        if waiting.dest.is_some() {
            let held = waiting.clone();
            let always = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                view.always(held.clone(), cx)
            });
            verbs = verbs.child(
                design::button(
                    SharedString::from(format!("ask-{id}-always")),
                    words::always(&who),
                    ladder,
                    theme,
                    always,
                )
                .kind(design::Kind::Outline)
                .busy(busy),
            );
        }
        card.child(verbs.child(decline))
    }

    fn here_box(
        &mut self,
        name: &str,
        mine: &Mine,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let busy = self.busy.is_some();
        let here = (mine.here.iter())
            .find(|(_, asked, _)| asked == name)
            .cloned();
        let Some((id, _, state)) = here else {
            let named = name.to_owned();
            let ask = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                view.ask_here(named.clone(), cx)
            });
            return div().child(
                design::button("secret-ask-here", words::ASK_HERE, ladder, theme, ask)
                    .kind(design::Kind::Outline)
                    .busy(busy),
            );
        };
        let done = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.done(id, cx));
        let done = design::button(
            SharedString::from(format!("here-{id}-done")),
            words::DONE,
            ladder,
            theme,
            done,
        )
        .kind(design::Kind::Primary)
        .busy(busy);
        match state {
            Here::Asked => div().child(design::quiet(words::ASKED_HERE, theme)),
            Here::Declined => div()
                .flex()
                .flex_col()
                .gap(design::space::XS)
                .child(design::quiet(words::DECLINED_HERE, theme))
                .child(done),
            Here::Answered(sealed) => {
                let shown = (self.shown.as_ref())
                    .filter(|(shown, _)| *shown == id)
                    .map(|(_, value)| value.clone());
                let masked = shown.unwrap_or_else(|| "•••• •••• •••• ••••".to_owned());
                let opened = sealed.clone();
                let show = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                    view.show(id, opened.clone(), false, cx)
                });
                let copy = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                    view.show(id, sealed.clone(), true, cx)
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(design::space::XS)
                    .child(
                        div()
                            .p(design::space::SM)
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.surface)
                            .child(design::mono(masked)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(design::space::XS)
                            .child(
                                design::button(
                                    SharedString::from(format!("here-{id}-show")),
                                    words::SHOW,
                                    ladder,
                                    theme,
                                    show,
                                )
                                .kind(design::Kind::Outline),
                            )
                            .child(
                                design::button(
                                    SharedString::from(format!("here-{id}-copy")),
                                    words::COPY,
                                    ladder,
                                    theme,
                                    copy,
                                )
                                .kind(design::Kind::Outline),
                            ),
                    )
                    .child(design::quiet(words::ONLY_HERE, theme))
                    .child(done)
            }
        }
    }

    fn ask_pane(
        &mut self,
        id: u64,
        mine: &Mine,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let waiting = (mine.waiting.iter())
            .find(|waiting| waiting.id == id)
            .cloned();
        match waiting {
            None => design::empty_state(
                "ask-gone",
                "lock",
                words::NO_ASK,
                words::NO_ASK_HINT,
                ladder,
                theme,
            )
            .into_any_element(),
            Some(waiting) => div()
                .p(design::space::BLOCK)
                .child(self.ask_card(waiting, ladder, theme, cx))
                .into_any_element(),
        }
    }
}
