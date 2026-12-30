//! What the links page draws: the links listed, the open link's figures, queue and receipts, the
//! ports with the links each takes from, and the packet opened from the queue. It only reads.
use std::collections::BTreeMap;

use crosspond_contract::{Holder, Link, Listed, NetworkId, Receipt, Status};
use view::accounts::{Names, Principal};
use view::design::{self, Figure, Ladder, Tone};
use view::host::Error;
use view::prelude::*;
use view::{Div, Paged, Stateful};

use crate::Links;
use crate::link::{OpenLink, OpenPacket};

const QUEUE_SHOWN: usize = 4;

fn hex(network: &NetworkId) -> String {
    network.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn short(network: &NetworkId) -> String {
    let hex = hex(network);
    format!("{}…{}", &hex[..4], &hex[hex.len() - 4..])
}

fn count(links: &Paged<Listed, Links>) -> String {
    let read = links.rows().len() as u64;
    match links.goes_on() {
        true => say!(over_read, read),
        false => design::grouped(read),
    }
}

fn counted(links: &Paged<Listed, Links>) -> String {
    let read = links.rows().len() as u64;
    match links.goes_on() {
        true => say!(over_links, read),
        false => say!(links, read),
    }
}

fn holder_words(holder: &Reread<Holder>, names: &Names) -> Option<String> {
    let Some(held_by) = holder.ready() else {
        return holder.failed().map(|_| say!(not_read).into());
    };
    Some(match held_by {
        Holder::Account(number) => match names.name(&Principal::Account(*number)) {
            Some(name) => say!(name_account_number, name, number),
            None => say!(account_number, number),
        },
        Holder::Accounts(numbers) => {
            let numbers: Vec<String> = numbers.iter().map(|n| say!(account_n, n)).collect();
            say!(any_of_numbers, numbers = numbers.join(", "))
        }
        Holder::Vote => say!(validators_vote).into(),
    })
}

fn unread(what: &str, refusal: &Error) -> String {
    say!(
        what_did_not_read_message,
        what,
        message = design::sentence(refusal)
    )
}

fn reads(what: &str) -> String {
    say!(reading_what, what)
}

fn uncounted<T>(figure: Figure, what: &str, slot: &Reread<T>) -> Figure {
    match slot.failed() {
        Some(refusal) => figure.note(unread(what, refusal)),
        None => figure.note_to_come(reads(what)),
    }
}

fn unread_line<T>(
    (id, what): (&'static str, &'static str),
    slot: &Reread<T>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    if let Some(refusal) = slot.failed() {
        return refused(id, unread(what, refusal), ladder, theme, cx);
    }
    let facts = design::coming(id, reads(what), ladder, theme);
    facts.facts(design::placeholder::ROWS).build()
}

fn refused(
    id: &'static str,
    words: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let retry = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| view.read(cx));
    design::refused(id, words, ladder, theme, retry)
}

pub(crate) fn packet_key(seq: u64) -> ElementId {
    ElementId::Name(format!("crosspond-packet-{seq}").into())
}

fn result_words(receipt: &Receipt) -> (String, String, Tone) {
    match &receipt.result {
        None => (
            say!(waiting_in_text).into(),
            say!(its_run_has_not_replied).into(),
            Tone::Quiet,
        ),
        Some(Ok(bytes)) => (
            say!(done).into(),
            say!(bytes_answered, bytes = bytes.len()),
            Tone::Good,
        ),
        Some(Err(refusal)) => (
            say!(refused_in_text).into(),
            format!("{}: {}", refusal.reason, refusal.sentence),
            Tone::Danger,
        ),
    }
}

fn status_words(status: &Option<Status>) -> (String, Tone) {
    match status {
        None => (say!(no_status_kept).into(), Tone::Quiet),
        Some(Status::Pending) => (say!(pending).into(), Tone::Warning),
        Some(Status::Refused { reason }) => (say!(refused_reason, reason), Tone::Danger),
        Some(Status::Done(Ok(_))) => (say!(done).into(), Tone::Good),
        Some(Status::Done(Err(refusal))) => (
            say!(done_refused_there_sentence, sentence = refusal.sentence),
            Tone::Danger,
        ),
        Some(Status::Closed) => (say!(closed_with_its_link).into(), Tone::Quiet),
    }
}

fn block(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
}

