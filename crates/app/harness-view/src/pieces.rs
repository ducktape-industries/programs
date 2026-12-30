//! What one agent's tokens went to: its conversations over some hours, those at one thing summed as
//! one piece of work, the one that took the most first, and the first few of them named.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{ModelPrice, PageRequest, Place, Summed, Usage, UsageFacet, UsageFacets};
use view::accounts::Principal;
use view::prelude::*;
use working_view::Kinds;

use crate::places::{Opening, shown_by};
use crate::read::{RoomNames, Rooms, accounts_of, name_rooms, room_of};
use crate::tokens::{Span, Sum, Unit, at_one_price};
use crate::work::About;

const PAGE: u64 = 500;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    pub chain: String,
    pub agent: u64,
    pub span: Span,
    /// The hour under way, whose conversations are asked apart since they alone still move.
    pub latest: u64,
    pub unit: Unit,
    pub prices: Vec<ModelPrice>,
    pub first: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub key: String,
    pub icon: &'static str,
    pub title: String,
    /// Where the thing it is about opens; what is about no thing opens as its conversation.
    pub link: Option<String>,
    pub conversation: u64,
    pub sum: Sum,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pieces {
    pub agent: u64,
    pub span: Span,
    pub unit: Unit,
    pub named: Vec<Piece>,
    pub left: usize,
}

/// What each conversation used in some hours: how many calls it made, and their tokens.
type Spent = BTreeMap<u64, (u64, Usage)>;

fn spend(spent: &mut Spent, conversation: u64, calls: u64, usage: &Usage) {
    let (all_calls, whole) = spent.entry(conversation).or_default();
    *all_calls += calls;
    whole.input += usage.input;
    whole.output += usage.output;
    whole.cache_read += usage.cache_read;
    whole.cache_write += usage.cache_write;
}

async fn over(host: &Host, agent: u64, hours: Span) -> Result<Spent, Error> {
    let Span { from, to } = hours;
    let (mut spent, mut after) = (Spent::new(), None);
    loop {
        let asked = harness_contract::ask::UsageStats {
            agent,
            from,
            to,
            facets: UsageFacets::Conversations,
            step: None,
            spreads: None,
            page: PageRequest::resume(after, u64::MAX),
        };
        let read = host.query(asked).await?.rows;
        for row in read.items {
            if let UsageFacet::Conversation { conversation } = row.facet {
                let calls = row.stat.responses + row.stat.summaries;
                spend(&mut spent, conversation, calls, &row.stat.usage);
            }
        }
        match read.next {
            None => return Ok(spent),
            next => after = next,
        }
    }
}

async fn under_way(host: &Host, agent: u64, hour: Span) -> Result<Spent, Error> {
    let rows = host.query_all(|page| harness_contract::ask::UsageThreadHours {
        agent,
        from: hour.from,
        to: hour.to,
        page,
    });
    let mut spent = Spent::new();
    for row in rows.await? {
        let Summed { calls, usage } = row.summed;
        spend(&mut spent, row.conversation, calls, &usage);
    }
    Ok(spent)
}

/// What was used in each stretch of the hours asked for through which no price changes, by the hour
/// it begins at: in tokens there is nothing to part them by.
async fn spent(host: &Host, asked: &Asked) -> Result<Vec<(u64, Spent)>, Error> {
    let Asked {
        agent,
        span,
        latest,
        unit,
        ..
    } = *asked;
    let past = Span {
        from: span.from,
        to: span.to.min(latest),
    };
    let prices: &[ModelPrice] = match unit {
        Unit::Tokens => &[],
        Unit::Dollars => asked.prices.as_slice(),
    };
    let stretches = at_one_price(past, prices).into_iter();
    let each = stretches.map(|hours| async move {
        let spent = over(host, agent, hours).await?;
        Ok::<_, Error>((hours.from, spent))
    });
    let mut each = futures::future::try_join_all(each).await?;
    if span.holds(latest) {
        let now = under_way(host, agent, Span::hour(latest)).await?;
        each.push((latest, now));
    }
    for (_, spent) in &mut each {
        spent.retain(|_, (_, usage)| crate::tokens::all(usage) > 0);
    }
    Ok(each)
}

/// The provider and model each of these conversations keeps, the provider by the word its prices go by.
/// The newest come first, so no page past the oldest of them is asked.
async fn models(
    host: &Host,
    agent: u64,
    of: impl Iterator<Item = u64>,
) -> Result<BTreeMap<u64, (String, String)>, Error> {
    let mut left: BTreeSet<u64> = of.collect();
    let (mut models, mut after) = (BTreeMap::new(), None);
    let mut words: BTreeMap<String, String> = BTreeMap::new();
    while !left.is_empty() {
        let asked = harness_contract::ask::ConversationModels {
            agent,
            page: PageRequest {
                after,
                limit: Some(PAGE),
            },
        };
        let read = host.query(asked).await?;
        for row in read.items {
            let Some(kept) = row.kept.filter(|_| left.remove(&row.thread)) else {
                continue;
            };
            let provider = kept.provider;
            let word = match words.get(&provider) {
                Some(word) => word.clone(),
                None => {
                    let word = accounts_of(host, provider.clone()).await?;
                    let word = word.unwrap_or_else(|| provider.clone());
                    words.insert(provider, word.clone());
                    word
                }
            };
            models.insert(row.thread, (word, kept.model));
        }
        match read.next {
            None => break,
            next => after = next,
        }
    }
    Ok(models)
}

