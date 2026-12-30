//! Files as other programs write them, and our own read back.
use super::*;
use crate::zip::packed;

fn text(word: &str) -> Is {
    match word {
        "" => Is::Nothing,
        word => Is::Text(word.into()),
    }
}

fn is(sheet: &Sheet) -> Vec<Vec<Is>> {
    let rows = sheet.rows.iter();
    rows.map(|row| row.cells.iter().map(|cell| cell.is.clone()).collect())
        .collect()
}

fn words(bytes: &[u8]) -> Vec<Vec<Is>> {
    is(&read(bytes).unwrap()[0])
}

const NAMES: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// A file as Excel writes it: words shared, a formula written once for the rows that share it, days as
/// numbers that a format makes days, and a sheet that is hidden.
fn customers() -> Vec<u8> {
    let sheet = format!(
        "<worksheet xmlns=\"{NAMES}\"><dimension ref=\"A1:F5\"/><sheetData>\
        <row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c><c r=\"C1\" t=\"s\"><v>2</v></c><c r=\"D1\" t=\"s\"><v>3</v></c><c r=\"E1\" t=\"inlineStr\"><is><t>Paid &amp; done</t></is></c></row>\
        <row r=\"3\" spans=\"1:5\"><c r=\"A3\" t=\"s\"><v>4</v></c><c r=\"B3\" s=\"1\"><v>46262</v></c><c r=\"C3\" s=\"2\"><v>18240.499999999996</v></c><c r=\"D3\" s=\"3\"><f t=\"shared\" ref=\"D3:D4\" si=\"0\">C3/2</f><v>9120.25</v></c><c r=\"E3\" t=\"b\"><v>1</v></c></row>\
        <row r=\"4\"><c r=\"A4\" t=\"str\"><f>\"Bay\"&amp;\" Bikes\"</f><v>Bay Bikes</v></c><c r=\"B4\" s=\"1\"/><c r=\"D4\" s=\"3\"><f t=\"shared\" si=\"0\"/><v>0</v></c><c r=\"E4\" t=\"e\"><v>#DIV/0!</v></c></row>\
        <row r=\"5\"><c r=\"B5\" s=\"4\"><v>46262.4375</v></c></row>\
        </sheetData></worksheet>"
    );
    let styles = format!(
        "<styleSheet xmlns=\"{NAMES}\"><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"[$$-1409]#,##0.00\"/></numFmts><cellStyleXfs><xf numFmtId=\"9\"/></cellStyleXfs><cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"14\"/><xf numFmtId=\"164\"/><xf numFmtId=\"10\"/><xf numFmtId=\"22\"/></cellXfs></styleSheet>"
    );
    let shared = format!(
        "<?xml version=\"1.0\"?><sst xmlns=\"{NAMES}\"><si><t>Name</t></si><si><t>Last order</t></si><si><t>Spent</t></si><si><t>Half</t></si><si><r><t>Northside </t></r><r><rPr><b/></rPr><t>Dental</t></r><rPh sb=\"0\" eb=\"1\"><t>no</t></rPh></si></sst>"
    );
    packed(&[
        (
            "_rels/.rels",
            "<Relationships><Relationship Id=\"rId1\" Target=\"xl/workbook.xml\"/></Relationships>".into(),
        ),
        (
            "xl/workbook.xml",
            "<x:workbook xmlns:x=\"a\"><x:sheets><x:sheet name=\"Old\" sheetId=\"2\" state=\"hidden\" r:id=\"rId2\"/><x:sheet name=\"Customers\" sheetId=\"1\" r:id=\"rId1\"/></x:sheets></x:workbook>".into(),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            "<Relationships><Relationship Id=\"rId1\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Target=\"worksheets/sheet2.xml\"/><Relationship Id=\"rId3\" Target=\"/xl/styles.xml\"/><Relationship Id=\"rId4\" Target=\"sharedStrings.xml\"/></Relationships>".into(),
        ),
        ("xl/styles.xml", styles),
        ("xl/sharedStrings.xml", shared),
        ("xl/worksheets/sheet1.xml", sheet),
        ("xl/worksheets/sheet2.xml", "<worksheet/>".into()),
    ])
}

/// 28 August 2026.
const A_DAY: i32 = 20_693;

#[test]
fn an_excel_file_is_read_as_what_its_cells_are() {
    let sheets = read(&customers()).unwrap();
    assert_eq!(sheets.len(), 1);
    let sheet = &sheets[0];
    assert_eq!(sheet.name, "Customers");
    assert_eq!(
        is(sheet),
        [
            vec![
                text("Name"),
                text("Last order"),
                text("Spent"),
                text("Half"),
                text("Paid & done")
            ],
            vec![
                text("Northside Dental"),
                Is::Day(A_DAY, None),
                Is::Number("18240.5".into()),
                Is::Number("9120.25".into()),
                Is::Yes(true),
            ],
            vec![
                text("Bay Bikes"),
                Is::Nothing,
                Is::Nothing,
                Is::Number("0".into()),
                Is::Fault("#DIV/0!".into()),
            ],
            vec![Is::Nothing, Is::Day(A_DAY, Some(37_800))],
        ]
    );
    let rows = &sheet.rows;
    assert_eq!(
        rows.iter().map(|row| row.at).collect::<Vec<_>>(),
        [1, 3, 4, 5]
    );
    assert_eq!(rows[1].cells[2].wears, Wears::Money("NZD".into()));
    assert_eq!(rows[1].cells[3].wears, Wears::Percent);
    for row in [&rows[1], &rows[2]] {
        assert_eq!(row.cells[3].formula.as_deref(), Some("{#3}/2"));
    }
    assert_eq!(
        rows[2].cells[0].formula.as_deref(),
        Some("\"Bay\"&\" Bikes\"")
    );
}

