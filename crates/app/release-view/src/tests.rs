//! Which networks this one takes new versions from, and whether they install by themselves: over a release that runs by a
//! name of its own, and the votes for it.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::preview::LinkAction;
use abi::open::Open;
use abi::role;
use crosspond_role::{self as crosspond, Contract as Crosspond, Op as Links};
use crosspond_trait::mock::{confirmed, linked};
use halo_role::{self as halo, Contract as Halo};
use programs_role::{self as programs, Contract as Programs};
use release_contract::{Follow, Followed, Following as State, Op, STABLE, Wanted};
use setting_view::testing::{
    self, Cast, Held as Voting, READER, Votes, asked, has_none, hears, page, part, passes, press,
    reads, seated,
};
use validators_role::{Motion, Part};
use view::methods::{FrameLayout, Framing, FramingGiven, NamedQuery, NamedSubmit, Submit};
use view::prelude::*;
use view::testing::{TestAppContext, applied};

use crate::UpdatesFrom;

mod switch;

const RELEASER: &str = "wasabi/updates";
const RELEASE: u64 = 55;
const SEALPOND: u64 = 3;
const SEALGARDEN: u64 = 4;
const HARBOR: [u8; 32] = [9; 32];
const WHY: &str = "the node at https://harbor.example refused the proof: HTTP 502";
const SWITCH: &str = "automatic-3-stable";
const UNFOLLOW: &str = "unfollow-3-stable";

/// What release answers, and programs, crosspond and halo of what concerns it.
#[derive(Clone)]
struct Releases {
    follows: Vec<Follow>,
    wanted: Vec<Wanted>,
    /// How it follows harbor, and what it offers from the link to the switch for that.
    followed: Option<Followed>,
    offers: Vec<LinkAction>,
    linked: Vec<u64>,
    /// None where programs lets nobody install by itself.
    may_update: Option<bool>,
    has_asked: bool,
    is_held: bool,
    egress_runs: bool,
}

struct Here {
    votes: Voting,
    releases: Rc<RefCell<Releases>>,
}

impl Here {
    fn passes(&self, cx: &mut TestAppContext, motion: &Motion) {
        passes(cx, &self.votes, motion, || {
            let mut releases = self.releases.borrow_mut();
            for motion in vote_view::open::motions(motion) {
                releases.role_takes(motion);
            }
        });
    }
}

impl Releases {
    fn follows_sealpond() -> Self {
        Self {
            follows: vec![follow(SEALPOND, false)],
            wanted: Vec::new(),
            followed: None,
            offers: Vec::new(),
            linked: vec![SEALPOND],
            may_update: Some(false),
            has_asked: false,
            is_held: false,
            egress_runs: true,
        }
    }

    fn role_takes(&mut self, motion: Motion) {
        let Motion::Role { role, op } = motion else {
            panic!("the page asks two roles alone: {motion:?}")
        };
        if role == release_contract::ROLE {
            return self.takes(abi::decode(&op).expect("a release op"));
        }
        let op = programs::Op::read(&op).expect("a programs op");
        let programs::Op::LetUpdate { may, .. } = op else {
            panic!("not the right to update: {op:?}")
        };
        assert!(self.has_asked, "programs refuses the vote then");
        self.may_update = Some(may);
    }

    fn takes(&mut self, op: Op) {
        match op {
            Op::Follow { link, .. } => self.follows.push(follow(link, false)),
            Op::Unfollow { link, .. } => self.follows.retain(|follow| follow.link != link),
            Op::UnfollowNetwork { network, .. } => {
                self.wanted.retain(|wanted| wanted.network != network);
            }
            Op::Settings {
                link, auto, ring, ..
            } => {
                let mut follows = self.follows.iter_mut();
                let followed = follows.find(|follow| follow.link == link);
                let followed = followed.expect("a followed network");
                (followed.auto, followed.ring) = (auto, ring);
            }
            other => panic!("unexpected op: {other:?}"),
        }
        let wanted = self.wanted.iter().any(|wanted| wanted.auto);
        let is_automatic = wanted | self.follows.iter().any(|follow| follow.auto);
        self.has_asked = is_automatic;
        self.may_update = self.may_update.map(|may| may & is_automatic);
    }

