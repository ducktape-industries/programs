//! A room and a thread as new code takes them over, and as a pane opened again does. In the first
//! picture, drawn before the host says a word, the reader is at the row they read, and nothing they
//! hear afterwards moves them.
use super::*;

const FAR_UP: [(f32, bool); 3] = [(44., true), (44., false), (160., true)];

impl Reading {
    fn is_taken_over(&mut self) {
        let state = self.cx.snapshot().expect("its state");
        self.takes_up(&state);
    }

    fn takes_up(&mut self, state: &[u8]) {
        self.view = (self.cx.restore::<Conversation>(state)).expect("new code takes it");
        self.reader = Reader::at(self.reader.pane, self.reader.tall);
    }

    fn shows_at_once(&mut self, stood: &(Option<String>, f32)) {
        self.reader.takes(&self.cx);
        let told = self.reader.lays(&self.cx);
        assert_eq!(&self.top(), stood, "rows of {}", self.reader.tall);
        let stands = self.reader.reported.as_ref().expect("its list is drawn");
        let on_screen = stands.visible_start..stands.visible_end;
        let list = self.cx.find(self.reader.pane).and_then(list_in);
        let Some(Node::List {
            range_start,
            children,
            ..
        }) = list
        else {
            panic!("its list is drawn");
        };
        let sent = *range_start..*range_start + children.len();
        let is_whole = sent.start <= on_screen.start && on_screen.end <= sent.end;
        assert!(is_whole, "{on_screen:?} on the screen, {sent:?} sent");
        self.cx.tick(told);
    }

    fn hears(&mut self, frame: Given) {
        self.cx.host().stream::<HostVisible>().send(true);
        given(&mut self.cx, frame, true);
        self.reader.settles(&mut self.cx, FRAMES);
        holding(&mut self.cx, Some(7));
    }

    fn wheels_up(&mut self) {
        for _ in 0..5 {
            self.reader.wheel(250.);
            self.reader.settles(&mut self.cx, FRAMES);
        }
    }
}

fn a_thread_alone_read_far_up(talk: &Talk, tall: f32) -> Reading {
    let alone = crate::place::in_thread(&room().place_key(), Some(1));
    let (cx, view) = opened_at(&alone, talk);
    let reader = Reader::at("chat-thread-messages", tall);
    let mut reading = Reading { cx, view, reader }.settled();
    reading.wheels_up();
    reading
}

fn stands_there_as_new_code_takes_over(mut reading: Reading) {
    let stood = reading.top();
    reading.is_taken_over();
    reading.shows_at_once(&stood);
    reading.hears(visit(1));
    reading.holds("all it hears", &stood);
}

#[test]
fn new_code_for_a_room_read_far_up_stands_where_the_old_did() {
    for (tall, landed) in FAR_UP {
        let reading = Reading::far_up(talk_of(300, 0), tall, landed);
        stands_there_as_new_code_takes_over(reading);
    }
}

#[test]
fn new_code_for_a_room_read_deep_in_a_run_the_reader_unfolded_stands_where_the_old_did() {
    let messages = 200;
    let is_among_the_first = |id: &str| (1..=50).any(|seq| id == format!("m{seq}"));
    for tall in SIZES {
        let talk = told_by_a_program(messages, messages);
        let mut reading = Reading::of(talk, tall).settled();
        let first = oldest(&reading.view, Pane::Timeline);
        assert_eq!(first, 1, "a folded run is read to its start");
        (reading.cx).simulate_click(&format!("chat-burst-m{first}-toggle"));
        reading.reader.settles(&mut reading.cx, FRAMES);
        let mut wheels = 0;
        while reading.top().0.is_none_or(|top| is_among_the_first(&top)) {
            assert!(wheels < 400, "it never came deep into the run");
            reading.reader.wheel(-250.);
            reading.reader.settles(&mut reading.cx, FRAMES);
            wheels += 1;
        }
        assert!(!reading.reader.is_following(), "its newest is far below");
        stands_there_as_new_code_takes_over(reading);
    }
}

#[test]
fn new_code_for_a_thread_alone_read_far_up_stands_where_the_old_did() {
    for tall in SIZES {
        let reading = a_thread_alone_read_far_up(&talk_of(1, 200), tall);
        assert!(!reading.reader.is_following(), "the newest is far below");
        stands_there_as_new_code_takes_over(reading);
    }
}

