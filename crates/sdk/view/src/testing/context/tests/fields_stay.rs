//! A field being typed in stands under the same ids from one frame to the next, the first frame of
//! new code too.
use super::*;
use crate::TextField;

#[derive(Default, Serialize, Deserialize)]
struct Note {
    words: TextField,
    #[serde(skip)]
    line: Option<Line>,
}

#[derive(Clone, Copy)]
enum Line {
    Named,
    Unnamed,
    Beside,
}

impl View for Note {
    const NAME: &'static str = "Note";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
}

impl Render for Note {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl crate::IntoElement {
        let words = crate::Input::new("words", &self.words, "Words");
        let screen = crate::div().id("screen");
        match self.line {
            None => screen.child(words),
            Some(Line::Named) => screen.child(crate::div().id("foot").child("busy").child(words)),
            Some(Line::Unnamed) => screen.child(crate::div().child("busy").child(words)),
            Some(Line::Beside) => screen
                .child(crate::div().id("line").child("busy"))
                .child(words),
        }
    }
}

fn typing() -> (TestAppContext, Entity<Note>) {
    let mut cx = TestAppContext::new();
    let note = cx.open::<Note>();
    cx.simulate_focus("words");
    cx.simulate_input("words", "half a wo");
    (cx, note)
}

fn shows(cx: &mut TestAppContext, note: &Entity<Note>, line: Option<Line>) {
    cx.update(note, |note, _, cx| {
        note.line = line;
        cx.notify();
    });
    cx.run_until_parked();
}

#[test]
fn what_comes_beside_a_field_or_around_it_without_an_id_leaves_it_the_keys() {
    let (mut cx, note) = typing();
    for line in [Some(Line::Unnamed), Some(Line::Beside), None] {
        shows(&mut cx, &note, line);
        assert_eq!(cx.focused().and_then(Node::key), Some("words"));
    }
}

#[test]
#[should_panic(expected = "whoever was typing lost the keyboard")]
fn an_id_that_comes_around_a_field_fails_the_test() {
    let (mut cx, note) = typing();
    shows(&mut cx, &note, Some(Line::Named));
}

#[test]
#[should_panic(expected = "whoever was typing lost the keyboard")]
fn an_id_that_new_code_draws_only_later_fails_the_test() {
    let mut cx = TestAppContext::new();
    cx.open_dressed::<Note>(|note| note.line = Some(Line::Named));
    cx.simulate_focus("words");
    let kept = cx.snapshot().expect("a snapshot");
    cx.restore::<Note>(&kept).expect("the code takes its own");
}
