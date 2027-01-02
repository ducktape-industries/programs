//! The words on a decision button belong to the asker, never to the signature machinery.
use super::*;
use approvals::{Decision, DecisionAnswer, Op, Undo};
use view::methods::{LinkPlace, LinkVisit};

const POST: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/launch/42";

fn question(n: u64, change: impl FnOnce(&mut Decision)) -> Approval {
    let Op::AskDecision {
        asks, mut decision, ..
    } = approvals::examples::ask_decision()
    else {
        unreachable!()
    };
    change(&mut decision);
    asked(n, &asks, Target::Decision(decision))
}

fn picture_file(cx: &TestAppContext, width: u32, height: u32) {
    use files_trait::{Contents, EntryInfo, Held, Node, Piece, Query, Reply, Stood};

    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(width.to_be_bytes());
    png.extend(height.to_be_bytes());
    let size = png.len() as u64;
    cx.host()
        .handle::<Asks<files_trait::Asked>>(move |query| match query {
            Query::Begins { at, .. } => Ok(Reply::Contents(Contents {
                snapshot: at.expect("the snapshot a picture was offered at"),
                bytes: png.clone(),
                ends: true,
            })),
            Query::Stat { path, at } => Ok(Reply::Stood(Stood {
                snapshot: at,
                entry: Some(EntryInfo {
                    path,
                    node: Node::File {
                        file: BlobId::Sha256([1; 32]),
                        size,
                        exec: false,
                    },
                    meta: BTreeMap::new(),
                }),
            })),
            Query::Held { file } => Ok(Reply::Held(Some(Held {
                size,
                meta: BTreeMap::new(),
                pieces: vec![Piece {
                    blob: file,
                    len: size,
                }],
                sealed: false,
            }))),
            other => panic!("unexpected picture query: {other:?}"),
        });
}

#[test]
fn the_choices_follow_the_caption_at_the_height_the_picture_fits() {
    let picture = |alt: &str| approvals_contract::Picture {
        path: "/shared/desk.png".into(),
        snapshot: [2; 32],
        alt: alt.into(),
    };
    for (pane, (w, h), touch, card, multiple) in [
        (1440., (1280, 860), false, false, false),
        (280., (1280, 860), false, true, true),
        (390., (600, 1200), true, false, true),
        (390., (130, 65), true, false, false),
    ] {
        let ask = question(3, |d| {
            d.points[0].pictures = vec![picture("Morning")];
            if multiple {
                d.points[0].asks = Some("Weekdays?".into());
                d.points.push(d.points[0].clone());
                d.points[1].asks = Some("Weekends?".into());
                d.points[1].pictures = vec![picture("Evening")];
                d.points[0].pictures.insert(0, picture("Before opening"));
            }
        });
        let signer = ask.signers[0];
        let book = Book::of(vec![ask]).came_from(3, POST);
        let mut cx = hosting(&book);
        picture_file(&cx, w, h);
        let framing = cx.host().stream::<FramingGiven>();
        cx.open::<Requests>();
        framing.send(match card {
            true => Framing {
                layout: FrameLayout::Flow,
                ..Framing::default()
            },
            false => Framing::default(),
        });
        cx.host().stream::<HostRoute>().send("3".into());
        cx.simulate_resize(pane, 844.);
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_rem_size(18.);
        }
        cx.run_until_parked();
        sign_in(&cx, signer);
        cx.run_until_parked();
        let check = |cx: &TestAppContext| {
            let page = view::testing::laid::laid(cx.node("decision"), cx.styles(), pane);
            let column = page.place("decision").unwrap().width();
            let width = f32::from(view::design::rem(w.into()).to_pixels(cx.rem_size())).min(column);
            let root = view::px(view::design::ROOT as f32);
            let between = f32::from(view::design::space::XS.to_pixels(root));
            let after = f32::from(view::design::space::MD.to_pixels(root));
            let captions = page.said();
            let caption = |alt: &str| captions.iter().find(|s| s.says == alt).unwrap().within;
            let pictures = page.pictures();
            let before = |alt: &str| {
                let top = caption(alt).top;
                let picture = pictures
                    .iter()
                    .find(|p| (top - p.bottom - between).abs() <= 1.)
                    .unwrap();
                assert!((picture.width() - width).abs() <= 1.);
                assert!((picture.height() - width * h as f32 / w as f32).abs() <= 1.);
                picture.top
            };
            let choices = |point, alt| {
                let options = page.place(&format!("decision-3-{point}")).unwrap();
                let gap = options.top - caption(alt).bottom;
                assert!((gap - after).abs() <= 1., "{pane}: {gap} below {alt}");
            };
            choices(0, "Morning");
            let morning = before("Morning");
            if multiple {
                before("Before opening");
                assert!((morning - caption("Before opening").bottom - between).abs() <= 1.);
                before("Evening");
                choices(1, "Evening");
            }
        };
        check(&cx);
        let send = if multiple {
            "decision-all"
        } else {
            "decision-yes"
        };
        press(&mut cx, send);
        assert!(cx.has_text("Chosen"));
        check(&cx);
    }
}

