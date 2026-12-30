//! What a face shows at each thing an agent is at: its pictures for that, its avatar for a look it has
//! none for, or the pattern of its name where it has no picture at all.
use super::*;
use crate::design::TOUCH;
use crate::faces::{Looks, Picture};
use crate::wire::{self, Node, SvgSource};
use gpui::ImageFormat;
use identity_contract::{Being, Standing};

const NEW: Stirs = Stirs::AtWork { called: true };
const BUSY: Stirs = Stirs::AtWork { called: false };
const SLEPT: Stirs = Stirs::Asleep { nods_off: None };
const NODS_OFF: Stirs = Stirs::Asleep { nods_off: Some(0) };
const EVERY: [Stirs; 8] = [
    NEW,
    BUSY,
    SLEPT,
    NODS_OFF,
    Stirs::Asking,
    Stirs::Finished,
    Stirs::Glad,
    Stirs::Stuck,
];

fn worn(standing: Standing, stirs: Option<Stirs>, picture: Picture, looks: Looks) -> Worn {
    Worn {
        wearer: Wearer::new(Being::Agent { standing }, "ada", picture),
        stirs,
        looks,
    }
}

fn wears(standing: Standing, stirs: Option<Stirs>, picture: Picture, looks: Looks) -> Node {
    let theme = Theme::light();
    let worn = worn(standing, stirs, picture, looks);
    let face = |_: &mut Context<()>| stirring(worn, TOUCH.avatar, &theme);
    crate::testing::lower(face).0
}

fn drawn(stirs: Option<Stirs>, picture: Picture, looks: Looks) -> Node {
    wears(Standing::Active, stirs, picture, looks)
}

fn held(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()))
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

fn patterns(node: &Node) -> Vec<u64> {
    match node {
        Node::Svg {
            source: SvgSource::Data { hash, .. },
            ..
        } => vec![*hash],
        _ => node.children().iter().flat_map(patterns).collect(),
    }
}

fn fits_and_what_stands_in(node: &Node) -> Vec<(wire::ImageObjectFit, Vec<u64>)> {
    let rules = |image: &Node| match image {
        Node::Image {
            image_style,
            fallback: true,
            state_children,
            ..
        } => {
            let stands_in = patterns(state_children.last()?);
            Some((image_style.object_fit, stands_in))
        }
        Node::Image { image_style, .. } => Some((image_style.object_fit, Vec::new())),
        _ => None,
    };
    images(node).into_iter().filter_map(rules).collect()
}

type Face = (Vec<u64>, Vec<u64>);

fn shows(node: &Node) -> Face {
    (pictures(node), patterns(node))
}

/// What stands in the place of each picture of the face until the app has decoded it.
fn stand_until_decoded(node: &Node) -> Vec<Option<Face>> {
    let stands = |image: &Node| match image {
        Node::Image {
            loading,
            state_children,
            ..
        } => loading.then(|| shows(&state_children[0])),
        _ => None,
    };
    images(node).into_iter().map(stands).collect()
}

fn only_asleep() -> Looks {
    [(Look::Asleep, held(b"asleep"))].into_iter().collect()
}

fn hash_of(bytes: &'static [u8]) -> u64 {
    let shown = drawn(None, Picture::Drawn(held(bytes)), Looks::default());
    pictures(&shown)[0]
}

#[test]
fn a_face_moves_on_its_own_only_while_its_agent_is_at_work() {
    for stirs in EVERY {
        let is_at_work = matches!(stirs, Stirs::AtWork { .. });
        let its_own = drawn(Some(stirs), photo(), every_look());
        assert_eq!(repeats(&its_own), is_at_work, "{stirs:?}");
    }
    for stands_still in [SLEPT, Stirs::Asking, Stirs::Glad, Stirs::Stuck] {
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
    assert_eq!(shown(Stirs::Glad), [glad]);
    assert_eq!(shown(Stirs::Stuck), [stuck]);
    let at_nothing_known = drawn(None, photo(), every_look());
    assert_eq!(pictures(&at_nothing_known), [avatar]);
}

#[test]
fn a_look_an_agent_has_no_picture_for_is_its_avatar() {
    let avatar = hash_of(b"a photo");
    for stirs in [NEW, BUSY, Stirs::Asking, Stirs::Glad, Stirs::Stuck] {
        let shown = drawn(Some(stirs), photo(), only_asleep());
        assert_eq!(pictures(&shown), [avatar], "{stirs:?}");
        assert!(!repeats(&shown), "{stirs:?}");
    }
    let finished = drawn(Some(Stirs::Finished), photo(), only_asleep());
    assert_eq!(pictures(&finished), [hash_of(b"asleep"), avatar]);
}

#[test]
fn every_picture_of_an_account_is_drawn_by_the_rules_of_its_face() {
    let the_pattern = patterns(&drawn(None, Picture::Unset, Looks::default()));
    assert_eq!(the_pattern.len(), 1);
    let fills_the_face = (wire::ImageObjectFit::Cover, the_pattern);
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
fn an_agent_with_no_looks_only_swells_as_it_is_called() {
    for picture in [photo(), Picture::Unset] {
        let shown = |stirs| drawn(stirs, picture.clone(), Looks::default());
        let still = shown(None);
        for stirs in EVERY.into_iter().filter(|stirs| *stirs != NEW) {
            assert_eq!(shown(Some(stirs)), still, "{stirs:?}");
        }
        let called = shown(Some(NEW));
        assert_eq!(pictures(&called), pictures(&still));
        assert_eq!(patterns(&called), patterns(&still));
        let moves = motions(&called);
        assert_eq!(moves.len(), 2);
        assert!(moves.iter().all(|motion| motion.repeat.is_none()));
    }
}

#[test]
fn one_that_no_longer_acts_shows_nothing_of_work() {
    let suspended = |stirs| wears(Standing::Suspended, stirs, photo(), every_look());
    assert_eq!(suspended(Some(BUSY)), suspended(None));
}

#[test]
fn a_look_the_app_has_yet_to_decode_leaves_the_face_as_it_stands_without_one() {
    for avatar in [photo(), Picture::Unset, Picture::Coming] {
        let without_a_look = drawn(None, avatar.clone(), Looks::default());
        let without_a_look = Some(shows(&without_a_look));
        for stirs in EVERY {
            let shown = drawn(Some(stirs), avatar.clone(), every_look());
            let stands = stand_until_decoded(&shown);
            assert_eq!(stands[0], without_a_look, "{stirs:?}");
        }
        let finished = drawn(Some(Stirs::Finished), avatar, every_look());
        let glad_over_asleep = [without_a_look.clone(), without_a_look];
        assert_eq!(stand_until_decoded(&finished), glad_over_asleep);
    }
}

#[test]
fn a_still_face_wears_the_same_picture_and_nothing_on_it_moves() {
    let theme = Theme::light();
    let still = |stirs, looks| {
        let worn = worn(Standing::Active, stirs, photo(), looks);
        crate::testing::lower(|_: &mut Context<()>| still(worn, TOUCH.avatar, &theme)).0
    };
    for stirs in EVERY {
        let shown = still(Some(stirs), every_look());
        let stirring = pictures(&drawn(Some(stirs), photo(), every_look()));
        assert!(motions(&shown).is_empty(), "{stirs:?}");
        assert_eq!(pictures(&shown), stirring[..1], "{stirs:?}");
    }
    let of_no_looks = still(Some(BUSY), Looks::default());
    assert_eq!(of_no_looks, drawn(None, photo(), Looks::default()));
}
