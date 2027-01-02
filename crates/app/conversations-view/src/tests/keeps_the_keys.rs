//! What a person types in a room or a thread goes on being typed there whatever moves around it: an
//! agent that begins to work and is done, another's message, new code of this view.
use super::dropped::with_a_reply;
use super::full_width::{IN_THE_ROOM, IN_THE_THREAD, at_work, drawn, framed, page_wide};
use super::linked::{Works, says};
use super::staged_pictures::under;
use super::*;
use conversations::frame::Given;
use view::wire::Node;

struct Typing {
    cx: TestAppContext,
    works: Works,
    talk: Talk,
    thread: Option<u64>,
    editor: String,
    line: &'static str,
}

#[derive(Clone, Copy)]
enum Writes {
    Room,
    ThreadAlone,
    ThreadBelow,
}

impl Typing {
    fn begins(writes: Writes, touch: bool) -> Self {
        let (works, talk) = (Works::default(), with_a_reply());
        let route = match writes {
            Writes::ThreadAlone => a_whole_page_thread(2),
            Writes::Room | Writes::ThreadBelow => page_wide(),
        };
        let (mut cx, view) = drawn(true, route, talk.clone(), |cx| works.serve(cx));
        if !touch {
            cx.simulate_touch(false);
            cx.simulate_resize(1100., 780.);
        }
        if let Writes::ThreadBelow = writes {
            cx.simulate_click("chat-message-m2-replies");
        }
        cx.run_until_parked();
        let (thread, line) = match writes {
            Writes::Room => (None, IN_THE_ROOM),
            Writes::ThreadAlone | Writes::ThreadBelow => (Some(2), IN_THE_THREAD),
        };
        let editor = format!("{}/editor", under(&view, thread).key());
        cx.simulate_focus(&editor);
        cx.simulate_input(&editor, "half a wo");
        cx.run_until_parked();
        Self {
            cx,
            works,
            talk,
            thread,
            editor,
            line,
        }
    }

    fn an_agent_works(&mut self, works: bool) {
        let marks = works.then(|| at_work().marks.take());
        self.works.marks.replace(marks.unwrap_or_default());
        self.works.now.replace(at_work().now.take());
        self.cx.host().stand::<agents_trait::Asked>().moved();
        self.cx.run_until_parked();
        if works {
            assert!(!says(&self.cx, self.line).is_empty(), "{}", self.line);
        } else {
            assert!(self.cx.find(self.line).is_none(), "{}", self.line);
        }
    }

    fn another_posts(&mut self) {
        let thread = self.thread;
        let one_more = MsgRow {
            thread,
            ..row(6, 9, "one more")
        };
        let said_there = match thread {
            Some(_) => &self.talk.replies,
            None => &self.talk.rows,
        };
        said_there.borrow_mut().push(one_more);
        moved(&mut self.cx);
        assert!(self.cx.has_text("one more"));
    }

    fn new_code_lands(&mut self) {
        let kept = self.cx.snapshot().expect("the view hands its state over");
        self.cx
            .restore::<Conversation>(&kept)
            .expect("new code takes the state");
        self.has_the_keys("before it hears its frame");
        self.cx.host().stream::<HostSession>().send(session());
        self.cx.host().stream::<HostVisible>().send(true);
        let wide = Given {
            full_width: true,
            ..Given::default()
        };
        framed(&mut self.cx, &wide);
        assert!(self.cx.find(self.line).is_some());
    }

    fn has_the_keys(&self, when: &str) {
        let held = self.cx.focused().and_then(Node::key);
        assert_eq!(held, Some(self.editor.as_str()), "{when}");
        let written = self.cx.field_text(&self.editor);
        assert_eq!(written.as_deref(), Some("half a wo"), "{when}");
    }
}

fn news_leaves_the_keys(writes: Writes) {
    for touch in [false, true] {
        let mut typing = Typing::begins(writes, touch);
        let on = |news: &str| format!("{news}, by touch: {touch}");
        typing.has_the_keys(&on("as it is typed"));
        typing.an_agent_works(true);
        typing.has_the_keys(&on("an agent began to work"));
        typing.an_agent_works(false);
        typing.has_the_keys(&on("the agent is done"));
        typing.another_posts();
        typing.has_the_keys(&on("another posted"));
    }
}

#[test]
fn whoever_writes_to_a_room_goes_on_writing_as_others_work_and_post() {
    news_leaves_the_keys(Writes::Room);
}

#[test]
fn whoever_replies_in_a_thread_alone_goes_on_writing_as_others_work_and_post() {
    news_leaves_the_keys(Writes::ThreadAlone);
}

#[test]
fn whoever_replies_in_a_thread_below_its_message_goes_on_writing_as_others_work_and_post() {
    news_leaves_the_keys(Writes::ThreadBelow);
}

#[test]
fn whoever_writes_goes_on_writing_as_new_code_lands() {
    for writes in [Writes::Room, Writes::ThreadAlone, Writes::ThreadBelow] {
        for touch in [false, true] {
            let mut typing = Typing::begins(writes, touch);
            typing.an_agent_works(true);
            typing.new_code_lands();
            typing.has_the_keys(&format!("new code landed, by touch: {touch}"));
        }
    }
}
