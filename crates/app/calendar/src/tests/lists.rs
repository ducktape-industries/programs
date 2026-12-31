use super::*;

fn list(name: &str) -> String {
    format!("@{SHOP}/{name}")
}

fn lists(world: &World) -> Vec<List> {
    let page = PageRequest::first(10);
    world.asks(Query::Lists { page }, |reply| match reply {
        Reply::Lists(page) => Some(page.items.iter().filter_map(Open::read).collect()),
        _ => None,
    })
}

#[test]
fn a_program_that_knows_no_calendar_has_its_things_stand_beside_the_events() {
    let world = world();
    world.job(7, "Print the menus", None);
    world.makes(meeting("Weekly", "2027-02-05 15:00", "2027-02-05 16:00"));
    let jobs = list("jobs");
    let items = world.items(&[], &[&jobs], "2027-02-05", "2027-02-05");
    let [Item::Event(event), Item::Listed(job)] = items.as_slice() else {
        panic!("an event and a job: {items:?}");
    };
    assert_eq!(event.title, "Weekly");
    assert_eq!(
        (job.title.as_str(), job.starts.as_str()),
        ("Print the menus", "2027-02-05 18:00")
    );
    assert_eq!(job.address, list("7"));
}

#[test]
fn a_rule_of_another_programs_is_read_and_one_that_cant_be_stands_on_its_first_day() {
    let world = world();
    let fairs = list("fairs");
    let items = world
        .items(&[], &[&fairs], "2027-02-01", "2027-02-20")
        .into_iter();
    let stood = items.map(|item| match item {
        Item::Listed(one) => (one.title, one.starts, one.unread.is_some()),
        other => panic!("nobody made {other:?}"),
    });
    let stood: Vec<(String, String, bool)> = stood.collect();
    let stands = |title: &str, starts: &str, is_unread: bool| {
        (title.to_owned(), starts.to_owned(), is_unread)
    };
    // the 9th is left out
    let expected = [
        stands("Auction", "2027-02-02", true),
        stands("Market", "2027-02-02", false),
        stands("Market", "2027-02-16", false),
    ];
    assert_eq!(stood, expected);
}

#[test]
fn a_list_is_put_on_everyones_calendar_and_taken_off_again() {
    let world = world();
    let named: Vec<String> = lists(&world).into_iter().map(|list| list.name).collect();
    assert_eq!(named, ["Fairs", "Jobs"]);
    world.does(JUN, Op::Show { list: list("jobs") });
    let jobs = |lists: Vec<List>| lists.into_iter().find(|list| list.name == "Jobs").unwrap();
    assert_eq!(jobs(lists(&world)).shown.unwrap().by, world.jun);
    world.does(MINA, Op::Hide { list: list("jobs") });
    let hidden = jobs(lists(&world));
    assert!(hidden.shown.is_none() && hidden.hidden.is_some());
    let nothing_dated = Op::Show {
        list: "@acme/board/1".into(),
    };
    assert!(
        world
            .refuses(MINA, nothing_dated)
            .contains("nothing with a date")
    );
}

#[test]
fn a_pasted_address_is_made_something_of_by_whichever_program_reads_it() {
    let world = world();
    let makes = |words: &str| {
        let query = Query::Pasted {
            words: words.to_owned(),
            reader: world.jun,
        };
        let takes: Vec<Takes> = world.asks(query, |reply| match reply {
            Reply::Pasted(takes) => Some(takes.iter().filter_map(Open::read).collect()),
            _ => None,
        });
        takes
    };
    assert_eq!(makes("https://example.org/a.ics"), []);
    let [Takes::Not { program, why }] = &makes("https://orders.example.org/private")[..] else {
        panic!("the shop doesn't take a private address");
    };
    assert_eq!(
        (program.as_str(), why.contains("whoever has it")),
        (SHOP, true)
    );
    let brings = Takes::ByOp {
        program: SHOP.to_owned(),
        op: vec![7],
    };
    assert_eq!(makes("https://orders.example.org/jobs"), [brings]);

    world.job(7, "Print the menus", None);
    let [Takes::Here(brought)] = &makes("https://orders.example.org/jobs")[..] else {
        panic!("it is brought already");
    };
    let its = brought.list.as_ref().and_then(Open::read);
    let its = its.map(|list| (list.address, list.shown.is_some()));
    assert_eq!(its, Some((list("jobs"), false)));
    assert_eq!(brought.lets_go, Some(vec![9]));
}

#[test]
fn a_list_that_stands_there_in_part_says_so_and_each_reader_sees_what_is_theirs() {
    let world = world();
    let jobs = list("jobs");
    let friday = || Query::Days {
        from: "2027-02-05".into(),
        to: "2027-02-05".into(),
        zone: SEOUL.into(),
        of: Vec::new(),
        lists: vec![jobs.clone()],
        page: PageRequest::first(10),
    };
    let read_by = |origin: Origin| {
        let reply: Reply = world.chain.query_as(origin, PROGRAM, &friday()).unwrap();
        let Reply::Days(page) = reply else {
            panic!("days were asked for");
        };
        let items = page.items.iter().filter_map(Open::read);
        items.collect::<Vec<Item>>()
    };
    world.job(7, "Print the menus", None);
    let titles = |items: Vec<Item>| -> Vec<String> {
        let titles = items.into_iter().map(|item| match item {
            Item::Listed(one) => one.title,
            other => panic!("only jobs are there: {other:?}"),
        });
        titles.collect()
    };
    let of_mina = titles(read_by(signed(MINA)));
    assert!(of_mina.contains(&format!("For {}", world.mina)));
    assert_eq!(of_mina.len(), 2);
    assert!(titles(read_by(signed(JUN))).contains(&format!("For {}", world.jun)));

    world.job(ENDLESS, "Wash up", None);
    let Item::Silent(Silent { list, why }) = &read_by(signed(MINA))[0] else {
        panic!("what is missing is said before all else");
    };
    assert_eq!(*list, jobs);
    assert!(why.contains("more than 1000"), "{why}");
}
