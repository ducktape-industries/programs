//! What the book answers: the kernel, which runs a block by it, and whoever asks the role.
use abi::kernel::programs::{Read, Reply as Told, Waiting};
use abi::open::Later;
use abi::{BlobId, Roles};
use program::crosspond::{self, Spoken, versions_in};
use program::source::{self, Source};
use program::{Error, ProgramId, QueryCtx, section};
use programs_role::{
    Built, CarriedSections, CodeSection, Course, Entry, Filled, Open, PageRequest, Pending,
    Provenance, Query, Reply, Section, SectionLayout, Sectioned, UnderName, Which, is_office,
    unread,
};
use store::LISTED;

use crate::book::{Book, Line, has_landed};
use crate::rules::{brings, brought, read};

pub fn the_kernel(ctx: &QueryCtx, asked: Read) -> Result<Told, Error> {
    let book = read(ctx)?;
    Ok(match asked {
        Read::At(height) => Told::Programs(programs(&book.taken_in(height))),
        Read::Roles => {
            let then = book.taken_in(ctx.env().height);
            Told::Roles(then.roles.into_iter().collect())
        }
        Read::Hooks(height) => {
            let then = book.taken_in(height);
            let hears = then.lines.iter().filter(|line| line.hears_all);
            Told::Hooks(hears.map(|line| line.name().clone()).collect())
        }
        Read::Renames(height) => Told::Renames(renames(&book.taken_in(height))),
        Read::Lands(height) => Told::Lands(lands(&book, height)),
        Read::Prepared(codes) => {
            let signed = codes.into_iter().map(|code| {
                let keys = book.prepared.get(&code).into_iter().flatten();
                brings(&book, code).then(|| keys.cloned().collect())
            });
            Told::Prepared(signed.collect())
        }
        Read::Waiting(after) => {
            let mut waiting: Vec<Waiting> = to_prepare(&book);
            waiting.retain(|waits| after.as_ref().is_none_or(|after| waits.place > *after));
            waiting.truncate(LISTED as usize);
            Told::Waiting(waiting)
        }
        Read::AsOne(_) => Told::AsOne(Vec::new()),
        other => return Err(program::kernel_unasked(&other)),
    })
}

/// The block something lands in next, from `height` on, of what the kernel does not have wait.
fn lands(book: &Book, height: u64) -> Option<u64> {
    let mut ready = book.ready(height).into_iter();
    if ready.any(|at| !book.made[at].taken_up) {
        return Some(height);
    }
    let waiting = book.waiting().into_iter();
    let due = waiting.map(|at| book.made[at].course.height);
    due.filter(|due| *due > height).min()
}

fn to_prepare(book: &Book) -> Vec<Waiting> {
    let waiting = book.waiting().into_iter();
    let waiting = waiting.filter_map(|at| {
        let course = &book.made[at].course;
        let since = course.asked.map_or(0, |asked| asked.height);
        Some(Waiting {
            place: (since, course.height, course.change.program().to_owned()),
            code: brought(&course.change)?,
            by: course.by,
        })
    });
    let mut waiting: Vec<Waiting> = waiting.collect();
    waiting.sort_by(|one, other| one.place.cmp(&other.place));
    waiting
}

fn programs(book: &Book) -> Vec<Entry> {
    let runs = book.lines.iter().filter_map(|line| line.program.clone());
    runs.collect()
}

fn renames(book: &Book) -> Vec<(ProgramId, ProgramId)> {
    let runs = |line: &&Line| line.code().is_some();
    let lines = book.lines.iter().filter(runs);
    let had = lines.flat_map(|line| {
        let before = line.names.iter().skip(1);
        before.map(|before| (before.clone(), line.name().clone()))
    });
    had.collect()
}