    fn release(&self, query: release_contract::Query) -> release_contract::Reply {
        use release_contract::{Query as Ask, Reply};
        match query {
            Ask::Follows { .. } => Reply::Follows(page(self.follows.clone())),
            Ask::Wanted { .. } => Reply::Wanted(page(self.wanted.clone())),
            Ask::Followable { .. } => Reply::Followable(page(self.linked.clone())),
            Ask::Followed { network, channel } => {
                let is_harbor = (network, channel.as_str()) == (HARBOR, STABLE);
                Reply::Followed(self.followed.clone().filter(|_| is_harbor))
            }
            Ask::LinkActions { reader, .. } => {
                assert_eq!(reader, READER);
                Reply::LinkActions(self.offers.clone())
            }
            other => panic!("unexpected query: {other:?}"),
        }
    }

    fn programs(&self, query: programs::Query) -> Result<programs::Reply, Error> {
        use programs::{Holder, Query as Ask, Reply};
        Ok(match query {
            Ask::Names { names, .. } => {
                assert_eq!(names, [RELEASER]);
                let holder = match self.is_held {
                    true => Holder::Account(READER),
                    false => Holder::Vote,
                };
                programs::mock::held(names, Some(holder))
            }
            Ask::MayUpdate { account } => {
                assert_eq!(account, RELEASE);
                let may = self.may_update.ok_or_else(lets_nobody_install)?;
                Reply::MayUpdate(self.has_asked.then_some(may))
            }
            other => panic!("unexpected query: {other:?}"),
        })
    }

    fn halo(&self, query: halo::Query) -> halo::Reply {
        let halo::Query::Slots {
            program,
            taking: Some(halo::Call { caller: None, .. }),
            ..
        } = query
        else {
            panic!("unexpected query: {query:?}")
        };
        let slot = self.egress_runs.then(|| {
            Open::of(&halo::Working {
                placement: halo::Placement {
                    id: 1,
                    node: vec![1; 32],
                    program,
                    code: programs::mock::ROSTERED,
                    grants: Vec::new(),
                    folder: None,
                    by: 1,
                    since: 1,
                },
                terms: halo::Terms::default(),
            })
        });
        halo::Reply::Slots {
            slots: slot.into_iter().collect(),
            next: None,
        }
    }
}

fn lets_nobody_install() -> Error {
    Error::new(abi::reason::UNSUPPORTED, "each update waits for a person")
}

fn called(query: crosspond_trait::Query) -> crosspond_trait::Reply {
    let crosspond_trait::Query::Link { link, .. } = query else {
        panic!("unexpected query: {query:?}")
    };
    let name = match link {
        SEALPOND => "sealpond",
        _ => "sealgarden",
    };
    let link = linked(confirmed([link as u8; 32], name, link), None);
    crosspond_trait::Reply::Link(Some(link))
}

fn crosspond(query: crosspond::Query) -> crosspond::Reply {
    use crosspond::{Query as Ask, Reply};
    match query {
        Ask::To { .. } => Reply::Linked {
            links: Vec::new(),
            next: None,
        },
        Ask::Unlinked { network } => {
            let harbor = crosspond::Unlinked {
                name: "harbor".into(),
                why: Some(WHY.into()),
            };
            Reply::Unlinked((network == HARBOR).then(|| Open::of(&harbor)))
        }
        other => panic!("unexpected query: {other:?}"),
    }
}

fn wanted(network: [u8; 32], auto: bool) -> Wanted {
    Wanted {
        network,
        channel: STABLE.into(),
        auto,
        ring: Some(READER),
    }
}

fn follow(link: u64, auto: bool) -> Follow {
    Follow {
        link,
        channel: STABLE.into(),
        auto,
        ring: Some(READER),
        state: State::Following,
    }
}

