//! A working value of each op and query, as `#[tool_op]` and `#[tool_query]` name them: what an agent
//! edits rather than build one from the schema.
use scheduler_role::RunRefused;
use store::PageRequest;
use store::ends::LinkEnds;
use store::found::LinksFound;
use store::glance::LinkGlances;
use store::labels::LinkPreviews;
use store::standings::LinkStandings;
use store::things::LinkThings;

use crate::{Answer, Does, Moved, Op, Query, Rewritten, Sealed, Time, When};

const ROOM: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/design";
const VISITS: &str = "@ducktape-industries/tables/7/column/4";
const ZONE: &str = "Pacific/Auckland";
const TWELFTH: Time = Time { rule: 1, n: 12 };

fn day(day: &str) -> String {
    day.to_owned()
}

fn page() -> PageRequest {
    PageRequest::first(50)
}

fn path() -> Vec<String> {
    vec!["7".to_owned(), "1".to_owned(), "12".to_owned()]
}

pub(crate) fn create() -> Op {
    Op::Create {
        title: Some("Design review".to_owned()),
        about: Some("The box for the spring roast.".to_owned()),
        when: When {
            starts: day("2027-02-04 15:00"),
            ends: Some(day("2027-02-04 16:00")),
            zone: Some(ZONE.to_owned()),
            repeats: Some("FREQ=WEEKLY;BYDAY=TH".to_owned()),
        },
        people: vec![18, 24],
        work: vec![Does {
            agent: 31,
            work: "Bring the drawings that changed since last Thursday, a link and a line each."
                .to_owned(),
        }],
        place: Some(ROOM.to_owned()),
        links: vec![format!("{ROOM}/209")],
        due: false,
        with: None,
        after: Vec::new(),
        private: false,
        from: Some(format!("{ROOM}/212")),
    }
}

pub(crate) fn edit() -> Op {
    let over = "The box for the spring roast.".to_owned();
    Op::Edit {
        event: 7,
        title: None,
        about: Some(Rewritten {
            text: format!("{over} Mina brings three samples."),
            over,
        }),
        place: None,
        link: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/190412077315".to_owned()],
        unlink: Vec::new(),
        due: None,
        with: None,
        after: Vec::new(),
        not_after: Vec::new(),
    }
}

pub(crate) fn seal() -> Op {
    Op::Seal {
        event: 9,
        words: Sealed {
            version: 1,
            bytes: vec![0; 40],
        },
        over: 0,
    }
}

pub(crate) fn add_people() -> Op {
    Op::AddPeople {
        event: 7,
        people: vec![26],
    }
}

pub(crate) fn take_out() -> Op {
    Op::TakeOut {
        event: 7,
        account: 26,
    }
}

pub(crate) fn set_work() -> Op {
    Op::SetWork {
        event: 8,
        agent: 31,
        work: "Check last week's invoices against the orders in Tables, and answer with the ones that differ, or that all of them agree.".to_owned(),
    }
}

pub(crate) fn move_one() -> Op {
    Op::Move {
        moves: vec![moved()],
    }
}

fn moved() -> Moved {
    Moved {
        event: 7,
        time: TWELFTH,
        starts: day("2027-02-05 10:00"),
        ends: Some(day("2027-02-05 11:00")),
        zone: None,
    }
}

pub(crate) fn finish() -> Op {
    Op::Finish {
        event: 12,
        time: None,
        done: true,
    }
}

pub(crate) fn shifts() -> Query {
    Query::Shifts { to: moved() }
}

pub(crate) fn clock_of() -> Query {
    Query::ClockOf { account: 15 }
}

pub(crate) fn set_when() -> Op {
    Op::SetWhen {
        event: 8,
        from: TWELFTH,
        when: When {
            starts: day("2027-02-09 09:00"),
            ends: None,
            zone: Some(ZONE.to_owned()),
            repeats: Some("FREQ=WEEKLY;BYDAY=TU".to_owned()),
        },
    }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        event: 7,
        time: Some(TWELFTH),
        answer: Answer::Yes,
    }
}

pub(crate) fn call_off() -> Op {
    Op::CallOff {
        event: 7,
        time: Some(TWELFTH),
    }
}

pub(crate) fn bring_back() -> Op {
    Op::BringBack {
        event: 7,
        time: Some(TWELFTH),
    }
}

pub(crate) fn do_now() -> Op {
    Op::DoNow {
        event: 8,
        time: None,
    }
}

pub(crate) fn show() -> Op {
    Op::Show {
        list: VISITS.to_owned(),
    }
}

pub(crate) fn hide() -> Op {
    Op::Hide {
        list: VISITS.to_owned(),
    }
}

pub(crate) fn set_zone() -> Op {
    Op::SetZone {
        zone: Some("Asia/Seoul".to_owned()),
    }
}

pub(crate) fn due() -> Op {
    Op::Due {
        event: 8,
        booked: 3,
    }
}

pub(crate) fn not_due() -> Op {
    Op::NotDue {
        event: 8,
        booked: 3,
        refused: RunRefused {
            entry: 4120,
            refusal: abi::Refusal::new("out_of_gas", "the run spent all it had"),
        },
    }
}

pub(crate) fn days() -> Query {
    Query::Days {
        from: day("2027-02-01"),
        to: day("2027-02-07"),
        zone: ZONE.to_owned(),
        of: vec![18, 31],
        lists: vec![VISITS.to_owned()],
        page: page(),
    }
}

pub(crate) fn event() -> Query {
    Query::Event { event: 7 }
}

pub(crate) fn time() -> Query {
    Query::Whole {
        event: 7,
        time: Some(TWELFTH),
        zone: Some(ZONE.to_owned()),
    }
}

pub(crate) fn times() -> Query {
    Query::Times {
        event: 8,
        ahead: false,
        zone: ZONE.to_owned(),
        page: page(),
    }
}

pub(crate) fn people() -> Query {
    Query::People {
        event: 7,
        page: page(),
    }
}

pub(crate) fn free() -> Query {
    Query::Free {
        people: vec![18, 24, 26],
        minutes: 60,
        from: day("2027-02-01"),
        to: day("2027-02-05"),
        zone: ZONE.to_owned(),
        open: "09:00".to_owned(),
        close: "18:00".to_owned(),
        weekends: false,
        page: page(),
    }
}

pub(crate) fn zones() -> Query {
    Query::Zones {
        ahead: Some(13 * 60),
        at: 1_801_706_400_000,
    }
}

pub(crate) fn lists() -> Query {
    Query::Lists { page: page() }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(LinkPreviews {
        paths: vec![vec!["7".to_owned()], path()],
        page: page(),
    })
}

pub(crate) fn link_actions() -> Query {
    Query::LinkActions {
        path: path(),
        reader: 18,
    }
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(LinkStandings {
        paths: vec![path()],
        page: page(),
    })
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(LinkEnds {
        paths: vec![path()],
        page: page(),
    })
}

pub(crate) fn link_things() -> Query {
    Query::LinkThings(LinkThings {
        paths: vec![path()],
        page: page(),
    })
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(LinksFound {
        text: "design rev".to_owned(),
        page: page(),
    })
}

pub(crate) fn find() -> Query {
    Query::Find {
        text: "design rev".to_owned(),
        zone: "Asia/Seoul".to_owned(),
        page: page(),
    }
}

pub(crate) fn pasted() -> Query {
    Query::Pasted {
        words: "https://example.org/school/holidays.ics".to_owned(),
        reader: 18,
    }
}

pub(crate) fn link_glances() -> Query {
    Query::LinkGlances(LinkGlances {
        paths: vec![vec!["7".to_owned()]],
        page: page(),
    })
}
