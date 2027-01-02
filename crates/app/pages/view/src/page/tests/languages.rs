//! A page read in another language: picked from the globe, asked for once, read as its words come, and
//! as it was written again at a press.
use std::cell::{Cell, RefCell};

use agents_trait::mock::Agents;
use agents_trait::{AskableAgent, Work};
use pages::{BlockId, TITLE, ToTranslate, TranslatedPart};
use program::implements::Called;
use store::standings::On;
use view::methods::HostRoute;
use view::testing::Screen;

use super::two_writers::{ADA, Desk, Net, SHARED};
use super::*;
use crate::hand::field_id;
use crate::languages::{Kept, PICKER};

const TECH: u64 = 21;
const CONVERSATION: u64 = 90;
const PHONE: (f32, f32) = (390., 844.);
const LINE: &str = "pages-language";
const ASKS: &str = "pages-language-ask";
const BACK: &str = "pages-language-original";
const WRITTEN: [&str; 2] = ["The van leaves at nine", "Pack the list"];
const IN_KOREAN: [(BlockId, &str); 3] = [
    (TITLE, "계획"),
    (5, "밴은 아홉 시에 떠납니다"),
    (6, "목록을 챙깁니다"),
];

fn with_an_agent() -> Net {
    let net = Net::of(&WRITTEN);
    net.seats(
        agents_trait::NAME,
        Box::new(|_, request| {
            let asked = Called::opened::<agents_trait::Op, agents_trait::Query>(request);
            let asked = asked.expect("whoever runs the agents is asked by its trait");
            let said = Agents::default().answer(&asked).unwrap_or_else(|| {
                agents_trait::Reply::Askable(PageRows {
                    items: vec![AskableAgent {
                        agent: TECH,
                        name: "tech".to_owned(),
                    }],
                    next: None,
                })
            });
            Ok(abi::encode(&said))
        }),
    );
    net
}

fn puts(net: &Net, language: &str, words: &[(BlockId, &str)]) {
    net.a_block_later();
    let left = Query::ToTranslate {
        page: SHARED,
        language: language.to_owned(),
    };
    let left = match net.tells(TECH, left) {
        Ok(Reply::ToTranslate(ToTranslate { parts, .. })) => parts,
        other => panic!("what is left of the page: {other:?}"),
    };
    let parts = words.iter().map(|(block, text)| {
        let part = left.iter().find(|part| part.block == *block);
        TranslatedPart {
            block: *block,
            of: part.expect("a part that is left").of.clone(),
            text: Some((*text).to_owned()),
        }
    });
    let translate = pages::Op::Translate {
        page: SHARED,
        language: language.to_owned(),
        parts: parts.collect(),
    };
    net.send(TECH, translate).expect("the words are kept");
}

struct Reader {
    net: Net,
    desk: Desk,
    agents: Rc<RefCell<Agents>>,
    counted: Rc<Cell<usize>>,
}

impl Reader {
    fn of(net: Net) -> Self {
        let mut desk = Desk::of(&net, ADA);
        let agents = Rc::new(RefCell::new(Agents::default()));
        let asked = agents.clone();
        let host = desk.cx.host();
        host.handle::<view::methods::Query<agents_trait::Asked>>(move |query| {
            let said = asked.borrow().answer(&query);
            said.ok_or_else(|| view::host::malformed("not asked in this test".to_owned()))
        });
        let counted = Rc::new(Cell::new(0));
        let (held, counts) = (net.clone(), counted.clone());
        host.handle::<view::methods::Query<pages::Pages>>(move |query| {
            let is_a_count = matches!(query, Query::Translations { .. });
            counts.set(counts.get() + usize::from(is_a_count));
            held.tells(ADA, query)
        });
        desk.cx.simulate_locale(&["en-GB", "fr-CA"]);
        desk.cx.run_until_parked();
        Self {
            net,
            desk,
            agents,
            counted,
        }
    }

    fn is_on_a_phone(&mut self) {
        self.desk.cx.simulate_touch(true);
        self.desk.cx.simulate_resize(PHONE.0, PHONE.1);
        self.desk.cx.run_until_parked();
    }

    fn presses(&mut self, name: &str) {
        self.desk.cx.simulate_click(name);
        self.desk.cx.run_until_parked();
    }

    fn opens_the_languages(&mut self) {
        self.presses(PICKER);
        let (width, _) = self.desk.cx.viewport();
        let at = ((width - 120., 8.), (28., 28.));
        self.desk
            .cx
            .simulate_bounds("pages-languages-at", at.0, at.1);
        self.desk.cx.run_until_parked();
    }

    fn picks(&mut self, called: &str, tag: &str) {
        self.opens_the_languages();
        let search = format!("{PICKER}-search");
        self.desk.cx.simulate_input(&search, called);
        self.desk.cx.run_until_parked();
        self.presses(&format!("{PICKER}-{tag}"));
        assert!(self.desk.cx.find(&search).is_none());
    }

    fn asked(&self) -> usize {
        let sent = self.desk.cx.host().requests::<Submit<pages::Pages>>();
        let asks = sent.iter();
        asks.filter(|op| matches!(op, pages::Op::AskTranslation { .. }))
            .count()
    }

