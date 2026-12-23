//! A block beats the heart by the network's name and grows the newest bar of the strip; an older
//! window shows no strip.
use super::*;

fn grows(cx: &TestAppContext, height: u64) -> bool {
    let bar = cx.interactivity(&format!("block-{height}"));
    let motion = bar.motion.as_ref().expect("a bar slides");
    assert!(motion.layout.is_some() && motion.repeat.is_none());
    motion.enter.is_some()
}

#[test]
fn a_block_beats_the_heart_once_and_grows_the_newest_bar_alone() {
    let (mut cx, heads) = ready();
    assert!(cx.find("beat-4200").is_some());
    assert!(!grows(&cx, 4200), "a strip first shown stands still");
    cx.host().handle::<ChainStatus>(|()| {
        Ok(NodeStatus {
            height: 4201,
            ..status()
        })
    });
    heads.send(head());
    cx.run_until_parked();
    assert!(cx.find("beat-4201").is_some() && cx.find("beat-4200").is_none());
    let beat = cx.interactivity("beat-4201").motion.as_ref();
    assert!(beat.is_some_and(|beat| beat.enter.is_some() && beat.repeat.is_none()));
    let block = &cx.interactivity("nodes-pane-block").aria.label;
    assert_eq!(block.as_deref(), Some("4,201"));
    assert!(grows(&cx, 4201) && !grows(&cx, 4200));
    assert!(cx.find("block-4176").is_some() && cx.find("block-4175").is_none());
}

#[test]
fn an_older_window_shows_no_strip() {
    let (mut cx, _heads) = ready();
    assert!(cx.find("nodes-strip").is_some());
    click(&mut cx, "nodes-history-older");
    assert!(cx.find("nodes-strip").is_none());
}
