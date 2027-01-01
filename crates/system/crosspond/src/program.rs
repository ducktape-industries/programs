//! The program: every op and every query, each handed to its rule.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::Anyone;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::role::halo::Capability;

use crate::admit::{Joining, Proves};
use crate::queries::{
    asking, cards, carriage, claimed, connection, connections, door as door_of, every_link,
    genesis, heard, hears, holder, home, kept_out, label, link_row, link_told, linked, linked_with,
    links, low, offered, offers, open_carriages, outbound, peer_reads as peer_reads_of, ported,
    ports, position, receipted, receipts, record, relays, role_from, speaking, spoken, status,
    takes, to, trust_period, unlinked, untold, usable, waiting,
};
use crate::rules::carriage::Requesting;
use crate::rules::ends::Ran;
use crate::rules::{
    Opening, Sending, allowing, asking as asked, confirm, connecting, deciding, deliver_pictures,
    halos, hold, init, join, open, open_offered, period as set_period, relays as set_relays, repin,
    replied, send, send_for, take_genesis, take_header,
};
use crate::{Op, PROGRAM, Query, Reply, halos_key, meeting_key, switch};
use abi::carrier;

pub struct Crosspond;

/// Answers an op with the number what it asked for was given.
fn numbered(ctx: &ExecCtx, number: u64) -> Result<(), Error> {
    ctx.set_return_data(abi::encode(&number));
    Ok(())
}

