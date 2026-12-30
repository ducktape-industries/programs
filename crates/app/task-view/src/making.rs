//! A new task, on a page of its own where the opened one stands: its title and who does it, sent as
//! `Create`. The task made opens in its place. One refused comes back with its title and the reason,
//! wherever the reader went meanwhile.
use view::create::Asked;
use view::design::{Kind, Ladder, Nav, Page};
use view::host::Ended;
use view::methods::{CreateAsk, Submit};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, TextField};

use crate::Tasks;
use crate::list::{List, Made};
use crate::whom;

const TITLE: &str = "task-new-title";
pub(crate) const NEW: Words = crate::sentences::new_task;
const NO_ACCOUNT: Words = crate::sentences::you_need_account_on_this;

/// A task being made, from the press until it opens or is let go.
#[derive(Default)]
pub(crate) struct Making {
    title: TextField,
    /// Whether the title held a word as it was last drawn: Create waits for one.
    named: bool,
    /// Who was picked to do it; its maker until someone is.
    picked: Option<Option<u64>>,
    stands: Stands,
    /// The ask of the app's own New menu it answers.
    asked: Option<Asked>,
    /// Whether its title was given the keyboard.
    pointed: bool,
}

enum Stands {
    Typed {
        refused: Option<String>,
    },
    /// Sent, and `aside` once the reader went elsewhere before it ended.
    Sent {
        aside: bool,
        _ends: Task<()>,
    },
}

impl Default for Stands {
    fn default() -> Self {
        Stands::Typed { refused: None }
    }
}

impl Making {
    fn is_sent(&self) -> bool {
        matches!(self.stands, Stands::Sent { .. })
    }

    fn is_aside(&self) -> bool {
        matches!(self.stands, Stands::Sent { aside: true, .. })
    }

    pub(crate) fn tells(&self) -> Option<design::Said> {
        match &self.stands {
            Stands::Typed { refused } => refused.clone().map(design::Said::alert),
            Stands::Sent { .. } => Some(design::Said::polite(say!(making_task))),
        }
    }

    fn can_go(&self, account: Option<u64>) -> bool {
        account.is_some() && self.named && !self.is_sent()
    }
}

impl Tasks {
    /// The new task on screen: one sent and left behind is not.
    pub(crate) fn drafted(&self) -> Option<&Making> {
        self.making.as_ref().filter(|making| !making.is_aside())
    }

