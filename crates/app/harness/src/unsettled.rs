//! The words of an answer whose turn still goes on. Nobody can tell what an agent says on its way from
//! its answer while it writes: only the words its turn ends on are posted, and any step, call or post of
//! its own may come behind the ones written now. So they are told as words that may give way
//! (`Draft::may_give_way`), each stretch of them as a message of its own, and stand where the answer
//! will until the next ones, the answer or a post of the agent's take their place, or the agent is done.
//! A message that ends a turn early takes them away no more than a step does.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::light::LightAsk;
use crate::state::CALLS;
use crate::{Partial, Place, Said};

/// A stretch of text in one reply: where among what it said it begins, and whether the reply still
/// ends on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    pub block: u64,
    pub text: String,
    pub is_last: bool,
}

/// What something said between two texts does to the words before it.
pub(crate) enum Between {
    Nothing,
    /// They are the reply's last still, and text behind it is a stretch of its own.
    Parts,
    /// They are the reply's last no more.
    Passes,
    /// The reply ends on no words, whatever text follows.
    EndsWords,
}

/// The stretch of words a reply wrote last.
pub(crate) fn last_stretch(said: &[Said], between: fn(&Said) -> Between) -> Option<Stretch> {
    let mut last: Option<Stretch> = None;
    let mut is_parted = true;
    for (block, said) in (0u64..).zip(said) {
        let text = match said {
            Said::Text(text) | Said::Cited { text, .. } => text,
            said => {
                let behind = between(said);
                is_parted |= !matches!(behind, Between::Nothing);
                if let (Some(last), Between::Passes | Between::EndsWords) = (&mut last, &behind) {
                    last.is_last = false;
                }
                match behind {
                    Between::EndsWords => break,
                    Between::Nothing | Between::Parts | Between::Passes => continue,
                }
            }
        };
        match &mut last {
            Some(last) if !is_parted => last.text.push_str(text),
            _ if text.trim().is_empty() => {}
            _ => {
                is_parted = false;
                last = Some(Stretch {
                    block,
                    text: text.clone(),
                    is_last: true,
                });
            }
        }
    }
    last.map(|last| Stretch {
        text: last.text.trim().to_owned(),
        ..last
    })
}

/// How the words written last stand.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stands {
    /// The turn ends on them if nothing comes behind them.
    Last,
    /// Something came behind them, and nothing stands in their place yet: what they said, whole.
    Passed { said: String },
    /// A post of the agent's own stands in their place.
    Replaced,
}

/// The words of an answer a conversation wrote last: the reply and the block of it they begin at, the
/// call that posts them where the turn ends on them, and the height they are read from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unsettled {
    pub reply: u64,
    pub block: u64,
    pub call: String,
    pub from: u64,
    pub place: Option<Place>,
    pub stands: Stands,
}

pub(crate) const UNSETTLED: Map<u64, Unsettled> = Map::new("unsettled-words/");

/// The words that begin at a reply's block, read from now on.
fn begun(
    ctx: &ExecCtx,
    conversation: u64,
    ask: &LightAsk,
    (reply, block): (u64, u64),
    said: &[Said],
) -> Result<Unsettled, Error> {
    let thread = crate::agents::thread(ctx, conversation)?;
    let height = ctx.env().height;
    Ok(Unsettled {
        reply,
        block,
        call: ask.call_from(height),
        from: height,
        place: crate::light::answers_at(ctx, &thread, ask, said)?,
        stands: Stands::Last,
    })
}

/// Whether the words written last may be others by now or stand otherwise, told by the kinds of the
/// blocks behind them alone. What only makes the words longer moves nothing, so a long answer is not
/// read whole at every word of it.
fn may_have_moved(held: Option<&Unsettled>, said: &[Said], between: fn(&Said) -> Between) -> bool {
    let is_last = held.is_some_and(|held| held.stands == Stands::Last);
    let first = held.map_or(0, |held| held.block + 1);
    let behind = said.get(usize::try_from(first).unwrap_or(usize::MAX)..);
    let mut is_parted = !is_last;
    for said in behind.unwrap_or_default() {
        match between(said) {
            Between::Passes if is_last => return true,
            Between::EndsWords => return is_last,
            Between::Parts | Between::Passes => is_parted = true,
            Between::Nothing if is_parted && is_text(said) => return true,
            Between::Nothing => {}
        }
    }
    false
}

