//! The open link: its row, the packets this network owes over it, the receipts it keeps and the
//! packet opened from its queue, each read and refused on its own and gone when another link opens.
use crosspond_contract::{Link, LinkId, Packet, Receipt, Status, ask};
use view::prelude::*;

#[derive(PartialEq)]
pub(crate) struct Listing<T> {
    pub(crate) rows: Vec<T>,
    pub(crate) goes_on: bool,
}

impl<T> Listing<T> {
    fn of<N>((rows, next): (Vec<T>, Option<N>)) -> Self {
        Self {
            rows,
            goes_on: next.is_some(),
        }
    }
}

pub(crate) struct OpenLink {
    pub(crate) link: LinkId,
    pub(crate) row: Reread<Option<Link>>,
    pub(crate) owed: Reread<Listing<Packet>>,
    pub(crate) receipts: Reread<Listing<Receipt>>,
    pub(crate) packet: Option<Entity<OpenPacket>>,
    pub(crate) queue_whole: bool,
    pub(crate) results: design::Results,
}

pub(crate) struct OpenPacket {
    pub(crate) packet: Packet,
    pub(crate) status: Reread<Option<Status>>,
}

pub(crate) fn ask_if_refused<T>(slot: &mut Reread<T>) {
    if slot.failed().or(slot.refused()).is_some() {
        slot.ask_anew();
    }
}

impl OpenLink {
    pub(crate) fn open(link: LinkId, cx: &mut Context<Self>) -> Self {
        let mut open = Self {
            link,
            row: Reread::default(),
            owed: Reread::default(),
            receipts: Reread::default(),
            packet: None,
            queue_whole: false,
            results: design::Results::default(),
        };
        open.read(cx);
        open
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let link = self.link;
        ask_if_refused(&mut self.row);
        ask_if_refused(&mut self.owed);
        ask_if_refused(&mut self.receipts);
        cx.stand(
            self,
            |open| &mut open.row,
            ask::Link { link },
            |row| row,
            |_, _| {},
        );
        let owed = ask::Outbound {
            to: link,
            after: 0,
            limit: None,
        };
        cx.stand(
            self,
            |open| &mut open.owed,
            owed,
            Listing::of,
            Self::close_sent_packet,
        );
        let kept = ask::Receipted {
            from: link,
            after: 0,
            limit: None,
        };
        cx.stand(
            self,
            |open| &mut open.receipts,
            kept,
            Listing::of,
            |_, _| {},
        );
    }

    fn close_sent_packet(&mut self, cx: &mut Context<Self>) {
        let (Some(open), Some(owed)) = (&self.packet, self.owed.ready()) else {
            return;
        };
        let seq = open.get().packet.seq;
        let is_owed = owed.rows.iter().any(|packet| packet.seq == seq);
        if !is_owed {
            self.results.say(say!(packet_seq_left_queue, seq));
            self.close_packet(cx);
        }
    }

    pub(crate) fn open_packet(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some(owed) = self.owed.ready() else {
            return;
        };
        let packet = owed.rows.iter().find(|packet| packet.seq == seq).cloned();
        let link = self.link;
        self.packet = packet.map(|packet| cx.new(|cx| OpenPacket::open(link, packet, cx)));
        cx.notify();
    }

    pub(crate) fn close_packet(&mut self, cx: &mut Context<Self>) {
        if self.packet.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn show_whole_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_whole = true;
        cx.notify();
    }

    pub(crate) fn oldest(&self, now: Option<u64>) -> Option<String> {
        let packet = self.owed.ready()?.rows.first()?;
        let age = now.map_or_else(String::new, |now| {
            say!(sent_sent_ago, sent = took(now.saturating_sub(packet.sent)))
        });
        Some(say!(oldest_seq_seq_age, seq = packet.seq, age))
    }
}

impl OpenPacket {
    fn open(to: LinkId, packet: Packet, cx: &mut Context<Self>) -> Self {
        let seq = packet.seq;
        let mut open = Self {
            packet,
            status: Reread::default(),
        };
        cx.stand(
            &mut open,
            |open| &mut open.status,
            ask::Status { to, seq },
            |status| status,
            |_, _| {},
        );
        open
    }
}

fn took(ms: u64) -> String {
    let seconds = ms / 1000;
    match seconds {
        0..60 => say!(seconds_s, seconds),
        60..3600 => say!(seconds_min, seconds = seconds / 60),
        3600..86_400 => say!(
            hours_and_minutes,
            hours = seconds / 3600,
            minutes = seconds % 3600 / 60
        ),
        _ => say!(
            days_and_hours,
            days = seconds / 86_400,
            hours = seconds % 86_400 / 3600
        ),
    }
}
