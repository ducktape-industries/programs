//! A talk whose words this computer was told (`talking`). One run has them, in its memory alone, from the
//! block that says so (`model::TOLD_ON`) until the chain says that they are no more this computer's. It asks
//! at each block what of the talk is given to this computer, answers that and has what it answers beside the
//! rest from then on, and what the person says meanwhile once an app told it. No app has to be there for any
//! round after. Where one holds words it was not told, it lets go, and that round is told whole.
//!
//! The run that was told the words is another one each time, which hands them over by a file: under a key of
//! its own, which stands on the chain sealed to this computer, and removed as it is read. The chain names
//! every file of a talk (`model::FILES`) until this computer says that it removed them, so one that nobody
//! took is found by whoever lets go of the talk, and after a restart by its row alone.
use std::collections::BTreeSet;
use std::rc::Rc;

use abi::role::halo::FollowAsk;
use contract::talk::{Called, Check, Due, Now, OwnAsk, Text, Told};
use contract::{Ask, Attempt, Op, Query, Reply};
use program::{Ctx, Error, all, code, decoded, invalid, unexpected_reply};
use seal::segments;
use sealed_words::Held;
use sha2::{Digest, Sha256};

use crate::reply::Replying;
use crate::sealing::Sealing;
use crate::speaking::Speaking;
use crate::words::Words;
use crate::{RESTARTED, answer, hosted, lookups};

pub(crate) const FOLLOWED: u32 = 5;

pub(crate) type Writes = Vec<(Vec<u8>, Option<Vec<u8>>)>;

/// Why the words a row says this computer has are in no file any more.
#[derive(Clone)]
pub(crate) enum Without {
    /// The run of the code before took them, and goes on with them.
    HeldAlready,
    /// The run that had them is gone.
    Lost,
    Broke(String),
}

/// A talk by what the chain knows its words here by.
#[derive(Clone)]
pub(crate) struct Talk {
    node: Vec<u8>,
    called: Called,
    since: u64,
}

/// The words of a talk, and the checks of those that nobody can tell any more.
#[derive(Clone)]
pub(crate) struct Known {
    pub(crate) held: Rc<Held>,
    pub(crate) gone: Rc<BTreeSet<Check>>,
}

impl Known {
    fn of(Told { texts, gone }: Told) -> Known {
        Known {
            held: Rc::new(sealed_words::held(&texts)),
            gone: Rc::new(gone.into_iter().collect()),
        }
    }

    fn learns(&mut self, Told { texts, gone }: Told) {
        Rc::make_mut(&mut self.held).extend(sealed_words::held(&texts));
        Rc::make_mut(&mut self.gone).extend(gone);
    }

    fn learns_its_own(&mut self, said: &[Text]) {
        Rc::make_mut(&mut self.held).extend(sealed_words::held(said));
    }
}

pub(crate) fn following(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![
            model::TOLD_ON.prefix_of(&node.to_vec()).start,
            model::FILES.prefix_of(&node.to_vec()).start,
        ],
    }
}

fn file(key: &[u8]) -> String {
    format!("talk-{}", abi::hex(&Sha256::digest(key)))
}

fn unread(refused: seal::Refused) -> Error {
    invalid(format!("the words of a talk: {refused:?}"))
}

/// Hands `told` on to the run that answers by it. Where another app told the same before, that one's words
/// stand and these go.
pub(crate) async fn handed(
    ctx: &Ctx,
    node: &[u8],
    (attempt, upto): (Attempt, Option<u64>),
    told: &[u8],
) -> Result<(), Error> {
    let drawn = hosted::drawn(ctx).await?;
    let key = hosted::sealed_here(ctx, node, drawn.to_vec()).await?;
    let file = file(&key);
    let kept = segments::seal(&drawn, 0, true, told).map_err(unread)?;
    hosted::keep(ctx, &file, kept).await?;
    let told = Op::OwnTold { attempt, key, upto };
    let Err(refused) = hosted::land(ctx, &told).await else {
        return Ok(());
    };
    hosted::forget(ctx, &file).await?;
    match refused.code == code::WRONG_STATE {
        true => Ok(()),
        false => Err(refused),
    }
}