fn is_text(said: &Said) -> bool {
    matches!(said, Said::Text(_) | Said::Cited { .. })
}

/// What a reply said with what its words are told by: the texts from `first` on, and the calls that
/// may post. An event folds into a reply that holds no text of the blocks before, and what the reply's
/// steps came to, which is most of a long turn, is not read for this.
fn told(ctx: &QueryCtx, conversation: u64, said: &[Said], first: u64) -> Result<Vec<Said>, Error> {
    let mut said = said.to_vec();
    for (block, said) in (0u64..).zip(&mut said) {
        let is_told = match &*said {
            Said::ToolUse { name, .. } => crate::post_input::posts(name),
            said => block >= first && is_text(said),
        };
        if is_told {
            *crate::replies::text_mut(said) = crate::replies::block_text(ctx, conversation, block)?;
        }
    }
    Ok(said)
}

/// Takes in what a reply said so far, and answers how the words it wrote last stand where that changed.
pub(crate) fn wrote(
    ctx: &ExecCtx,
    conversation: u64,
    ask: &LightAsk,
    said: &[Said],
) -> Result<Option<Unsettled>, Error> {
    let reply = crate::replies::number(ctx, conversation)?;
    let held = UNSETTLED.get(ctx, &conversation)?;
    let held = held.filter(|held| held.reply == reply);
    let between = crate::light::between(ctx, conversation);
    if !may_have_moved(held.as_ref(), said, between) {
        return Ok(None);
    }
    let first = held.as_ref().map_or(0, |held| held.block);
    let said = told(ctx, conversation, said, first)?;
    let Some(stretch) = last_stretch(&said, between) else {
        return Ok(None);
    };
    let held = held.filter(|held| held.block == stretch.block);
    let is_known = match held.as_ref().map(|held| &held.stands) {
        Some(Stands::Last) => stretch.is_last,
        Some(Stands::Passed { .. } | Stands::Replaced) => true,
        None => false,
    };
    if is_known {
        return Ok(None);
    }
    let words = match held {
        Some(held) => held,
        None => begun(ctx, conversation, ask, (reply, stretch.block), &said)?,
    };
    let words = Unsettled {
        stands: match stretch.is_last {
            true => Stands::Last,
            false => Stands::Passed { said: stretch.text },
        },
        ..words
    };
    UNSETTLED.put(ctx, &conversation, &words);
    Ok(Some(words))
}

/// A post of the agent's own goes to `place`, said at `block` of the reply being written: it stands
/// there in the place of the words before it.
pub(crate) fn posts_behind(
    ctx: &ExecCtx,
    conversation: u64,
    block: u64,
    place: &Place,
) -> Result<(), Error> {
    let at = (crate::replies::number(ctx, conversation)?, block);
    let before = UNSETTLED.get(ctx, &conversation)?.filter(|words| {
        let is_before = (words.reply, words.block) < at;
        is_before && words.place.as_ref() == Some(place)
    });
    if let Some(mut words) = before {
        words.stands = Stands::Replaced;
        UNSETTLED.put(ctx, &conversation, &words);
    }
    Ok(())
}

/// The text of the words a reply wrote last, which only the reply itself holds while it is written.
pub(crate) fn text_of_the_last(
    ctx: &QueryCtx,
    conversation: u64,
    partial: Option<&Partial>,
) -> String {
    let said = partial.map_or(&[][..], |partial| partial.said.as_slice());
    let last = crate::light::last_stretch(ctx, conversation, said);
    last.map(|last| last.text).unwrap_or_default()
}

/// The reply that wrote them says no more. Words that nothing posts stand until others take their place,
/// whether its agent takes a step, is asked for the same again or hears something else.
pub(crate) fn reply_is_over(ctx: &ExecCtx, conversation: u64, text: String) -> Result<(), Error> {
    let Some(mut words) = written_now(ctx, conversation)? else {
        return Ok(());
    };
    let is_posted = CALLS.has(ctx, &(conversation, words.call.clone()));
    if !is_posted {
        words.stands = Stands::Passed { said: text };
        UNSETTLED.put(ctx, &conversation, &words);
    }
    Ok(())
}