    fn is_counted_at_an_edit(&mut self) -> bool {
        let before = self.counted.get();
        self.net.writes(6, 0, "a");
        self.desk.hears();
        self.counted.get() > before
    }

    fn says(&self, part: &str) -> bool {
        self.desk.cx.texts().iter().any(|text| text.contains(part))
    }

    #[track_caller]
    fn sees(&self, parts: &[&str]) {
        for part in parts {
            assert!(self.says(part), "{part}: {:?}", self.desk.cx.texts());
        }
    }

    fn offers_to_ask(&self) -> bool {
        self.desk.cx.find(ASKS).is_some()
    }

    fn may_write(&self) -> bool {
        self.desk.cx.field_text(&field_id(5)).is_some()
    }

    fn is_put(&mut self, language: &str, words: &[(BlockId, &str)]) {
        puts(&self.net, language, words);
        self.desk.hears();
    }

    fn is_worked_at(&mut self, work: Work) {
        let link = ducklink::mint(
            super::left::CHAIN,
            pages::PROGRAM,
            &[&SHARED.to_string(), pages::IN, "ko"],
        );
        *self.agents.borrow_mut() = Agents {
            works: vec![work],
            linked: vec![(link.expect("a link"), CONVERSATION)],
            ..Agents::default()
        };
        self.desk.cx.host().stand::<agents_trait::Asked>().moved();
        self.desk.cx.run_until_parked();
    }

    fn offered(&mut self) -> Vec<(String, Option<Kept>)> {
        self.desk.cx.update(&self.desk.pages, |view, _, _| {
            let choices = view.open_page.language.choices().into_iter();
            choices.map(|choice| (choice.tag, choice.kept)).collect()
        })
    }
}

#[test]
fn a_language_picked_is_asked_for_once_and_read_as_its_words_come() {
    for is_a_phone in [false, true] {
        let mut reader = Reader::of(with_an_agent());
        if is_a_phone {
            reader.is_on_a_phone();
        }
        assert!(reader.may_write());
        reader.picks("korean", "ko");
        reader.sees(&["was asked to translate this into Korean", WRITTEN[0]]);
        assert_eq!([reader.may_write(), reader.offers_to_ask()], [false; 2]);
        reader.is_worked_at(Work::of(TECH, CONVERSATION));
        reader.is_put("ko", &IN_KOREAN[1..2]);
        reader.sees(&[
            "is translating this into Korean",
            "1 of 3 done",
            IN_KOREAN[1].1,
            WRITTEN[1],
        ]);
        assert!(!reader.says(WRITTEN[0]));
        reader.is_put("ko", &[IN_KOREAN[0], IN_KOREAN[2]]);
        let written_by = match is_a_phone {
            true => "Korean, by",
            false => "Korean, translated by",
        };
        reader.sees(&[written_by, IN_KOREAN[0].1, IN_KOREAN[1].1, IN_KOREAN[2].1]);
        assert!(!reader.offers_to_ask());
        assert_eq!(reader.asked(), 1);
        assert_eq!(reader.net.words(), WRITTEN);
        reader.presses(BACK);
        assert!(reader.desk.cx.find(LINE).is_none());
        assert!(reader.may_write());
        assert_eq!(reader.desk.words(), WRITTEN);
    }
}

#[test]
fn a_language_the_page_is_in_opens_at_once_and_one_it_has_left_behind_is_asked_for() {
    let net = with_an_agent();
    puts(
        &net,
        "ja",
        &[(TITLE, "計画"), (5, "九時に出ます"), (6, "持ち物")],
    );
    net.writes(5, 0, "Today ");
    puts(&net, "ko", &IN_KOREAN);
    let mut reader = Reader::of(net);
    reader.opens_the_languages();
    reader.sees(&["日本語 · Rotten", "한국어 · Available"]);
    let first = reader.offered();
    let first: Vec<_> = (first.iter().take(5))
        .map(|(tag, kept)| (tag.as_str(), *kept))
        .collect();
    let expected = [
        ("ja", Some(Kept::Rotten)),
        ("ko", Some(Kept::Available)),
        ("en", None),
        ("fr", None),
        ("ar", None),
    ];
    assert_eq!(first, expected);
    reader.presses(&format!("{PICKER}-ko"));
    reader.sees(&["Korean, translated by", IN_KOREAN[1].1]);
    assert_eq!(reader.asked(), 0);
    reader.picks("japanese", "ja");
    reader.sees(&["Today The van leaves at nine", "持ち物"]);
    assert_eq!(reader.asked(), 1);
}

