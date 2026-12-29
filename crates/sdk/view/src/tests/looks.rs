//! The pictures an account shows for what it is at: read only where a face says what that is, and
//! shown once every one of them has come.
use super::*;
use crate::accounts::Accounts;
use crate::design::Stirs;
use crate::methods::{BlobGet, Query};
use identity_contract::{Category, Contract, Face, Kind, Look, Profile, Shown, Standing, mock};
use program::abi::BlobId;
use program::abi::open::{Later, Open};

const AGENT: u64 = 8;
const AVATAR: u8 = 1;
const ASLEEP: u8 = 2;
const WORKING: u8 = 3;

#[derive(Default, Serialize, Deserialize)]
struct Beside {
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    stirs: Option<Stirs>,
}

impl View for Beside {
    const NAME: &'static str = "Beside";
    const CAPABILITIES: &'static [wire::methods::Capability] = &[
        wire::methods::Capability::Blob,
        wire::methods::Capability::Chain,
        wire::methods::Capability::Host,
        wire::methods::Capability::Program,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
    }
}

impl Render for Beside {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let worn = self.accounts.faces().stirring(AGENT, self.stirs);
        let face = design::stirring(worn, px(32.), &Theme::default());
        div().id("face").child(face)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Undeclared {
    #[serde(skip)]
    accounts: Accounts,
}

impl View for Undeclared {
    const NAME: &'static str = "Undeclared";
    const CAPABILITIES: &'static [wire::methods::Capability] = &[
        wire::methods::Capability::Blob,
        wire::methods::Capability::Program,
    ];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
    }
}

impl Render for Undeclared {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let ada = self.accounts.faces().of(AGENT);
        div().child(design::face(ada, px(32.), &Theme::default()))
    }
}

fn ada() -> Face {
    let shown = [(Look::Asleep, ASLEEP), (Look::Working, WORKING)];
    let shown = shown.map(|(look, picture)| Shown {
        look,
        picture: BlobId::Sha256([picture; 32]),
    });
    let ada = Profile {
        number: AGENT,
        name: "ada".into(),
        kind: Kind::Program {
            manager: 7,
            script: None,
            category: Category::Agent,
            standing: Standing::Active,
        },
    };
    Face {
        avatar: Some(BlobId::Sha256([AVATAR; 32])),
        looks: Later(shown.iter().map(Open::of).collect()),
        ..ada.into()
    }
}

fn answering(missing: Option<u8>) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().handle::<Query<Contract>>(|query| {
        let answer = mock::found(&[ada()], &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
    });
    cx.host().handle::<BlobGet>(move |id| {
        let held = [AVATAR, ASLEEP, WORKING].into_iter();
        let named = |byte: &u8| id == format!("sha256:{}", format!("{byte:02x}").repeat(32));
        let byte = held.filter(|byte| Some(*byte) != missing).find(named);
        Ok(byte.map(|byte| [b"\x89PNG\r\n\x1a\n".as_slice(), &[byte]].concat()))
    });
    cx
}

fn pictures(node: &wire::Node) -> Vec<u64> {
    match node {
        wire::Node::Image { hash, .. } => vec![*hash],
        _ => node.children().iter().flat_map(pictures).collect(),
    }
}

fn shown(cx: &mut TestAppContext, dress: fn(&mut Beside)) -> Vec<u64> {
    cx.open_dressed::<Beside>(dress);
    cx.run_until_parked();
    pictures(cx.node("face"))
}

#[test]
#[should_panic(expected = "a view that draws faces declares this")]
fn a_view_that_leaves_out_what_pictures_are_read_with_is_stopped_as_it_draws_a_face() {
    let mut cx = answering(None);
    cx.open::<Undeclared>();
    cx.run_until_parked();
}

#[test]
fn a_face_that_says_nothing_of_work_reads_its_avatar_alone() {
    let mut cx = answering(None);
    assert_eq!(shown(&mut cx, |_| {}).len(), 1);
    assert_eq!(cx.host().requests::<BlobGet>().len(), 1);
}

#[test]
fn a_face_shows_the_picture_of_what_its_account_is_at() {
    let avatar = shown(&mut answering(None), |_| {});
    let asleep = shown(&mut answering(None), |view| {
        view.stirs = Some(Stirs::Asleep { nods_off: None });
    });
    let working = shown(&mut answering(None), |view| {
        view.stirs = Some(Stirs::AtWork { called: false });
    });
    let stuck = shown(&mut answering(None), |view| {
        view.stirs = Some(Stirs::Stuck);
    });
    assert_eq!([asleep.len(), working.len()], [1, 1]);
    assert_ne!(asleep, avatar);
    assert_ne!(working, avatar);
    assert_ne!(asleep, working);
    assert_eq!(stuck, avatar, "it was given no picture for that");
}

#[test]
fn a_look_whose_picture_no_one_holds_leaves_the_others() {
    let avatar = shown(&mut answering(None), |_| {});
    let mut cx = answering(Some(WORKING));
    let asleep = shown(&mut cx, |view| {
        view.stirs = Some(Stirs::Asleep { nods_off: None });
    });
    assert_ne!(asleep, avatar);
    let working = shown(&mut answering(Some(WORKING)), |view| {
        view.stirs = Some(Stirs::AtWork { called: false });
    });
    assert_eq!(working, avatar);
}