impl Program for Crosspond {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Crosspond: confirming_trait, crosspond_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = crate::tools::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn anyone() -> Anyone {
        Anyone {
            queries: &[],
            rows: vec![halos_key(), meeting_key()],
        }
    }

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const DELIVERS: bool = true;

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: Some(Halo {
            grants: &[Capability::Lane, Capability::Submit],
            targets: &["blobs"],
            optional: &[Capability::Abroad, Capability::Upload],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Crosspond",
        says: "Carries messages and updates to and from linked workspaces.",
        works_for: WorksFor::Unasked,
    });

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        init(ctx, params)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::rules::open_lanes(ctx)?;
        crate::rules::reaching::cut_off(ctx)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        replied(ctx, id, outcome)
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        use carrier::crosspond::{Answer, Read};
        let answer = match read {
            carrier::Read::Crosspond(Read::Link { link }) => Answer::Link(link_row(ctx, link)?),
            carrier::Read::Crosspond(Read::To {
                network,
                after,
                limit,
            }) => {
                let (links, next) = to(ctx, network, after, limit)?;
                Answer::Linked { links, next }
            }
            other => return Err(::program::carrier_unasked(&other)),
        };
        Ok(carrier::Answer::Crosspond(answer))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Link { link } => Ok(Reply::Link(link_told(ctx, link)?)),
            Query::Outbound { to, after, limit } => {
                let (packets, next) = outbound(ctx, to, after, limit)?;
                Ok(Reply::Outbound { packets, next })
            }
            Query::Receipts { from, after } => Ok(Reply::Receipts(receipts(ctx, from, after)?)),
            Query::Receipted { from, after, limit } => {
                let (receipts, next) = receipted(ctx, from, after, limit)?;
                Ok(Reply::Receipted { receipts, next })
            }
            Query::Ported { after, limit } => {
                let (ports, next) = ported(ctx, after, limit)?;
                Ok(Reply::Ported { ports, next })
            }
            Query::RoleFrom { network, role } => {
                Ok(Reply::RoleFrom(role_from(ctx, network, role)?))
            }
            Query::LinkedWith { network } => Ok(Reply::LinkedWith(linked_with(ctx, network)?)),
            Query::Links { after, limit } => {
                let (links, next) = links(ctx, after, limit)?;
                Ok(Reply::Links { links, next })
            }
            Query::Status { to, seq } => Ok(Reply::Status(status(ctx, to, seq)?)),
            Query::Ports => Ok(Reply::Ports(ports(ctx)?)),
            Query::Home => Ok(Reply::Home(home(ctx)?)),
            Query::Linked { name, after, limit } => {
                let (links, next) = linked(ctx, &name, after, limit)?;
                Ok(Reply::Linked { links, next })
            }
            Query::To {
                network,
                after,
                limit,
            } => {
                let (links, next) = to(ctx, network, after, limit)?;
                Ok(Reply::Linked { links, next })
            }
            Query::Takes { role, after, limit } => {
                let (links, next) = takes(ctx, &role, after, limit)?;
                Ok(Reply::Linked { links, next })
            }
            Query::Untold { after, limit } => {
                let (links, next) = untold(ctx, after, limit)?;
                Ok(Reply::Linked { links, next })
            }
            Query::Holder => Ok(Reply::Holder(holder(ctx)?)),
            Query::Relays { after, limit } => {
                let (relays, next) = relays(ctx, after, limit)?;
                Ok(Reply::Relays { relays, next })
            }
            Query::Low { to } => Ok(Reply::Low(low(ctx, to)?)),
            Query::Door => Ok(Reply::Door(door_of(ctx)?)),
            Query::Halos => Ok(Reply::Halos(crate::hosts::named(ctx)?)),
            Query::Hosts { after, limit } => {
                let (hosts, next) = crate::hosts::hosts(ctx, after, limit)?;
                Ok(Reply::Hosts { hosts, next })
            }
            Query::Offered { after, limit } => {
                let (offered, next) = offered(ctx, after, limit)?;
                Ok(Reply::Offered { offered, next })
            }
            Query::Introduction => Ok(Reply::Introduction(crate::state::INTRODUCTION.get(ctx)?)),
            Query::Genesis => Ok(Reply::Genesis(genesis(ctx)?)),
            Query::PeerReads { link } => Ok(Reply::PeerReads(peer_reads_of(ctx, link)?)),
            Query::Cards { to, seq } => Ok(Reply::Cards(cards(ctx, to, seq)?)),
            Query::Waiting { link, after, limit } => {
                let (waiting, next) = waiting(ctx, link, after, limit)?;
                Ok(Reply::Waiting { waiting, next })
            }
            Query::Spoken { role } => Ok(Reply::Spoken(spoken(ctx, &role)?)),
            Query::Speaking { role } => Ok(Reply::Spoken(speaking(ctx, &role)?)),
            Query::Heard { link, role } => Ok(Reply::Spoken(heard(ctx, link, role)?)),
            Query::Hears { link, after, limit } => {
                let (hears, next) = hears(ctx, link, after, limit)?;
                Ok(Reply::Hears { hears, next })
            }
            Query::Record { role, version } => Ok(Reply::Record(record(ctx, &role, &version)?)),
            Query::Offers {
                link,
                port,
                after,
                limit,
            } => {
                let (offers, next) = offers(ctx, link, port, after, limit)?;
                Ok(Reply::Offers { offers, next })
            }
            Query::Carriage { request } => Ok(Reply::Carriage(carriage(ctx, request)?)),
            Query::Open { after, limit } => {
                let (carriages, next) = open_carriages(ctx, after, limit)?;
                Ok(Reply::Carriages { carriages, next })
            }
            Query::Claimed { key, after, limit } => {
                let (carriages, next) = claimed(ctx, key, after, limit)?;
                Ok(Reply::Carriages { carriages, next })
            }
            Query::Trust { link } => Ok(Reply::Trust(trust_period(ctx, link)?)),
            Query::Delegated { message, port } => Ok(Reply::Delegated(crate::queries::delegated(
                ctx, message, &port,
            )?)),
            Query::Meeting => Ok(Reply::Meeting(crate::state::MEETING.get(ctx)?)),
            Query::Meets { link } => Ok(Reply::Meeting(crate::state::MEETS.get(ctx, &link)?)),
            Query::Letters { link } => Ok(Reply::Letters(crate::state::LETTERS.get(ctx, &link)?)),
            Query::EveryLink { role } => Ok(Reply::EveryLink(every_link(ctx, &role)?)),
            Query::Reaching { network } => {
                Ok(Reply::Reaching(crate::state::REACHING.get(ctx, &network)?))
            }
            Query::Unlinked { network } => Ok(Reply::Unlinked(unlinked(ctx, network)?)),
            Query::Called { link } => Ok(Reply::Called(crate::called::called(ctx, link)?)),
            Query::LinkedAs {
                called,
                after,
                limit,
            } => {
                let (links, next) = crate::called::linked_as(ctx, &called, after, limit)?;
                Ok(Reply::Linked { links, next })
            }
            Query::OpenedBy { link, role } => Ok(Reply::OpenedBy(crate::queries::opened_by(
                ctx, link, &role,
            )?)),
            Query::Position => Ok(Reply::Position(position(ctx)?)),
            Query::Connections { after, limit } => {
                let (connections, next) = connections(ctx, after, limit)?;
                Ok(Reply::Connections { connections, next })
            }
            Query::Asking { after, limit } => {
                let (connections, next) = asking(ctx, after, limit)?;
                Ok(Reply::Connections { connections, next })
            }
            Query::KeptOut { after, limit } => {
                let (networks, next) = kept_out(ctx, after, limit)?;
                Ok(Reply::KeptOut { networks, next })
            }
            Query::Address => Ok(Reply::Address(connecting::address(ctx)?)),
            Query::Usable => Ok(Reply::Usable(usable(ctx)?)),
            Query::Connection { network } => {
                Ok(Reply::Connection(connection(ctx, network)?.map(Box::new)))
            }
            Query::LinkPreviews(ask) => {
                let labels = ::store::labels::answer(ctx, ask, |path| label(ctx, path))?;
                Ok(Reply::LinkPreviews(labels))
            }
            Query::LinkActions { path, reader } => {
                Ok(Reply::LinkActions(switch::actions(ctx, &path, reader)?))
            }
        }
    }
}

