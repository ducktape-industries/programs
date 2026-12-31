//! Kinds of column somebody made: which are taken in, and what a table does with a column of one.
use super::*;

fn makes(op: Op) -> Result<KindMade, Error> {
    makes_on(&host(), op)
}

fn makes_on(host: &MockHost, op: Op) -> Result<KindMade, Error> {
    answered(host, ADA, op)
}

fn roast() -> Op {
    examples::make_kind()
}

fn kinds(host: &MockHost, offered: Option<bool>) -> Vec<Made> {
    let page = PageRequest::default();
    let Reply::Kinds(kinds) = ask(host, Query::Kinds { offered, page }) else {
        panic!("another answer");
    };
    kinds.items.iter().filter_map(|kind| kind.read()).collect()
}

fn takes(kind: Kind) -> Op {
    Op::EditColumn {
        table: 1,
        column: "Orders".into(),
        edit: ColumnEdit::Kind {
            kind,
            choices: None,
        },
        from: None,
    }
}

fn stands(host: &MockHost) -> Column {
    let mut columns = table(host).columns.into_iter();
    columns.find(|column| column.name == "Orders").unwrap()
}

#[test]
fn a_column_of_a_made_kind_says_what_it_is_kept_as_and_has_the_kind_whole() {
    let host = started();
    let KindMade { kind } = makes_on(&host, roast()).unwrap();
    let changed = send(&host, GRACE, takes(Kind::Made(kind)));
    let column = stands(&host);
    assert_eq!(column.kind, Kind::Number { places: None });
    let made = column.made().unwrap();
    assert_eq!(
        (made.name.as_str(), made.by, made.whom),
        ("Roast", ADA, Some(18))
    );
    let written = send(
        &host,
        ADA,
        write(vec![cell(1, "Orders", "dark"), cell(2, "Orders", "12")]),
    );
    assert_eq!(written.unread, 1);
    assert_eq!(said(&host, "Orders")[..2], ["5", "12"]);
    send(&host, ADA, take_back(&[changed.change]));
    assert_eq!(stands(&host).made(), None);
}

#[test]
fn a_new_column_takes_a_made_kind_by_its_number_and_no_kind_that_nobody_made() {
    let host = started();
    let kind = makes_on(&host, roast()).unwrap().kind;
    let add = |kind: u64| Op::AddColumn {
        table: 1,
        column: column("Roast", Kind::Made(kind)),
        before: None,
        from: None,
    };
    assert!(refusal(&host, ADA, add(kind + 1)).contains("kinds lists those there are"));
    send(&host, ADA, add(kind));
    send(&host, ADA, write(vec![cell(1, "Roast", "2")]));
    let shown = Query::RowsShown {
        table: 1,
        view: None,
        pick: None,
        columns: Some(words(&["Roast"])),
        today: None,
        page: PageRequest::default(),
    };
    let found = found_by(&host, shown);
    assert_eq!(
        found.rows[0].cells,
        ["\u{25cf}\u{25cf}\u{25cb}\u{25cb}\u{25cb}"]
    );
}

#[test]
fn a_kind_taken_out_of_the_list_stays_with_the_columns_that_are_of_it() {
    let host = started();
    let kind = makes_on(&host, roast()).unwrap().kind;
    send(&host, ADA, takes(Kind::Made(kind)));
    for (offered, listed) in [(false, 0), (true, 1)] {
        makes_on(&host, Op::OfferKind { kind, offered }).unwrap();
        assert_eq!(kinds(&host, None).len(), listed);
        assert_eq!(kinds(&host, Some(false)).len(), 1 - listed);
        assert!(stands(&host).made().is_some());
    }
}

#[test]
fn a_kind_that_would_not_work_is_refused_where_it_is_made() {
    let with = |change: fn(&mut Op)| {
        let mut op = roast();
        change(&mut op);
        makes(op).unwrap_err().message
    };
    let blank = with(|op| {
        if let Op::MakeKind { name, .. } = op {
            name.clear();
        }
    });
    assert!(blank.contains("needs one"), "{blank}");
    let undrawn = with(|op| {
        if let Op::MakeKind { icon, .. } = op {
            *icon = Some("Coffee cup".into());
        }
    });
    assert!(undrawn.contains("none of Lucide's"), "{undrawn}");
    let odd = with(|op| {
        if let Op::MakeKind { takes, .. } = op {
            *takes = Some("{value} < 5".into());
        }
    });
    assert!(odd.contains("offers 5"), "{odd}");
    let silent = with(|op| {
        if let Op::MakeKind { shows, .. } = op {
            *shows = Some("REPT(\"x\", {value} - 1)".into());
        }
    });
    assert!(silent.contains("shows comes to nothing"), "{silent}");
    let kept = with(|op| {
        if let Op::MakeKind { kind, .. } = op {
            *kind = Kind::Choice;
        }
    });
    assert!(kept.contains("kept as text"), "{kept}");
}