#[test]
fn an_answer_in_the_thread_still_leaves_the_exact_post_and_the_work_with_the_answer() {
    let ask = question(3, |d| d.points[0].yes.says = approvals::APPROVE.into());
    let book = Book::of(vec![ask]).came_from(3, POST);
    let mut cx = opened(&book, 3);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(cx.has_text("Desk shifts"), "{:?}", cx.texts());
    assert!(cx.has_text("One more paid hour each weekday."));
    assert!(shows(&cx, "decision-origin"));
    assert!(!shows(&cx, "approval-verb-0"));
    press(&mut cx, "decision-yes");
    assert!(cx.host().requests::<OpBulk>().is_empty());
    let sends = cx.host().requests::<NamedSubmit>();
    assert_eq!(sends.len(), 1);
    assert_eq!(
        sends[0].body,
        abi::encode(&Op::AnswerDecision {
            n: 3,
            answer: DecisionAnswer::single(true)
        })
    );
    assert!(cx.has_text("Yes: Approve"), "{:?}", cx.texts());
    assert!(seen_in(&cx, "decision-side-0-true").contains(&"Chosen".to_owned()));
    assert!(!seen_in(&cx, "decision-side-0-false").contains(&"Chosen".to_owned()));
    assert!(!shows(&cx, "decision-yes"));
    assert!(shows(&cx, "decision-work"));
    press(&mut cx, "decision-origin");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [POST]);
}

fn final_say(d: &mut Decision) {
    d.points[0].undo = Undo::Cannot {
        why: "The shift will already be paid for.".into(),
    };
}

#[test]
fn an_irreversible_yes_takes_a_slide_but_a_no_does_not() {
    let book = Book::of(vec![question(3, final_say)]).came_from(3, POST);
    let mut cx = opened(&book, 3);
    assert!(shows(&cx, "decision-yes-knob"), "{:?}", cx.texts());
    press(&mut cx, "decision-no");
    assert!(cx.has_text("No: Keep nine"), "{:?}", cx.texts());
}

#[test]
fn an_irreversible_recommendation_is_not_a_preselected_yes() {
    let ask = question(3, |d| {
        d.points[0].asks = Some("Weekdays?".into());
        d.points.push(d.points[0].clone());
        d.points[1].asks = Some("Weekends?".into());
        final_say(d);
    });
    let book = Book::of(vec![ask]).came_from(3, POST);
    let mut cx = opened(&book, 3);
    assert!(!shows(&cx, "decision-all"));
    press(&mut cx, "decision-side-0-true");
    assert!(shows(&cx, "decision-all-knob"));
    press(&mut cx, "decision-side-0-false");
    assert!(!shows(&cx, "decision-all-knob"));
    press(&mut cx, "decision-all");
    let sends = cx.host().requests::<NamedSubmit>();
    assert_eq!(
        sends[0].body,
        abi::encode(&Op::AnswerDecision {
            n: 3,
            answer: DecisionAnswer::Points { yes: vec![1] }
        })
    );
}