fn by_release(op: &Op) -> Part {
    part(release_contract::ROLE, abi::encode(op))
}

fn lets_release_update() -> Part {
    let op = programs::Op::LetUpdate {
        account: RELEASE,
        may: true,
    };
    part(role::PROGRAMS, abi::encode(&op))
}

/// The one vote that has release ask for the right and gives it, telling `ring` of what comes.
fn turns_it_on(ring: u64) -> Motion {
    Motion::Together(vec![
        by_release(&settings(true, ring)),
        lets_release_update(),
    ])
}

fn settings(auto: bool, ring: u64) -> Op {
    Op::Settings {
        link: SEALPOND,
        channel: STABLE.into(),
        auto,
        ring: Some(ring),
    }
}

fn unfollows() -> Op {
    Op::Unfollow {
        link: SEALPOND,
        channel: STABLE.into(),
    }
}

/// How a network is first followed: with nothing of it installed by itself.
fn follows(link: u64) -> Op {
    Op::Follow {
        link,
        channel: STABLE.into(),
        auto: false,
        ring: Some(READER),
    }
}

/// A vote the validator `by` cast, with nobody asked.
fn voted(motion: Motion, by: usize) -> Votes {
    let cast = Cast {
        motion,
        voters: vec![by],
        waits_on: Vec::new(),
    };
    Votes {
        open: vec![cast],
        ..Votes::of_five()
    }
}

fn shows(releases: Releases, votes: Votes) -> TestAppContext {
    shows_on_chain(releases, votes).0
}

fn shows_on_chain(releases: Releases, votes: Votes) -> (TestAppContext, Here) {
    let mut cx = TestAppContext::new();
    let releases = Rc::new(RefCell::new(releases));
    cx.host().fills(release_contract::ROLE, Some(RELEASER));
    cx.host().fills(role::EGRESS, Some("acme/outside"));
    cx.host().fills(software_trait::NAME, Some("acme/software"));
    let held = releases.clone();
    cx.host().handle::<NamedQuery>(move |told| {
        assert_eq!(told.target, RELEASER);
        let query = abi::decode(&told.body).expect("a release query");
        Ok(abi::encode(&held.borrow().release(query)))
    });
    let held = releases.clone();
    cx.host().handle::<NamedSubmit>(move |told| {
        assert_eq!(told.target, RELEASER);
        let op = abi::decode(&told.body).expect("a release op");
        held.borrow_mut().takes(op);
        Ok(applied(Vec::new()))
    });
    let held = releases.clone();
    cx.host()
        .handle::<Query<Programs>>(move |query| held.borrow().programs(query));
    let held = releases.clone();
    cx.host()
        .handle::<Query<Halo>>(move |query| Ok(held.borrow().halo(query)));
    cx.host()
        .handle::<Query<Crosspond>>(|query| Ok(crosspond(query)));
    cx.host()
        .handle::<Query<crosspond_trait::Asked>>(|query| Ok(called(query)));
    cx.host()
        .handle::<Submit<Crosspond>>(|_| Ok(applied(Vec::new())));
    let votes = testing::answers(
        &cx,
        Votes {
            programs: vec![(RELEASER, RELEASE)],
            ..votes
        },
    );
    cx.open::<UpdatesFrom>();
    seated(&mut cx, &votes);
    (cx, Here { votes, releases })
}

/// What a press sent to release itself, and not to whoever keeps the votes.
fn told_release(cx: &TestAppContext) -> Vec<Op> {
    let told = cx.host().requests::<NamedSubmit>().into_iter();
    let told = told.filter(|told| told.target == RELEASER);
    let ops = told.map(|told| abi::decode(&told.body).expect("a release op"));
    ops.collect()
}

fn automatic() -> Releases {
    Releases {
        follows: vec![follow(SEALPOND, true)],
        may_update: Some(true),
        has_asked: true,
        ..Releases::follows_sealpond()
    }
}

fn is_disabled(cx: &TestAppContext, id: &str) -> bool {
    let interactivity = cx.interactivity(id);
    (interactivity.aria.disabled == Some(true)) & interactivity.on_click.is_none()
}

