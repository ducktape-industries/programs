//! Whose turn it is on the opened task, each with a face: whoever waits on the reader first, then those
//! at it now, and the owner whatever they do; under them what the reader can do about it, the others at
//! it, the agents who helped before and how far along it is.
use view::design::{Kind, Rim, Stirs, rem, space};
use view::particle;
use view::prelude::*;
use view::{Div, FontWeight, Memo, Rems, Stateful};
use working_view::AtWork;

use crate::hands::{self, AtIt};
use crate::measures::OpenedLook;
use crate::panes::Details;
use crate::waits::{NOTHING_SAID, untold};
use crate::{Head, Tasks, Wait, Word, stages, steer, words};

const CELL: Rems = rem(150.);
const CELL_AT_MOST: Rems = rem(360.);
const APART: Rems = rem(13.);
const HELPED_FACE: Rems = rem(20.);
const FACES_OF_HELPERS: usize = 4;
const WITH_WORDS_BESIDE_THE_OWNER: usize = 2;
const EVERYONE: &str = "everyone-at-work";

/// How one whose turn it is stands, as their face wears it and the ink of their words says it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stands {
    AtWork,
    Yours,
    Waits,
    Stopped,
    Rests,
    Done,
    Cancelled,
}

impl Stands {
    fn rim(self) -> Option<Rim> {
        match self {
            Stands::AtWork => Some(Rim::Runs),
            Stands::Yours => Some(Rim::AsksAPerson),
            Stands::Stopped => Some(Rim::Stopped),
            _ => None,
        }
    }

    fn stirs(self) -> Stirs {
        match self {
            Stands::AtWork => Stirs::AtWork { called: false },
            Stands::Yours => Stirs::Asking,
            Stands::Stopped => Stirs::Stuck,
            _ => Stirs::Asleep { nods_off: None },
        }
    }

    fn ink(self, theme: &Theme) -> Hsla {
        match self {
            Stands::AtWork => theme.agent,
            Stands::Yours => theme.warning,
            Stands::Stopped => theme.danger,
            Stands::Done => theme.success,
            Stands::Waits | Stands::Rests | Stands::Cancelled => theme.muted,
        }
    }
}

/// One whose turn it is, what the line under their name says, and the place it opens.
#[derive(Clone, Debug, PartialEq)]
struct Turn {
    who: Option<u64>,
    stands: Stands,
    said: String,
    opens: Option<String>,
}

fn at_work(view: &Tasks, task: &Head) -> Vec<(u64, String)> {
    let id = task.id;
    let here = view.hands().tells(move |hands| hands.at(id).to_vec());
    let here = here.into_iter();
    let there = task
        .waits
        .iter()
        .flat_map(|wait| at_a_wait(view, task, wait));
    let mut every: Vec<(u64, Vec<AtIt>)> = Vec::new();
    for one in here.chain(there) {
        match every.iter_mut().find(|(agent, _)| *agent == one.agent) {
            Some((_, does)) => does.push(one),
            None => every.push((one.agent, vec![one])),
        }
    }
    let every = every.into_iter();
    every
        .map(|(agent, does)| (agent, hands::says(&does).unwrap_or_default()))
        .collect()
}

fn at_a_wait(view: &Tasks, task: &Head, wait: &Wait) -> Vec<AtIt> {
    if wait.unwoken {
        return Vec::new();
    }
    let place = view.place_of(task.id, wait);
    let (owner, wait) = (task.owner, wait.clone());
    let there = move |work: &AtWork| hands::at_a_wait(work, owner, &wait, &place);
    view.at_work().tells(there)
}

