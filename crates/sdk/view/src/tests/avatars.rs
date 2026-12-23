//! A person's picture by blob id: read once however many faces draw it, the plain ground in its
//! place until it lands, and the pattern of their name where it is no picture.
use super::*;
use crate::faces::{Card, Portraits};
use crate::methods::{BlobGet, ChainHeads, Head, HostSession, Session, refusal};
use program::abi::BlobId;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nface";

#[derive(Default, Serialize, Deserialize)]
struct Faces {
    #[serde(skip)]
    portraits: Option<Entity<Portraits>>,
}
impl View for Faces {
    const NAME: &'static str = "Faces";
    const CAPABILITIES: &'static [wire::methods::Capability] = &[
        wire::methods::Capability::Blob,
        wire::methods::Capability::Chain,
        wire::methods::Capability::Host,
    ];
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            portraits: Some(cx.new(|_| Portraits::default())),
        }
    }
}
impl Render for Faces {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::default();
        let faces = [("ada", 1), ("bo", 1), ("cy", 2), ("di", 3)].map(|(name, blob)| {
            let card = Card {
                number: u64::from(blob),
                being: Some(identity_contract::Being::Person),
                name: name.into(),
                avatar: Some(BlobId::Sha256([blob; 32])),
            };
            let wearer = card.worn(self.portraits.as_ref(), cx);
            let face = design::face(wearer, px(32.), &theme);
            div().id(name).child(face)
        });
        div().id("faces").children(faces)
    }
}

fn blob(byte: u8) -> String {
    format!("sha256:{}", format!("{byte:02x}").repeat(32))
}

fn drawn(cx: &TestAppContext, counted: fn(&wire::Node) -> bool) -> usize {
    fn within(node: &wire::Node, counted: fn(&wire::Node) -> bool) -> usize {
        let its_own = usize::from(counted(node));
        let falls_back_to_the_rest = is_picture(node);
        if falls_back_to_the_rest {
            return its_own;
        }
        let under = (node.children().iter()).map(|child| within(child, counted));
        its_own + under.sum::<usize>()
    }
    within(cx.root(), counted)
}

fn is_picture(node: &wire::Node) -> bool {
    matches!(node, wire::Node::Image { .. })
}

fn is_pattern(node: &wire::Node) -> bool {
    matches!(node, wire::Node::Svg { .. })
}

#[test]
fn a_picture_is_read_once_per_blob_and_drawn_where_it_is_one() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<BlobGet>(|id| {
        Ok(match id {
            id if id == blob(1) => Some(PNG.to_vec()),
            id if id == blob(2) => Some(b"plain words".to_vec()),
            _ => None,
        })
    });
    cx.open::<Faces>();
    assert_eq!(
        cx.host().requests::<BlobGet>(),
        [blob(1), blob(2), blob(3)],
        "one read per blob, however many faces draw it"
    );
    assert_eq!(drawn(&cx, is_picture), 2, "ada's and bo's");
    assert_eq!(
        drawn(&cx, is_pattern),
        2,
        "cy's blob is no picture and di's is not held"
    );
    cx.tick(vec![]);
    assert_eq!(cx.host().requests::<BlobGet>().len(), 3, "never read again");
}

#[test]
fn nothing_stands_in_for_a_picture_while_it_is_read() {
    let mut cx = TestAppContext::new();
    cx.host().never::<BlobGet>();
    cx.open::<Faces>();
    assert_eq!(drawn(&cx, is_picture), 0);
    assert_eq!(drawn(&cx, is_pattern), 0);
    assert!(cx.texts().is_empty());
}

fn head(height: u64) -> Head {
    Head {
        height,
        ..Head::default()
    }
}

fn asked(cx: &TestAppContext) -> usize {
    cx.host().requests::<BlobGet>().len()
}

#[test]
fn a_picture_no_node_answered_for_is_read_again_once_a_later_block() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<BlobGet>(refusal::RPC_CLIENT, "connection refused");
    let heads = cx.host().stream::<ChainHeads>();
    heads.hold(head(7));
    cx.open::<Faces>();
    cx.run_until_parked();
    assert_eq!(asked(&cx), 3, "the block that stood brings nothing new");
    assert_eq!(drawn(&cx, is_picture), 0);
    assert_eq!(drawn(&cx, is_pattern), 0, "nobody said it is no picture");
    heads.send(head(8));
    cx.run_until_parked();
    assert_eq!(asked(&cx), 6, "each once more, and refused again");
    cx.host().handle::<BlobGet>(|_| Ok(Some(PNG.to_vec())));
    heads.send(head(9));
    cx.run_until_parked();
    assert_eq!(asked(&cx), 9);
    assert_eq!(drawn(&cx, is_picture), 4);
    assert!(!heads.subscribed(), "nothing is waited for any more");
}

#[test]
fn a_picture_no_node_was_connected_for_is_read_once_one_is() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<BlobGet>(refusal::NOT_CONNECTED, "no node");
    cx.open::<Faces>();
    cx.run_until_parked();
    let heads = cx.host().stream::<ChainHeads>();
    heads.end_refused(refusal::NOT_CONNECTED, "no node");
    cx.run_until_parked();
    let sessions = cx.host().stream::<HostSession>();
    sessions.send(Session::default());
    cx.run_until_parked();
    assert_eq!(asked(&cx), 3, "no node is connected yet");
    cx.host().handle::<BlobGet>(|_| Ok(Some(PNG.to_vec())));
    sessions.send(Session {
        connected: true,
        ..Session::default()
    });
    cx.run_until_parked();
    assert_eq!(asked(&cx), 6);
    assert_eq!(drawn(&cx, is_picture), 4);
}
