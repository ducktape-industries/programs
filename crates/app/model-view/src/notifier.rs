//! The notifier of model, which the app runs whether or not the page is open: it tells the words of each
//! round that an agent of this person's asks in a talk nobody on the network reads (`talks`), for as long
//! as the chain says that the computer which answers it has them from nobody.
use std::collections::BTreeMap;

use model_contract::ask::OwnRounds;
use model_contract::talk::OwnRound;
use view::prelude::*;
use view::{Notifier, Whence};

use crate::talks::{Opened, Telling};

/// Whose words this app tells, on which network, and the name model runs as there.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Seat {
    chain: String,
    account: u64,
    program: String,
}

impl Seat {
    fn of(session: &Session) -> Option<Seat> {
        let chain = session.chain_id.clone();
        let account = session.account.filter(|_| !chain.is_empty())?;
        let program = session.runs_as(model_contract::PROGRAM).to_owned();
        Some(Seat {
            chain,
            account,
            program,
        })
    }
}

/// A call and one attempt at it, and which of its words are told ([`Telling::upto`]).
type Attempt = (u64, u64, Option<u64>);

#[derive(Default)]
pub struct TellsTalks {
    seat: Option<Seat>,
    rounds: Option<Task<()>>,
    /// Each attempt whose words the computer lacks.
    telling: BTreeMap<Attempt, Task<()>>,
    opened: Opened,
}

impl Notifier for TellsTalks {
    const NAME: &'static str = crate::sentences::ai_accounts.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Chain,
        Capability::Program,
        Capability::Blob,
        Capability::Lane,
        Capability::Device,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |tells, session, cx| match session {
            Ok(session) => tells.seated(Seat::of(&session), cx),
            Err(refused) => log(&cx.host(), "the session", &refused),
        })
        .detach();
        Self::default()
    }
}

impl TellsTalks {
    fn seated(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        if self.seat == seat {
            return;
        }
        *self = Self::default();
        self.rounds = seat.as_ref().map(|seat| follows(seat.account, cx));
        self.seat = seat;
    }

    fn asked(&mut self, rounds: Vec<OwnRound>, cx: &mut Context<Self>) {
        let mut before = std::mem::take(&mut self.telling);
        for round in rounds {
            let Some(at) = round.attempt().filter(|_| !round.is_told) else {
                continue;
            };
            let attempt = (at.call, at.turn, Telling::upto(&round));
            let telling = before.remove(&attempt);
            let telling = telling.or_else(|| self.tells(round, cx));
            self.telling
                .extend(telling.map(|telling| (attempt, telling)));
        }
    }

    fn tells(&self, round: OwnRound, cx: &mut Context<Self>) -> Option<Task<()>> {
        let telling = Telling {
            host: cx.host(),
            program: self.seat.as_ref()?.program.clone(),
            at: round.attempt()?,
            node: round.at.as_ref()?.node.clone(),
            round,
            opened: self.opened.clone(),
        };
        let host = cx.host();
        Some(cx.spawn(async move |_, _| {
            if let Err(why) = telling.tells().await {
                log(&host, "telling an agent's round", &why.into());
            }
        }))
    }
}

fn follows(person: u64, cx: &mut Context<TellsTalks>) -> Task<()> {
    cx.keep_with_whence(
        move |_, reading| rounds(reading.host(), person),
        |tells, rounds, whence, cx| match (rounds, whence) {
            (Ok(rounds), Whence::Node) => tells.asked(rounds, cx),
            (Ok(_), Whence::Memory) => {}
            (Err(refused), _) => log(&cx.host(), "the rounds of this person's agents", &refused),
        },
    )
}

/// None on an app from before it could ask another program's code, or hear a lane.
async fn rounds(host: Host, person: u64) -> Result<Vec<OwnRound>, Error> {
    let app = host.hosted().await.unwrap_or_default();
    if ![FollowLane::KIND, AskDevice::KIND]
        .iter()
        .all(|kind| app.has(kind))
    {
        return Ok(Vec::new());
    }
    let rounds = host.query_all(|page| OwnRounds { person, page }).await?;
    Ok(rounds.iter().filter_map(|round| round.read()).collect())
}

fn log(host: &Host, what: &str, refused: &Error) {
    let name = TellsTalks::NAME;
    host.log(format!("{name}: {what} refused: {refused}"));
}
