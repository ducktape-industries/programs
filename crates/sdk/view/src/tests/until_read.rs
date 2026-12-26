//! A place that shows one page after another keeps the last one until the next is read, and has the
//! next over it meanwhile, unseen until the read has lasted.
use super::*;

struct Readers(u32);

#[derive(Default, Serialize, Deserialize)]
struct Book {
    page: u32,
    is_reading: bool,
    note: TextField,
    #[serde(skip)]
    readers: Option<Entity<Readers>>,
}
impl View for Book {
    const NAME: &'static str = "Book";
    fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self::default()
    }
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.readers = Some(cx.new(|_| Readers(1)));
    }
}
impl Render for Book {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let turned = cx.listener(|book: &mut Self, _: &ClickEvent, _, cx| {
            book.page += 1;
            book.is_reading = true;
            cx.notify();
        });
        let asked_again = cx.listener(|book: &mut Self, _: &ClickEvent, _, cx| {
            book.is_reading = true;
            cx.notify();
        });
        let answered = cx.listener(|book: &mut Self, _: &ClickEvent, _, cx| {
            book.is_reading = false;
            cx.notify();
        });
        let turned_back = cx.listener(|book: &mut Self, _: &ClickEvent, _, cx| {
            (book.page, book.is_reading) = (book.page - 1, false);
            cx.notify();
        });
        let press = |id: &'static str| div().id(id).role(Role::Button).aria_label(id).focusable();
        let spread = cx.part("spread", |book, _, cx| {
            let (page, is_read) = (book.page, !book.is_reading);
            let place = cx.until_read(
                div().id("place"),
                format!("page-{page}"),
                is_read,
                move |book, _, cx| {
                    let words = match book.is_reading {
                        true => "Reading".to_owned(),
                        false => format!("Words of page {page}"),
                    };
                    let note = Input::new(format!("note-{page}"), &book.note, "Note");
                    let readers = cx.part("readers", |book, _, _| {
                        let readers = book.readers.as_ref().expect("attached");
                        let words = readers.read(|readers| format!("{} readers", readers.0));
                        div().id("readers").child(words)
                    });
                    div().child(words).child(note).child(readers)
                },
            );
            div().id("spread").child(place)
        });
        div()
            .id("book")
            .child(press("turn").on_click(turned))
            .child(press("turn-back").on_click(turned_back))
            .child(press("ask-again").on_click(asked_again))
            .child(press("answer").on_click(answered))
            .child(spread)
    }
}

fn pages(cx: &TestAppContext) -> Vec<String> {
    let place = cx.node("place").children();
    let named = place.iter().filter_map(|page| page.identity()?.name());
    named.map(str::to_owned).collect()
}

fn unseen_for(cx: &TestAppContext, page: &str) -> Option<u32> {
    let motion = cx.interactivity(page).motion.as_ref()?;
    Some(motion.enter.as_ref()?.timing.delay_ms)
}

#[test]
fn a_page_stands_until_the_one_turned_to_is_read() {
    let mut cx = TestAppContext::new();
    cx.open::<Book>();
    cx.simulate_click("turn");
    assert_eq!(pages(&cx), ["page-0", "page-1"]);
    assert!(cx.has_text("Words of page 0"), "{:?}", cx.texts());
    assert!(unseen_for(&cx, "page-1") > Some(design::READ_UNSEEN_MS));
    assert!(cx.interactivity("page-1").occlude);
    cx.simulate_click("answer");
    assert_eq!(pages(&cx), ["page-1"]);
    assert!(cx.has_text("Words of page 1"), "{:?}", cx.texts());
    assert_eq!(unseen_for(&cx, "page-1"), None);
}

#[test]
fn a_page_turned_past_before_it_was_read_never_stands() {
    let mut cx = TestAppContext::new();
    cx.open::<Book>();
    cx.simulate_click("turn");
    cx.simulate_click("turn");
    assert_eq!(pages(&cx), ["page-0", "page-2"]);
    cx.simulate_click("answer");
    assert_eq!(pages(&cx), ["page-2"]);
}

#[test]
fn the_page_that_stands_is_drawn_as_it_is_while_it_is_read_again() {
    let mut cx = TestAppContext::new();
    cx.open::<Book>();
    cx.simulate_click("ask-again");
    assert_eq!(pages(&cx), ["page-0"]);
    assert!(cx.has_text("Reading"), "{:?}", cx.texts());
}

#[test]
fn a_field_typed_in_before_its_page_was_read_keeps_the_keys() {
    let mut cx = TestAppContext::new();
    let book = cx.open::<Book>();
    cx.simulate_click("turn");
    cx.simulate_focus("note-1");
    cx.update(&book, |book, _, cx| {
        book.is_reading = false;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(pages(&cx), ["page-1"]);
    let holds_the_keys = cx.focused().and_then(|node| node.identity()?.name());
    assert_eq!(holds_the_keys, Some("note-1"));
}

#[test]
fn a_page_takes_no_press_for_as_long_as_it_is_unseen() {
    let mut cx = TestAppContext::new();
    cx.open::<Book>();
    cx.simulate_click("turn");
    let over_all_of_it = cx.node("page-1").children().last();
    let name = over_all_of_it.and_then(|node| node.identity()?.name());
    assert_eq!(name, Some("unseen"));
    assert!(cx.interactivity("unseen").occlude);
    assert_eq!(unseen_for(&cx, "unseen"), unseen_for(&cx, "page-1"));
    cx.simulate_click("answer");
    assert!(cx.find("unseen").is_none());
}

#[test]
fn what_moves_in_a_page_that_gives_way_is_seen_where_the_reader_turns_back_to_it() {
    let mut cx = TestAppContext::new();
    let book = cx.open::<Book>();
    let readers = book.read(|book| book.readers.clone()).expect("attached");
    cx.simulate_click("turn");
    cx.update(&readers, |readers, _, cx| {
        readers.0 += 1;
        cx.notify();
    });
    cx.run_until_parked();
    let told = |cx: &TestAppContext| {
        let texts = cx.texts().into_iter();
        texts
            .filter(|text| text.ends_with("readers"))
            .collect::<Vec<_>>()
    };
    assert_eq!(told(&cx), ["1 readers", "2 readers"]);
    cx.simulate_click("turn-back");
    assert_eq!(pages(&cx), ["page-0"]);
    assert_eq!(told(&cx), ["2 readers"]);
}