fn section(head: Stateful<Div>) -> Div {
    div().flex().flex_col().child(head)
}

fn none(words: impl Into<SharedString>, theme: &Theme) -> Div {
    said(words, theme).pb(design::space::LG)
}

fn said(words: impl Into<SharedString>, theme: &Theme) -> Div {
    design::quiet(words, theme).px(design::space::BLOCK)
}

fn head(
    (id, title): (&'static str, &'static str),
    aside: String,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::section_head(id, title, ladder, theme).child(aside)
}

pub(crate) fn page(
    view: &Links,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let root = div()
        .id("crosspond-page")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll();
    let refusal = view.links.as_ref().and_then(|links| links.failed());
    if let Some(refusal) = refusal {
        let words = say!(
            crosspond_did_not_read_message,
            message = design::sentence(refusal)
        );
        return root.child(refused("crosspond", words, ladder, theme, cx));
    }
    let read = view.links.as_ref().filter(|links| !links.is_loading());
    let Some(links) = read else {
        let links = design::coming("crosspond-reading", say!(reading_links), ladder, theme);
        let links = links.rows(design::Lead::Icon, design::placeholder::PAGE);
        return root.child(links.build());
    };
    let listed = links_listed(view, links, ladder, theme, cx);
    let ports = ports(view, links, ladder, theme);
    let Some(open) = &view.open else {
        return root.child(listed).child(ports);
    };
    let open = open.get();
    let name = name_of(links, &open);
    root.child(listed)
        .children(row_of(view, &open, ladder, theme, cx))
        .child(queue(&open, view.tip_time, ladder, theme, cx))
        .child(receipts(&open, name, ladder, theme, cx))
        .child(ports)
}

fn name_of(links: &Paged<Listed, Links>, open: &OpenLink) -> String {
    let listed = links.rows().iter().find(|listed| listed.link == open.link);
    listed.map_or_else(
        || say!(link_link, link = open.link),
        |listed| listed.name.clone(),
    )
}

fn links_listed(
    view: &Links,
    links: &Paged<Listed, Links>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Div {
    let mut listed = section(head(
        ("crosspond-links-head", say!(links_heading)),
        count(links),
        ladder,
        theme,
    ));
    if links.rows().is_empty() {
        listed = listed.child(none(say!(no_link_to_another_network), theme));
    }
    let open = view.open_link();
    for (at, link) in links.rows().iter().enumerate() {
        let id = link.link;
        let is_open = open == Some(id);
        let (state, tone) = match link.closed {
            true => (say!(closed), Tone::Quiet),
            false => (say!(open), Tone::Good),
        };
        let network = short(&link.network);
        let letters = design::spelled(&network);
        let (caption, says) = match &link.refused {
            Some(refused) => (
                format!("{network} · {refused}"),
                say!(state_letters_do_not_get, state, refused, letters),
            ),
            None => (network, say!(state_network_letters, state, letters)),
        };
        let pick =
            cx.listener(move |view: &mut Links, _: &ClickEvent, _, cx| view.pick_link(id, cx));
        let row = design::row(
            ElementId::Name(format!("crosspond-link-{at}").into()),
            ladder,
            theme,
        )
        .min_h(ladder.row_tall)
        .when(is_open, |row| row.bg(theme.accent_soft))
        .child(
            design::row_words(design::row_title(link.name.clone(), ladder, theme))
                .child(crate::ui::caption(caption, ladder, theme)),
        )
        .child(design::status(
            ElementId::Name(format!("crosspond-link-{at}-state").into()),
            state,
            tone,
            theme,
        ));
        listed = listed.child(
            design::pressed(row, ladder)
                .role(Role::Button)
                .aria_label(say!(open_link_to_name, name = link.name))
                .aria_description(says)
                .aria_toggled(is_open.into())
                .focusable()
                .on_click(pick),
        );
    }
    if !links.goes_on() {
        return listed;
    }
    let words = match links.refused() {
        Some(refusal) => say!(more_links_did_not_read, message = design::sentence(refusal)),
        None => say!(more_links).into(),
    };
    let reads = links.is_reading_more();
    let reads = reads.then(|| design::spinner("reading", say!(reading_links), theme));
    let says = words.clone();
    let more = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| view.more_links(cx));
    let row = design::row("crosspond-links-more", ladder, theme)
        .child(design::row_words(design::row_title(words, ladder, theme)))
        .children(reads)
        .child(design::chevron(ladder, theme));
    listed.child(
        design::pressed(row, ladder)
            .role(Role::Button)
            .aria_label(say!(show_more_links))
            .aria_description(says)
            .focusable()
            .on_click(more),
    )
}

