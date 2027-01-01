//! The program: every op and query handed to its rule, and the release protocol's entry, through
//! which a linked network's release follows a channel and tells its releases.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};
use protocol::Peer;
use release_protocol::{Arrival, Bundled, Released};

use crate::checksum;
use crate::rules::{self, Publishing, Subscribing};
use crate::state::{
    ANSWERS, ARRIVALS, ASKED_OVER, ASKED_TO_BEGIN_FOR, ASKING, AUTO, BREAKS, BUNDLED_TO, BUNDLES,
    CARRIES, CAUGHT_UP_TO, CHECKSUMS, COMES_WITH, COMING, FOLLOWS, GOING, HEARD, HEARS, HELD_FOR,
    IDLE_FOLLOWERS, ISSUED, ISSUED_CHECKSUMS, LANDS, LATEST, MEETS, NEWEST, NEXT_ARRIVAL, NEXT_IN,
    NOTES, ORIGINS, PENDING, PUBLISHED, SAID_OF, SAYS, SENT_TO, SOURCES, SUBSCRIBERS, Sent,
    TOLD_GO, TOLD_TO, TURNED_DOWN, WANTED, WANTED_AUTO,
};
use crate::{
    Compared, Op, PROGRAM, Query, Reply, Ring, Wanted, bundles, coming, offered, telling, wanted,
};

pub struct Release;

impl release_protocol::Release for Release {
    fn follow(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
        telling::followed(ctx, peer, channel)
    }

    fn unfollow(ctx: &ExecCtx, peer: &Peer, channel: String) -> Result<(), Error> {
        telling::unfollowed(ctx, peer, channel)
    }

    fn released(ctx: &ExecCtx, peer: &Peer, released: Released) -> Result<Arrival, Error> {
        rules::hear(ctx)?;
        let sent = Sent {
            released,
            checksum: None,
        };
        rules::released(ctx, peer, sent)
    }

    fn origins(
        ctx: &ExecCtx,
        _: &Peer,
        codes: Vec<crate::BlobId>,
    ) -> Result<Vec<Vec<release_protocol::Issued>>, Error> {
        rules::own_releases(ctx, codes)
    }

    fn bundled(ctx: &ExecCtx, peer: &Peer, bundled: Bundled) -> Result<(), Error> {
        rules::hear(ctx)?;
        coming::bundled(ctx, peer, bundled)
    }

    fn released_with_checksum(
        ctx: &ExecCtx,
        peer: &Peer,
        released: Released,
        validators: Vec<Vec<u8>>,
        checksum: [u8; 32],
    ) -> Result<Arrival, Error> {
        rules::hear(ctx)?;
        let checksum = checksum::matching(ctx, peer.link, &released, validators, checksum)?;
        let sent = Sent {
            released,
            checksum: Some(checksum.clone()),
        };
        let taken = rules::released(ctx, peer, sent)?;
        checksum::keep_if_taken(ctx, &checksum, taken);
        Ok(taken)
    }
}