pub(crate) fn go_on_in_the_next_reply(
    ctx: &ExecCtx,
    conversation: u64,
    from: u64,
) -> Result<(), Error> {
    let reply = crate::replies::number(ctx, conversation)?;
    let Some(words) = UNSETTLED.get(ctx, &conversation)? else {
        return Ok(());
    };
    let goes_on = words.reply == reply && words.block >= from;
    if goes_on {
        let words = Unsettled {
            reply: reply + 1,
            block: words.block - from,
            ..words
        };
        UNSETTLED.put(ctx, &conversation, &words);
    }
    Ok(())
}

/// Another reply, or another attempt at one, is written from here.
pub(crate) fn begins_anew(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    let partial = crate::replies::read(ctx, conversation)?;
    let text = text_of_the_last(ctx, conversation, partial.as_ref());
    reply_is_over(ctx, conversation, text)?;
    let is_posted = written_now(ctx, conversation)?.is_some();
    if is_posted {
        UNSETTLED.remove(ctx, &conversation);
    }
    Ok(())
}

/// The turn broke off and is asked on. The last it said is only that, which nobody is to read, so the
/// words before it stand on.
pub(crate) fn broke_off(
    ctx: &ExecCtx,
    conversation: u64,
    ask: &LightAsk,
    said: &[Said],
) -> Result<(), Error> {
    let before = said.split_last().map_or(said, |(_, before)| before);
    let reply = crate::replies::number(ctx, conversation)?;
    let in_this_reply = crate::light::last_stretch(ctx, conversation, before);
    let (reply, stretch) = match in_this_reply {
        Some(stretch) => (reply, stretch),
        None => match crate::turn_pages::words_before(ctx, conversation)? {
            Some(stretch) => (reply - 1, stretch),
            None => {
                UNSETTLED.remove(ctx, &conversation);
                return Ok(());
            }
        },
    };
    let at = (reply, stretch.block);
    let held = UNSETTLED.get(ctx, &conversation)?;
    let words = match held.filter(|held| (held.reply, held.block) == at) {
        Some(held) => held,
        None => begun(ctx, conversation, ask, at, said)?,
    };
    let words = Unsettled {
        stands: Stands::Passed { said: stretch.text },
        ..words
    };
    UNSETTLED.put(ctx, &conversation, &words);
    Ok(())
}

/// The answer is posted: by the call of the words it ends on, or by one of its own where it came whole.
pub(crate) fn answered(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    if written_now(ctx, conversation)?.is_none() {
        UNSETTLED.remove(ctx, &conversation);
    }
    Ok(())
}

/// Its agent is done.
pub(crate) fn let_go(ctx: &ExecCtx, conversation: u64) {
    UNSETTLED.remove(ctx, &conversation);
}

/// The words the turn ends on if nothing comes behind them.
pub(crate) fn written_now(ctx: &QueryCtx, conversation: u64) -> Result<Option<Unsettled>, Error> {
    let words = UNSETTLED.get(ctx, &conversation)?;
    Ok(words.filter(|words| words.stands == Stands::Last))
}

/// Whether somebody may have read the words written now. An encrypted talk's always were: they are
/// said past the chain, and nobody here knows whether an app of its person's shows them.
pub(crate) fn are_read(ctx: &QueryCtx, conversation: u64) -> Result<bool, Error> {
    if crate::talks::is_talk(ctx, conversation) {
        return Ok(true);
    }
    let words = written_now(ctx, conversation)?;
    Ok(words.is_some_and(|words| words.from < ctx.env().height))
}

/// Whether the words `call` would post stand yet.
pub(crate) fn stand(ctx: &QueryCtx, conversation: u64, call: &str) -> Result<bool, Error> {
    let words = UNSETTLED.get(ctx, &conversation)?;
    Ok(words.is_some_and(|words| words.call == call && words.stands != Stands::Replaced))
}

/// Words that something came behind and that stand yet: where, by which call and what they say.
pub(crate) fn passed(
    ctx: &QueryCtx,
    conversation: u64,
) -> Result<Option<(Place, String, String)>, Error> {
    let words = UNSETTLED.get(ctx, &conversation)?;
    Ok(words.and_then(|words| match words.stands {
        Stands::Passed { said } if !said.is_empty() => Some((words.place?, words.call, said)),
        Stands::Last | Stands::Passed { .. } | Stands::Replaced => None,
    }))
}