#[test]
fn turning_it_on_is_one_vote_that_also_lets_release_install_and_turning_it_off_another() {
    let (mut cx, here) = shows_on_chain(Releases::follows_sealpond(), Votes::alone());
    press(&mut cx, SWITCH);
    let on = turns_it_on(READER);
    assert_eq!(asked(&cx), std::slice::from_ref(&on));
    let named = "Install updates from sealpond automatically, with 1 other change";
    reads(&cx, &[say!(in_vote), named, "0 of 1 approved"]);
    assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
    here.passes(&mut cx, &on);
    assert_eq!(here.releases.borrow().may_update, Some(true));
    press(&mut cx, SWITCH);
    let off = by_release(&settings(false, READER)).motion();
    assert_eq!(asked(&cx), [on, off.clone()]);
    here.passes(&mut cx, &off);
    assert!(!cx.has_text(say!(in_vote)), "{:?}", cx.texts());
}

#[test]
fn a_network_is_unfollowed_and_another_linked_one_is_followed_by_a_vote_each() {
    let (mut cx, here) = shows_on_chain(
        Releases {
            linked: vec![SEALPOND, SEALGARDEN],
            ..Releases::follows_sealpond()
        },
        Votes::alone(),
    );
    press(&mut cx, UNFOLLOW);
    let ends = by_release(&unfollows()).motion();
    assert_eq!(asked(&cx), std::slice::from_ref(&ends));
    here.passes(&mut cx, &ends);
    assert!(cx.find("follow-3").is_some(), "{:?}", cx.texts());
    press(&mut cx, "follow-4");
    let follows = by_release(&follows(SEALGARDEN)).motion();
    assert_eq!(&asked(&cx)[1..], std::slice::from_ref(&follows));
    reads(&cx, &["Follow sealgarden"]);
    here.passes(&mut cx, &follows);
    assert!(cx.find("unfollow-4-stable").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_network_whose_updates_no_longer_come_says_why() {
    let refused = State::Refused {
        why: "it follows nobody".into(),
    };
    for (state, says) in [
        (
            State::LinkClosed,
            "No longer linked, so nothing comes from here",
        ),
        (
            refused,
            "It does not send its updates here: it follows nobody",
        ),
    ] {
        let follows = vec![Follow {
            state,
            ..follow(SEALPOND, false)
        }];
        let cx = shows(
            Releases {
                follows,
                ..Releases::follows_sealpond()
            },
            Votes::alone(),
        );
        reads(&cx, &[says]);
        assert!(cx.find(UNFOLLOW).is_some(), "{:?}", cx.texts());
    }
}

#[test]
fn a_vote_others_opened_to_turn_it_on_is_the_same_one_whoever_it_has_release_tell() {
    let theirs = turns_it_on(15);
    let mut cx = shows(Releases::follows_sealpond(), voted(theirs, 1));
    reads(&cx, &[say!(in_vote), "1 of 4 approved"]);
    assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
    press(&mut cx, UNFOLLOW);
    assert_eq!(asked(&cx), [by_release(&unfollows()).motion()]);
}

#[test]
fn a_reader_without_an_account_reads_how_each_network_stands() {
    let not_followed = Releases {
        follows: Vec::new(),
        ..Releases::follows_sealpond()
    };
    for (releases, says) in [
        (Releases::follows_sealpond(), "By hand"),
        (automatic(), "Automatic"),
        (not_followed, "Not followed"),
    ] {
        let cx = shows(
            releases,
            Votes {
                account: None,
                ..Votes::of_five()
            },
        );
        reads(
            &cx,
            &[says, "Only someone with an account here can ask for this."],
        );
        has_none(&cx, &[SWITCH, UNFOLLOW, "follow-3"]);
    }
}

#[test]
fn whoever_holds_releases_name_starts_a_vote_to_turn_it_on_and_turns_it_off_alone() {
    let (mut cx, here) = shows_on_chain(
        Releases {
            is_held: true,
            ..Releases::follows_sealpond()
        },
        Votes::alone(),
    );
    press(&mut cx, SWITCH);
    let on = turns_it_on(READER);
    assert_eq!(asked(&cx), std::slice::from_ref(&on));
    here.passes(&mut cx, &on);
    press(&mut cx, SWITCH);
    assert_eq!(asked(&cx).len(), 1);
    assert_eq!(told_release(&cx), [settings(false, READER)]);
}

#[test]
fn where_nobody_is_let_install_by_itself_a_network_is_followed_by_hand() {
    let by_hand = Releases {
        may_update: None,
        ..Releases::follows_sealpond()
    };
    let cx = shows(by_hand, Votes::alone());
    reads(&cx, &["By hand"]);
    has_none(&cx, &[SWITCH]);
    assert!(!is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
}

#[test]
fn a_second_network_turned_on_needs_no_other_right() {
    let mut cx = shows(
        Releases {
            follows: vec![follow(SEALPOND, false), follow(SEALGARDEN, true)],
            linked: vec![SEALPOND, SEALGARDEN],
            ..automatic()
        },
        Votes::alone(),
    );
    press(&mut cx, SWITCH);
    let on = by_release(&settings(true, READER)).motion();
    assert_eq!(asked(&cx), [on]);
}

#[test]
fn a_channel_that_is_automatic_without_the_right_is_by_hand_until_it_is_turned_on() {
    for has_asked in [true, false] {
        let mut cx = shows(
            Releases {
                may_update: Some(false),
                has_asked,
                ..automatic()
            },
            Votes::alone(),
        );
        press(&mut cx, SWITCH);
        let on = match has_asked {
            true => lets_release_update().motion(),
            false => turns_it_on(READER),
        };
        assert_eq!(asked(&cx), [on]);
    }
}

#[test]
fn a_vote_to_unfollow_that_waits_says_so() {
    let motion = by_release(&unfollows()).motion();
    let cx = shows(Releases::follows_sealpond(), voted(motion, 0));
    reads(
        &cx,
        &[say!(in_vote), "Unfollow sealpond", "1 of 4 approved"],
    );
    assert!(is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
    assert!(!is_disabled(&cx, SWITCH), "{:?}", cx.texts());
}

#[test]
fn a_vote_that_edits_how_it_installs_says_so_as_one_that_sets_both_does() {
    let edit = Op::SettingsEdit {
        link: SEALPOND,
        channel: STABLE.into(),
        auto: Some(false),
        ring: None,
    };
    let motion = by_release(&edit).motion();
    let cx = shows(Releases::follows_sealpond(), voted(motion, 0));
    reads(
        &cx,
        &["Install updates from sealpond by hand", "1 of 4 approved"],
    );
}

#[test]
fn a_holder_ends_each_alone_however_many_validators_there_are() {
    let mut cx = shows(
        Releases {
            follows: vec![follow(SEALPOND, false), follow(SEALGARDEN, true)],
            linked: vec![SEALPOND, SEALGARDEN],
            is_held: true,
            ..automatic()
        },
        Votes::of_five(),
    );
    let turns_off = Op::Settings {
        link: SEALGARDEN,
        channel: STABLE.into(),
        auto: false,
        ring: Some(READER),
    };
    press(&mut cx, "automatic-4-stable");
    press(&mut cx, UNFOLLOW);
    assert_eq!(told_release(&cx), [turns_off, unfollows()]);
    assert!(asked(&cx).is_empty());
}

fn wants_harbor() -> Releases {
    Releases {
        follows: Vec::new(),
        linked: Vec::new(),
        wanted: vec![wanted(HARBOR, true)],
        may_update: Some(true),
        has_asked: true,
        ..Releases::follows_sealpond()
    }
}

#[test]
fn a_network_not_linked_for_want_of_egress_says_where_to_run_it_until_a_computer_does() {
    let unserved = Releases {
        egress_runs: false,
        ..wants_harbor()
    };
    let (mut cx, here) = shows_on_chain(unserved, Votes::alone());
    let needs = "Not linked yet: no computer here runs Web access for this workspace, which reaches the other one over the internet. Run it on yours from its page in Software, then try again.";
    reads(&cx, &["harbor", needs, "Open Web access in Software"]);
    here.releases.borrow_mut().egress_runs = true;
    cx.host().stand::<Halo>().moved();
    cx.run_until_parked();
    reads(
        &cx,
        &[&format!("Not linked yet. The last try failed: {WHY}")],
    );
    has_none(&cx, &["to-egress"]);
}

#[test]
fn a_network_followed_before_it_is_linked_says_why_it_is_not_and_is_sought_again_or_dropped() {
    let (mut cx, here) = shows_on_chain(wants_harbor(), Votes::alone());
    let why = format!("Not linked yet. The last try failed: {WHY}");
    reads(&cx, &["harbor", &why, "Automatic"]);
    let row = format!("{}-stable", abi::hex(&HARBOR));
    press(&mut cx, &format!("try-again-{row}"));
    let sought = cx.host().requests::<Submit<Crosspond>>();
    assert_eq!(sought, [Links::Seek { network: HARBOR }]);
    press(&mut cx, &format!("unfollow-{row}"));
    let ends = Op::UnfollowNetwork {
        network: HARBOR,
        channel: STABLE.into(),
    };
    let ends = by_release(&ends).motion();
    assert_eq!(asked(&cx), std::slice::from_ref(&ends));
    here.passes(&mut cx, &ends);
    assert!(!cx.has_text("harbor"), "{:?}", cx.texts());
}

#[test]
fn a_press_that_starts_a_vote_tells_who_approves_it_what_it_does() {
    let mut cx = shows(Releases::follows_sealpond(), Votes::alone());
    press(&mut cx, UNFOLLOW);
    let ask = validators_role::Op::Propose {
        motion: by_release(&unfollows()).motion(),
        note: "Unfollow sealpond".into(),
        from: None,
    };
    let sent = cx.host().requests::<Submit<validators_role::Contract>>();
    assert_eq!(sent, [ask]);
    hears(&cx, "Asked for approval: Unfollow sealpond");
}

#[test]
fn a_network_with_nobody_to_follow_says_so_in_a_frame_as_on_its_own() {
    let nobody = Releases {
        follows: Vec::new(),
        linked: Vec::new(),
        ..Releases::follows_sealpond()
    };
    let mut cx = shows(nobody, Votes::alone());
    let none = crate::sentences::this_network_can_take_no.said();
    assert!(cx.find("setting-title").is_some(), "{:?}", cx.texts());
    reads(&cx, &[none]);
    assert!(scrolls(&cx));
    for (layout, in_itself) in [(FrameLayout::Fit, true), (FrameLayout::Flow, false)] {
        cx.host().stream::<FramingGiven>().send(Framing {
            layout,
            ..Framing::default()
        });
        cx.run_until_parked();
        has_none(&cx, &["setting-title"]);
        reads(&cx, &[none]);
        assert_eq!(scrolls(&cx), in_itself, "{layout:?}");
    }
}

fn scrolls(cx: &TestAppContext) -> bool {
    cx.style("setting").overflow.y == Some(view::wire::gpui::Overflow::Scroll)
}

#[test]
fn a_link_that_names_no_switch_shows_every_network_and_says_it_opened_nothing() {
    let mut cx = shows(Releases::follows_sealpond(), Votes::alone());
    cx.simulate_link_to_nothing("nowhere");
    assert!(cx.find(UNFOLLOW).is_some(), "{:?}", cx.texts());
}

#[test]
fn software_offers_the_app_under_the_name_the_request_to_add_it_says() {
    let offered = include_str!("../../../sdk/founding/catalog.toml");
    let entry = format!(
        "id = \"ducktape-industries/release\"\ntitle = \"{}\"",
        UpdatesFrom::NAME
    );
    assert!(offered.contains(&entry), "{entry}");
}