async fn taken(ctx: &Ctx, key: Vec<u8>) -> Result<Option<Told>, Error> {
    let file = file(&key);
    let Some(kept) = hosted::secret(ctx, &file).await? else {
        return Ok(None);
    };
    hosted::forget(ctx, &file).await?;
    let key = hosted::opened(ctx, key).await?;
    let key = key
        .try_into()
        .map_err(|_| invalid("the key of a talk's words has another length"))?;
    let told = segments::open(&key, 0, true, &kept).map_err(unread)?;
    decoded(contract::PROGRAM, "Told", &told).map(Some)
}

impl Talk {
    /// How it stands for this computer at a block no lower than `height`.
    async fn now(&self, ctx: &Ctx, height: u64) -> Result<Now, Error> {
        let program = ctx.env().program.clone();
        let (agent, talk) = self.called.clone();
        let asked = Query::OwnDue {
            node: self.node.clone(),
            agent,
            talk,
            since: self.since,
        };
        match hosted::asked_from(ctx, height, &program, &asked).await? {
            Reply::OwnDue(now) => Ok(now),
            other => Err(unexpected_reply(&program, "OwnDue", &other)),
        }
    }

    /// `attempt` as it stands a block later. None once it is over.
    pub(crate) async fn later(&self, ctx: &Ctx, attempt: &Attempt) -> Result<Option<Due>, Error> {
        let now = self.now(ctx, ctx.env().height + 1).await?;
        Ok(now
            .due
            .into_iter()
            .flatten()
            .find(|due| due.attempt == *attempt))
    }

    /// Removes each file of the talk that lies here still and says that this computer has nothing of it. What
    /// it was told while it said so is named after, and goes the same way.
    async fn lets_go(&self, ctx: &Ctx) -> Result<(), Error> {
        loop {
            let Now { files, .. } = self.now(ctx, ctx.env().height).await?;
            if files.is_empty() {
                return Ok(());
            }
            for key in &files {
                hosted::forget(ctx, &file(key)).await?;
            }
            let (agent, talk) = self.called.clone();
            let lets_go = Op::OwnForgotten {
                agent,
                talk,
                since: self.since,
                files: files.len() as u64,
            };
            hosted::land(ctx, &lets_go).await?;
        }
    }

    /// Lets go of the words before it ends what was to be answered by them: whoever asked asks again by
    /// then, and finds nobody who has them.
    async fn ends(&self, ctx: &Ctx, without: Without) -> Result<(), Error> {
        let why = match without {
            Without::HeldAlready => return Ok(()),
            Without::Lost => None,
            Without::Broke(why) => Some(why),
        };
        let Now { due, .. } = self.now(ctx, ctx.env().height).await?;
        self.lets_go(ctx).await?;
        let ended = due.into_iter().flatten().map(async |Due { attempt, .. }| {
            let mut replying = Replying::new(attempt, false);
            match why.clone() {
                Some(why) => replying.broke(ctx, why).await,
                None => replying.lost(ctx, RESTARTED.to_owned()).await,
            }
        });
        all(ended).await.into_iter().collect()
    }

    /// Answers by the words it has, `told` first, until the chain says that they are no more this computer's
    /// or a round holds words it was not told.
    async fn goes_on(&self, ctx: &Ctx, told: Told, mut now: Now) -> Result<(), Error> {
        let mut known = Known::of(told);
        let mut begun = BTreeSet::new();
        let mut took = 1;
        let mut lacks = false;
        while let Some(due) = now.due.filter(|_| !lacks) {
            for key in now.files.into_iter().skip(took) {
                took += 1;
                if let Some(told) = taken(ctx, key).await? {
                    known.learns(told);
                }
            }
            let is_new = |due: &Due| begun.insert((due.attempt.call, due.attempt.turn));
            let due: Vec<Due> = due.into_iter().filter(is_new).collect();
            let is_quiet = due.is_empty();
            let rounds = due.into_iter().map(|due| self.answers(ctx, due, &known));
            for said in all(rounds).await {
                match said? {
                    Some(said) => known.learns_its_own(&said),
                    None => lacks = true,
                }
            }
            let from = ctx.env().height + u64::from(is_quiet);
            now = self.now(ctx, from).await?;
        }
        self.lets_go(ctx).await
    }

