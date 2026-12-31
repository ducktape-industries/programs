//! On the page of the reader's own computer: where the logs of its programs stay, who reads them from elsewhere,
//! each with the press that takes that back, and the programs whose log it has yet to keep.
use view::Div;
use view::design::{Kind, Ladder};
use view::prelude::*;

use super::computers::{button, head, moves, network, refusal, verbs};
use crate::computers::{Read, Switch};
use crate::hosting::Computer;
use crate::{Nodes, Pick, words};

pub(super) fn section(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let logs = computer.logs.as_ref()?;
    let readers = readers(view, computer);
    let shows_nobody = readers.is_empty() && logs.asks.is_empty();
    let empty = shows_nobody && computer.on().next().is_none();
    if empty {
        return None;
    }
    let nobody_reads = readers.is_empty() && !logs.asks_each_time;
    let section = design::section(theme).child(head("nodes-computer-logs", say!(logs), ladder));
    let asks = logs.asks.iter().map(|ask| {
        let name = view.account_name(ask.by);
        let program = title(computer, &ask.program);
        let id = |part: &str| ElementId::Name(format!("nodes-review-{}{part}", ask.ask).into());
        let pick = Pick::LogAsk(computer.key.clone(), ask.ask);
        let opens = moves(None, cx, move |view, cx| view.choose(pick.clone(), cx));
        let review = design::button(id(""), say!(review_log), ladder, theme, opens)
            .named(format!("{}: {name}, {program}", say!(review_log)));
        design::setting_row(id("-row"), name, program, review, ladder, theme)
            .border_b_0()
            .pb_0()
    });
    let asks: Vec<_> = asks.collect();
    let rows = readers.into_iter();
    let rows = rows.map(|reader| row(view, &computer.key, reader, ladder, theme, cx));
    let rows: Vec<Div> = rows.collect();
    if !logs.answers {
        let older = words::keeps_no_logs(&read.name(&computer.key));
        return Some(
            section
                .child(design::quiet(older, theme).id("nodes-logs-older"))
                .children(asks)
                .children(rows),
        );
    }
    let nobody = nobody_reads.then(|| design::quiet(say!(no_agent_reads_the_logs), theme));
    let who = words::who_reads_the_logs(&network(view), logs.asks_each_time);
    Some(
        section
            .child(design::quiet(say!(logs_stay_on_this_computer), theme))
            .child(design::quiet(who, theme))
            .children(asks)
            .children(rows)
            .children(nobody)
            .children(unlogged(view, computer, ladder, theme, cx)),
    )
}

pub(super) fn title(computer: &Computer, program: &str) -> String {
    let name = computer.does(program).map(|does| does.title.as_str());
    name.unwrap_or_else(|| design::program_name(program))
        .to_owned()
}

/// Somebody who reads the computer's logs, and since when, or who did until the reader took that back on this page.
type LogReader = (u64, Option<u64>);

fn readers(view: &Nodes, computer: &Computer) -> Vec<LogReader> {
    let logs = computer.logs.iter();
    let stand = logs.flat_map(|logs| &logs.readers);
    let mut rows: Vec<LogReader> = stand
        .map(|reader| (reader.account, Some(reader.since_ms)))
        .collect();
    for gone in view.owned.taken_back() {
        if rows.iter().all(|(account, _)| account != gone) {
            rows.push((*gone, None));
        }
    }
    rows.sort_unstable();
    rows
}

fn row(
    view: &Nodes,
    key: &[u8],
    (account, since): LogReader,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let name = view.account_name(account);
    let id = |part: &str| ElementId::Name(format!("nodes-log-reader-{account}{part}").into());
    let row = match since {
        Some(since) => {
            let node = key.to_vec();
            let ends = moves(None, cx, move |view, cx| {
                view.read_no_more(&node, account, cx)
            });
            let take = design::button(id(""), say!(take_back), ladder, theme, ends)
                .named(format!("{}: {name}", say!(take_back)))
                .enabled(!view.owned.is_busy());
            let day = design::date_in_digits(design::local(since) / 86_400_000);
            let since = say!(allowed_since_day, day = day);
            design::setting_row(id("-row"), name, since, take, ladder, theme)
        }
        None => {
            let gone = say!(taken_back);
            design::announced(design::setting_row(
                id("-row"),
                name,
                gone,
                div(),
                ladder,
                theme,
            ))
        }
    };
    let refused = refusal(view, key, Some(&Switch::LogReader(account)), ladder, theme);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(row.border_b_0().pb_0())
        .children(refused)
}

fn unlogged(
    view: &Nodes,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let titles = computer.unlogged().into_iter();
    let titles: Vec<String> = titles.map(|does| does.title.clone()).collect();
    if titles.is_empty() {
        return None;
    }
    let key = computer.key.clone();
    let keeps = moves(None, cx, move |view, cx| view.keep_logs(&key, cx));
    let label = say!(keep_a_log);
    let keep = button(
        "nodes-logs-keep",
        label,
        Kind::Outline,
        keeps,
        ladder,
        theme,
    );
    let keep = keep.enabled(!view.owned.is_busy()).into_any_element();
    let refused = refusal(view, &computer.key, Some(&Switch::Unlogged), ladder, theme);
    let line = design::quiet(words::keeps_no_log_of(&titles), theme).id("nodes-logs-unkept");
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .child(line)
            .child(verbs([keep]))
            .children(refused),
    )
}
