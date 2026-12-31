//! A screen somebody made for a table: what is taken in, what is refused where it is written, and which
//! one its view draws once it was saved over, called otherwise and taken back.
use program::{Blob, BlobId, interface_code};

use super::*;

const COUNT: &str = r#"{"root": "count", "elements": {
    "count": {"type": "Metric", "props": {"label": "Customers", "value": {"$state": "/count"}}}
}, "queries": {
    "/count": {"program": "ducktape-industries/tables", "at": "/rows/found",
        "query": {"rows": {"table": 1, "columns": [], "today": "$today", "page": {"limit": 1}}}}
}}"#;

/// The host of `started`, on a network that runs this program.
fn network() -> MockHost {
    let host = started();
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<Tables>(),
    };
    let everyones = BlobId::Sha256([0; 32]);
    host.borrow_mut().blobs.insert(everyones, code);
    host
}

fn saves(view: Option<u64>, name: &str, screen: &str) -> Op {
    Op::SaveScreen {
        table: 1,
        view,
        name: name.into(),
        screen: screen.into(),
        from: None,
    }
}

fn view_saved(view: Option<u64>, name: &str, drawn: Option<Drawn>) -> Op {
    Op::SaveView {
        table: 1,
        view,
        name: name.into(),
        pick: None,
        group: None,
        columns: None,
        drawn,
        from: None,
    }
}

fn screen_of(host: &MockHost, view: u64) -> Option<String> {
    let Reply::Screen(screen) = ask(host, Query::Screen { table: 1, view }) else {
        panic!("no answer about a screen")
    };
    screen
}

#[test]
fn a_screen_is_a_view_that_is_saved_over_and_taken_back() {
    let host = network();
    let view = send(&host, ADA, saves(None, "Monday", COUNT)).made.unwrap();
    assert_eq!(screen_of(&host, view).as_deref(), Some(COUNT));
    let saved = table(&host).views[0].clone();
    assert_eq!(saved.drawn.read(), Some(Drawn::Screen { written: 3 }));
    let other = COUNT.replace("Customers", "How many");
    let over = send(&host, GRACE, saves(Some(view), "Monday", &other));
    assert_eq!(screen_of(&host, view), Some(other));
    send(&host, ADA, take_back(&[over.change]));
    assert_eq!(screen_of(&host, view).as_deref(), Some(COUNT));
    let again = send(&host, ADA, saves(Some(view), "Monday", COUNT));
    assert_eq!(again.change, 0, "it draws that already");
}

#[test]
fn a_screen_is_called_otherwise_like_any_view_and_none_draws_what_nobody_wrote() {
    let host = network();
    let view = send(&host, ADA, saves(None, "Monday", COUNT)).made.unwrap();
    send(&host, GRACE, view_saved(Some(view), "Mondays", None));
    assert_eq!(table(&host).views[0].name, "Mondays");
    assert_eq!(screen_of(&host, view).as_deref(), Some(COUNT));
    let nobodys = view_saved(None, "Copy", Some(Drawn::Screen { written: 2 }));
    let refused = refusal(&host, ADA, nobodys);
    assert!(refused.contains("wrote no screen"), "{refused}");
    send(
        &host,
        ADA,
        view_saved(Some(view), "Mondays", Some(Drawn::Rows)),
    );
    assert_eq!(screen_of(&host, view), None);
}

#[test]
fn a_screen_that_would_draw_blanks_is_refused_where_it_is_written() {
    let host = network();
    let wrong = [
        (
            COUNT.replace("Metric", "Marquee"),
            "Marquee is not a component",
        ),
        (
            COUNT.replace("/rows/found", "/rows/fuond"),
            "no field fuond",
        ),
        (COUNT.replace("columns", "colums"), "colums"),
    ];
    for (screen, why) in &wrong {
        let refused = refusal(&host, ADA, saves(None, "Monday", screen));
        assert!(refused.contains(why), "{refused}");
    }
    let cut = refusal(&host, ADA, saves(None, "Monday", &COUNT[..40]));
    assert!(cut.contains("not whole"), "{cut}");
    assert_eq!(table(&host).change, 2);
}

#[test]
fn the_screen_of_the_example_reads_whole() {
    let host = network();
    send(&host, ADA, saves(None, "Monday", crate::examples::MONDAY));
}
