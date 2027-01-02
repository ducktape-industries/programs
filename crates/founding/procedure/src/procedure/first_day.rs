//! What a new network opens with, its founder's to keep or throw away: the page that takes them
//! through setting up, the tutorials, and the request that waits for their yes. The request goes first,
//! since the page links it by the number it is answered with. A founding taken up again finds the page by
//! the number it always has, even once removed, and the request by what it asks.

mod pages;
mod pictures;
mod requests;
mod screen;
mod switches;
mod tutorials;

use abi::founding::Part;
use conversations_contract::{Op as Talk, Resource};
use hierarchy_contract::{Filing, Op as Tree, Parent, Spot};
use pages_contract::{Op as Pages, PageId, Place};
use store::PageRequest;
use store::things::LinkThings;

use super::call::{self, Batch};
use super::pack::Recommended;
use super::part;
use crate::port::{Port, Refused};
use switches::Switches;
pub(super) use switches::{
    are_known as knows_switches, is_known_for_code as knows_the_code_switch,
};

const APPROVALS: &str = approvals_contract::PROGRAM;
const CHAT: &str = chat_contract::PROGRAM;
const CONVERSATIONS: &str = conversations_contract::PROGRAM;
const CROSSPOND: &str = crosspond_contract::PROGRAM;
const FILES: &str = files_contract::PROGRAM;
pub const FORGE_SYNC: &str = forge_sync_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const HIERARCHY: &str = hierarchy_contract::PROGRAM;
const MODEL: &str = model_contract::PROGRAM;
const PAGES: &str = pages_contract::PROGRAM;
pub const PUSH: &str = push_contract::PROGRAM;
const TASK: &str = task_contract::PROGRAM;
pub const UPDATES: &str = "ducktape-industries/updates";

/// What it sends to and what its pages ask or tell of, beside the programs every network runs. What the pages
/// say of phone notices and of Software each stands only where their own program runs (`Day`).
pub const TAKES: [&str; 10] = [
    APPROVALS,
    CHAT,
    CONVERSATIONS,
    CROSSPOND,
    FILES,
    HARNESS,
    HIERARCHY,
    MODEL,
    PAGES,
    TASK,
];

/// A page's maker picks its number, and a new network has none taken.
const LIST: PageId = 100_000_000_000;

#[derive(Clone, Copy)]
pub struct Day<'a> {
    pub network: &'a str,
    pub founder: u64,
    pub node: &'a [u8],
    pub linked: Option<Recommended>,
    pub runs_push: bool,
    pub runs_updates: bool,
    /// Whether a coordinator leads people in from outside the founder's own Wi-Fi.
    pub opens_from_anywhere: bool,
    pub accounts_in_agents: bool,
}

/// A new procedure can found with a channel from before Agents had its AI accounts tab.
pub(super) async fn accounts_in_agents(port: &impl Port) -> Result<bool, Refused> {
    let asked = programs_contract::ask::CarriedBy {
        program: HARNESS.into(),
        sections: vec![program::view::MANIFEST_SECTION.into()],
    };
    let carried = call::asked_where_known(port, super::PROGRAMS, asked).await?;
    let sections = carried.flatten().unwrap_or_default();
    Ok(harness_contract::account_tab::declared(&sections))
}

struct Page {
    number: PageId,
    title: String,
    text: String,
}

/// Where the pages lead.
struct Links {
    list: String,
    first_task: String,
    track_tasks: String,
    letting_agents_work: String,
    people: String,
    talking: String,
    updates: String,
    other_providers: String,
    models: String,
    agents: String,
    nodes: String,
    crosspond: String,
    room: String,
    /// The request for phone notices, where the founder is asked for them.
    phone: Option<String>,
    /// The Software page, where the network has one.
    software: Option<String>,
}

impl Links {
    fn of(chain: &str, day: Day<'_>, phone: Option<u64>) -> Option<Self> {
        let to = |program: &str, tail: &[&str]| ducklink::mint(chain, program, tail);
        let page = |number: PageId| to(PAGES, &[&number.to_string()]);
        Some(Self {
            list: page(LIST)?,
            first_task: page(tutorials::FIRST_TASK)?,
            track_tasks: page(tutorials::TRACK_TASKS)?,
            letting_agents_work: page(tutorials::LETTING_AGENTS_WORK)?,
            people: page(tutorials::PEOPLE)?,
            talking: page(tutorials::TALKING)?,
            updates: page(tutorials::UPDATES)?,
            other_providers: page(tutorials::OTHER_PROVIDERS)?,
            models: match day.accounts_in_agents {
                true => to(HARNESS, &[harness_contract::AI_ACCOUNTS])?,
                false => to(MODEL, &[])?,
            },
            agents: to(HARNESS, &[])?,
            nodes: to(halo_contract::PROGRAM, &[])?,
            crosspond: to(CROSSPOND, &[])?,
            room: to(CHAT, &[super::team::room()])?,
            phone: match phone {
                Some(number) => Some(to(APPROVALS, &[&number.to_string()])?),
                None => None,
            },
            software: match day.runs_updates {
                true => Some(to(UPDATES, &[])?),
                false => None,
            },
        })
    }
}