fn waited_for(view: &Tasks, task: &Head) -> String {
    let mut names: Vec<String> = Vec::new();
    for wait in task.waits.iter().filter(|wait| !wait.unwoken) {
        let at_it = at_a_wait(view, task, wait);
        let who = wait
            .awaited
            .into_iter()
            .chain(at_it.iter().map(|at| at.agent));
        let mut who: Vec<String> = who.map(|account| view.who(Some(account))).collect();
        if who.is_empty() {
            who.push(view.place_of(task.id, wait).called);
        }
        for name in who {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let names = design::listed(&names);
    says!(
        format!("Waits for {names}"),
        format!("{} 기다리는 중", particle::object(&names))
    )
}

fn waits(view: &Tasks, task: &Head) -> Turn {
    let turn = |stands, said: String, opens: Option<&Wait>| Turn {
        who: task.owner,
        stands,
        said,
        opens: opens
            .filter(|wait| !view.is_in_the_flow(task.id, wait))
            .map(|wait| wait.link.clone()),
    };
    let yours = task.waits.iter().find(|wait| view.is_mine(wait));
    if yours.is_some() {
        return turn(
            Stands::Yours,
            says!("Waits for your answer", "내 답을 기다리는 중").to_owned(),
            yours,
        );
    }
    let stands = task.waits.iter().find(|wait| !wait.unwoken);
    if stands.is_some() {
        return turn(Stands::Waits, waited_for(view, task), stands);
    }
    let said = match task.waits.is_empty() {
        true => NOTHING_SAID.to_owned(),
        false => untold(task.owner.map(|owner| view.who(Some(owner)))),
    };
    turn(Stands::Stopped, said, task.waits.first())
}

fn owners(view: &Tasks, task: &Head, does: Option<String>) -> Turn {
    let turn = |stands, said: &str| Turn {
        who: task.owner,
        stands,
        said: said.to_owned(),
        opens: None,
    };
    let is_yours = task.waits.iter().any(|wait| view.is_mine(wait));
    let is_an_agent = task.owner.is_some_and(|owner| view.is_agent(owner));
    match (task.status, does) {
        (Word::Done, _) => turn(Stands::Done, says!("Done", "완료")),
        (Word::Cancelled, _) => turn(Stands::Cancelled, says!("Cancelled", "취소됨")),
        (Word::Waiting, _) if is_yours => waits(view, task),
        (_, Some(does)) => turn(Stands::AtWork, &does),
        (Word::Waiting, None) => waits(view, task),
        (Word::Todo, None) => turn(Stands::Rests, says!("Not started", "시작 전")),
        (Word::Active, None) if is_an_agent => turn(Stands::Rests, says!("Resting", "쉬는 중")),
        (Word::Active, None) => turn(Stands::Rests, says!("Under way", "진행 중")),
    }
}

/// Everyone whose turn it is: those shown with what they do, and the others at it.
struct Turns {
    shown: Vec<Turn>,
    others: Vec<Turn>,
}

impl Turns {
    fn of(view: &Tasks, task: &Head) -> Self {
        let is_over = matches!(task.status, Word::Done | Word::Cancelled);
        let mut at_work = match is_over {
            true => Vec::new(),
            false => at_work(view, task),
        };
        let owner_at = (at_work.iter()).position(|(agent, _)| Some(*agent) == task.owner);
        let does = owner_at.map(|at| at_work.remove(at).1);
        let owner = owners(view, task, does);
        let mut shown: Vec<Turn> = (at_work.into_iter())
            .map(|(agent, said)| Turn {
                who: Some(agent),
                stands: Stands::AtWork,
                said,
                opens: None,
            })
            .collect();
        let others = shown.split_off(shown.len().min(WITH_WORDS_BESIDE_THE_OWNER));
        let leads = matches!(owner.stands, Stands::Yours | Stands::AtWork);
        let at = if leads { 0 } else { shown.len() };
        shown.insert(at, owner);
        Self { shown, others }
    }

    fn has(&self, account: u64) -> bool {
        (self.shown.iter().chain(&self.others)).any(|turn| turn.who == Some(account))
    }
}

/// Whose turn it is, drawn again without the rest of the task as who is at it moves.
pub(crate) fn section(look: &OpenedLook, cx: &mut Context<Tasks>) -> Memo {
    let look = *look;
    cx.part("task-turns", move |view, _, cx| {
        let task = view.open.head().cloned();
        let turns = task.map(|task| turns(view, &task, &look, cx));
        div().id("task-turns").children(turns)
    })
}

fn turns(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let turns = Turns::of(view, task);
    let stages = (!task.stages.is_empty()).then(|| stages::way(task, look));
    let shown = cells(view, &turns.shown, look, cx);
    div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(shown)
        .children(next(view, task, look, cx))
        .children(others(view, &turns, look, cx))
        .children(helped(view, task, &turns, look))
        .children(stages)
}

fn cells(view: &Tasks, turns: &[Turn], look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let cells: Vec<_> = (turns.iter())
        .map(|turn| cell(view, turn, look, cx))
        .collect();
    div()
        .flex()
        .flex_wrap()
        .gap_x(space::SM)
        .gap_y(space::BLOCK)
        .children(cells)
}

fn face(view: &Tasks, turn: &Turn, look: &OpenedLook) -> Stateful<Div> {
    let OpenedLook { sizes, theme, .. } = look;
    let Some(account) = turn.who else {
        let mark = design::icon("user-plus", look.ladder.icon).text_color(theme.muted);
        return div()
            .id("turn-face")
            .flex_none()
            .size(sizes.face)
            .rounded_full()
            .border_1()
            .border_color(theme.border_strong)
            .flex()
            .items_center()
            .justify_center()
            .child(mark);
    };
    let worn = match turn.stands {
        Stands::Done => {
            let glad = hands::wears(&hands::worn(view.faces(), account), Word::Done, &[]);
            div().child(design::face(glad, sizes.face, theme))
        }
        stands => {
            let worn = view.faces().stirring(account, Some(stands.stirs()));
            design::stirring(worn, sizes.face, theme)
        }
    };
    design::rimmed("turn-face", worn, sizes.face, turn.stands.rim(), theme).flex_none()
}

fn cell(view: &Tasks, turn: &Turn, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let (key, name) = match turn.who {
        Some(account) => (account.to_string(), view.who(turn.who)),
        None => (
            "no-one".to_owned(),
            says!("No one yet", "담당자 없음").to_owned(),
        ),
    };
    let heard = design::heard([name.clone(), turn.said.clone()]);
    let is_over = matches!(turn.stands, Stands::Done | Stands::Cancelled);
    let ended = view.open.head().and_then(|task| task.finished);
    let ended = ended.filter(|_| is_over);
    let said = div()
        .flex()
        .flex_wrap()
        .gap_x(space::XS)
        .text_type(sizes.line)
        .text_color(turn.stands.ink(theme))
        .child(div().min_w_0().line_clamp(3).child(turn.said.clone()))
        .children(ended.map(|ended| design::aged("ago", ended, words::long_ago)));
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(
            div()
                .truncate()
                .text_type(sizes.name)
                .font_weight(FontWeight::SEMIBOLD)
                .child(name),
        )
        .child(said);
    let cell = div()
        .id(format!("turn-{key}"))
        .flex_1()
        .flex_basis(CELL)
        .min_w_0()
        .max_w(CELL_AT_MOST)
        .flex()
        .items_start()
        .gap(APART)
        .aria_label(heard)
        .child(face(view, turn, look))
        .child(words);
    let Some(link) = turn.opens.clone() else {
        return cell.role(Role::Group);
    };
    let address = link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    design::pressed_row(cell, ladder)
        .resource(address)
        .role(Role::Link)
        .focusable()
        .on_click(open)
}

fn small_faces(view: &Tasks, accounts: &[u64], theme: &Theme) -> Div {
    let faces = accounts.iter().take(FACES_OF_HELPERS);
    let faces = faces.map(|account| design::face(view.face(*account), HELPED_FACE, theme));
    div()
        .flex_none()
        .flex()
        .gap(space::XS)
        .children(faces.collect::<Vec<_>>())
}

fn others(view: &Tasks, turns: &Turns, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    if turns.others.is_empty() {
        return None;
    }
    let is_open = view.open.unfolded.contains(EVERYONE);
    let accounts: Vec<u64> = turns.others.iter().filter_map(|turn| turn.who).collect();
    let others = accounts.len();
    let said = says!(
        format!("{others} more at work"),
        format!("추가로 {others}명 작업 중")
    );
    let toggle = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| {
        view.toggle_card(EVERYONE, cx);
    });
    let line = div()
        .id("task-others-at-work")
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(sizes.line)
        .text_color(theme.agent)
        .child(small_faces(view, &accounts, theme))
        .child(div().min_w_0().truncate().child(said.clone()))
        .child(design::fold_mark(is_open, ladder.icon_row));
    let line = design::pressed_row(line, ladder)
        .role(Role::Button)
        .aria_label(said)
        .aria_expanded(is_open)
        .focusable()
        .on_click(toggle);
    let held = is_open.then(|| cells(view, &turns.others, look, cx).pt(space::SM));
    let held = design::unfolded("task-others-held", held);
    Some(div().flex().flex_col().child(line).child(held))
}

fn helped(view: &Tasks, task: &Head, turns: &Turns, look: &OpenedLook) -> Option<Stateful<Div>> {
    let OpenedLook { sizes, theme, .. } = look;
    let spoke = view.open.speakers.ready().into_iter().flatten().copied();
    let mut helpers: Vec<u64> = Vec::new();
    for account in spoke.chain(view.open.flow.reviewers()) {
        let is_shown = task.owner == Some(account) || turns.has(account);
        let helped = view.is_agent(account) && !is_shown && !helpers.contains(&account);
        if helped {
            helpers.push(account);
        }
    }
    if helpers.is_empty() {
        return None;
    }
    let names: Vec<String> = (helpers.iter())
        .map(|account| view.who(Some(*account)))
        .collect();
    let names = design::listed(&names);
    let said = says!(
        format!("{names} helped earlier"),
        format!("{} 앞서 이 일을 도왔습니다", particle::subject(&names))
    );
    let line = div()
        .id("task-helped")
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(sizes.small)
        .text_color(theme.muted)
        .child(small_faces(view, &helpers, theme))
        .child(div().min_w_0().line_clamp(2).child(said));
    Some(line)
}

fn next(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let is_over = matches!(task.status, Word::Done | Word::Cancelled);
    let may_open_again = is_over && view.account().is_some();
    if may_open_again {
        let again = steer::reopen(view, task.id, look, cx);
        let is_said_here = view.details_stand(cx) == Details::Folded;
        let refused = steer::refused(view, task.id, look).filter(|_| is_said_here);
        let again = div().flex().child(again);
        return Some(div().flex().flex_col().child(again).children(refused));
    }
    let yours = task.waits.iter().find(|wait| view.is_mine(wait));
    let elsewhere = yours.filter(|wait| !is_over && !view.is_in_the_flow(task.id, wait))?;
    let link = elsewhere.link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    let answer = design::button(
        "task-answer",
        says!("Answer", "답하기"),
        ladder,
        theme,
        open,
    )
    .kind(Kind::Primary)
    .leads_to(Some(elsewhere.link.clone()));
    Some(div().flex().child(answer))
}

impl Tasks {
    pub(crate) fn is_in_the_flow(&self, task: u32, wait: &Wait) -> bool {
        let chain = self.chain.as_deref();
        chain.is_some_and(|chain| words::is_within_the_task(&wait.link, chain, task))
    }
}
