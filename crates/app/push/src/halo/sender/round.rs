//! What goes in one batch, and one batch at a time: the relay keeps the last number it took of a sender,
//! so a batch goes only once the relay is done with the one before, and one that failed is handed again
//! first, under its own number. What is due meanwhile stays where it is found: the notices in the record,
//! what was seen under `seen/`, and the rest in `Left`.
use std::collections::BTreeMap;

use push_contract::{PURPOSE, Saw, SeenAt};

use super::*;
use crate::Op;
use crate::batch::Batch;
use crate::halo::cards::{Moves, Moving, moves};
use crate::halo::hosted::{land, secret};
use crate::halo::stream::Page;
use crate::seen::Said;

const LEFT: &str = "left";

/// What is due and found nowhere else once the run that was told of it ends: the accounts whose
/// enrollments moved or whose wait ended, with the alert it ended through, and the cards that are to move.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(super) struct Left {
    pub(super) accounts: BTreeMap<u64, Option<u64>>,
    pub(super) cards: Moving,
}

impl Left {
    fn with(mut self, came: Left) -> Self {
        for (account, waited) in came.accounts {
            let through = self.accounts.entry(account).or_default();
            *through = (*through).max(waited);
        }
        self.cards.extend(came.cards);
        self
    }
}

/// One page of what is due.
struct Round {
    through: u64,
    addressed: Vec<Addressed>,
    /// Of the accounts in `Left`, those it takes.
    accounts: Vec<u64>,
    seen: Vec<SeenAt>,
    cards: Moves,
}

/// The sender in one run: where it stands and by what it sends.
struct Sender {
    place: Place,
    followed: Followed,
    route: Routed,
    grant: Authority,
    left: Left,
}

/// Sends what is due and what `came`, as far as the relay is done with what went before. None while this
/// node cannot send: then it passes all of it by.
pub(super) async fn forward(ctx: &Ctx, came: Left) -> Result<Option<Place>, Error> {
    ctx.call_raw(HOLD, []).await?;
    let mut place = placed(ctx).await?;
    let before: Left = kept(ctx, LEFT).await?.unwrap_or_default();
    let Some((route, grant)) = sending(ctx).await? else {
        place.through = head(ctx, &place.record)?;
        place.unanswered = None;
        passed_on(ctx, &place).await?;
        stays(ctx, &before, Left::default()).await?;
        return Ok(None);
    };
    let mut sender = Sender {
        followed: followed(ctx, &place).await?,
        place,
        route,
        grant,
        left: before.clone().with(came),
    };
    sender.settle(ctx).await?;
    while sender.place.unanswered.is_none() {
        let Some(round) = sender.next(ctx).await? else {
            break;
        };
        sender.goes(ctx, round).await?;
    }
    stays(ctx, &before, sender.left).await?;
    Ok(Some(sender.place))
}

async fn stays(ctx: &Ctx, before: &Left, left: Left) -> Result<(), Error> {
    match left == *before {
        true => Ok(()),
        false => keep(ctx, LEFT, &left).await,
    }
}

async fn say(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let push = &ctx.env().program;
    land(ctx, push, abi::encode(op)).await.map(drop)
}

async fn has_a_phone(ctx: &Ctx, account: u64) -> Result<bool, Error> {
    let page = PageRequest::first(1);
    match query(ctx, Query::Devices { account, page }).await? {
        Reply::Devices(found) => Ok(!found.items.is_empty()),
        _ => Err(wrong_state("push answered Devices with another reply")),
    }
}

impl Sender {
    /// The batch it handed last, by what became of it: gone where the relay is done with it or its route
    /// is, handed again where it failed or never landed, and waited for while it is on its way. A computer
    /// that never answers says nothing of it, so it is handed again too, once, for each notice that comes to
    /// a phone meanwhile: another computer may be asked then.
    async fn settle(&mut self, ctx: &Ctx) -> Result<(), Error> {
        let Some(built) = &self.place.unanswered else {
            return Ok(());
        };
        let header = &built.signed.header;
        let is_for_this_route =
            header.destination == self.route.relay.key && header.path == self.grant.path;
        let handed = HANDED.row_of(ctx, &ctx.env().program)?;
        let its_try = handed
            .filter(|handed| handed.key == self.route.key && handed.sequence == header.sequence);
        let is_over = its_try
            .as_ref()
            .is_some_and(|its| its.stands == Stands::Over);
        if !is_for_this_route || is_over {
            self.place.unanswered = None;
            return keep(ctx, PLACE, &self.place).await;
        }
        let waits = match its_try {
            Some(its) if its.stands == Stands::Out => !self.is_another_due(ctx, its.at).await?,
            _ => false,
        };
        match waits {
            true => Ok(()),
            false => self.hand(ctx).await,
        }
    }

