//! What a new network opens with, its founder's to keep or throw away: the page that takes them
//! through setting up, the tutorials with two tasks to try, and the requests that wait for their yes.
//! Two frames make it, since the pages link the tasks and the requests by the numbers the first one
//! answers. A founding taken up again finds the page by the number it always has, even once removed,
//! and what the first frame made by its own words.

mod pages;
mod requests;
mod screen;
mod switches;
mod tutorials;

use abi::founding::Part;
use conversations_contract::{Op as Talk, Resource};
use hierarchy_contract::{Filing, Op as Tree, Parent, Spot};
use pages_contract::{Op as Pages, PageId, Place};
use program::Ask;
use store::things::LinkThings;
use store::{PageRequest, PageResponse};
use task_contract::{Op as Tasks, Status, TaskId};

use super::call::{self, Batch};
use super::pack::Recommended;
use super::part;
use crate::port::{Port, Refused};
use switches::Switches;
pub(super) use switches::are_known as knows_switches;

const APPROVALS: &str = approvals_contract::PROGRAM;
const CHAT: &str = chat_contract::PROGRAM;
const CONVERSATIONS: &str = conversations_contract::PROGRAM;
const CROSSPOND: &str = crosspond_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const HIERARCHY: &str = hierarchy_contract::PROGRAM;
const MODEL: &str = model_contract::PROGRAM;
const PAGES: &str = pages_contract::PROGRAM;
pub const PUSH: &str = push_contract::PROGRAM;
const TASK: &str = task_contract::PROGRAM;
pub const UPDATES: &str = "ducktape-industries/updates";