#[test]
fn a_pane_opened_again_stands_where_it_was_left_unless_its_route_names_a_message() {
    for (tall, landed) in FAR_UP {
        for names in [None, Some(21)] {
            let mut reading = Reading::far_up(talk_of(300, 0), tall, landed);
            let stood = reading.top();
            let state = reading.cx.snapshot().expect("its state");
            let route = conversations::link::path(&room(), names).join("/");
            reading.cx.host().stream::<HostRoute>().hold(route);
            reading.takes_up(&state);
            if names.is_none() {
                reading.shows_at_once(&stood);
                reading.hears(visit(1));
                reading.holds("the route it is opened with", &stood);
                continue;
            }
            reading.hears(visit(1));
            reading.reader.settles(&mut reading.cx, FRAMES);
            assert_ne!(reading.top(), stood, "it goes to the message");
        }
    }
}

#[test]
fn the_rows_an_embedder_supplies_stand_in_their_places_as_new_code_takes_over() {
    let mut reading = Reading::of(talk_among(10, 800), 44.);
    asked_of_an_embedder_with(&mut reading, 800);
    let mut reading = reading.settled();
    reading.wheels_up();
    let stood = reading.top();
    let row = stood.0.as_deref().unwrap_or_default();
    assert!(row.starts_with("hosted-"), "{row}");
    reading.is_taken_over();
    reading.shows_at_once(&stood);
    reading.hears(with_rows(1));
    reading.holds("the rows are read again", &stood);
}

#[test]
fn a_reader_far_up_in_a_room_stays_when_more_came_meanwhile_than_one_read_brings() {
    let talk = talk_of(300, 0);
    let mut reading = Reading::far_up(talk.clone(), 44., false);
    assert!(!reading.is_landed(), "it holds the newest");
    let stood = reading.top();
    let state = reading.cx.snapshot().expect("its state");
    let since = (301..=700).map(|seq| row(seq, 8, "said since"));
    talk.rows.borrow_mut().extend(since);
    reading.takes_up(&state);
    reading.shows_at_once(&stood);
    reading.hears(visit(1));
    reading.holds("the newest are read", &stood);
    let held = rows_held(&reading.view, Pane::Timeline);
    assert_eq!(held.last(), Some(&300), "what lies between is not read");
    assert!(reading.is_landed(), "and more are said to follow");
}

#[test]
fn a_reader_far_up_in_a_thread_stays_when_more_came_meanwhile_than_one_read_brings() {
    let talk = talk_of(1, 200);
    let mut reading = a_thread_alone_read_far_up(&talk, 44.);
    let has_newer = |reading: &Reading| {
        let thread = |chat: &Conversation| chat.thread(1).is_some_and(|thread| thread.has_newer);
        reading.view.read(thread)
    };
    assert!(!has_newer(&reading), "it holds the newest");
    let stood = reading.top();
    let state = reading.cx.snapshot().expect("its state");
    let since = (202..=600).map(|seq| MsgRow {
        thread: Some(1),
        ..row(seq, 8, "said since")
    });
    talk.replies.borrow_mut().extend(since);
    reading.takes_up(&state);
    reading.shows_at_once(&stood);
    reading.hears(visit(1));
    reading.holds("the newest are read", &stood);
    let held = replies_held(&reading.view);
    assert_eq!(held.last(), Some(&201), "what lies between is not read");
    assert!(has_newer(&reading), "and more are said to follow");
}

#[test]
fn new_code_over_a_tags_posts_gives_the_reader_their_row_back_as_the_tag_is_let_go() {
    let of_a_tag = Given {
        tag: Some("bug".into()),
        ..visit(1)
    };
    let mut reading = Reading::far_up(talk_of(300, 0), 44., true);
    let stood = reading.top();
    given(&mut reading.cx, of_a_tag.clone(), true);
    reading.reader.settles(&mut reading.cx, FRAMES);
    assert_ne!(reading.top(), stood);
    reading.is_taken_over();
    reading.hears(of_a_tag);
    reading.reader.settles(&mut reading.cx, FRAMES);
    given(&mut reading.cx, visit(1), true);
    reading.holds("the tag let go", &stood);
}

#[test]
fn a_state_that_does_not_say_where_its_reader_stood_is_read_again() {
    let mut reading = Reading::far_up(talk_of(300, 0), 44., true);
    let stood = reading.top();
    let mut older = (reading.view).read(|chat| serde_json::to_value(chat).expect("its state"));
    let fields = older.as_object_mut().expect("a view's fields");
    fields.remove("timeline_drawn").expect("where it stood");
    reading.takes_up(&view::wire::encode(&older));
    let held = rows_held(&reading.view, Pane::Timeline).len();
    assert!(held as f32 > HEIGHT / 44., "a pane of them is read: {held}");
    reading.hears(visit(1));
    reading.holds("the room read anew", &stood);
}
