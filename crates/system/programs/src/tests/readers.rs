//! What a signed query is shown of the roster: no name the access program keeps from its signer,
//! and every name to the chain itself and to a signer no list keeps anything from.

use ::program::{Error, ExecCtx, QueryCtx};

use super::*;

const DESIGNER: u8 = 30;

struct Lists;

impl Program for Lists {
    const NAME: &'static str = "access";
    type Op = ();
    type Query = access_role::Query;
    type Reply = access_role::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: access_role::Query) -> Result<access_role::Reply, Error> {
        let access_role::Query::Readable { reader } = query else {
            panic!("programs asks access only Readable, not {query:?}");
        };
        let designer = reader == access_role::Reader::Key(vec![DESIGNER]);
        let unread = match designer {
            true => vec!["o/explorer".to_owned(), "o/compute".to_owned()],
            false => Vec::new(),
        };
        Ok(access_role::Reply::Readable(access_role::Readable {
            account: None,
            unread,
        }))
    }
}

type Shown = (Vec<String>, Vec<String>);

fn shown(store: &MockHost, origin: Origin) -> Shown {
    match Programs::query(&store.query(env(5, origin)), Query::Roster).unwrap() {
        Reply::Roster {
            programs, views, ..
        } => (
            programs
                .into_iter()
                .map(|entry| entry.program)
                .filter(|program| !seat(program))
                .collect(),
            views.into_iter().map(|view| view.name).collect(),
        ),
        other => panic!("{other:?}"),
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_signed_roster_leaves_out_the_names_a_read_list_keeps_from_its_signer() {
    let (store, code) = founded();
    store.sibling::<Lists>(MockHost::role(abi::role::ACCESS), &MockHost::default());
    schedule(&store, 5, Change::Set(entry("o/compute", code))).unwrap();
    let explorer = View {
        name: "o/explorer".into(),
        view: code,
    };
    schedule(&store, 5, Change::SetView(explorer)).unwrap();
    let everything = (
        names(&["boot", "o/compute"]),
        names(&["lens", "o/explorer"]),
    );
    assert_eq!(shown(&store, Origin::Root), everything);
    assert_eq!(shown(&store, Origin::Signed(vec![17])), everything);
    let designer = Origin::Signed(vec![DESIGNER]);
    assert_eq!(
        shown(&store, designer.clone()),
        (names(&["boot"]), names(&["lens"]))
    );
    let asked = Query::Program("o/compute".into());
    let Reply::Program { entry, .. } =
        Programs::query(&store.query(env(5, designer)), asked).unwrap()
    else {
        panic!("a Program query answers Program");
    };
    assert_eq!(entry, None);
}

#[test]
fn a_link_to_a_name_a_read_list_keeps_from_its_reader_reads_as_none_to_that_reader() {
    let (store, code) = founded();
    store.sibling::<Lists>(MockHost::role(abi::role::ACCESS), &MockHost::default());
    schedule(&store, 5, Change::Set(entry("o/compute", code))).unwrap();
    let path = ["program", "o", "compute"].map(str::to_owned).to_vec();
    let label = |reader: u8| {
        let reader = env(5, Origin::Signed(vec![reader]));
        let paths = [path.clone()];
        conformance::labels::read::<Programs>(&store, reader, &paths, 1)
    };
    let named = Some("compute".to_owned());
    assert_eq!(label(17), [(path.clone(), named)]);
    assert_eq!(label(DESIGNER), [(path.clone(), None)]);
}

fn named_to(store: &MockHost, origin: Origin, query: Query) -> Vec<String> {
    let of_a_change = |change: Change| match change {
        Change::Set(entry) => entry.program,
        Change::SetHook(name) => name,
        other => panic!("{other:?}"),
    };
    match Programs::query(&store.query(env(7, origin)), query).unwrap() {
        Reply::Scheduled(page) => (page.items.into_iter())
            .map(|pending| of_a_change(pending.change))
            .collect(),
        Reply::Landed(page) => (page.items.into_iter())
            .map(|landed| of_a_change(landed.change))
            .collect(),
        Reply::Sections(page) => page.items.into_iter().map(|one| one.program).collect(),
        Reply::Hooks(hooks) => hooks,
        Reply::Standing(standing) => (standing.into_iter())
            .flat_map(|under| {
                let runs = under.program.map(|entry| entry.program);
                let waits = under.waits.into_iter();
                let waits = waits.map(|pending| of_a_change(pending.change));
                (under.names.into_iter())
                    .chain(runs)
                    .chain(waits)
                    .collect::<Vec<_>>()
            })
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn no_query_names_what_a_read_list_keeps_from_its_signer() {
    let (store, code) = founded();
    store.sibling::<Lists>(MockHost::role(abi::role::ACCESS), &MockHost::default());
    schedule(&store, 5, Change::Set(entry("o/compute", code))).unwrap();
    schedule(&store, 6, Change::SetHook("o/compute".into())).unwrap();
    fold_to(&store, 7);
    schedule(&store, 9, Change::Set(entry("o/compute", code))).unwrap();
    let page = PageRequest::default;
    let queries = || {
        [
            Query::Scheduled { page: page() },
            Query::Landed { page: page() },
            Query::Sections { page: page() },
            Query::Hooks(7),
            Query::Standing {
                names: names(&["o/compute"]),
                at_height: 7,
            },
        ]
    };
    let names_it = |origin: Origin, query: Query| {
        named_to(&store, origin, query)
            .iter()
            .any(|name| name == "o/compute")
    };
    for query in queries() {
        assert!(
            names_it(Origin::Signed(vec![17]), query.clone()),
            "{query:?}"
        );
        assert!(
            !names_it(Origin::Signed(vec![DESIGNER]), query.clone()),
            "{query:?}"
        );
    }
}

#[test]
fn a_card_has_no_words_for_a_name_a_read_list_keeps_from_whoever_reads_it() {
    let (store, code) = founded();
    store.sibling::<Lists>(MockHost::role(abi::role::ACCESS), &MockHost::default());
    schedule(&store, 15, Change::Set(entry("o/compute", code))).unwrap();
    let program = || "o/compute".to_owned();
    for op in [
        Op::Cancel {
            height: 15,
            program: program(),
        },
        Op::Own {
            program: program(),
            holder: Holder::Vote,
        },
    ] {
        let has_words = |key| {
            let origin = Origin::Signed(vec![key]);
            !super::confirming::asked(&store, origin, &op).is_empty()
        };
        assert!(has_words(17), "{op:?}");
        assert!(!has_words(DESIGNER), "{op:?}");
    }
}