/// What it sends to and what its pages ask, beside the programs every network runs. What the pages say of
/// phone notices and of Software each stands only where their own program runs (`Day`).
pub const TAKES: [&str; 9] = [
    APPROVALS,
    CHAT,
    CONVERSATIONS,
    CROSSPOND,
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
    pub name: &'a str,
    pub node: &'a [u8],
    pub linked: Option<Recommended>,
    pub runs_push: bool,
    pub runs_updates: bool,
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

/// What the first frame made.
#[derive(Clone, Copy)]
struct Made {
    welcome: TaskId,
    picture: TaskId,
    phone: Option<u64>,
}

/// Where the pages lead.
struct Links {
    list: String,
    updates: String,
    connecting: String,
    people: String,
    letting_agents_work: String,
    models: String,
    agents: String,
    nodes: String,
    crosspond: String,
    room: String,
    welcome: String,
    picture: String,
    phone: Option<Phone>,
}

/// The request for phone notices and the page about them, where the founder is asked for them.
struct Phone {
    request: String,
    page: String,
}

impl Links {
    fn of(chain: &str, day: Day<'_>, made: Made) -> Option<Self> {
        let to = |program: &str, tail: &[&str]| ducklink::mint(chain, program, tail);
        let page = |number: PageId| to(PAGES, &[&number.to_string()]);
        let task = |number: TaskId| to(TASK, &[&number.to_string()]);
        Some(Self {
            list: page(LIST)?,
            updates: page(tutorials::UPDATES)?,
            connecting: page(tutorials::CONNECTING)?,
            people: page(tutorials::PEOPLE)?,
            letting_agents_work: page(tutorials::LETTING_AGENTS_WORK)?,
            models: match day.accounts_in_agents {
                true => to(HARNESS, &[harness_contract::AI_ACCOUNTS])?,
                false => to(MODEL, &[])?,
            },
            agents: to(HARNESS, &[])?,
            nodes: to(halo_contract::PROGRAM, &[])?,
            crosspond: to(CROSSPOND, &[])?,
            room: to(CHAT, &[super::team::room()])?,
            welcome: task(made.welcome)?,
            picture: task(made.picture)?,
            phone: match made.phone {
                Some(number) => Some(Phone {
                    request: to(APPROVALS, &[&number.to_string()])?,
                    page: page(tutorials::PHONE)?,
                }),
                None => None,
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
        let made = first_frame(port, day, &list).await?;
        let links = Links::of(&chain, day, made).ok_or_else(no_link)?;
        let switches = day
            .linked
            .map(|linked| Switches::of(&chain, day.network, linked));
        let switches = switches.map(|switches| switches.ok_or_else(no_link));
        let switches = switches.transpose()?;
        second_frame(port, day, &links, switches.as_ref(), made).await?;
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

async fn every<T, A: Ask<Reply = PageResponse<T>>>(
    port: &impl Port,
    program: &str,
    asked: impl Fn(PageRequest) -> A,
) -> Result<Vec<T>, Refused> {
    let mut held = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let read = call::asked(port, program, asked(page)).await?;
        held.extend(read.items);
        match read.next {
            Some(next) => page = PageRequest::resume(Some(next), u64::MAX),
            None => return Ok(held),
        }
    }
}

async fn first_frame(port: &impl Port, day: Day<'_>, list: &str) -> Result<Made, Refused> {
    let phone = requests::phone(day);
    let tasks = tutorials::tasks(day);
    if let Some(made) = made_before(port, day, phone.as_ref(), &tasks).await? {
        return Ok(made);
    }
    let mut batch = Batch::default();
    let tasks = tasks.map(|task| batch.add(TASK, &task.opened()));
    let phone = phone.map(|request| {
        let asked = approvals_contract::Op::AskFrom {
            target: request.target,
            why: request.why,
            signers: vec![day.founder],
            from: list.to_owned(),
        };
        batch.add(APPROVALS, &asked)
    });
    let outputs = batch.send(port).await?;
    let task = |step: usize| -> Result<TaskId, Refused> { read(TASK, &outputs[step]) };
    let request = |step: usize| -> Result<u64, Refused> { read(APPROVALS, &outputs[step]) };
    Ok(Made {
        welcome: task(tasks[0])?,
        picture: task(tasks[1])?,
        phone: phone.map(request).transpose()?,
    })
}

fn read<T: borsh::BorshDeserialize>(program: &str, output: &[u8]) -> Result<T, Refused> {
    abi::decode(output).map_err(|refusal| call::unread(program, refusal))
}

/// The first frame landed whole or not at all, so one thing of it that is missing says it never did.
async fn made_before(
    port: &impl Port,
    day: Day<'_>,
    phone: Option<&requests::Request>,
    [welcome, picture]: &[tutorials::Task; 2],
) -> Result<Option<Made>, Refused> {
    let open = |page| task_contract::ask::NewestInStatus {
        status: Status::Todo,
        page,
    };
    let open = every(port, TASK, open).await?;
    let of_the_founder = |page| approvals_contract::ask::Asked {
        by: day.founder,
        page,
    };
    let asked = every(port, APPROVALS, of_the_founder).await?;
    let task = |named: &tutorials::Task| {
        let mut open = open.iter().filter(|row| row.created.by == day.founder);
        open.find(|row| row.title == named.title).map(|row| row.id)
    };
    let request = |wanted: &requests::Request| {
        let same = asked.iter().find(|asked| asked.target == wanted.target);
        same.map(|asked| asked.n)
    };
    let made = || {
        Some(Made {
            welcome: task(welcome)?,
            picture: task(picture)?,
            phone: match phone {
                Some(wanted) => Some(request(wanted)?),
                None => None,
            },
        })
    };
    Ok(made())
}

async fn second_frame(
    port: &impl Port,
    day: Day<'_>,
    links: &Links,
    switches: Option<&Switches<'_>>,
    made: Made,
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
    let under = address(PAGES, tutorials::TASKS)?;
    let mut filings = Vec::new();
    for task in [made.welcome, made.picture] {
        filings.push(Filing {
            address: address(TASK, u64::from(task))?,
            parent: Parent::Entry(under.clone()),
            spot: Spot::Last,
        });
    }
    batch.add(HIERARCHY, &Tree::File { filings });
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

impl tutorials::Task {
    fn opened(&self) -> Tasks {
        Tasks::Open {
            title: self.title.clone(),
            owner: None,
            requester: None,
            now: self.now.clone(),
            links: Vec::new(),
            brief: self.brief.clone(),
        }
    }
}
