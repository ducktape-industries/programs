//! What a signed query is shown of the roster: no name the access program keeps from its signer,
//! and every name to the chain itself and to a signer no list keeps anything from.

use ::program::{Error, ExecCtx, QueryCtx};

use super::*;

const DESIGNER: u8 = 30;

struct Lists;

impl Program for Lists {
    const NAME: &'static str = "access";
    type Op = ();
    type Query = ::access::Query;
    type Reply = ::access::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: ::access::Query) -> Result<::access::Reply, Error> {
        let ::access::Query::Readable { reader } = query else {
            panic!("programs asks access only Readable, not {query:?}");
        };
        let designer = reader == ::access::Reader::Key(vec![DESIGNER]);
        let unread = match designer {
            true => vec!["o/explorer".to_owned(), "o/compute".to_owned()],
            false => Vec::new(),
        };
        Ok(::access::Reply::Readable(::access::Readable {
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
