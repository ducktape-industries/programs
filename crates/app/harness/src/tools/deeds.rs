//! What each op a call sends does, read once before any of them goes out: what it says and where, what
//! it sets of whoever sends it, who hears a place by it. The program it goes to says so (the trait
//! `deeds`), but for one sent by the traits `messaging` and `sealed-answers`, whose words are the same
//! whoever keeps the conversations. An op harness books does what the op in it will do. Places are spelled as the rows are.
use ::program::implements::Called;
use ::program::{Error, ProgramId, QueryCtx};
use deeds_trait::Deed;
use messaging_trait::{Address, Op as Asked, Resource, Said as Words};
use sealed_answers_trait::{AnswerSealed, Op as Encrypted};

use super::Write;
use crate::Op;

pub(crate) struct Said<'a> {
    pub(crate) at: &'a Address,
    pub(crate) message_id: &'a str,
    /// Each duck:// link in what it says.
    pub(crate) links: &'a [String],
}

/// The place an op writes in: its room, the thread, and whether it says something there.
pub(crate) type WrittenIn = (String, Option<u64>, bool);

#[derive(Default)]
pub(crate) struct Deeds {
    deeds: Vec<Deed>,
    is_booked: bool,
    /// Whether what it says is the encrypted answer of a talk.
    answers_sealed: bool,
}

impl Deeds {
    pub(crate) fn of(ctx: &QueryCtx, target: &str, payload: &[u8]) -> Result<Deeds, Error> {
        if !ctx.same_program(target, &ctx.env().program)? {
            let deeds = told(ctx, target, payload)?;
            return Ok(Deeds {
                deeds,
                is_booked: false,
                answers_sealed: encrypted(payload).is_some(),
            });
        }
        let op = abi::decode::<Op>(payload).ok();
        let deeds = match op.as_ref().and_then(Op::books) {
            Some((target, payload)) => told(ctx, target, payload)?,
            None => Vec::new(),
        };
        Ok(Deeds {
            deeds,
            is_booked: true,
            answers_sealed: false,
        })
    }

    pub(crate) fn of_each(ctx: &QueryCtx, writes: &[Write]) -> Result<Vec<Deeds>, Error> {
        let each = writes.iter();
        each.map(|write| Deeds::of(ctx, &write.target, &write.payload))
            .collect()
    }

    fn done_as_sent(&self) -> &[Deed] {
        match self.is_booked {
            true => &[],
            false => &self.deeds,
        }
    }

    /// What it says, sent now or booked for later.
    pub(crate) fn says(&self) -> Option<Said<'_>> {
        said_in(&self.deeds).next()
    }

    /// What it says as it is sent.
    pub(crate) fn says_now(&self) -> Option<Said<'_>> {
        said_in(self.done_as_sent()).next()
    }

    pub(crate) fn sets(&self) -> Option<&str> {
        self.done_as_sent().iter().find_map(|deed| match deed {
            Deed::Sets { what } => Some(what.as_str()),
            _ => None,
        })
    }

    /// The place somebody hears from now on.
    pub(crate) fn listens(&self) -> Option<&Resource> {
        self.done_as_sent().iter().find_map(|deed| match deed {
            Deed::Listens { at } => Some(&at.resource),
            _ => None,
        })
    }

    /// Nowhere for an encrypted answer, which whoever keeps the messages takes only in a talk of its agent.
    pub(crate) fn written_in(&self) -> Option<WrittenIn> {
        if self.answers_sealed {
            return None;
        }
        self.deeds.iter().find_map(|deed| match deed {
            Deed::Says { at, .. } | Deed::Rewords { thread: at } => {
                Some((crate::timelines::of(at), at.thread(), true))
            }
            Deed::Touches { at } => Some((crate::timelines::of(at), None, false)),
            Deed::Sets { .. } | Deed::Listens { .. } | Deed::AsksToSign { .. } => None,
        })
    }
}

fn said_in(deeds: &[Deed]) -> impl Iterator<Item = Said<'_>> {
    deeds.iter().filter_map(|deed| match deed {
        Deed::Says {
            at,
            message_id,
            links,
        } => Some(Said {
            at,
            message_id,
            links,
        }),
        _ => None,
    })
}

/// The ids of the messages ops post as they are sent.
pub(crate) fn posts_in(each: &[Deeds]) -> Vec<String> {
    let said = each.iter().flat_map(|deeds| said_in(deeds.done_as_sent()));
    said.map(|said| said.message_id.to_owned()).collect()
}

/// The ops an op puts before somebody to sign, each with the program it goes to.
pub(crate) fn asks_to_sign(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Result<Vec<(ProgramId, Vec<u8>)>, Error> {
    let deeds = told(ctx, target, payload)?.into_iter();
    let asked = deeds.filter_map(|deed| match deed {
        Deed::AsksToSign { ops } => Some(ops),
        _ => None,
    });
    Ok(asked.flatten().collect())
}

// harness reads its own ops itself: it is no program to ask in the middle of its own call
fn told(ctx: &QueryCtx, target: &str, payload: &[u8]) -> Result<Vec<Deed>, Error> {
    if ctx.same_program(target, &ctx.env().program)? {
        return Ok(Vec::new());
    }
    let mut deeds = match (Called::opened::<Asked, Asked>(payload), encrypted(payload)) {
        (Some(asked), _) => by_messaging(ctx, asked)?,
        (None, Some(answer)) => vec![Deed::Says {
            at: Address::of(answer.resource),
            message_id: answer.message_id,
            links: Vec::new(),
        }],
        (None, None) => deeds_trait::of(ctx, target, payload)?,
    };
    for deed in &mut deeds {
        match deed {
            Deed::Says { at, .. }
            | Deed::Rewords { thread: at }
            | Deed::Touches { at }
            | Deed::Listens { at } => *at = crate::place_names::address(ctx, at.clone())?,
            Deed::Sets { .. } | Deed::AsksToSign { .. } => {}
        }
    }
    Ok(deeds)
}

fn encrypted(payload: &[u8]) -> Option<AnswerSealed> {
    let asked = Called::opened::<Encrypted, Encrypted>(payload);
    asked.map(|Encrypted::AnswerSealed(answer)| answer)
}

fn by_messaging(ctx: &QueryCtx, asked: Asked) -> Result<Vec<Deed>, Error> {
    Ok(match asked {
        Asked::Post(post) => {
            let links = match &post.said {
                Words::Blocks(blocks) => crate::messages::links_of(blocks),
                Words::Notice { text, .. } => {
                    crate::messages::links_said(text.as_deref().unwrap_or_default())
                }
            };
            vec![Deed::Says {
                at: post.at,
                message_id: post.message_id,
                links,
            }]
        }
        Asked::Delete { message_id } => {
            let said = messaging_trait::message(ctx, message_id, None)?;
            let of = |said: messaging_trait::Message| Deed::Rewords {
                thread: crate::timelines::thread_at(
                    crate::timelines::address(&said),
                    Some(said.thread().unwrap_or(said.seq)),
                ),
            };
            said.map(of).into_iter().collect()
        }
        Asked::Listen {
            resource,
            listening,
        } => {
            let at = Address::of(resource);
            let what = "what an account hears".to_owned();
            let mut deeds = vec![Deed::Touches { at: at.clone() }, Deed::Sets { what }];
            deeds.extend(listening.then_some(Deed::Listens { at }));
            deeds
        }
        _ => Vec::new(),
    })
}