impl Program for Release {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Release: confirming_trait, notifier_trait, subscriber_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            abi::role::CROSSPOND,
            notifications_trait::NAME,
            abi::role::SCHEDULER,
            subscriptions_trait::NAME,
        ],
        halo: None,
    };

    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);
    const TABLES: &'static [::program::schema::Table] = &[
        NEXT_IN.table(),
        PUBLISHED.table(),
        NEWEST.table(),
        SUBSCRIBERS.table(),
        CARRIES.table(),
        TOLD_TO.table(),
        IDLE_FOLLOWERS.table(),
        SENT_TO.table(),
        CAUGHT_UP_TO.table(),
        ANSWERS.table(),
        FOLLOWS.table(),
        SOURCES.table(),
        NEXT_ARRIVAL.table(),
        ARRIVALS.table(),
        LATEST.table(),
        NOTES.table(),
        ISSUED.table(),
        ASKING.table(),
        ORIGINS.table(),
        ISSUED_CHECKSUMS.table(),
        CHECKSUMS.table(),
        PENDING.table(),
        TOLD_GO.table(),
        GOING.left.table(),
        GOING.waited.table(),
        AUTO.table(),
        TURNED_DOWN.table(),
        COMES_WITH.table(),
        SAYS.table(),
        BREAKS.table(),
        MEETS.table(),
        COMING.table(),
        SAID_OF.table(),
        ASKED_OVER.table(),
        BUNDLES.table(),
        BUNDLED_TO.table(),
        HELD_FOR.table(),
        ASKED_TO_BEGIN_FOR.table(),
        HEARD.table(),
        LANDS.table(),
        HEARS.table(),
        WANTED.table(),
        WANTED_AUTO.table(),
        moves::TABLES[0],
        moves::TABLES[1],
        moves::TABLES[2],
        moves::TABLES[3],
        moves::TABLES[4],
    ];

    const CROSSPOND: Option<::program::crosspond::Entry> =
        Some(protocol::entry!(Release: release_protocol));

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::begin_again(ctx, crate::upgrade::MOVES, crate::upgrade::WHAT_WAITS);
        rules::hear(ctx)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if release_contract::counts(&op) {
            identity_role::by_guard(ctx)?;
        }
        let begins_to_hear = matches!(op, Op::Hear { .. });
        if !begins_to_hear {
            rules::hear(ctx)?;
        }
        match op {
            Op::Publish {
                channel,
                what,
                note,
                source,
                tag,
            } => rules::publish(
                ctx,
                Publishing {
                    channel,
                    what,
                    note,
                    source,
                    tag,
                },
            ),
            Op::Follow {
                link,
                channel,
                auto,
                ring,
            } => rules::follow(
                ctx,
                Subscribing {
                    link,
                    channel,
                    auto,
                    ring,
                },
            ),
            Op::Unfollow { link, channel } => rules::unfollow(ctx, link, channel),
            Op::FollowNetwork {
                network,
                channel,
                auto,
                ring,
            } => wanted::follow(
                ctx,
                Wanted {
                    network,
                    channel,
                    auto,
                    ring,
                },
            ),
            Op::UnfollowNetwork { network, channel } => wanted::unfollow(ctx, &(network, channel)),
            Op::Settings {
                link,
                channel,
                auto,
                ring,
            } => {
                let ring = ring.map_or(Ring::Nobody, Ring::Account);
                rules::settings(ctx, (link, channel), Some(auto), Some(ring))
            }
            Op::SettingsEdit {
                link,
                channel,
                auto,
                ring,
            } => rules::settings(ctx, (link, channel), auto, ring),
            Op::Source {
                subject,
                link,
                channel,
            } => rules::source(ctx, subject, link, channel),
            Op::Go { arrival } => rules::go(ctx, arrival),
            Op::Withdraw { arrival } => rules::withdraw(ctx, arrival),
            Op::Send { channel, n } => telling::send(ctx, channel, n),
            Op::CatchUp { channel, link } => telling::catch_up(ctx, channel, link),
            Op::Answered {
                link,
                channel,
                delivery,
            } => rules::answered(ctx, link, channel, delivery),
            Op::Carried { arrival, carried } => rules::carried(ctx, arrival, carried),
            Op::GoLatest { after } => rules::go_latest(ctx, after),
            #[allow(deprecated)]
            Op::Settle { arrival } => rules::settle(ctx, arrival),
            Op::Taken {
                channel,
                link,
                n,
                delivery,
            } => telling::taken(ctx, (channel, link), n, delivery),
            #[allow(deprecated)]
            Op::SetEnded { arrival, ended } => rules::set_ended(ctx, arrival, ended),
            Op::Announced(activity) => {
                subscriber_trait::handed(ctx)?;
                rules::announced(ctx, &activity)
            }
            Op::Judge { arrival } => rules::judge(ctx, arrival),
            Op::JudgeRefused { arrival, refused } => rules::judge_refused(ctx, arrival, refused),
            Op::Hear { after } => rules::begin_to_hear(ctx, after),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::OriginTold {
                arrival,
                code,
                delivery,
            } => rules::origin_told(ctx, arrival, code, delivery),
            Op::Bundle { channel, note } => bundles::bundle(ctx, channel, note),
            Op::SendBundle { channel } => telling::send_bundle(ctx, channel),
            Op::AskForVotes { link, channel } => coming::ask_for_votes(ctx, link, channel),
            Op::NotAsked {
                link,
                channel,
                refused,
            } => coming::not_asked(ctx, link, channel, refused),
            Op::BundleTaken {
                channel,
                link,
                n,
                word,
                delivery: _,
            } => telling::word_taken(ctx, (channel, link), (n, word)),
            Op::AskToBeLet => rules::ask_to_be_let(ctx),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        rules::replied(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Published { channel, page } => {
                Ok(Reply::Published(rules::published(ctx, channel, &page)?))
            }
            Query::Release { channel, n } => Ok(Reply::Release(PUBLISHED.get(ctx, &(channel, n))?)),
            Query::Subscribers { channel, page } => {
                Ok(Reply::Subscribers(rules::subscribers(ctx, channel, &page)?))
            }
            Query::Follows { page } => Ok(Reply::Follows(rules::follows(ctx, &page)?)),
            Query::Sources { page } => Ok(Reply::Sources(rules::sources(ctx, &page)?)),
            Query::Arrival { n } => Ok(Reply::Arrival(ARRIVALS.get(ctx, &n)?)),
            Query::Arrivals { page } => Ok(Reply::Arrivals(rules::arrivals(ctx, &page)?)),
            Query::Notes { codes } => Ok(Reply::Notes(rules::notes(ctx, codes)?)),
            Query::Checksums { codes } => Ok(Reply::Checksums(checksum::texts(ctx, codes)?)),
            Query::Compare { code, checksum } => {
                let compared = Compared::of(code, &checksum).map_err(invalid)?;
                Ok(Reply::Compared(compared))
            }
            Query::Answers { channel, page } => {
                Ok(Reply::Answers(rules::answers(ctx, channel, &page)?))
            }
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Ok(Reply::Words(rules::words(ctx, &change.0)?.map(Box::new)))
            }
            Query::Origins { link, codes } => Ok(Reply::Origins(rules::origins(ctx, link, codes)?)),
            Query::Wanted { page } => Ok(Reply::Wanted(wanted::page(ctx, &page)?)),
            Query::Followed { network, channel } => {
                Ok(Reply::Followed(wanted::followed(ctx, network, channel)?))
            }
            Query::Followable { page } => Ok(Reply::Followable(rules::followable(ctx, &page)?)),
            Query::Coming { page } => Ok(Reply::Coming(coming::coming(ctx, &page)?)),
            Query::Latest { page, asker } => Ok(Reply::Latest(rules::latest(ctx, &page, asker)?)),
            Query::LinkPreviews(ask) => {
                let labels = store::labels::answer(ctx, ask, |path| offered::label(ctx, path))?;
                Ok(Reply::LinkPreviews(labels))
            }
            Query::LinkActions { path, reader } => {
                Ok(Reply::LinkActions(offered::actions(ctx, &path, reader)?))
            }
        }
    }
}