#[test]
fn a_file_that_is_none_says_why() {
    assert_eq!(read(b"\xd0\xcf\x11\xe0\xa1\xb1"), Err(Unread::OldOrLocked));
    assert_eq!(read(b"PK\x03\x04 cut short"), Err(Unread::Broken));
    let mut cut = customers();
    cut.truncate(cut.len() / 2);
    assert_eq!(read(&cut), Err(Unread::Broken));
    assert_eq!(read(b""), Err(Unread::Empty));
    assert_eq!(read(b" , ,\n,,\n"), Err(Unread::Empty));
}

#[test]
fn rows_of_words_are_split_by_what_stands_between_them() {
    let two = [
        vec![text("Name"), text("Spent, in all")],
        vec![text("Bay \"Bikes\"\nLtd"), text("1240,50")],
    ];
    for file in [
        "Name,\"Spent, in all\"\r\n\"Bay \"\"Bikes\"\"\r\nLtd\",\"1240,50\"\r\n",
        "Name;Spent, in all\n\"Bay \"\"Bikes\"\"\nLtd\";1240,50\n",
        "Name\tSpent, in all\n\"Bay \"\"Bikes\"\"\nLtd\"\t1240,50",
        "sep=;\nName;Spent, in all\n\"Bay \"\"Bikes\"\"\nLtd\";1240,50\n",
    ] {
        assert_eq!(words(file.as_bytes()), two, "{file}");
    }
    let one = words(b"Name\nBay Bikes\n\nOld Mill\n");
    assert_eq!(
        one,
        [
            vec![text("Name")],
            vec![text("Bay Bikes")],
            vec![text("Old Mill")]
        ]
    );
}

#[test]
fn words_are_read_in_the_letters_they_were_saved_in() {
    let named = [vec![text("이름"), text("도시")]];
    let mut marked = b"\xef\xbb\xbf".to_vec();
    marked.extend_from_slice("이름,도시".as_bytes());
    assert_eq!(words(&marked), named);
    let mut wide = vec![0xff, 0xfe];
    wide.extend("이름,도시".encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(words(&wide), named);
    assert_eq!(words(b"\xc0\xcc\xb8\xa7,\xb5\xb5\xbd\xc3"), named);
    assert_eq!(words(b"Caf\xe9,x"), [vec![text("Caf\u{e9}"), text("x")]]);
}

#[test]
fn what_was_written_reads_back() {
    let columns = [
        ("Name", written::Wears::Plain),
        ("Spent", written::Wears::Money("NZD".into(), 2)),
        ("Last order", written::Wears::Day),
        ("Share", written::Wears::Percent(None)),
        ("Twice", written::Wears::Number(None)),
        ("Paid", written::Wears::Plain),
        ("At", written::Wears::Time),
    ];
    let columns = columns.map(|(name, wears)| Column {
        name: name.into(),
        wears,
    });
    let plain = |holds: Holds| Said {
        holds,
        formula: None,
    };
    let row = vec![
        plain(Holds::Text("Bay <Bikes> & \"Sons\"".into())),
        plain(Holds::Number("1240.5".into())),
        plain(Holds::Day(A_DAY, None)),
        plain(Holds::Number("0.15".into())),
        Said {
            holds: Holds::Number("2481".into()),
            formula: Some("{#2} * 2".into()),
        },
        plain(Holds::Yes(true)),
        plain(Holds::Time(37_800)),
    ];
    let bytes = excel("Customers: 2026/27", &columns, &[row]);
    let sheets = read(&bytes).unwrap();
    assert_eq!(sheets[0].name, "Customers 202627");
    let row = &sheets[0].rows[1].cells;
    let is: Vec<Is> = row.iter().map(|cell| cell.is.clone()).collect();
    assert_eq!(
        is,
        [
            text("Bay <Bikes> & \"Sons\""),
            Is::Number("1240.5".into()),
            Is::Day(A_DAY, None),
            Is::Number("0.15".into()),
            Is::Number("2481".into()),
            Is::Yes(true),
            Is::Time(37_800),
        ]
    );
    assert_eq!(row[1].wears, Wears::Money("NZD".into()));
    assert_eq!(row[3].wears, Wears::Percent);
    assert_eq!(row[4].formula.as_deref(), Some("{#2} * 2"));
    let rows = [
        vec!["Name".to_owned(), "Said".to_owned()],
        vec!["Ada".into(), "a, \"b\"".into()],
    ];
    let read = words(&csv(rows));
    assert_eq!(
        read,
        [
            vec![text("Name"), text("Said")],
            vec![text("Ada"), text("a, \"b\"")]
        ]
    );
}

#[test]
fn days_go_out_as_excel_counts_them_and_with_their_time() {
    let columns = [
        Column {
            name: "Opened".into(),
            wears: written::Wears::Day,
        },
        Column {
            name: "Rang".into(),
            wears: written::Wears::DayAndTime,
        },
    ];
    let first = -25_567;
    let days = [first, first + 58, first + 59, A_DAY];
    let rows = days.map(|day| {
        let holds = [Holds::Day(day, None), Holds::Day(day, Some(37_800))];
        let said = holds.map(|holds| Said {
            holds,
            formula: None,
        });
        said.to_vec()
    });
    let read = words(&excel("Shops", &columns, &rows));
    let expected = days.map(|day| vec![Is::Day(day, None), Is::Day(day, Some(37_800))]);
    assert_eq!(read[1..], expected);
}

#[test]
fn a_picture_is_no_file_of_words() {
    let picture = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    assert_eq!(read(picture), Err(Unread::Broken));
    let wide: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain("Name\nAda".encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    assert_eq!(words(&wide), [[text("Name")], [text("Ada")]]);
}