impl Awaiting for Crosspond {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Open {
                network,
                name,
                epoch_length,
                epoch,
                kind,
                validators,
                peer,
            } => {
                let opening = Opening {
                    network,
                    name,
                    epoch_length,
                    epoch,
                    kind,
                    validators,
                    peer,
                };
                open(&ctx, opening)
            }
            Op::Repin {
                link,
                epoch,
                kind,
                validators,
            } => repin(&ctx, link, epoch, kind, validators),
            Op::Close { link } => crate::rules::closing::close(&ctx, link),
            Op::CloseAll => crate::rules::closing::close_all(&ctx),
            Op::Decide { network, decision } => deciding::decide(&ctx, network, decision),
            Op::OpenLike { role, like } => allowing::open_like(&ctx, role, like),
            Op::Port { role, from } => allowing::port(&ctx, role, from),
            Op::SetDoor { door } => deciding::set_door(&ctx, door),
            Op::ConnectWith {
                address,
                roles,
                why,
            } => connecting::connect(&ctx, &address, roles, why),
            Op::LookAgain { network } => connecting::look_again(&ctx, network),
            Op::Accept {
                network,
                roles,
                asked: request,
            } => asked::accept(&ctx, network, roles, request),
            Op::Decline {
                network,
                asked: request,
            } => asked::decline(&ctx, network, request),
            Op::Refuse { network } => deciding::refuse(&ctx, network),
            Op::AskOwners {
                network,
                asked: request,
            } => asked::ask_owners(&ctx, network, request).await,
            Op::Voted {
                network,
                asked: request,
                brought,
            } => asked::voted(&ctx, network, request, brought),
            Op::Founded {
                network,
                name,
                genesis,
                beginning,
                links,
                header,
                halos,
                halos_proof,
            } => {
                let proves = Proves {
                    network,
                    name,
                    genesis,
                    beginning,
                    links,
                    header,
                    halos,
                    halos_proof,
                };
                connecting::founded(&ctx, proves)
            }
            Op::Declined {
                link,
                header,
                refused,
                proof,
            } => connecting::declined(&ctx, link, &header, &refused, &proof),
            Op::Unreached {
                network,
                attempt,
                why,
            } => connecting::unreached(&ctx, network, attempt, why),
            Op::Send {
                to,
                port,
                op,
                deadline,
            } => {
                let sending = Sending {
                    to,
                    port,
                    op,
                    deadline,
                    told: None,
                    about: Vec::new(),
                };
                numbered(&ctx, send(&ctx, sending).await?)
            }
            Op::SendFor {
                to,
                port,
                op,
                deadline,
                account,
                told,
            } => {
                let sending = Sending {
                    to,
                    port,
                    op,
                    deadline,
                    told,
                    about: Vec::new(),
                };
                numbered(&ctx, send_for(&ctx, sending, account).await?)
            }
            Op::SendAbout {
                to,
                port,
                op,
                deadline,
                account,
                told,
                about,
            } => {
                let sending = Sending {
                    to,
                    port,
                    op,
                    deadline,
                    told,
                    about,
                };
                numbered(&ctx, send_for(&ctx, sending, account).await?)
            }
            Op::Header { link, header } => take_header(&ctx, link, header),
            Op::Rows { link, rows } => crate::rules::proven::rows(&ctx, link, rows),
            Op::DeliverProven { link, .. }
            | Op::DeliverCarded { link, .. }
            | Op::Acked { link, .. }
            | Op::PeerReads { link, .. }
            | Op::Heard { link, .. }
            | Op::Meets { link, .. }
            | Op::Reported { link, .. }
            | Op::Stands { link, .. }
            | Op::Closed { link, .. } => crate::rules::proven::older(&ctx, link, &op),
            Op::DeliverPictures { link, pictures } => deliver_pictures(&ctx, link, pictures),
            Op::Hold { holder } => hold(&ctx, holder),
            Op::Relays { link, relays } => set_relays(&ctx, link, relays),
            op @ (Op::Join { .. } | Op::JoinFounded { .. } | Op::AskToJoin { .. }) => {
                join(&ctx, Joining::of(op)?)
            }
            Op::Door { door } => deciding::older_door(&ctx, door),
            Op::OpenDoor { roles, greeting } => deciding::open_door(&ctx, roles, greeting),
            Op::Confirm {
                link,
                peer,
                header,
                opened,
            } => confirm(&ctx, link, peer, header, opened),
            Op::Halos { halos: named } => halos(&ctx, named),
            Op::Genesis { time, epoch_length } => take_genesis(&ctx, time, epoch_length),
            Op::Reach { network, origin } => crate::rules::reaching::reach(&ctx, network, origin),
            Op::Seek { network } => crate::rules::reaching::seek(&ctx, network).await,
            Op::Introduce { .. }
            | Op::Connect { .. }
            | Op::DiscoveryFailed { .. }
            | Op::Discovered { .. } => crate::rules::carriage::unkept(
                "introduction",
                "the validators' vote links this network with one its founding offered by Reach { network, origin }, which needs no grant for the relay",
            ),
            Op::Period { link, period } => set_period(&ctx, link, period),
            Op::Link { network } => open_offered(&ctx, network),
            Op::Spoken { role } => crate::rules::carriage::spoken(&ctx, role),
            Op::Offer { link, port, blobs } => {
                crate::rules::carriage::offer(&ctx, link, port, blobs)
            }
            Op::Withdraw { link, port, blobs } => {
                crate::rules::carriage::withdraw(&ctx, link, port, blobs)
            }
            Op::Request {
                link,
                port,
                blob,
                len,
                told,
            } => {
                let requesting = Requesting {
                    link,
                    port,
                    blob,
                    len,
                    told,
                };
                numbered(&ctx, crate::rules::carriage::request(&ctx, requesting)?)
            }
            Op::Claim { request } => crate::rules::carriage::claim(&ctx, request),
            Op::Serve { .. } | Op::ServeRows { .. } => crate::rules::carriage::unkept(
                "record of a blob served",
                "a relay judges each ask by its own network's rows and writes the blob back with no op",
            ),
            Op::CarryOn => {
                crate::rules::again::look(&ctx)?;
                crate::upgrade::carry_on(&ctx)
            }
            Op::Received { request } => crate::rules::carriage::received(&ctx, request),
            Op::Failed { request, why } => crate::rules::carriage::failed(&ctx, request, why),
            Op::Cancel { request } => crate::rules::carriage::cancel(&ctx, request),
            Op::Said { .. } => crate::rules::carriage::unkept(
                "Said",
                "a role is told a link until the other end's standing shows it heard it",
            ),
            Op::Unspoken { link, role } => crate::rules::carriage::unspoken(&ctx, link, role),
            Op::Meet => crate::rules::meet(&ctx),
            Op::Written { .. } => crate::rules::carriage::unkept(
                "Written",
                "Wrote keeps the letter a halo wrote, and the other end's Closed that it was told",
            ),
            Op::Wrote {
                link,
                letter,
                stood,
            } => crate::rules::carriage::wrote(&ctx, link, letter, stood),
            Op::Letters { link, known, met } => {
                crate::rules::carriage::letters(&ctx, link, known, met)
            }
            Op::Learn { link, role } => crate::rules::learning::learn(&ctx, link, role),
            Op::Recorded {
                link,
                version,
                record,
            } => crate::rules::learning::recorded(&ctx, link, version, record),
            Op::Unrecorded { link, version } => {
                crate::rules::learning::unrecorded(&ctx, link, version)
            }
            Op::Stand { link } => crate::rules::standing::raise(&ctx, link),
            Op::Stuck { link, way, why } => crate::rules::carriage::stuck(&ctx, link, way, why),
            Op::End { link } => crate::rules::closing::end(&ctx, link),
            Op::Unpaired { link } => crate::rules::closing::unpaired(&ctx, link),
            Op::Told { link, newest } => crate::rules::carriage::told(&ctx, link, newest),
            Op::Later { message } => crate::rules::later::later(&ctx, message),
            Op::Settle { message, result } => crate::rules::later::answer(&ctx, message, result),
            Op::Run {
                link,
                seq,
                packet,
                account,
                port,
                op,
            } => {
                let ran = Ran { link, seq, packet };
                crate::rules::ends::run(&ctx, ran, account, port, op).await
            }
            Op::Ended {
                link,
                seq,
                packet,
                brought,
            } => {
                let ran = Ran { link, seq, packet };
                crate::rules::ends::ended(&ctx, ran, brought).await
            }
            Op::BringCard { account, after } => {
                crate::rules::given::bring_card(&ctx, account, after).await
            }
            Op::BringCards { link, after } => {
                crate::rules::given::bring_cards(&ctx, link, after).await
            }
            Op::Watch { link, port, told } => crate::rules::closing::watch(&ctx, link, port, told),
        }
    }
}