fn on_a_phone() -> TestAppContext {
    let ask = question(3, |d| {
        d.points[0].asks = Some("Weekdays?".into());
        d.points.push(d.points[0].clone());
        d.points[1].asks = Some("Weekends?".into());
        d.points[1].undo = Undo::Cannot {
            why: "The shift will already be paid for.".into(),
        };
    });
    let book = Book::of(vec![ask]).came_from(3, POST);
    let mut cx = hosting(&book);
    let framing = cx.host().stream::<FramingGiven>();
    cx.open::<Requests>();
    framing.send(Framing::default());
    cx.host().stream::<HostRoute>().send("3".into());
    cx.simulate_resize(390., 844.);
    cx.simulate_touch(true);
    cx.simulate_theme(true);
    cx.run_until_parked();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    press(&mut cx, "decision-side-1-false");
    cx
}

#[test]
fn both_sends_can_scroll_above_an_unread_reply_and_each_point_keeps_its_own_answer() {
    let mut cx = on_a_phone();
    let page =
        view::testing::laid::laid_within(cx.node("approval-page"), cx.styles(), (390., 844.));
    let pane = page.place("approval-picked").unwrap();
    let end = page.place("approval-scroll-end").unwrap();
    let scroll = (end.bottom - pane.bottom).max(0.);
    let unread_top_from_bottom = 144. + 54. + 20.;
    for send in ["decision-all", "decision-write"] {
        let button = page.place(send).unwrap();
        assert!(button.top - scroll > pane.top, "{send}");
        assert!(
            button.bottom - scroll < pane.bottom - unread_top_from_bottom,
            "{send}"
        );
    }
    assert!(!cx.has_text("Chosen"));
    press(&mut cx, "decision-all");
    let sends = cx.host().requests::<NamedSubmit>();
    assert_eq!(sends.len(), 1);
    assert_eq!(
        sends[0].body,
        abi::encode(&Op::AnswerDecision {
            n: 3,
            answer: DecisionAnswer::Points { yes: vec![0] }
        })
    );
    for (i, yes) in [true, false].into_iter().enumerate() {
        for side in [true, false] {
            let row = format!("decision-side-{i}-{side}");
            assert_eq!(
                seen_in(&cx, &row).contains(&"Chosen".to_owned()),
                side == yes
            );
        }
    }
}

#[test]
fn sending_words_marks_neither_the_recommendation_nor_the_draft() {
    let mut cx = on_a_phone();
    let Node::Field { placeholder, .. } = cx.node("decision-words") else {
        panic!("missing words field");
    };
    assert_eq!(placeholder, "Answer in your own words");
    let text = "Only on Mondays.";
    cx.simulate_input("decision-words", text);
    cx.run_until_parked();
    press(&mut cx, "decision-write");
    let sends = cx.host().requests::<NamedSubmit>();
    assert_eq!(sends.len(), 1);
    assert_eq!(
        sends[0].body,
        abi::encode(&Op::AnswerDecision {
            n: 3,
            answer: DecisionAnswer::Words { text: text.into() }
        })
    );
    assert!(cx.has_text(text));
    assert!(!cx.has_text("Chosen"));
}

#[test]
fn the_old_link_keeps_its_words_and_never_offers_the_new_choices() {
    let old = Approval {
        state: State::Closed,
        ..question(3, |_| {})
    };
    let new = question(4, |d| d.instead_of = Some(3));
    let book = Book::of(vec![old, new])
        .came_from(3, POST)
        .came_from(4, POST);
    let cx = opened(&book, 3);
    assert!(shows(&cx, "decision-replaced"));
    assert!(shows(&cx, "decision-origin"));
    assert!(!shows(&cx, "decision-words"));
    assert!(!shows(&cx, "decision-yes"));
}

#[test]
fn a_decision_cannot_be_added_to_a_batch_of_signatures() {
    let book = Book::of(vec![
        question(3, |_| {}),
        asked(4, "Archive tests", one(archive("tests", true))),
        asked(5, "Rename builds", one(rename("builds", "ships"))),
    ])
    .came_from(3, POST);
    let cx = many::wide(&book);
    assert!(shows(&cx, "approval-tick-4"));
    assert!(!shows(&cx, "approval-tick-3"));
}
