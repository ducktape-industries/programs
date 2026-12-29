//! What links_inside answers: each file with a line that has every word of a text, what no one reads
//! as text passed over, and none of them where there is more than one question reads.
use store::found::{FoundLink, Inside, LinksInside};

use super::*;

fn inside(host: &MockHost, texts: &[&str], limit: u32) -> Inside {
    let texts = texts.iter().map(|text| (*text).to_owned()).collect();
    let asked = Query::LinksInside(LinksInside { texts, limit });
    let Reply::LinksInside(inside) = ask(host, asked).unwrap() else {
        panic!("LinksInside answers what it read")
    };
    inside
}

fn links(inside: &Inside, text: usize) -> Vec<FoundLink> {
    let links = inside.found[text].links.iter();
    links.map(|link| link.read().unwrap()).collect()
}

fn paths(inside: &Inside, text: usize) -> Vec<String> {
    links(inside, text)
        .into_iter()
        .map(|link| link.beside)
        .collect()
}

#[test]
fn each_text_is_found_in_the_files_with_a_line_that_has_all_its_words() {
    let host = host();
    let notice = "# Notice\nThe shop is open 10 to 6.\n영업시간은 열 시부터 여섯 시까지\n";
    let changes = vec![
        put(&host, "/shared/notice.md", notice),
        put(&host, "/shared/shop/Makefile", "open:\n\techo shop hours\n"),
        put(&host, "/shared/shop/hours.png", "shop open"),
        put(&host, "/shared/shop/core", "shop open\0"),
        put(&host, "/shared/empty.md", ""),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let found = inside(&host, &["영업시간", "Shop open", "hours", "closed"], 5);
    assert_eq!(found.unread, None);
    let [korean] = links(&found, 0).try_into().unwrap();
    assert_eq!(korean.name, "영업시간은 열 시부터 여섯 시까지");
    assert_eq!(korean.beside, "/shared/notice.md");
    let address = ducklink::path(PROGRAM, &["shared", "notice.md"]).unwrap();
    assert_eq!(korean.address, address);
    assert_eq!(paths(&found, 1), ["/shared/notice.md"]);
    assert_eq!(paths(&found, 2), ["/shared/shop/Makefile"]);
    assert!(links(&found, 3).is_empty());

    let first = inside(&host, &["shop"], 1);
    assert_eq!(paths(&first, 0), ["/shared/notice.md"]);
    assert!(first.found[0].more);
}

#[test]
fn a_long_file_is_named_and_left_out_and_more_text_than_one_look_reads_is_not_read_at_all() {
    let host = host();
    let of = |bytes: u64| "shop open\n".repeat(bytes as usize / 10);
    let read_through = store::found::READ_THROUGH;
    let changes = vec![
        put(&host, "/shared/log.csv", &of(read_through / 4 + 10)),
        put(&host, "/shared/notice.md", "the shop"),
    ];
    commit(&host, ada(), None, changes).unwrap();
    let found = inside(&host, &["shop"], 5);
    assert_eq!(paths(&found, 0), ["/shared/notice.md"]);
    let unread = found.unread.unwrap();
    assert!(unread.contains("/shared/log.csv"), "{unread}");

    let more = (0..5).map(|n| {
        put(
            &host,
            &format!("/shared/{n}.txt"),
            &of(read_through / 4 - 10),
        )
    });
    commit(&host, ada(), head(&host), more.collect()).unwrap();
    let found = inside(&host, &["shop", "hours"], 5);
    assert!(found.unread.is_some());
    assert_eq!(found.found, vec![store::found::Held::default(); 2]);
}