#[test]
fn words_changed_since_read_in_the_original_marked_until_they_are_asked_for() {
    let net = with_an_agent();
    puts(&net, "ko", &IN_KOREAN);
    let mut reader = Reader::of(net);
    reader.picks("korean", "ko");
    let marked = "pages-row-5-changed";
    assert!(reader.desk.cx.find(marked).is_none());
    reader.net.writes(5, 0, "Today ");
    reader.desk.hears();
    reader.sees(&["1 part changed since", "Today The van leaves at nine"]);
    assert!(!reader.says(IN_KOREAN[1].1));
    assert!(reader.desk.cx.find(marked).is_some());
    assert!(reader.desk.cx.find("pages-row-6-changed").is_none());
    assert_eq!(reader.asked(), 0);
    reader.net.a_block_later();
    reader.presses(ASKS);
    assert_eq!(reader.asked(), 1);
    assert!(!reader.offers_to_ask());
    reader.is_put("ko", &[(5, "오늘 밴은 아홉 시에 떠납니다")]);
    reader.sees(&["Korean, translated by", "오늘 밴은 아홉 시에 떠납니다"]);
    assert!(reader.desk.cx.find(marked).is_none());
}

#[test]
fn a_link_into_a_language_opens_the_page_in_it_and_asks_nobody() {
    let mut reader = Reader::of(with_an_agent());
    let routes = reader.desk.cx.host().stream::<HostRoute>();
    routes.send(format!("{SHARED}/in/KO"));
    reader.desk.cx.run_until_parked();
    reader.sees(&["This page isn't in Korean yet", WRITTEN[0]]);
    assert_eq!([reader.asked(), usize::from(reader.may_write())], [0, 0]);
    reader.presses(ASKS);
    reader.sees(&["was asked to translate this into Korean"]);
    assert_eq!(reader.asked(), 1);
}

#[test]
fn the_languages_are_counted_again_only_while_somebody_looks_at_them() {
    let net = with_an_agent();
    puts(&net, "ko", &IN_KOREAN);
    let mut reader = Reader::of(net);
    assert!(!reader.is_counted_at_an_edit());
    reader.opens_the_languages();
    assert!(reader.is_counted_at_an_edit());
    reader.presses(PICKER);
    assert!(!reader.is_counted_at_an_edit());
    reader.picks("korean", "ko");
    assert!(reader.is_counted_at_an_edit());
    reader.presses(BACK);
    assert!(!reader.is_counted_at_an_edit());
}

#[test]
fn where_no_agent_answers_the_reader_the_line_says_so_and_the_page_is_as_written() {
    let mut reader = Reader::of(Net::of(&WRITTEN));
    reader.picks("korean", "ko");
    reader.sees(&["No agent answers you here", WRITTEN[0], WRITTEN[1]]);
    assert!(!reader.offers_to_ask());
    reader.presses(BACK);
    assert!(reader.may_write());
}

#[test]
fn an_agent_that_waits_goes_on_by_itself_and_one_that_stopped_is_asked_again() {
    let mut reader = Reader::of(with_an_agent());
    reader.picks("korean", "ko");
    let at_work = Work::of(TECH, CONVERSATION);
    let rests = Work {
        is_at_work: false,
        ..at_work.clone()
    };
    let waits = Work {
        waits_on: Some(On::Account(ADA)),
        ..rests.clone()
    };
    reader.is_worked_at(rests.clone());
    reader.sees(&["was asked to translate this into Korean"]);
    assert!(!reader.offers_to_ask(), "the notice is still on its way");
    reader.is_worked_at(at_work);
    reader.sees(&["is translating this into Korean"]);
    reader.is_worked_at(waits);
    reader.sees(&["is waiting for something and goes on by itself"]);
    assert!(!reader.offers_to_ask());
    reader.is_worked_at(rests);
    reader.sees(&["stopped"]);
    reader.presses(ASKS);
    assert_eq!(reader.asked(), 2);
}

fn standing(name: &str) -> TestAppContext {
    let (state, device) = name.split_once('-').expect("a state on a device");
    let net = match state {
        "nobody" => Net::of(&WRITTEN),
        _ => with_an_agent(),
    };
    puts(&net, "ja", &IN_KOREAN);
    net.writes(6, 0, "First, ");
    let mut reader = Reader::of(net);
    if device == "phone" {
        reader.is_on_a_phone();
    }
    match state {
        "menu" => reader.opens_the_languages(),
        _ => reader.picks("korean", "ko"),
    }
    let words = [IN_KOREAN[0], IN_KOREAN[1], (6, "먼저 목록을 챙깁니다")];
    match state {
        "translating" => {
            reader.is_worked_at(Work::of(TECH, CONVERSATION));
            reader.is_put("ko", &words[..2]);
        }
        "translated" => reader.is_put("ko", &words),
        "changed" => {
            reader.is_put("ko", &words);
            reader.net.writes(5, 0, "Today ");
            reader.desk.hears();
        }
        _ => {}
    }
    reader.desk.cx
}

#[test]
fn export_language_screens() {
    let on_a_computer = [
        "menu-computer",
        "asked-computer",
        "translating-computer",
        "translated-computer",
        "changed-computer",
        "nobody-computer",
    ];
    let on_a_phone = [
        "menu-phone",
        "asked-phone",
        "translating-phone",
        "translated-phone",
        "changed-phone",
        "nobody-phone",
    ];
    let screens = [
        on_a_computer.map(|name| Screen::computer(name, name)),
        on_a_phone.map(|name| Screen::phone(name, name)),
    ];
    view::testing::export_screens("languages", &screens.concat(), standing);
}
