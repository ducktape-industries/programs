//! What a face shows at each thing an agent is at: its own pictures, its avatar for a look it has
//! none for, or the duck where it has no picture at all.
use super::*;
use crate::design::TOUCH;
use crate::design::looks::held;
use crate::faces::{Picture, Wearer};
use crate::wire::{self, Node};
use ::design::duck::{self, picture};
use identity_contract::{Being, Standing};

const NEW: Stirs = Stirs::AtWork { called: true };
const BUSY: Stirs = Stirs::AtWork { called: false };
const SLEPT: Stirs = Stirs::Asleep { nods_off: None };
const NODS_OFF: Stirs = Stirs::Asleep { nods_off: Some(0) };
const EVERY: [Stirs; 7] = [
    NEW,
    BUSY,
    SLEPT,
    NODS_OFF,
    Stirs::Asking,
    Stirs::Finished,
    Stirs::Stuck,
];

fn wears(standing: Standing, stirs: Option<Stirs>, picture: Picture, looks: Looks) -> Node {
    let theme = Theme::light();
    let worn = Worn {
        wearer: Wearer::new(Being::Agent { standing }, "ada", picture),
        stirs,
        looks,
    };
    let face = |_: &mut Context<()>| stirring(worn, TOUCH.avatar, &theme);
    crate::testing::lower(face).0
}

fn drawn(stirs: Option<Stirs>, picture: Picture, looks: Looks) -> Node {
    wears(Standing::Active, stirs, picture, looks)
}

fn the_duck(stirs: Stirs) -> Node {
    drawn(Some(stirs), Picture::Unset, Looks::default())
}

fn photo() -> Picture {
    Picture::Drawn(held(b"a photo"))
}