/// What it makes, as the founding lists it.
pub fn parts(network: &str) -> [Part; 2] {
    [
        part("page", say!(set_up, network)),
        part("folder", say!(tutorials)),
    ]
}

/// Answers the list's link, which chief's first message gives the founder.
pub async fn leave(port: &impl Port, day: Day<'_>) -> Result<String, Refused> {
    let home = call::asked(port, CROSSPOND, crosspond_contract::ask::Home).await?;
    let no_link = || say!(no_link_names_the_network, network = day.network);
    let chain = ducklink::ChainId::of(day.network, &home).ok_or_else(no_link)?;
    let chain = chain.to_string();
    let list = ducklink::mint(&chain, PAGES, &[&LIST.to_string()]).ok_or_else(no_link)?;
    if !was_left(port).await? {
        let phone = match requests::phone(day) {
            Some(request) => Some(asked_of_the_founder(port, day, request, &list).await?),
            None => None,
        };
        let links = Links::of(&chain, day, phone).ok_or_else(no_link)?;
        let switches = day
            .linked
            .map(|linked| Switches::of(&chain, day.network, linked));
        let switches = switches.map(|switches| switches.ok_or_else(no_link));
        let switches = switches.transpose()?;
        pages_left(port, day, &links, switches.as_ref()).await?;
    }
    Ok(list)
}

async fn was_left(port: &impl Port) -> Result<bool, Refused> {
    let asked = pages_contract::ask::LinkThings(LinkThings {
        paths: vec![vec![LIST.to_string()]],
        page: PageRequest::every(),
    });
    let named = call::asked(port, PAGES, asked).await?;
    Ok(named.items.iter().any(|(_, page)| page.is_some()))
}

/// The number of the founder's request, asked once however often a founding is taken up.
async fn asked_of_the_founder(
    port: &impl Port,
    day: Day<'_>,
    request: requests::Request,
    list: &str,
) -> Result<u64, Refused> {
    if let Some(asked) = asked_before(port, day.founder, &request.target).await? {
        return Ok(asked);
    }
    let asked = approvals_contract::Op::AskFrom {
        target: request.target,
        why: request.why,
        signers: vec![day.founder],
        from: list.to_owned(),
    };
    let mut batch = Batch::default();
    let step = batch.add(APPROVALS, &asked);
    let outputs = batch.send(port).await?;
    abi::decode(&outputs[step]).map_err(|refusal| call::unread(APPROVALS, refusal))
}

async fn asked_before(
    port: &impl Port,
    by: u64,
    target: &approvals_contract::Target,
) -> Result<Option<u64>, Refused> {
    let mut page = PageRequest::every();
    loop {
        let asked = approvals_contract::ask::Asked { by, page };
        let asked = call::asked(port, APPROVALS, asked).await?;
        let mut before = asked.items.iter();
        match (before.find(|asked| asked.target == *target), asked.next) {
            (Some(same), _) => return Ok(Some(same.n)),
            (None, Some(next)) => page = PageRequest::resume(Some(next), u64::MAX),
            (None, None) => return Ok(None),
        }
    }
}

async fn pages_left(
    port: &impl Port,
    day: Day<'_>,
    links: &Links,
    switches: Option<&Switches<'_>>,
) -> Result<(), Refused> {
    let mut batch = Batch::default();
    let list = pages::list(day, links, switches);
    let first = Filing {
        address: address(PAGES, list.number)?,
        parent: Parent::Top,
        spot: Spot::First,
    };
    write(&mut batch, list);
    batch.add(
        HIERARCHY,
        &Tree::File {
            filings: vec![first],
        },
    );
    let folder = say!(tutorials).to_owned();
    let made_folder = Tree::CreateFolder {
        name: folder.clone(),
        description: say!(tutorials_about).to_owned(),
        parent: None,
        spot: Spot::Last,
    };
    batch.add(HIERARCHY, &made_folder);
    pictures::leave(port, &mut batch).await?;
    for tutorial in tutorials::pages(day, links, switches) {
        let filed = Tree::FileByPath {
            address: address(PAGES, tutorial.number)?,
            folders: vec![folder.clone()],
        };
        let unfollowed = Talk::Follow {
            resource: Resource {
                program: PAGES.to_owned(),
                kind: "page".to_owned(),
                id: tutorial.number.to_string(),
            },
            account: day.founder,
            following: false,
        };
        write(&mut batch, tutorial);
        batch.add(HIERARCHY, &filed);
        batch.add(CONVERSATIONS, &unfollowed);
    }
    batch.send(port).await.map(drop)
}

fn address(program: &str, number: u64) -> Result<String, Refused> {
    let path = ducklink::path(program, &[&number.to_string()]);
    path.ok_or_else(|| say!(no_address_in, program))
}

fn write(batch: &mut Batch, page: Page) {
    let Page {
        number: page,
        title,
        text,
    } = page;
    let made = Pages::CreatePage {
        page,
        place: Place::Shared,
        parent: None,
        title,
    };
    batch.add(PAGES, &made);
    let written = Pages::WriteMarkdown {
        page,
        parent: None,
        after: None,
        tag: 1,
        text,
    };
    batch.add(PAGES, &written);
}