pub fn whoever_asks(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let height = ctx.env().height;
    let book = read(ctx)?.shown_without(&unread(ctx)?);
    let code_of = |entry: &Entry| (entry.program.clone(), entry.code);
    Ok(match query {
        Query::Scheduled { page } => {
            let waiting = book.waiting().into_iter();
            let waiting: Vec<Pending> = waiting.map(|at| book.pending(at)).collect();
            let listing = page.listing(ctx, PageRequest::scope_of(&"scheduled"))?;
            Reply::Scheduled(listing.slice(&waiting)?)
        }
        Query::Program(name) => {
            let entry = book.line(&name).and_then(|line| line.program.clone());
            Reply::Program { height, entry }
        }
        Query::Roles => {
            let offices = filled(ctx, &book)
                .into_iter()
                .filter(|filled| filled.office);
            let offices = offices.map(|filled| (filled.role, filled.program));
            Reply::Roles(offices.collect::<Roles>())
        }
        Query::Roster => Reply::Roster {
            height,
            programs: programs(&book),
            views: book.lines.iter().filter_map(Line::shows).collect(),
        },
        Query::Sources => {
            let built = programs(&book).into_iter().map(|entry| Built {
                source: provenance(ctx, entry.code),
                program: entry.program,
                code: entry.code,
            });
            let programs = built.collect();
            Reply::Sources { height, programs }
        }
        Query::Renames(height) => Reply::Renames(renames(&book.as_of(height))),
        Query::Sections { page } => {
            let runs: Vec<_> = programs(&book).iter().map(code_of).collect();
            let listing = page.listing(ctx, PageRequest::scope_of(&"sections"))?;
            let laid = listing.slice(&runs)?.map(|(program, code)| Sectioned {
                program,
                code,
                layout: layout(ctx, code),
            });
            Reply::Sections(laid)
        }
        Query::MayUpdate { account } => Reply::MayUpdate(book.lets.get(&account).copied()),
        Query::Filled => Reply::Filled(filled(ctx, &book)),
        Query::Names { names, at_height } => {
            let then = at_height.map_or_else(|| book.clone(), |height| book.as_of(height));
            let named = names.into_iter().map(|name| named(&book, &then, name));
            Reply::Names(named.map(|name| Open::of(&name)).collect())
        }
        Query::Changes { of, page } => {
            let mut over = book.over();
            let courses: Vec<&Course> = match of {
                Which::Waiting => {
                    let waiting = book.waiting().into_iter();
                    waiting.map(|at| &book.made[at].course).collect()
                }
                Which::Landed => {
                    over.retain(|course| has_landed(course));
                    over
                }
                Which::Unlanded => {
                    over.retain(|course| !has_landed(course));
                    over
                }
            };
            let listing = page.listing(ctx, PageRequest::scope_of(&of))?;
            Reply::Changes {
                as_one: false,
                page: listing.slice(&courses)?.map(Open::of).into(),
            }
        }
        Query::Carries {
            programs: asked,
            sections,
            page,
        } => {
            let line = |name: &ProgramId| book.line(name).and_then(|line| line.program.clone());
            let runs: Vec<_> = match asked.is_empty() {
                true => programs(&book).iter().map(code_of).collect(),
                false => {
                    let asked = asked.iter().filter_map(line);
                    asked.map(|entry| code_of(&entry)).collect()
                }
            };
            let listing = page.listing(ctx, PageRequest::scope_of(&(asked, &sections)))?;
            let carried = listing
                .slice(&runs)?
                .map(|(program, code)| CarriedSections {
                    program,
                    sections: sections.iter().map(|name| holds(ctx, code, name)).collect(),
                });
            Reply::Carries(carried.into())
        }
    })
}

/// A name as it stands now, but for what runs there, which is as `then` has it.
fn named(book: &Book, then: &Book, asked: ProgramId) -> UnderName {
    let line = then.line(&asked);
    let held = book.line(&asked);
    let moves = |at: &usize| held.is_some_and(|line| book.moves(*at, line.name()));
    let waiting = book.waiting().into_iter().filter(moves);
    UnderName {
        names: line.map_or_else(|| vec![asked.clone()], |line| line.names.clone()),
        program: line.and_then(|line| line.program.clone()),
        view: line.and_then(Line::shows),
        waits: waiting.map(|at| book.pending(at)).collect(),
        holder: held.map(|line| line.holder.clone()),
        makes_names: None,
        before: held.and_then(|line| line.before.clone()),
        hears_all: line.is_some_and(|line| line.hears_all),
        brought: Later(held.and_then(|line| book.brought(line))),
    }
}

fn filled(ctx: &QueryCtx, book: &Book) -> Vec<Filled> {
    let filled = book.roles.iter().map(|(role, program)| Filled {
        role: role.clone(),
        program: program.clone(),
        office: is_office(role, || speaks(ctx, book.code(program), role)),
    });
    filled.collect()
}

fn speaks(ctx: &QueryCtx, code: Option<BlobId>, role: &str) -> bool {
    let read = |code| section::read(ctx, code, crosspond::SECTION).ok().flatten();
    let spoken = code.and_then(read);
    let spoken = spoken.and_then(|spoken| abi::decode::<Spoken>(&spoken).ok());
    spoken.is_some_and(|spoken| !versions_in(spoken, role).is_empty())
}

/// What a code says it was built from.
pub fn provenance(ctx: &QueryCtx, code: BlobId) -> Provenance {
    match holds(ctx, code, source::SECTION) {
        Section::Read(stamp) => match abi::decode::<Source>(&stamp) {
            Ok(source) => Provenance::Commit(source),
            Err(_) => Provenance::Unread("its stamp is no repository and commit".to_owned()),
        },
        Section::Absent => Provenance::Unstamped,
        Section::Unread(why) => Provenance::Unread(why),
    }
}

fn holds(ctx: &QueryCtx, code: BlobId, name: &str) -> Section {
    match section::read(ctx, code, name) {
        Ok(Some(payload)) => Section::Read(payload),
        Ok(None) => Section::Absent,
        Err(why) => Section::Unread(why.message),
    }
}

fn layout(ctx: &QueryCtx, code: BlobId) -> SectionLayout {
    let lies = |custom: section::Custom| CodeSection {
        name: custom.name,
        offset: custom.offset,
        len: custom.len,
    };
    match section::list(ctx, code) {
        Ok(Some(customs)) => SectionLayout::Module(customs.into_iter().map(lies).collect()),
        Ok(None) => SectionLayout::NoModule,
        Err(why) => SectionLayout::Unread(why.message),
    }
}
