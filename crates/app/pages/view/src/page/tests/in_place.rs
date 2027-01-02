//! An embed on a page: the thing itself where its program offers the reader something to do there, else
//! its folded card.
use ::program::preview::LinkAction;
use ::store::labels::{Labels, LinkPreviews};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use view::methods::{BlobSection, HostSession, NamedQuery, Sectioned, Session};
use view::wire::Node;

use super::carded::writes;
use super::left::{CHAIN, Chain, PLANS, Send, goes_to, line_id, quiet, seated};
use super::*;

const SWITCH: &str = "acme/switch";
const READER: u64 = 15;

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Nothing {
    Nothing,
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    LinkPreviews(LinkPreviews),
    LinkActions { path: Vec<String>, reader: u64 },
}

#[allow(clippy::enum_variant_names)]
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answered {
    LinkPreviews(Labels),
    LinkActions(Vec<LinkAction>),
}

struct Switch;

impl ::program::Program for Switch {
    const NAME: &'static str = SWITCH;
    type Op = Nothing;
    type Query = Asked;
    type Reply = Answered;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn query(_: &::program::QueryCtx, asked: Asked) -> Result<Answered, ::program::Error> {
        Ok(answers(asked))
    }
}

/// Something to press at `lamp` and nothing at any other.
fn answers(asked: Asked) -> Answered {
    match asked {
        Asked::LinkPreviews(asked) => {
            let paths = asked.paths.into_iter();
            let items = paths.map(|path| {
                let title = format!("The {}", path.join("/"));
                (path, Some(title))
            });
            Answered::LinkPreviews(answered(items.collect()))
        }
        Asked::LinkActions { path, reader } => {
            assert_eq!(reader, READER, "asked for the reader");
            let turns_on = (path == ["lamp"]).then(|| LinkAction {
                label: "Turn on".into(),
                sends: Vec::new(),
            });
            Answered::LinkActions(turns_on.into_iter().collect())
        }
    }
}

fn link(path: &str) -> String {
    ducklink::on_chain(CHAIN, &format!("@{SWITCH}/{path}")).expect("a link")
}

/// A page with the lamp on its first line and a wall on its second, for the account `reader`.
fn opened(reader: Option<u64>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    quiet(&host);
    host.never::<Send>();
    host.handle::<view::methods::Query<programs_role::Contract>>(|query| match query {
        programs_role::Query::Program(program) => Ok(programs_role::Reply::Program {
            height: 3,
            entry: Some(programs_role::Entry {
                program,
                code: abi::BlobId::Sha256([1; 32]),
                params: Vec::new(),
            }),
        }),
        programs_role::Query::Names { names, .. } => Ok(programs_role::mock::held(names, None)),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    host.handle::<BlobSection>(|asked| {
        let is_its_schema = asked.name == ::program::schema::SECTION;
        let section = is_its_schema.then(|| abi::encode(&::program::schema::interface::<Switch>()));
        Ok(Some(Sectioned { section }))
    });
    host.handle::<NamedQuery>(|call| {
        assert_eq!(call.target, SWITCH);
        let asked = abi::decode(&call.body).expect("a question of links");
        Ok(abi::encode(&answers(asked)))
    });
    let chain = Chain::new(&host);
    chain.writes_out(PLANS, 3);
    for (line, path) in [(1, "lamp"), (2, "wall")] {
        let embed = pages::Kind::Embed {
            link: link(path),
            show: pages::Show::Live,
        };
        writes(&chain, line, embed, "", Vec::new());
    }
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(Session {
        account: reader,
        ..seated(READER)
    });
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    cx.run_until_parked();
    cx
}

fn embed(line: u64) -> String {
    format!("pages-embed-{}", line_id(line))
}

fn is_folded(cx: &TestAppContext, line: u64) -> bool {
    cx.find(&format!("{}-open", embed(line))).is_some()
}

#[test]
fn what_offers_the_reader_something_stands_in_place_and_the_rest_as_folded_cards() {
    let cx = opened(Some(READER));
    let Node::Embed { link: shown, .. } = cx.node(&embed(1)) else {
        panic!("the lamp is no card: {:?}", cx.texts());
    };
    assert_eq!(*shown, link("lamp"));
    assert!(!is_folded(&cx, 1), "{:?}", cx.texts());
    assert!(is_folded(&cx, 2), "{:?}", cx.texts());
}

#[test]
fn a_reader_without_an_account_is_offered_nothing_so_each_is_a_card() {
    let cx = opened(None);
    assert!(is_folded(&cx, 1) & is_folded(&cx, 2), "{:?}", cx.texts());
}
