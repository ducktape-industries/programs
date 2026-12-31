//! What is on its way over one link: its figures, why its letters don't get through, the packets this
//! network owes over it, the receipts it keeps of what came, and a packet opened from the queue. It only
//! reads.
use crosspond_contract::{Link, Receipt, Status};
use view::design::{self, Ladder, Tone};
use view::host::Error;
use view::prelude::*;
use view::{Div, Stateful};

use crate::link::{OpenLink, OpenPacket};
use crate::{Links, words};

const QUEUE_SHOWN: usize = 4;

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

fn uncounted<T>(figure: design::Figure, what: &str, slot: &Reread<T>) -> design::Figure {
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
        let again = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
            view.in_open(cx, OpenLink::read);
        });
        return design::refused(id, unread(what, refusal), ladder, theme, again);
    }
    let facts = design::coming(id, reads(what), ladder, theme);
    facts.facts(design::placeholder::ROWS).build()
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

/// Everything on its way over the link `open`, to the network called `name`.
pub(crate) fn page(
    view: &Links,
    open: &OpenLink,
    name: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Stateful<Div> {
    let name = name.unwrap_or_else(|| say!(link_link, link = open.link));
    div()
        .id("crosspond-way-rows")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .children(row_of(view, open, ladder, theme, cx))
        .child(queue(open, view.tip_time, ladder, theme, cx))
        .child(receipts(open, name, ladder, theme, cx))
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
    let whole = abi::hex(&link.network);
    let id = design::value_to_copy("crosspond-network", say!(networks_id), whole, ladder, theme)
        .shown(words::short(&link.network))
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
    let cells = cells.into_iter().map(IntoElement::into_any_element);
    let figures = design::figures(cells.collect(), ladder);
    design::section(theme).child(figures)
}

fn not_through(refused: &str, ladder: &Ladder, theme: &Theme) -> Div {
    let words = design::row_words(design::row_title(
        say!(letters_do_not_get_through, refused),
        ladder,
        theme,
    ))
    .child(design::row_caption(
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
    for packet in &owed.rows[..shown] {
        let seq = packet.seq;
        let open = crate::ui::clicked(cx, move |view, cx| {
            view.in_open(cx, |open, cx| open.open_packet(seq, cx));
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
            .child(
                design::row_words(design::row_title(
                    format!("{seq} · {} · {}", packet.name, packet.port),
                    ladder,
                    theme,
                ))
                .child(design::row_caption(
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

/// A packet, under its title.
pub(crate) fn packet(open: &OpenPacket, ladder: &Ladder, theme: &Theme) -> (String, Stateful<Div>) {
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
    let drawn = div()
        .id("crosspond-packet")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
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
