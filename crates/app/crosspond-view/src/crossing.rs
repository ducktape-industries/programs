//! Crosspond's links: every link the ports name with its row, the open link's owed packets and
//! receipts, the ports and the holder, read from crosspond's queries while the view is open.
use std::collections::BTreeSet;

use crosspond_contract::{
    Contract as Crosspond, Holder, Link, LinkId, NetworkId, Packet, Query, Receipt, Reply, Status,
};
use view::Host;
use view::accounts::{Names, Principal};
use view::design::{self, Ladder, Tone};
use view::methods::Query as Asked;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Links;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crossing {
    pub holder: Option<Holder>,
    pub ports: Vec<(String, Vec<LinkId>)>,
    pub links: Vec<(LinkId, Option<Link>)>,
    pub open: Option<LinkId>,
    pub owed: Vec<Packet>,
    pub owed_past_the_page: bool,
    pub receipts: Vec<Receipt>,
    pub receipts_go_on: bool,
}

pub struct OpenPacket {
    pub seq: u64,
    pub status: Loadable<Option<Status>>,
}

impl Crossing {
    pub fn name_of(&self, link: &LinkId) -> String {
        self.links
            .iter()
            .find(|(id, _)| id == link)
            .and_then(|(_, row)| row.as_ref())
            .map_or_else(|| format!("link {link}"), |row| row.name.clone())
    }

    pub fn owed_count(&self) -> String {
        match self.owed_past_the_page {
            true => format!("over {}", self.owed.len()),
            false => self.owed.len().to_string(),
        }
    }

    pub fn receipt_count(&self) -> String {
        let more = if self.receipts_go_on { "+" } else { "" };
        format!("{}{more}", self.receipts.len())
    }

    pub fn open_link(&self) -> Option<(&LinkId, &Link)> {
        let open = self.open.as_ref()?;
        self.links
            .iter()
            .find(|(id, _)| id == open)
            .and_then(|(id, link)| Some((id, link.as_ref()?)))
    }
}

pub fn short(network: &NetworkId) -> String {
    let hex: String = network.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}…{}", &hex[..4], &hex[hex.len() - 4..])
}

fn unexpected(what: &str) -> Error {
    Error::new(
        "protocol",
        format!("crosspond answered {what} with another reply"),
    )
}

async fn ask(host: &Host, query: Query) -> Result<Reply, Error> {
    host.ask::<Asked<Crosspond>>(query).await
}

pub(crate) fn linked(ports: &[(String, Vec<LinkId>)]) -> Vec<LinkId> {
    let links: BTreeSet<LinkId> = ports
        .iter()
        .flat_map(|(_, from)| from.iter().copied())
        .collect();
    links.into_iter().collect()
}

async fn read_crossing(host: Host, wanted: Option<LinkId>) -> Result<Crossing, Error> {
    let Reply::Holder(holder) = ask(&host, Query::Holder).await? else {
        return Err(unexpected("Holder"));
    };
    let mut ports = Vec::new();
    let mut after = None;
    loop {
        let page = Query::Ported { after, limit: None };
        let Reply::Ported { ports: open, next } = ask(&host, page).await? else {
            return Err(unexpected("Ported"));
        };
        ports.extend(open);
        after = next;
        if after.is_none() {
            break;
        }
    }
    let mut links = Vec::new();
    for id in linked(&ports) {
        let Reply::Link(row) = ask(&host, Query::Link { link: id }).await? else {
            return Err(unexpected("Link"));
        };
        links.push((id, row));
    }
    let open = wanted
        .filter(|wanted| links.iter().any(|(id, _)| id == wanted))
        .or_else(|| links.first().map(|(id, _)| *id));
    let (owed, owed_past_the_page, receipts, receipts_go_on) = match open {
        Some(open) => {
            let Reply::Outbound {
                packets: owed,
                next,
            } = ask(
                &host,
                Query::Outbound {
                    to: open,
                    after: 0,
                    limit: None,
                },
            )
            .await?
            else {
                return Err(unexpected("Outbound"));
            };
            let kept = Query::Receipted {
                from: open,
                after: 0,
                limit: None,
            };
            let Reply::Receipted { receipts, next: on } = ask(&host, kept).await? else {
                return Err(unexpected("Receipted"));
            };
            (owed, next.is_some(), receipts, on.is_some())
        }
        None => (Vec::new(), false, Vec::new(), false),
    };
    Ok(Crossing {
        holder: Some(holder),
        ports,
        links,
        open,
        owed,
        owed_past_the_page,
        receipts,
        receipts_go_on,
    })
}