    /// Answers a round, and says what stands encrypted in the answer. None where the round holds words this
    /// computer was not told.
    async fn answers(
        &self,
        ctx: &Ctx,
        Due {
            call,
            attempt,
            under,
        }: Due,
        known: &Known,
    ) -> Result<Option<Vec<Text>>, Error> {
        let ask: Ask = decoded(contract::PROGRAM, "Ask", &call.ask)?;
        let Some(OwnAsk { own, looks_up }) = ask.own.0.clone() else {
            return Err(invalid("a round of a talk has its words encrypted"));
        };
        let body = answer::parts(ctx, &ask).await;
        let words = Words::of(own.clone(), known.clone(), hosted::drawn(ctx).await?);
        let lacks = match (&looks_up, &body) {
            (Some(lookup), _) => words.lacks(&lookup.input),
            (None, Ok(body)) => words.lacks(&String::from_utf8_lossy(body)),
            (None, Err(_)) => false,
        };
        if lacks {
            return Ok(None);
        }
        crate::takes(ctx, &call, &ask);
        let mut replying = Replying::new(attempt.clone(), false);
        let sealing = match Sealing::of(self.clone(), &attempt, &own, under) {
            Ok(sealing) => sealing,
            Err(why) => {
                replying.failed(ctx, why.message).await?;
                return Ok(Some(Vec::new()));
            }
        };
        let speaking = Speaking::encrypted(ctx, &attempt, &own, &sealing).await?;
        replying.tells(words, sealing, speaking);
        let answered = match looks_up {
            Some(lookup) => lookups::answered(ctx, &call.requester, &lookup, &mut replying).await,
            None => answer::answer(ctx, &call, (&ask, body), &mut replying).await,
        };
        crate::ended(ctx, &call, &mut replying, answered).await?;
        Ok(Some(replying.said()))
    }
}

/// Whether the words the talk began with were here to go on by.
async fn went_on(ctx: &Ctx, talk: &Talk) -> Result<bool, Error> {
    let now = talk.now(ctx, talk.since).await?;
    let Some(first) = now.files.first().cloned() else {
        return Ok(false);
    };
    let Some(told) = taken(ctx, first).await? else {
        return Ok(false);
    };
    talk.goes_on(ctx, told, now).await.map(|()| true)
}

async fn held(ctx: &Ctx, talk: Talk, without: Without) -> Result<(), Error> {
    if let Without::Broke(_) = without {
        return talk.ends(ctx, without).await;
    }
    match went_on(ctx, &talk).await {
        Ok(true) => Ok(()),
        Ok(false) => talk.ends(ctx, without).await,
        Err(why) => talk.ends(ctx, Without::Broke(why.message)).await,
    }
}

/// Takes up the talks this computer was told, each until its words are another's or nobody's. What it was
/// told of one since goes to the run that has it.
pub(crate) async fn told(ctx: &Ctx, writes: Writes, without: Without) -> Result<(), Error> {
    let mut talks = Vec::new();
    for (key, row) in writes {
        let Some(row) = row.filter(|_| model::TOLD_ON.owns(&key)) else {
            continue;
        };
        let (node, called) = model::TOLD_ON.key_of(&key)?;
        let talk = Talk {
            node,
            called,
            since: decoded(contract::PROGRAM, "TOLD_ON", &row)?,
        };
        talks.push(held(ctx, talk, without.clone()));
    }
    all(talks).await.into_iter().collect()
}

/// Takes up every talk of which a file may lie here still, as this computer starts: also those that ended or
/// went to another meanwhile.
pub(crate) async fn found(ctx: &Ctx, rows: Vec<Vec<u8>>) -> Result<(), Error> {
    let mut talks = Vec::new();
    for key in rows.iter().filter(|key| model::FILES.owns(key)) {
        let (node, called, since) = model::FILES.key_of(key)?;
        let talk = Talk {
            node,
            called,
            since,
        };
        talks.push(held(ctx, talk, Without::Lost));
    }
    all(talks).await.into_iter().collect()
}