async fn places(host: &Host, conversations: Vec<u64>) -> Result<BTreeMap<u64, Place>, Error> {
    if conversations.is_empty() {
        return Ok(BTreeMap::new());
    }
    let placed = host.query_all(|page| harness_contract::ask::OpenedAt {
        conversations: conversations.clone(),
        page,
    });
    let placed = placed.await?.into_iter().filter_map(|at| {
        let place = Place::at(&at.channel?, None).ok()?;
        Some((at.conversation, place))
    });
    Ok(placed.collect())
}

/// One thing's conversations summed, with the one of them that took the most.
struct Gathered {
    sum: Sum,
    most: u64,
    lead: u64,
    place: Option<Place>,
}

/// The two who speak in a direct room: what one of them says there is not another's to open.
fn between(place: &Place) -> Option<(u64, u64)> {
    rooms_trait::direct::peers(&room_of(place.clone())?)
}

async fn spoken_with(host: &Host, agent: u64, place: &Place) -> Option<String> {
    let (one, two) = between(place)?;
    let other = if one == agent { two } else { one };
    let names = view::accounts::named(host, [other]).await.ok()?;
    Some(say!(
        dm_other,
        other = names.member(&Principal::Account(other))
    ))
}

/// A room by its name or whom it is with, a thing by its own title, and what is neither by what it
/// says it is about, which is asked of that one alone.
async fn title(
    host: &Host,
    agent: u64,
    gathered: &Gathered,
    rooms: &RoomNames,
    opening: Option<Opening>,
) -> String {
    let room = gathered.place.clone().and_then(room_of);
    if let Some(name) = room.and_then(|room| rooms.get(&room)) {
        return format!("#{name}");
    }
    if let Some(place) = &gathered.place
        && let Some(with) = spoken_with(host, agent, place).await
    {
        return with;
    }
    let is_said = |said: &String| !said.trim().is_empty();
    if let Some(title) = opening.and_then(|opening| opening.title).filter(is_said) {
        return title;
    }
    let thread = gathered.lead;
    let topic = host.query(harness_contract::ask::Topic { thread }).await;
    let topic = topic.ok().flatten().filter(is_said);
    topic.unwrap_or_else(|| say!(conversation_thread, thread))
}

async fn piece(
    host: &Host,
    asked: &Asked,
    (rooms, kinds): (&RoomNames, &Kinds),
    about: About,
    gathered: Gathered,
) -> Piece {
    let place = gathered.place.as_ref();
    let opening = match place {
        Some(place) => Opening::of(host, &place.whole()).await.ok().flatten(),
        None => None,
    };
    let is_direct = place.and_then(between).is_some();
    let opens = opening.as_ref().filter(|_| !is_direct);
    let keeper = host.seated(rooms_trait::NAME).await.ok().flatten();
    let shown_by = place.map(|place| shown_by(place, keeper.as_deref()));
    Piece {
        key: about.key(),
        icon: shown_by.map_or("message-square", |program| kinds.icon(&program)),
        link: opens.and_then(|opening| opening.link(&asked.chain)),
        title: title(host, asked.agent, &gathered, rooms, opening).await,
        conversation: gathered.lead,
        sum: gathered.sum,
    }
}

pub(crate) async fn pieces(host: Host, rooms: Rooms, asked: Asked) -> Result<Pieces, Error> {
    let Asked {
        agent, span, unit, ..
    } = asked;
    let spent = spent(&host, &asked).await?;
    let spenders = spent.iter().flat_map(|(_, spent)| spent.keys().copied());
    let spenders: BTreeSet<u64> = spenders.collect();
    let models = async {
        match unit {
            Unit::Tokens => Ok(BTreeMap::new()),
            Unit::Dollars => models(&host, agent, spenders.iter().copied()).await,
        }
    };
    let conversations = spenders.iter().copied().collect();
    let (models, places) = futures::try_join!(models, places(&host, conversations))?;
    let mut of_each: BTreeMap<u64, Sum> = BTreeMap::new();
    for (from, spent) in &spent {
        for (conversation, (calls, usage)) in spent {
            let price = models.get(conversation).and_then(|(provider, model)| {
                ModelPrice::at(&asked.prices, provider, model, *from)
            });
            let its = of_each.entry(*conversation).or_default();
            its.take(*calls, usage, price);
        }
    }
    let mut gathered: BTreeMap<About, Gathered> = BTreeMap::new();
    for (conversation, its) in of_each {
        let place = places.get(&conversation);
        let about = match place {
            Some(place) => About::Resource(place.resource().key()),
            None => About::Conversation(conversation),
        };
        let all = gathered.entry(about).or_insert_with(|| Gathered {
            sum: Sum::default(),
            most: 0,
            lead: conversation,
            place: place.cloned(),
        });
        all.sum.add(&its);
        if its.tokens() > all.most {
            all.most = its.tokens();
            all.lead = conversation;
        }
    }
    let mut ranked: Vec<(About, Gathered)> = gathered.into_iter().collect();
    ranked.sort_by_key(|(_, all)| std::cmp::Reverse((all.sum.much(unit), all.sum.tokens())));
    let left = ranked.len().saturating_sub(asked.first);
    ranked.truncate(asked.first);
    let placed = ranked.iter().filter_map(|(_, all)| all.place.clone());
    let (named, kinds) = futures::join!(name_rooms(&host, &rooms, placed), Kinds::read(&host));
    let (named, kinds) = (named.unwrap_or_default(), kinds.unwrap_or_default());
    let ranked = ranked.into_iter();
    let ranked = ranked.map(|(about, all)| piece(&host, &asked, (&named, &kinds), about, all));
    let named = futures::future::join_all(ranked).await;
    Ok(Pieces {
        agent,
        span,
        unit,
        named,
        left,
    })
}