async fn read_status(host: Host, to: LinkId, seq: u64) -> Result<Option<Status>, Error> {
    match ask(&host, Query::Status { to, seq }).await? {
        Reply::Status(status) => Ok(status),
        _ => Err(unexpected("Status")),
    }
}

impl Links {
    pub(crate) fn read_crossing(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.crossing,
            |view, cx| read_crossing(cx.host(), view.link),
            Self::read_crossing,
        );
    }

    pub(crate) fn pick_link(&mut self, link: LinkId, cx: &mut Context<Self>) {
        self.link = Some(link);
        self.packet = None;
        self.read_crossing(cx);
        cx.notify();
    }

    pub(crate) fn open_packet(&mut self, to: LinkId, seq: u64, cx: &mut Context<Self>) {
        let task = cx.land(read_status(cx.host(), to, seq), move |view, answer, cx| {
            if let Some(packet) = view.packet.as_mut() {
                let is_this_packet = packet.seq == seq;
                if is_this_packet {
                    packet.status = answer.into();
                    cx.notify();
                }
            }
        });
        self.packet = Some(OpenPacket {
            seq,
            status: Loadable::Loading(task),
        });
        cx.notify();
    }

    pub(crate) fn close_packet(&mut self, cx: &mut Context<Self>) {
        if self.packet.take().is_some() {
            cx.notify();
        }
    }
}

const QUEUE_SHOWN: usize = 4;

pub(crate) fn took(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => format!("{seconds} s"),
        60..3600 => format!("{} min", seconds / 60),
        3600..86_400 => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
        _ => format!("{} d {} h", seconds / 86_400, seconds % 86_400 / 3600),
    }
}

impl Crossing {
    pub(crate) fn oldest(&self, now: Option<u64>) -> Option<String> {
        let packet = self.owed.first()?;
        let age = now.map_or_else(String::new, |now| {
            format!(
                ", sent {} before the tip",
                took(now.saturating_sub(packet.sent))
            )
        });
        Some(format!("oldest seq {}{age}", packet.seq))
    }
}

fn holder_words(crossing: &Crossing, names: &Names) -> String {
    match &crossing.holder {
        Some(Holder::Account(number)) => match names.name(&Principal::Account(*number)) {
            Some(name) => format!("{name} (account {number})"),
            None => format!("account {number}"),
        },
        Some(Holder::Accounts(numbers)) => {
            let numbers: Vec<String> = numbers.iter().map(|n| format!("account {n}")).collect();
            format!("any of {}", numbers.join(", "))
        }
        Some(Holder::Vote) => "the validators' vote alone".into(),
        None => "not read".into(),
    }
}

fn result_words(receipt: &Receipt) -> (String, String, Tone) {
    match &receipt.result {
        None => (
            "waiting".into(),
            "its run has not replied".into(),
            Tone::Quiet,
        ),
        Some(Ok(bytes)) => (
            "done".into(),
            format!("{} bytes answered", bytes.len()),
            Tone::Good,
        ),
        Some(Err(refusal)) => (
            "refused".into(),
            format!("{}: {}", refusal.reason, refusal.sentence),
            Tone::Danger,
        ),
    }
}

fn status_words(status: &Option<Status>) -> (String, Tone) {
    match status {
        None => ("no status kept".into(), Tone::Quiet),
        Some(Status::Pending) => ("pending".into(), Tone::Warning),
        Some(Status::Refused { reason }) => (format!("refused: {reason}"), Tone::Danger),
        Some(Status::Done(Ok(_))) => ("done".into(), Tone::Good),
        Some(Status::Done(Err(refusal))) => (
            format!("done, refused there: {}", refusal.sentence),
            Tone::Danger,
        ),
        Some(Status::Closed) => ("closed with its link".into(), Tone::Quiet),
    }
}

fn block(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
}

fn head(title: &str, aside: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_wrap()
        .justify_between()
        .gap(design::space::MD)
        .child(design::row_title(title.to_owned(), ladder, theme))
        .child(crate::ui::caption(aside, ladder, theme))
}

