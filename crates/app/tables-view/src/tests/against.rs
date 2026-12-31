//! Next month's file, dropped on the table that has last month's: which of its rows are new, which say
//! something else, and all of it taken back again.
use super::brought::dropped;
use super::*;

const NEXT: &str = "\
Name,Stage,Spent,Orders,Last order,Owner,Region
Northside Dental,Regular,\"$19,100.00\",153,29/12/2026,Ada,North
Kaitaia Cafe,Regular,\"$3,120.50\",41,21/12/2026,Bo Rangi,North
bay  bikes,Asleep,,,,,South
Matakana Roast,Lead,$410.00,2,30/12/2026,Ada,North
";

/// The names of two of them were changed, and their orders were not.
const RENAMED: &str = "\
Name,Orders
Northside Dentists,152
Kaitaia Cafe,41
Bay Bikes,7
";

const EVERY: [&str; 7] = [
    "Name",
    "Stage",
    "Spent",
    "Orders",
    "Last order",
    "Owner",
    "Paid",
];

fn counts(cx: &TestAppContext, [new, changed, same, gone]: [u64; 4]) {
    says(cx, &say!(rows_new, rows = new));
    says(cx, &say!(rows_changed, rows = changed));
    says(cx, &say!(rows_the_same, rows = same));
    says(cx, &say!(rows_gone, rows = gone));
}

#[test]
fn what_is_new_and_what_changed_goes_in_and_one_press_takes_it_all_back() {
    for touch in [false, true] {
        let net = Net::started();
        let before = net.says(&EVERY);
        let mut cx = opened(&net, "1");
        cx.simulate_touch(touch);
        dropped(&mut cx, "December.csv", NEXT.into());
        counts(&cx, [1, 2, 1, 1]);
        says(&cx, "Region");
        says(&cx, "Asleep");
        press(&mut cx, "file-changed");
        for said in ["$18,240.00", "$19,100.00", "Bay Bikes"] {
            says(&cx, said);
        }
        press(&mut cx, "file-gone");
        says(&cx, "Harbour Gym");
        assert_eq!(sent(&cx), []);
        press(&mut cx, "file-take");
        settled(&mut cx);
        assert_eq!(
            net.says(&EVERY),
            [
                "Northside Dental | Regular | 19100 | 153 | 2026-12-29 | <@21> | yes",
                "Kaitaia Cafe | Regular | 3120.5 | 41 | 2026-12-21 | <@30> | no",
                "Bay Bikes | Asleep |  |  |  |  | ",
                "Harbour Gym | Quiet | 960 | 8 | 2026-09-30 | <@30> | ",
                "Matakana Roast | Lead | 410 | 2 | 2026-12-30 | <@21> | ",
            ]
        );
        says(&cx, "Matakana Roast");
        says(&cx, &say!(changed_rows, rows = 2_u64));
        press(&mut cx, "tables-said-back");
        settled(&mut cx);
        assert_eq!(net.says(&EVERY), before);
    }
}

#[test]
fn rows_are_told_apart_by_another_column_where_somebody_picks_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    dropped(&mut cx, "December.csv", RENAMED.into());
    counts(&cx, [1, 1, 1, 2]);
    press(&mut cx, "file-key");
    picks(&mut cx, "Orders");
    counts(&cx, [1, 1, 1, 1]);
    press(&mut cx, "file-changed");
    says(&cx, "Northside Dentists");
    press(&mut cx, "file-take");
    settled(&mut cx);
    let names = net.says(&["Name", "Orders"]);
    assert_eq!(
        (&*names[0], &*names[4]),
        ("Northside Dentists | 152", "Bay Bikes | 7")
    );
}

#[test]
fn it_is_weighed_again_as_somebody_else_writes_in_the_table_meanwhile() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    dropped(&mut cx, "December.csv", RENAMED.into());
    counts(&cx, [1, 1, 1, 2]);
    net.does(BO, write(3, 4, "7"));
    settled(&mut cx);
    counts(&cx, [1, 0, 2, 2]);
}

#[test]
fn a_row_whose_name_stands_twice_is_left_alone_and_said() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let shops: String = (1..=40).map(|at| format!("Shop {at},{at}\n")).collect();
    let file = format!("Name,Orders\nKaitaia Cafe,1\nKaitaia Cafe,2\n{shops}");
    dropped(&mut cx, "December.csv", file.into_bytes());
    counts(&cx, [40, 0, 0, 3]);
    says(
        &cx,
        &say!(rows_alike, rows = 2_u64, column = "Name".to_owned()),
    );
}

#[test]
fn a_file_of_something_else_becomes_a_table_of_its_own_unless_somebody_says_otherwise() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let stock = "Part,Shelf,Left,Name\nBolt M4,A1,410,Ada\nBolt M6,A2,96,Ada\n";
    dropped(&mut cx, "Stock.csv", stock.into());
    assert!(cx.find("file-add").is_some() & cx.find("file-take").is_none());
    press(&mut cx, "file-into");
    says(&cx, say!(no_column_tells));
    assert!(cx.find("file-add").is_none() & cx.find("file-take").is_some());
    press(&mut cx, "file-as-new");
    press(&mut cx, "file-add");
    settled(&mut cx);
    assert_eq!((net.table(1).rows, net.table(2).rows), (4, 2));
}

#[test]
fn where_the_file_says_what_the_table_says_there_is_nothing_to_take() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let same = "Name,Orders\nNorthside Dental,152\nKaitaia Cafe,41\n";
    dropped(&mut cx, "December.csv", same.into());
    counts(&cx, [0, 0, 2, 2]);
    says(&cx, say!(nothing_to_take));
    press(&mut cx, "file-cancel");
    says(&cx, "Northside Dental");
    assert_eq!(sent(&cx), []);
}
