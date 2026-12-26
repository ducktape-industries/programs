//! The link_ends contract: what ends a wait on what each of a program's own duck:// link paths names,
//! for whoever is about to wait there. A program answers from the rows it announces from, and any
//! program is asked by the query's name alone, at the tags its live code gives it.
use abi::open::Open;
use borsh::schema::BorshSchemaContainer;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx, invalid, schema, section};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "LinkEnds";

/// The link paths a reader would wait at, decoded, and the page of their ends it wants.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct LinkEnds {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

/// What ends a wait at a path; a path where nothing ever does has none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WaitEnd {
    /// Its program announces it, settling, at the path or below it; ask again once a part below closes.
    Comes,
    /// It came: nothing more is announced as settling there. `text` says what it was.
    Came { text: String },
    /// An account acting there, which its program announces and never as settling.
    AnAct,
}

pub type Ending = (Vec<String>, Option<Open<WaitEnd>>);

pub type Endings = PageResponse<Ending>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkEnds,
    mut end: impl FnMut(&[String]) -> Result<Option<WaitEnd>, Error>,
) -> Result<Endings, Error> {
    crate::labels::each_path(ctx, "link-ends", ask.paths, ask.page, |path| {
        Ok(end(path)?.map(Open::from))
    })
}

/// What a program says of one of its own paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// Nothing: no code of that name runs, or its code has no link_ends query.
    Unsaid,
    /// Nothing there ever ends a wait.
    Never,
    Ends(WaitEnd),
}

pub fn asked(ctx: &QueryCtx, program: &str, path: Vec<String>) -> Result<Said, Error> {
    let Some((query, reply)) = tags(ctx, program)? else {
        return Ok(Said::Unsaid);
    };
    let one = LinkEnds {
        paths: vec![path],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    };
    let answer = ctx.query_raw(program, abi::encode(&(query, one)))?;
    let unread = || {
        invalid(format!(
            "{program} answers {QUERY} otherwise than its contract"
        ))
    };
    let (_, page) = answer
        .split_first()
        .filter(|(tag, _)| **tag == reply)
        .ok_or_else(unread)?;
    let page: Endings = abi::decode(page).map_err(|_| unread())?;
    match page.items.into_iter().next() {
        Some((_, Some(end))) => end.read().map(Said::Ends).ok_or_else(unread),
        _ => Ok(Said::Never),
    }
}

fn tags(ctx: &QueryCtx, program: &str) -> Result<Option<(u8, u8)>, Error> {
    let Some(code) = ctx.code_of(program)? else {
        return Ok(None);
    };
    let Some(interface) = section::read(ctx, code, schema::SECTION)? else {
        return Ok(None);
    };
    let interface: Option<BorshSchemaContainer> = abi::decode(&interface).ok();
    Ok(interface.and_then(|interface| schema::tags(&interface, QUERY)))
}

#[cfg(test)]
mod tests {
    use abi::kernel::programs::Entry;
    use abi::{Blob, HashKind};
    use program::roster::{Read, Reply as Role};
    use program::{Env, MockHost, Program, blob_id, code, interface_code};

    use super::*;

    const ASKER: &str = "asker";
    const NOW: &str = "o/door";
    const BEFORE: &str = "door";

    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    enum Query {
        Bell,
        LinkEnds(LinkEnds),
    }

    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
    enum Reply {
        Rung(u64),
        Bell,
        LinkEnds(Endings),
    }

    struct Door;

    impl Program for Door {
        const NAME: &'static str = NOW;
        const TABLES: &'static [program::schema::Table] = &[];
        type Op = ();
        type Query = Query;
        type Reply = Reply;

        fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
            let Query::LinkEnds(ask) = query else {
                return Ok(Reply::Rung(0));
            };
            Ok(Reply::LinkEnds(answer(ctx, ask, |path| {
                Ok(match path.first().map(String::as_str) {
                    Some("open") => Some(WaitEnd::Comes),
                    Some("shut") => Some(WaitEnd::Came {
                        text: "the door shut".into(),
                    }),
                    Some("mat") => Some(WaitEnd::AnAct),
                    _ => None,
                })
            })?))
        }
    }

    struct Older;

    impl Program for Older {
        const NAME: &'static str = NOW;
        const TABLES: &'static [program::schema::Table] = &[];
        type Op = ();
        type Query = u64;
        type Reply = u64;

        fn query(_: &QueryCtx, asked: u64) -> Result<u64, Error> {
            Ok(asked)
        }
    }

    fn running(body: Option<Vec<u8>>) -> MockHost {
        let host = MockHost::default();
        let runs = body.map(|body| {
            let code = blob_id(HashKind::Sha256, "program", &body).unwrap();
            let kind = "program".to_owned();
            host.borrow_mut().blobs.insert(code, Blob { kind, body });
            code
        });
        let role = move |_: Env, asked: &[u8]| {
            let Read::Program(asked) = abi::decode(asked).unwrap();
            assert!([NOW, BEFORE].contains(&asked.as_str()));
            let entry = runs.map(|code| Entry {
                program: NOW.into(),
                code,
                params: Vec::new(),
            });
            Ok(abi::encode(&Role::Program { height: 1, entry }))
        };
        host.borrow_mut()
            .siblings
            .insert("programs".into(), Box::new(role));
        host
    }

    fn answering(answer: impl Fn() -> Result<Reply, Error> + 'static) -> MockHost {
        let host = running(Some(interface_code::<Door>()));
        let door = move |_: Env, _: &[u8]| answer().map(|reply| abi::encode(&reply));
        host.borrow_mut()
            .siblings
            .insert(NOW.into(), Box::new(door));
        host
    }

    fn door() -> MockHost {
        let host = running(Some(interface_code::<Door>()));
        host.sibling::<Door>(NOW, &MockHost::default());
        host
    }

    fn says(host: &MockHost, path: &str) -> Result<Said, Error> {
        let ctx = host.query(MockHost::env(ASKER));
        asked(&ctx, NOW, vec![path.to_owned()])
    }

    #[test]
    fn a_program_is_asked_at_the_tags_its_live_code_gives_the_query_and_its_reply() {
        let came = WaitEnd::Came {
            text: "the door shut".into(),
        };
        let expected = [
            ("open", Said::Ends(WaitEnd::Comes)),
            ("shut", Said::Ends(came)),
            ("mat", Said::Ends(WaitEnd::AnAct)),
            ("window", Said::Never),
        ];
        let host = door();
        for (path, said) in expected {
            assert_eq!(says(&host, path).unwrap(), said, "{path}");
        }
    }

    #[test]
    fn a_program_whose_code_has_no_such_query_and_a_name_nothing_runs_under_say_nothing() {
        let older = interface_code::<Older>();
        let not_a_module = b"no module".to_vec();
        for code in [Some(older), Some(not_a_module), None] {
            assert_eq!(says(&running(code), "open").unwrap(), Said::Unsaid);
        }
    }

    #[test]
    fn a_refusal_and_an_answer_that_is_no_page_of_ends_are_never_read_as_nothing_said() {
        let refuses = answering(|| Err(program::unauthorized("not for you")));
        assert_eq!(says(&refuses, "open").unwrap_err().code, code::UNAUTHORIZED);
        let another_reply = answering(|| Ok(Reply::Bell));
        let refusal = says(&another_reply, "open").unwrap_err();
        assert_eq!(refusal.code, code::INVALID_INPUT, "{}", refusal.message);
        let a_later_end = answering(|| {
            let later: Open<WaitEnd> = abi::decode(&later_end()).unwrap();
            Ok(Reply::LinkEnds(PageResponse {
                height: 1,
                items: vec![(vec!["open".into()], Some(later))],
                next: None,
            }))
        });
        let refusal = says(&a_later_end, "open").unwrap_err();
        assert_eq!(refusal.code, code::INVALID_INPUT, "{}", refusal.message);
    }

    #[derive(BorshSerialize)]
    enum Later {
        Comes,
        Came,
        AnAct,
        Rings(u64),
    }

    fn later_end() -> Vec<u8> {
        let _ = [Later::Comes, Later::Came, Later::AnAct];
        abi::encode(&Open::from(Later::Rings(4)))
    }

    #[test]
    fn an_end_keeps_its_place_on_the_wire() {
        let came = WaitEnd::Came {
            text: String::new(),
        };
        let tags = [WaitEnd::Comes, came, WaitEnd::AnAct].map(|end| abi::encode(&end)[0]);
        assert_eq!(tags, [0, 1, 2]);
    }
}