fn every_look() -> Looks {
    let of_its_own: [(Look, &'static [u8]); 6] = [
        (Look::Asleep, b"asleep"),
        (Look::Working, b"working"),
        (Look::WorkingOn, b"working on"),
        (Look::Asking, b"asking"),
        (Look::Glad, b"glad"),
        (Look::Stuck, b"stuck"),
    ];
    let looks = of_its_own.map(|(look, bytes)| (look, held(bytes)));
    looks.into_iter().collect()
}

fn motions(node: &Node) -> Vec<wire::Motion> {
    let own = node.interactivity().and_then(|own| own.motion.as_deref());
    let below = node.children().iter().flat_map(motions);
    own.cloned().into_iter().chain(below).collect()
}

fn repeats(node: &Node) -> bool {
    motions(node).iter().any(|motion| motion.repeat.is_some())
}

fn images(node: &Node) -> Vec<&Node> {
    match node {
        Node::Image { .. } => vec![node],
        _ => node.children().iter().flat_map(images).collect(),
    }
}

fn pictures(node: &Node) -> Vec<u64> {
    let hash = |image: &Node| match image {
        Node::Image { hash, .. } => Some(*hash),
        _ => None,
    };
    images(node).into_iter().filter_map(hash).collect()
}

fn fits_and_what_stands_in(node: &Node) -> Vec<(wire::ImageObjectFit, Vec<u64>)> {
    let rules = |image: &Node| match image {
        Node::Image {
            image_style,
            state_children,
            ..
        } => {
            let stands_in = state_children.iter().flat_map(pictures).collect();
            Some((image_style.object_fit, stands_in))
        }
        _ => None,
    };
    images(node).into_iter().filter_map(rules).collect()
}

fn only_asleep() -> Looks {
    [(Look::Asleep, held(b"asleep"))].into_iter().collect()
}

fn hash_of(bytes: &'static [u8]) -> u64 {
    let shown = drawn(None, Picture::Drawn(held(bytes)), Looks::default());
    pictures(&shown)[0]
}

#[test]
fn every_look_is_the_square_of_one_face() {
    let looks = [
        duck::Look::Awake,
        duck::Look::Shut,
        duck::Look::Startled,
        duck::Look::Asleep,
        duck::Look::Night,
        duck::Look::Asking,
        duck::Look::Glad,
        duck::Look::Stuck,
    ];
    for look in looks {
        let size = crate::picture::picture_size(picture(look));
        assert_eq!(size, Some((256, 256)), "{look:?}");
    }
}

#[test]
fn a_face_moves_on_its_own_only_while_its_agent_is_at_work() {
    for stirs in EVERY {
        let is_at_work = matches!(stirs, Stirs::AtWork { .. });
        assert_eq!(repeats(&the_duck(stirs)), is_at_work, "{stirs:?}");
        let its_own = drawn(Some(stirs), photo(), every_look());
        assert_eq!(repeats(&its_own), is_at_work, "{stirs:?}");
    }
    for stands_still in [SLEPT, Stirs::Asking, Stirs::Stuck] {
        assert!(motions(&the_duck(stands_still)).is_empty());
        let its_own = drawn(Some(stands_still), photo(), every_look());
        assert!(motions(&its_own).is_empty(), "{stands_still:?}");
    }
}

#[test]
fn an_agent_shows_its_own_picture_of_what_it_is_at() {
    let shown = |stirs| pictures(&drawn(Some(stirs), photo(), every_look()));
    let [asleep, working, working_on] = [&b"asleep"[..], b"working", b"working on"].map(hash_of);
    let [asking, glad, stuck] = [&b"asking"[..], b"glad", b"stuck"].map(hash_of);
    let avatar = hash_of(b"a photo");
    assert_eq!(shown(SLEPT), [asleep]);
    assert_eq!(shown(NODS_OFF), [asleep, avatar], "awake until it dozes");
    assert_eq!(shown(BUSY), [working, working_on]);
    assert_eq!(shown(NEW), [working, working_on]);
    assert_eq!(shown(Stirs::Asking), [asking]);
    assert_eq!(shown(Stirs::Finished), [asleep, glad], "glad, then asleep");
    assert_eq!(shown(Stirs::Stuck), [stuck]);
    let at_nothing_known = drawn(None, photo(), every_look());
    assert_eq!(pictures(&at_nothing_known), [avatar]);
}

#[test]
fn a_look_an_agent_has_no_picture_for_is_its_avatar_and_never_the_duck() {
    let avatar = hash_of(b"a photo");
    for stirs in [NEW, BUSY, Stirs::Asking, Stirs::Stuck] {
        let shown = drawn(Some(stirs), photo(), only_asleep());
        assert_eq!(pictures(&shown), [avatar], "{stirs:?}");
        assert!(!repeats(&shown), "{stirs:?}");
    }
    let finished = drawn(Some(Stirs::Finished), photo(), only_asleep());
    assert_eq!(pictures(&finished), [hash_of(b"asleep"), avatar]);
}

#[test]
fn every_picture_of_an_account_is_drawn_by_the_rules_of_its_face() {
    let the_duck = pictures(&drawn(None, Picture::Unset, Looks::default()));
    let fills_the_face = (wire::ImageObjectFit::Cover, the_duck);
    let face = drawn(None, photo(), Looks::default());
    let rules_of_the_face = fits_and_what_stands_in(&face);
    assert_eq!(rules_of_the_face, std::slice::from_ref(&fills_the_face));
    for looks in [every_look(), only_asleep()] {
        for stirs in EVERY {
            let shown = drawn(Some(stirs), photo(), looks.clone());
            for rules in fits_and_what_stands_in(&shown) {
                assert_eq!(rules, fills_the_face, "{stirs:?}");
            }
        }
    }
}

#[test]
fn an_agent_with_a_picture_and_no_looks_only_swells_as_it_is_called() {
    let still = drawn(None, photo(), Looks::default());
    for stirs in EVERY.into_iter().filter(|stirs| *stirs != NEW) {
        let shown = drawn(Some(stirs), photo(), Looks::default());
        assert_eq!(shown, still, "{stirs:?}");
    }
    let called = drawn(Some(NEW), photo(), Looks::default());
    assert_eq!(pictures(&called), pictures(&still));
    let moves = motions(&called);
    assert_eq!(moves.len(), 2);
    assert!(moves.iter().all(|motion| motion.repeat.is_none()));
}

#[test]
fn one_that_no_longer_acts_shows_nothing_of_work() {
    let suspended = |stirs| wears(Standing::Suspended, stirs, photo(), every_look());
    assert_eq!(suspended(Some(BUSY)), suspended(None));
}

#[test]
fn what_plays_once_leaves_the_look_it_ends_in() {
    let asleep = pictures(&the_duck(SLEPT));
    for falls_asleep in [NODS_OFF, Stirs::Finished] {
        assert!(pictures(&the_duck(falls_asleep)).starts_with(&asleep));
    }
    let at_work = pictures(&the_duck(BUSY));
    assert_eq!(pictures(&the_duck(NEW))[0], at_work[0]);
    let at_nothing_known = drawn(None, Picture::Unset, Looks::default());
    assert_eq!(pictures(&at_nothing_known), at_work[..1]);
}
