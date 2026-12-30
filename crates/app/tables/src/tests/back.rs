//! Taking back what a change did, and what stays because somebody wrote it since.
use super::*;

#[test]
fn a_piece_of_work_is_taken_back_and_brought_again() {
    let host = started();
    let first = send(&host, GRACE, write(vec![cell(1, "Stage", "Lead")]));
    let second = send(
        &host,
        GRACE,
        write(vec![cell(1, "Stage", "Regular"), cell(2, "Orders", "")]),
    );
    let back = send(&host, ADA, take_back(&[first.change, second.change]));
    assert_eq!(said(&host, "Stage")[0], "Quiet");
    assert_eq!(said(&host, "Orders")[1], "41");
    assert_eq!(back.kept, 0);
    let refused = refusal(&host, ADA, take_back(&[first.change]));
    assert!(
        refused.contains("taken back already, by change 5"),
        "{refused}"
    );
    send(&host, ADA, take_back(&[back.change]));
    assert_eq!(said(&host, "Stage")[0], "Regular");
    assert_eq!(said(&host, "Orders")[1], "");
    send(&host, ADA, take_back(&[second.change]));
    assert_eq!(said(&host, "Stage")[0], "Lead");
}

#[test]
fn what_somebody_wrote_since_stays_and_is_named() {
    let host = started();
    let filled = send(
        &host,
        GRACE,
        write(vec![cell(1, "Orders", "160"), cell(2, "Orders", "42")]),
    );
    send(&host, ADA, write(vec![cell(1, "Orders", "161")]));
    send(&host, ADA, write(vec![cell(2, "Stage", "Lead")]));
    let back = send(&host, ADA, take_back(&[filled.change]));
    assert_eq!(said(&host, "Orders")[..2], ["161", "41"]);
    assert_eq!(back.kept, 1);
    let stays = &back.kept_cells[0];
    assert_eq!((stays.row, stays.text.as_str()), (1, "161"));
}

#[test]
fn a_file_that_was_brought_in_goes_again_but_for_the_rows_somebody_wrote_in() {
    let host = started();
    let brought = send(
        &host,
        ADA,
        add(&[&["Old Mill"], &["Pond Books"], &["Tea Hut"]]),
    );
    send(&host, GRACE, write(vec![cell(6, "Stage", "Lead")]));
    let touched = send(&host, GRACE, write(vec![cell(7, "Stage", "Lead")]));
    send(&host, GRACE, take_back(&[touched.change]));
    let back = send(&host, ADA, take_back(&[brought.change]));
    let names = [
        "Northside Dental",
        "Kaitaia Cafe",
        "Bay Bikes",
        "Harbour Gym",
        "Pond Books",
    ];
    assert_eq!(said(&host, "Name"), names);
    assert_eq!(table(&host).rows, 5);
    assert_eq!(back.kept_cells[0].text, "Pond Books");
    send(&host, ADA, take_back(&[back.change]));
    assert_eq!(table(&host).rows, 7);
    assert_eq!(said(&host, "Name")[6], "Tea Hut");
}

#[test]
fn deleted_rows_come_back_with_their_numbers_and_their_notes() {
    let host = started();
    let noted = PutRow {
        row: 1,
        cells: vec![Put {
            column: "Orders".into(),
            to: "160".into(),
            note: Some("From their page".into()),
            link: None,
        }],
    };
    send(&host, ADA, write(vec![noted]));
    let gone = send(
        &host,
        ADA,
        Op::Delete {
            table: 1,
            rows: vec![1, 3, 99],
            from: None,
        },
    );
    assert_eq!(said(&host, "Name"), ["Kaitaia Cafe", "Harbour Gym"]);
    send(&host, GRACE, take_back(&[gone.change]));
    assert_eq!(said(&host, "Name")[0], "Northside Dental");
    let asked = Query::Cell {
        table: 1,
        row: 1,
        column: "Orders".into(),
        today: None,
    };
    let Reply::Cell(Some(read)) = ask(&host, asked) else {
        panic!("no cell")
    };
    let note = read.read().unwrap().note.unwrap().read().unwrap();
    assert_eq!(note.text, "From their page");
    let after = send(&host, ADA, add(&[&["Old Mill"]]));
    assert_eq!(after.made, Some(5));
}

#[test]
fn a_change_there_is_none_of_and_the_one_that_made_the_table_are_refused() {
    let host = started();
    assert!(refusal(&host, ADA, take_back(&[40])).contains("has no change 40"));
    assert!(refusal(&host, ADA, take_back(&[1])).contains("remove takes it off"));
    assert_eq!(send(&host, ADA, take_back(&[])).change, 0);
}