pub(crate) fn page(
    view: &Links,
    now: Option<u64>,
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
    let Some(crossing) = view.crossing.ready() else {
        let words = match view.crossing.failed() {
            Some(refusal) => format!("Crosspond did not read: {}", refusal.message),
            None => "Reading crosspond.".into(),
        };
        return root.child(block(theme).child(design::quiet(words, theme)));
    };
    let mut links = block(theme).child(head(
        "Links",
        format!(
            "{} linked through a port · holder {}",
            crossing.links.len(),
            holder_words(crossing, view.accounts.names())
        ),
        ladder,
        theme,
    ));
    if crossing.links.is_empty() {
        links = links.child(design::quiet(
            "No port takes packets from another network.",
            theme,
        ));
    }
    for (at, (id, link)) in crossing.links.iter().enumerate() {
        let id = *id;
        let is_open = crossing.open == Some(id);
        let (state, tone) = match link {
            Some(link) if link.closed => ("closed".to_owned(), Tone::Quiet),
            Some(_) => ("open".to_owned(), Tone::Good),
            None => ("not linked".to_owned(), Tone::Quiet),
        };
        let caption = match link {
            Some(link) => {
                let refused = link
                    .refused
                    .clone()
                    .unwrap_or_else(|| "no relay refused".into());
                format!("{} · {refused}", short(&link.network))
            }
            None => format!("link {id}"),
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
            design::row_words(design::row_title(crossing.name_of(&id), ladder, theme))
                .child(crate::ui::caption(caption, ladder, theme)),
        )
        .child(design::status(
            ElementId::Name(format!("crosspond-link-{at}-state").into()),
            state,
            tone,
            theme,
        ));
        links = links.child(
            design::pressed(row, ladder)
                .role(Role::Button)
                .aria_label(format!("Open the link to {}", crossing.name_of(&id)))
                .focusable()
                .on_click(pick),
        );
    }
    let mut page = root.child(links);
    let Some((open, link)) = crossing.open_link() else {
        return page.child(ports(crossing, view.accounts.names(), ladder, theme));
    };
    let open = *open;
    let header = link
        .header
        .map_or_else(|| "none".to_owned(), design::grouped);
    let figures = crate::ui::figures(
        vec![
            design::figure(
                "crosspond-trusted",
                "Trusted epoch",
                design::grouped(link.trusted),
                ladder,
                theme,
            )
            .note(format!(
                "epochs of {} blocks",
                design::grouped(link.epoch_length)
            )),
            design::figure("crosspond-header", "Header held", header, ladder, theme)
                .note("the epoch whose header the link holds"),
            design::figure(
                "crosspond-next-out",
                "Next out",
                design::grouped(link.next_out),
                ladder,
                theme,
            )
            .note(format!("{} owed", crossing.owed_count())),
            design::figure(
                "crosspond-next-in",
                "Next in",
                design::grouped(link.next_in),
                ladder,
                theme,
            )
            .note(format!("{} receipts kept", crossing.receipt_count())),
        ],
        ladder,
        theme,
    );
    page = page.child(figures);
    if let Some(refused) = &link.refused {
        page = page.child(
            block(theme).child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::MD)
                    .child(design::status("crosspond-refused", "", Tone::Danger, theme))
                    .child(
                        design::row_words(crate::ui::title(
                            format!("Letters do not get through: {refused}"),
                            ladder,
                            theme,
                        ))
                        .child(crate::ui::caption(
                            "the link's record of its last relay; crosspond keeps no history",
                            ladder,
                            theme,
                        )),
                    ),
            ),
        );
    }
    let oldest = crossing.oldest(now);
    let mut queue = block(theme).child(head(
        "Queue",
        match oldest {
            Some(oldest) => format!("{} owed · {oldest}", crossing.owed_count()),
            None => "nothing owed".into(),
        },
        ladder,
        theme,
    ));
    let listed = match (ladder.touch, view.queue_whole) {
        (true, false) => QUEUE_SHOWN.min(crossing.owed.len()),
        _ => crossing.owed.len(),
    };
    for packet in &crossing.owed[..listed] {
        let seq = packet.seq;
        let is_open = view.packet.as_ref().is_some_and(|open| open.seq == seq);
        let open = cx.listener(move |view: &mut Links, _: &ClickEvent, _, cx| {
            view.open_packet(open, seq, cx)
        });
        let row = design::row(
            ElementId::Name(format!("crosspond-packet-{seq}").into()),
            ladder,
            theme,
        )
        .min_h(ladder.row_tall)
        .when(is_open, |row| row.bg(theme.accent_soft))
        .child(
            design::row_words(design::row_title(
                format!("{seq} · {} · {}", packet.name, packet.port),
                ladder,
                theme,
            ))
            .child(crate::ui::caption(
                format!(
                    "sent at {} · account {}",
                    design::clock(packet.sent),
                    packet.from
                ),
                ladder,
                theme,
            )),
        )
        .child(design::chevron(ladder, theme));
        queue = queue.child(
            design::pressed(row, ladder)
                .role(Role::Button)
                .aria_label(format!("Open packet {seq}"))
                .focusable()
                .on_click(open),
        );
    }
    let more = crossing.owed.len() - listed;
    if more > 0 {
        let whole = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| {
            view.queue_whole = true;
            cx.notify();
        });
        let row = design::row("crosspond-queue-more", ladder, theme)
            .child(design::row_words(design::row_title(
                format!("{more} more"),
                ladder,
                theme,
            )))
            .child(design::chevron(ladder, theme));
        queue = queue.child(
            design::pressed(row, ladder)
                .role(Role::Button)
                .aria_label(format!("Show {more} more packets"))
                .focusable()
                .on_click(whole),
        );
    }
    let mut receipts = block(theme).child(head(
        "Receipts",
        format!("packets taken from {}", crossing.name_of(&open)),
        ladder,
        theme,
    ));
    if crossing.receipts.is_empty() {
        receipts = receipts.child(design::quiet("No receipt kept.", theme));
    }
    for receipt in &crossing.receipts {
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
    if crossing.receipts_go_on {
        let shown = crossing.receipts.len();
        let caption = format!("The first {shown} are shown.");
        receipts = receipts.child(design::quiet(caption, theme));
    }
    page.child(queue)
        .child(receipts)
        .child(ports(crossing, view.accounts.names(), ladder, theme))
}

