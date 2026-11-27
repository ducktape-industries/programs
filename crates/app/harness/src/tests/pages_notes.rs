use super::*;

const PAGE: u64 = 7;

fn pages_world() -> World {
    let mut world = world();
    world.chain.seat::<pages::Pages>(pages::PROGRAM);
    let page = pages::Op::CreatePage {
        page: PAGE,
        place: pages::Place::Shared,
        parent: None,
        title: "spec".into(),
    };
    world
        .chain
        .submit(signed(ADA), pages::PROGRAM, &page)
        .unwrap();
    world
}

fn told(world: &World) -> Vec<String> {
    let chain = &world.chain;
    let threads = world.threads().into_iter();
    threads
        .flat_map(|row| frames(chain, row.id).into_iter().chain(held(chain, row.id)))
        .filter_map(|body| match body {
            Body::Post { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

fn comment_tagging(account: AccountNumber) -> pages::Op {
    pages::Op::Comment {
        page: PAGE,
        block: pages::TITLE,
        text: "@them look".into(),
        marks: vec![pages::Marked {
            start: 0,
            end: 5,
            style: pages::Style::Mention(format!("<@{account}>")),
        }],
    }
}

#[test]
fn a_mentioned_agent_hears_the_note_as_a_mention_at_its_thread() {
    let world = pages_world();
    world
        .chain
        .submit(signed(BO), pages::PROGRAM, &comment_tagging(world.agent))
        .unwrap();
    let told = told(&world);
    let heard = told.iter().any(|text| {
        text.contains("mentioned you in") & text.contains(&format!("(place {PAGE}.1)"))
    });
    assert!(heard, "{told:?}");
}

#[test]
fn a_note_that_never_reaches_the_agent_tells_it_nothing() {
    let world = pages_world();
    world
        .chain
        .submit(signed(ADA), pages::PROGRAM, &comment_tagging(world.bo))
        .unwrap();
    let told = told(&world);
    let heard = told
        .iter()
        .any(|text| text.contains(&format!("(place {PAGE}.1)")));
    assert!(!heard, "{told:?}");
}

#[test]
fn an_agent_woken_by_a_note_is_told_its_reply_wakes_the_next_one_and_not_that_a_note_is_held() {
    let names = ["ada".to_owned()];
    assert_eq!(
        crate::agents::also_tagged_note(&names, false),
        "(Also tagged in this message, not woken: ada. Mention whoever should take it next in your reply: your reply wakes them.)"
    );
    assert!(
        crate::agents::also_tagged_note(&names, true)
            .ends_with("they get this message with your tag.)")
    );
}

#[test]
fn a_reason_name_is_heard_only_from_the_program_that_defines_it() {
    let defined = |name: &str| attribution::Reason::Defined(name.into());
    let thread = defined(::conversations::attributed::THREAD);
    assert_eq!(
        crate::agents::heard_as(::conversations::PROGRAM, &thread),
        Some(crate::hearing::Heard::Thread)
    );
    assert_eq!(crate::agents::heard_as(pages::PROGRAM, &thread), None);
    assert_eq!(crate::agents::heard_as("forge", &thread), None);
    assert_eq!(
        crate::agents::heard_as(pages::PROGRAM, &defined(pages::attributed::ANSWER)),
        Some(crate::hearing::Heard::Thread)
    );
    assert_eq!(
        crate::agents::heard_as(pages::PROGRAM, &defined(pages::attributed::FOLLOW)),
        None
    );
    assert_eq!(
        crate::agents::heard_as(pages::PROGRAM, &attribution::Reason::Mention),
        Some(crate::hearing::Heard::Mention)
    );
}