    pub(crate) fn begin_task(&mut self, asked: Option<Asked>, cx: &mut Context<Self>) {
        self.list().update(cx, List::leave_pictures);
        self.visits.puts_nowhere_away(cx);
        self.picking = None;
        let making = self.making.get_or_insert_default();
        match &mut making.stands {
            Stands::Sent { aside, .. } => *aside = false,
            Stands::Typed { .. } => {
                making.pointed = false;
                if asked.is_some() {
                    making.asked = asked;
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn create_asked(&mut self, ask: CreateAsk, cx: &mut Context<Self>) {
        let asked = Asked::new(cx.host().clone(), ask.ask);
        if Tasks::CREATES.contains(&ask.label.as_str()) {
            self.begin_task(Some(asked), cx);
        }
    }

    pub(crate) fn leave_the_new_one(&mut self, cx: &mut Context<Self>) {
        let Some(making) = &mut self.making else {
            return;
        };
        match &mut making.stands {
            Stands::Sent { aside, .. } => *aside = true,
            Stands::Typed { .. } => self.making = None,
        }
        self.picking = None;
        cx.notify();
    }

    pub(crate) fn point_at_the_title(&mut self, window: &mut Window) {
        let making = self.making.as_mut();
        if let Some(making) = making.filter(|making| !making.pointed) {
            making.pointed = true;
            window.focus(TITLE);
        }
    }

    pub(crate) fn new_ones_owner(&self) -> Option<u64> {
        let picked = self.making.as_ref().and_then(|making| making.picked);
        picked.unwrap_or(self.account)
    }

    pub(crate) fn give_the_new_one(&mut self, owner: Option<u64>, cx: &mut Context<Self>) {
        if let Some(making) = &mut self.making {
            making.picked = Some(owner);
        }
        cx.notify();
    }

    fn titled(&mut self, cx: &mut Context<Self>) {
        let Some(making) = &mut self.making else {
            return;
        };
        let named = !making.title.is_blank();
        if std::mem::replace(&mut making.named, named) != named {
            cx.notify();
        }
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let (owner, requester) = (self.new_ones_owner(), self.account);
        let making = self.making.as_ref();
        let making = making.filter(|making| making.can_go(requester));
        let Some(making) = making else {
            return;
        };
        let op = ::task_contract::Op::Open {
            title: making.title.text().trim().to_owned(),
            owner,
            requester,
            now: String::new(),
            links: Vec::new(),
            brief: String::new(),
        };
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::task_contract::Contract>>(op).await;
            host.ended(::task_contract::PROGRAM, answer).await
        };
        let ends = cx.hear(sent, |view, ended, cx| view.create_ended(&ended, cx));
        if let Some(making) = &mut self.making {
            making.stands = Stands::Sent {
                aside: false,
                _ends: ends,
            };
        }
        cx.notify();
    }

    fn create_ended(&mut self, ended: &Ended, cx: &mut Context<Self>) {
        let refused = design::ended(ended);
        let Some(making) = &mut self.making else {
            return;
        };
        cx.notify();
        if refused.is_some() {
            making.stands = Stands::Typed { refused };
            making.pointed = false;
            return;
        }
        let opens = !making.is_aside();
        let asked = making.asked.take();
        let title = making.title.text().trim().to_owned();
        self.making = None;
        let Ended::Applied(output) = ended else {
            return;
        };
        match view::methods::decode::<u32>(output) {
            Ok(task) => {
                if let Some(asked) = asked {
                    asked.made(task.to_string());
                }
                if opens {
                    self.go(Some(task), None, cx);
                    self.open.called = Some(title);
                    let made = Made {
                        task,
                        brings_the_keys: self.draws_the_list(cx),
                    };
                    (self.list().clone()).update(cx, |list, cx| list.goes_on_from(made, cx));
                }
            }
            Err(unread) => {
                let unread = Error::new(error::code::CORRUPT, unread);
                cx.log_refused("the number of the task made", &unread);
            }
        }
    }
}

pub(crate) fn page(
    view: &Tasks,
    making: &Making,
    beside: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Page {
    let nav = match beside {
        true => Nav::Child,
        false => Nav::back(
            1,
            cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
                view.leave_the_new_one(cx);
                view.gives_the_list_the_keys(window, cx);
            }),
        ),
    };
    let submit = cx.listener(|view: &mut Tasks, _: &(), _, cx| view.create(cx));
    let typed = cx.listener(|view: &mut Tasks, _: &TextChange, _, cx| view.titled(cx));
    let title = Input::new(TITLE, &making.title, say!(what_should_be_done))
        .read_only(making.is_sent())
        .quiet()
        .on_change(typed)
        .on_submit(submit);
    let refused = match &making.stands {
        Stands::Typed { refused } => refused.clone(),
        Stands::Sent { .. } => None,
    };
    let title = design::field(title, ladder, theme).label(say!(what_should_be_done));
    let title = match refused {
        Some(refused) => title.problem(refused),
        None => title,
    };
    let owner = view.new_ones_owner();
    let form = div()
        .id("task-new-form")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::BLOCK)
        .p(design::space::BLOCK)
        .child(title)
        .child(whom::control(view, owner, ladder, theme, cx))
        .children(starts(view, owner, ladder, theme))
        .children(stops(view, ladder, theme))
        .child(buttons(view, making, ladder, theme, cx));
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx);
    design::page("task-new-page", NEW, nav, ladder, theme)
        .over_content(nowhere.filter(|_| !beside))
        .child(form)
}

fn starts(view: &Tasks, owner: Option<u64>, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let agent = owner.filter(|owner| view.starts_by_itself(*owner))?;
    let said = say!(agent_starts_on_it_as, agent = view.who(Some(agent)));
    Some(crate::ui::caption(said, ladder, theme))
}

fn stops(view: &Tasks, ladder: &Ladder, theme: &Theme) -> Option<Div> {
    let stops = view.has_no_reader();
    stops.then(|| crate::ui::caption(NO_ACCOUNT, ladder, theme))
}

fn buttons(
    view: &Tasks,
    making: &Making,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let create = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.create(cx));
    let cancel = cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| {
        view.leave_the_new_one(cx);
        view.gives_the_list_the_keys(window, cx);
    });
    let create = design::button("task-new-create", say!(create), ladder, theme, create)
        .kind(Kind::Primary)
        .enabled(making.can_go(view.account));
    let cancel = design::button("task-new-cancel", say!(cancel), ladder, theme, cancel)
        .kind(Kind::Quiet)
        .enabled(!making.is_sent());
    design::form_verbs(cancel, create)
}