fn ports(crossing: &Crossing, names: &Names, ladder: &Ladder, theme: &Theme) -> Div {
    let mut ports = block(theme).child(head(
        "Ports",
        "each open port and the links it takes from".into(),
        ladder,
        theme,
    ));
    for (role, from) in &crossing.ports {
        let from: Vec<String> = from.iter().map(|link| crossing.name_of(link)).collect();
        ports = ports.child(
            design::row(
                ElementId::Name(format!("crosspond-port-{role}").into()),
                ladder,
                theme,
            )
            .child(design::row_words(design::row_title(
                role.clone(),
                ladder,
                theme,
            )))
            .child(design::row_caption(from.join(", "), ladder, theme)),
        );
    }
    ports.child(head("Holder", holder_words(crossing, names), ladder, theme))
}

pub(crate) fn packet(
    view: &Links,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Links>,
) -> Option<(String, Stateful<Div>)> {
    let open = view.packet.as_ref()?;
    let crossing = view.crossing.ready()?;
    let packet = crossing.owed.iter().find(|packet| packet.seq == open.seq)?;
    let close = cx.listener(|view: &mut Links, _: &ClickEvent, _, cx| view.close_packet(cx));
    let status = match &open.status {
        Loadable::Ready(status) | Loadable::Reloading(status, _) => status_words(status),
        Loadable::Failed(refusal) => (format!("did not read: {}", refusal.message), Tone::Danger),
        Loadable::Idle | Loadable::Loading(_) => ("reading".into(), Tone::Quiet),
    };
    let deadline = packet.deadline.map_or_else(
        || "no deadline".to_owned(),
        |at| format!("deadline {}", design::clock(at)),
    );
    let via = packet
        .via
        .as_ref()
        .map_or_else(String::new, |via| format!(", via {via}"));
    let fact = |id: &'static str, label: &'static str, value: String| {
        design::row(id, ladder, theme).min_h(ladder.row_tall).child(
            design::row_words(design::row_caption(label, ladder, theme))
                .child(design::row_title(value, ladder, theme)),
        )
    };
    let title = format!("Packet {}", packet.seq);
    let head = (!ladder.touch).then(|| {
        div()
            .flex()
            .items_center()
            .justify_between()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .border_b_1()
            .border_color(theme.border)
            .child(design::row_title(title.clone(), ladder, theme))
            .child(design::button("crosspond-packet-close", "Close", ladder, theme, close).small())
    });
    Some((
        title,
        div()
            .id("crosspond-packet")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .children(head)
            .child(fact(
                "crosspond-packet-sender",
                "Sender",
                format!("{} · account {}", packet.name, packet.from),
            ))
            .child(fact(
                "crosspond-packet-port",
                "Port",
                format!("{}{via}", packet.port),
            ))
            .child(fact(
                "crosspond-packet-sent",
                "Sent",
                format!("{} · {deadline}", design::clock(packet.sent)),
            ))
            .child(
                design::row("crosspond-packet-status", ladder, theme)
                    .min_h(ladder.row_tall)
                    .child(design::row_words(design::row_caption(
                        "Status", ladder, theme,
                    )))
                    .child(design::status(
                        "crosspond-packet-status-word",
                        status.0,
                        status.1,
                        theme,
                    )),
            )
            .child(fact(
                "crosspond-packet-op",
                "Op",
                format!("{} bytes for {}", packet.op.len(), packet.port),
            )),
    ))
}