fn row_of(
    view: &Links,
    open: &OpenLink,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Vec<Div> {
    let Some(row) = open.row.ready() else {
        let line = unread_line(("crosspond-row", say!(link)), &open.row, ladder, theme, cx);
        return vec![block(theme).child(line)];
    };
    let Some(link) = row else {
        return vec![block(theme).child(said(say!(link_has_no_row), theme))];
    };
    let refused = (link.refused.as_ref()).map(|refused| not_through(refused, ladder, theme));
    let figures = figures(open, link, ladder, theme);
    let network = network(view, link, ladder, theme, cx);
    [figures, network].into_iter().chain(refused).collect()
}

fn network(view: &Links, link: &Link, ladder: &Ladder, theme: &Theme, cx: &Context<Links>) -> Div {
    let whole = hex(&link.network);
    let id = design::value_to_copy("crosspond-network", say!(networks_id), whole, ladder, theme)
        .shown(short(&link.network))
        .mono()
        .copies(&view.answers, |view| &mut view.answers, cx);
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(design::fact(say!(network), id, ladder, theme))
}

fn figures(open: &OpenLink, link: &Link, ladder: &Ladder, theme: &Theme) -> Div {
    let header = link
        .header
        .map_or_else(|| say!(none).to_owned(), design::grouped);
    let next = |id: &'static str, label: &'static str, seq| {
        design::figure(id, label, design::grouped(seq), ladder, theme)
    };
    let next_out = next("crosspond-next-out", say!(next_out), link.next_out);
    let next_out = match open.owed.ready() {
        Some(owed) if owed.goes_on => next_out.note(say!(over_rows_owed, rows = owed.rows.len())),
        Some(owed) => next_out.note(say!(rows_owed, rows = owed.rows.len())),
        None => uncounted(next_out, say!(the_queue), &open.owed),
    };
    let next_in = next("crosspond-next-in", say!(next_in), link.next_in);
    let next_in = match open.receipts.ready() {
        Some(kept) if kept.goes_on => {
            next_in.note(say!(rows_receipts_kept, rows = kept.rows.len()))
        }
        Some(kept) => {
            let receipts = say!(receipts, rows = kept.rows.len());
            next_in.note(say!(receipts_kept, receipts))
        }
        None => uncounted(next_in, say!(the_receipts), &open.receipts),
    };
    let epochs = say!(
        epochs_of_epoch_length_blocks,
        epoch_length = link.epoch_length
    );
    let cells = vec![
        design::figure(
            "crosspond-trusted",
            say!(trusted_epoch),
            design::grouped(link.trusted),
            ladder,
            theme,
        )
        .note(epochs),
        design::figure("crosspond-header", say!(header_held), header, ladder, theme)
            .note(say!(newest_block_whose_header_link)),
        next_out,
        next_in,
    ];
    crate::ui::figures(cells, ladder, theme)
}

fn not_through(refused: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let words = design::row_words(crate::ui::title(
        say!(letters_do_not_get_through, refused),
        ladder,
        theme,
    ))
    .child(crate::ui::caption(
        say!(what_last_attempt_answered),
        ladder,
        theme,
    ));
    block(theme).child(
        div()
            .flex()
            .items_center()
            .gap(design::space::MD)
            .px(design::space::BLOCK)
            .child(design::status("crosspond-refused", "", Tone::Danger, theme))
            .child(words),
    )
}

fn queue(
    open: &OpenLink,
    now: Option<u64>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Div {
    let Some(owed) = open.owed.ready() else {
        let head = head(
            ("crosspond-queue-head", say!(queue_heading)),
            String::new(),
            ladder,
            theme,
        );
        let unread = unread_line(
            ("crosspond-queue", say!(the_queue)),
            &open.owed,
            ladder,
            theme,
            cx,
        );
        return section(head).child(unread);
    };
    let aside = match open.oldest(now) {
        Some(oldest) if owed.goes_on => {
            say!(over_rows_owed_with_oldest, rows = owed.rows.len(), oldest)
        }
        Some(oldest) => say!(rows_owed_with_oldest, rows = owed.rows.len(), oldest),
        None => say!(nothing_owed).into(),
    };
    let mut queue = section(head(
        ("crosspond-queue-head", say!(queue_heading)),
        aside,
        ladder,
        theme,
    ));
    let shown = match (ladder.touch, open.queue_whole) {
        (true, false) => QUEUE_SHOWN.min(owed.rows.len()),
        _ => owed.rows.len(),
    };
    let beside = (open.packet.as_ref()).map(|open| open.get().packet.seq);
    let is_beside = !design::one_page(crate::ui::PACKET, cx);
    for packet in &owed.rows[..shown] {
        let seq = packet.seq;
        let is_open = beside == Some(seq);
        let open = cx.listener(move |view: &mut Links, _: &ClickEvent, window, cx| {
            view.in_open(cx, |open, cx| open.open_packet(seq, cx));
            let way_out = match design::one_page(crate::ui::PACKET, cx) {
                true => "crosspond-over-back",
                false => "crosspond-packet-close",
            };
            if !window.touch() {
                window.focus(way_out);
            }
        });
        let sent = design::clock(packet.sent);
        let says = say!(
            name_to_port_sent_at,
            name = packet.name,
            port = packet.port,
            sent,
            from = packet.from
        );
        let row = design::row(packet_key(seq), ladder, theme)
            .min_h(ladder.row_tall)
            .when(is_open, |row| row.bg(theme.accent_soft))
            .child(
                design::row_words(design::row_title(
                    format!("{seq} · {} · {}", packet.name, packet.port),
                    ladder,
                    theme,
                ))
                .child(crate::ui::caption(
                    say!(sent_at_sent_account_from, sent, from = packet.from),
                    ladder,
                    theme,
                )),
            )
            .child(design::chevron(ladder, theme));
        queue = queue.child(
            design::pressed(row, ladder)
                .role(Role::Button)
                .aria_label(say!(open_packet_seq, seq))
                .aria_description(says)
                .when(is_beside, |row| row.aria_toggled(is_open.into()))
                .focusable()
                .on_click(open),
        );
    }
    let more = owed.rows.len() - shown;
    if more == 0 {
        return queue;
    }
    let next = owed.rows[shown].seq;
    let whole = cx.listener(move |view: &mut Links, _: &ClickEvent, window, cx| {
        view.in_open(cx, OpenLink::show_whole_queue);
        window.focus(packet_key(next));
    });
    let row = design::row("crosspond-queue-more", ladder, theme)
        .child(design::row_words(design::row_title(
            say!(more_more, more),
            ladder,
            theme,
        )))
        .child(design::chevron(ladder, theme));
    queue.child(
        design::pressed(row, ladder)
            .role(Role::Button)
            .aria_label(say!(show_more_more_packets, more))
            .focusable()
            .on_click(whole),
    )
}

fn receipts(
    open: &OpenLink,
    from: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Div {
    let aside = say!(packets_taken_from_from, from);
    let mut receipts = section(head(
        ("crosspond-receipts-head", say!(receipts_heading)),
        aside,
        ladder,
        theme,
    ));
    let Some(kept) = open.receipts.ready() else {
        return receipts.child(unread_line(
            ("crosspond-receipts", say!(the_receipts)),
            &open.receipts,
            ladder,
            theme,
            cx,
        ));
    };
    if kept.rows.is_empty() {
        receipts = receipts.child(none(say!(no_receipt_kept), theme));
    }
    for receipt in &kept.rows {
        let (word, said, tone) = result_words(receipt);
        receipts = receipts.child(
            design::row(
                ElementId::Name(format!("crosspond-receipt-{}", receipt.seq).into()),
                ladder,
                theme,
            )
            .min_h(ladder.row_tall)
            .child(
                design::row_words(design::row_title(
                    format!("{} · {word}", receipt.seq),
                    ladder,
                    theme,
                ))
                .child(design::row_caption(said, ladder, theme)),
            )
            .child(design::status(
                ElementId::Name(format!("crosspond-receipt-{}-state", receipt.seq).into()),
                "",
                tone,
                theme,
            )),
        );
    }
    if !kept.goes_on {
        return receipts;
    }
    let caption = say!(first_rows_are_shown, rows = kept.rows.len());
    receipts.child(none(caption, theme).pt(design::space::SM))
}

fn ports(view: &Links, links: &Paged<Listed, Links>, ladder: &Ladder, theme: &Theme) -> Div {
    let aside = match links.goes_on() {
        true => say!(each_open_port_and_which, links = counted(links)),
        false => say!(each_open_port_and_links).into(),
    };
    let mut ports = section(head(
        ("crosspond-ports-head", say!(ports)),
        aside,
        ladder,
        theme,
    ));
    let mut takes: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for link in links.rows() {
        for role in &link.roles {
            takes.entry(role).or_default().push(&link.name);
        }
    }
    for (role, from) in takes {
        let id = ElementId::Name(format!("crosspond-port-{role}").into());
        let port = design::row_words(design::row_title(role.to_owned(), ladder, theme));
        let from = design::row_caption(from.join(", "), ladder, theme);
        let row = design::row(id, ladder, theme);
        ports = ports.child(match ladder.touch {
            true => row.child(port.child(from)),
            false => row.child(port).child(from),
        });
    }
    let held_by = match holder_words(&view.holder, view.accounts.names()) {
        Some(held_by) => design::row_caption(held_by, ladder, theme).into_any_element(),
        None => {
            let reading = design::reading("crosspond-holder-reading", say!(reading_holder), theme);
            reading.into_any_element()
        }
    };
    ports.child(
        design::row("crosspond-holder", ladder, theme)
            .child(design::row_words(design::row_title(
                say!(holder),
                ladder,
                theme,
            )))
            .child(held_by),
    )
}

pub(crate) fn packet(
    open: &OpenPacket,
    is_beside: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> (String, Stateful<Div>) {
    let packet = &open.packet;
    let word = "crosspond-packet-status-word";
    let stands = |(status, tone): (String, Tone)| {
        design::status(word, status, tone, theme).into_any_element()
    };
    let status = match (open.status.ready(), open.status.failed()) {
        (Some(status), _) => stands(status_words(status)),
        (None, Some(refusal)) => stands((
            say!(did_not_read_message, message = design::sentence(refusal)),
            Tone::Danger,
        )),
        (None, None) => design::reading(word, say!(reading_its_status), theme).into_any_element(),
    };
    let deadline = packet.deadline.map_or_else(
        || say!(no_deadline).to_owned(),
        |at| say!(deadline_at, at = design::clock(at)),
    );
    let via = packet
        .via
        .as_ref()
        .map_or_else(String::new, |via| say!(via_via, via));
    let fact = |id: &'static str, label: &'static str, value: String| {
        design::row(id, ladder, theme).min_h(ladder.row_tall).child(
            design::row_words(design::row_caption(label, ladder, theme))
                .child(design::row_title(value, ladder, theme)),
        )
    };
    let title = say!(packet_seq, seq = packet.seq);
    let head = is_beside.then(|| {
        let opener = packet_key(packet.seq);
        let close = cx.listener(move |view: &mut Links, _: &ClickEvent, window, cx| {
            view.in_open(cx, OpenLink::close_packet);
            window.focus(opener.clone());
        });
        let named = design::row_title(title.clone(), ladder, theme)
            .id("crosspond-packet-title")
            .role(Role::Heading)
            .aria_level(2);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(named)
            .child(
                design::button("crosspond-packet-close", say!(close), ladder, theme, close)
                    .named(say!(close_packet_seq, seq = packet.seq))
                    .small(),
            )
    });
    let drawn = div()
        .id("crosspond-packet")
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .children(head)
        .child(fact(
            "crosspond-packet-sender",
            say!(sender),
            say!(name_account_from, name = packet.name, from = packet.from),
        ))
        .child(fact(
            "crosspond-packet-port",
            say!(port),
            format!("{}{via}", packet.port),
        ))
        .child(fact(
            "crosspond-packet-sent",
            say!(sent),
            format!("{} · {deadline}", design::clock(packet.sent)),
        ))
        .child(
            design::row("crosspond-packet-status", ladder, theme)
                .min_h(ladder.row_tall)
                .child(design::row_words(design::row_caption(
                    say!(status),
                    ladder,
                    theme,
                )))
                .child(status),
        )
        .child(fact(
            "crosspond-packet-op",
            say!(op),
            say!(op_bytes_for_port, op = packet.op.len(), port = packet.port),
        ));
    (title, drawn)
}