    /// Whether the record told a phone anything since the block of the newest try, of its last page alone.
    async fn is_another_due(&self, ctx: &Ctx, tried: u64) -> Result<bool, Error> {
        let source = &self.followed.record;
        let head = head(ctx, source)?;
        let last_page = head.saturating_sub(u64::from(MAX_PAGE));
        let scan = Range::prefix(CHANGES.prefix())
            .after(CHANGES.key(&self.place.through.max(last_page)))
            .limit(u64::from(MAX_PAGE));
        for (_, change) in CHANGES.rows_of(ctx, source, scan)? {
            if change.height < tried {
                continue;
            }
            let account = change.recipient;
            let due = noted(ctx, source, change)?.due();
            let is_told = matches!(due, Some(Due::Notice | Due::Ring { .. }));
            if is_told && has_a_phone(ctx, account).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn hand(&self, ctx: &Ctx) -> Result<(), Error> {
        let Some(built) = self.place.unanswered.clone() else {
            return Ok(());
        };
        let op = Op::SendBatch {
            signed: built.signed,
            body: built.body,
            wakes: built.wakes,
        };
        say(ctx, &op).await
    }

    /// What was seen is read before the head of the record, so that no alert is seen that the round does
    /// not know yet.
    async fn next(&self, ctx: &Ctx) -> Result<Option<Round>, Error> {
        let source = &self.followed.record;
        let after = self.place.through;
        let a_page = Range::prefix(SEEN.prefix()).limit(u64::from(MAX_PAGE));
        let said = SEEN.rows_of(ctx, &ctx.env().program, a_page)?;
        let head = head(ctx, source)?;
        let page = match after < head {
            true => Page::after(after, noted_after(ctx, source, after, head)?)?,
            false => Page::default(),
        };
        let through = page.through.max(after);
        let mut news: BTreeMap<u64, News> = BTreeMap::new();
        for (account, due) in page.recipients {
            news.entry(account).or_default().due = due;
        }
        let mut accounts = Vec::new();
        for (account, waited) in self.left.accounts.iter().take(MAX_PAGE as usize) {
            news.entry(*account).or_default().waited = *waited;
            accounts.push(*account);
        }
        let mut seen = Vec::new();
        let is_read_to_the_head = through >= head;
        for ((account, order), Said { key, sealed }) in said {
            if is_read_to_the_head {
                let saw = Saw::of(&opened(ctx, &sealed).await?.unwrap_or_default());
                news.entry(account).or_default().seen.push((key, saw));
                seen.push(SeenAt { account, order });
            }
        }
        let is_nothing_due = through == after
            && accounts.is_empty()
            && seen.is_empty()
            && self.left.cards.is_empty();
        if is_nothing_due {
            return Ok(None);
        }
        let requests =
            (news.into_iter()).map(|(account, news)| addressed(ctx, &self.followed, account, news));
        let addressed: Vec<Addressed> =
            all(requests).await.into_iter().collect::<Result<_, _>>()?;
        let wakes: usize = addressed.iter().map(|one| one.sent.len()).sum();
        let room = (MAX_PAGE as usize).saturating_sub(wakes);
        Ok(Some(Round {
            through,
            addressed,
            accounts,
            seen,
            cards: moves(ctx, &self.left.cards, room).await?,
        }))
    }

    async fn goes(&mut self, ctx: &Ctx, round: Round) -> Result<(), Error> {
        let mut sent = Vec::new();
        let mut marks = Vec::new();
        let mut waits = Vec::new();
        let mut devices = Vec::new();
        for one in round.addressed {
            sent.extend(one.sent);
            marks.extend(one.mark);
            waits.extend(one.waits);
            devices.extend(one.unread);
        }
        sent.extend(round.cards.sent);
        let wakes_a_device = !sent.is_empty();
        if !waits.is_empty() {
            say(ctx, &Op::Wait { waits }).await?;
        }
        self.place.through = round.through;
        self.place.marks = marks;
        if wakes_a_device {
            self.build(ctx, sent).await?;
        }
        keep(ctx, PLACE, &self.place).await?;
        if wakes_a_device {
            self.hand(ctx).await?;
        }
        mark(ctx, &mut self.place).await?;
        if !devices.is_empty() {
            say(ctx, &Op::DropDevices { devices }).await?;
        }
        if !round.seen.is_empty() {
            say(ctx, &Op::DropSeen { seen: round.seen }).await?;
        }
        if !round.cards.never.is_empty() {
            let cards = round.cards.never;
            say(ctx, &Op::DropCards { cards }).await?;
        }
        for account in round.accounts {
            self.left.accounts.remove(&account);
        }
        self.left.cards = round.cards.left;
        Ok(())
    }

    async fn build(&mut self, ctx: &Ctx, sent: Vec<Sent>) -> Result<(), Error> {
        let place = &mut self.place;
        place.batches = (place.batches.checked_add(1))
            .ok_or_else(|| wrong_state("push batch sequence exhausted"))?;
        let (wakes, letters): (Vec<Retired>, Vec<Wake>) = sent.into_iter().unzip();
        let batch = Batch {
            path: self.grant.path.clone(),
            destination: self.route.relay.key,
            sequence: place.batches,
            wakes: letters,
        };
        let (header, body) = batch.parts(ctx);
        let sign = SecretAsk::Sign {
            purpose: PURPOSE.into(),
            message: abi::encode(&header),
        };
        let signature: Vec<u8> = secret(ctx, sign).await?;
        place.unanswered = Some(Built {
            signed: Signed { header, signature },
            body,
            wakes,
        });
        Ok(())
    }
}
