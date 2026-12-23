// `Query::Sections`: where each custom section lies in each running program's code.

use ::program::section::{CUSTOM, MODULE};
use ::program::{BlobId, MockChain, Roles};

use crate::{
    CODE_KIND, CodeSection, Entry, Genesis, PROGRAM, Programs, Query, Reply, SectionLayout,
    Sectioned,
};

fn module(customs: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = MODULE.to_vec();
    out.extend([1, 1, 0]);
    for (name, payload) in customs {
        let mut body = leb(name.len());
        body.extend(name.as_bytes());
        body.extend(*payload);
        out.push(CUSTOM);
        out.extend(leb(body.len()));
        out.extend(body);
    }
    out
}

fn leb(mut value: usize) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        out.push(byte | if value == 0 { 0 } else { 0x80 });
        if value == 0 {
            return out;
        }
    }
}

fn payload<'a>(code: &'a [u8], section: &CodeSection) -> &'a [u8] {
    &code[section.offset as usize..(section.offset + section.len) as usize]
}

#[test]
fn each_program_says_where_its_sections_lie_and_a_reader_finds_each_payload_there() {
    let mut chain = MockChain::default();
    chain.seat::<Programs>(PROGRAM);
    let viewed = module(&[
        ("ducktape.view", b"the view"),
        ("ducktape.notify", b"the notifier"),
        ("ducktape.schema", b"after"),
    ]);
    let codes = [
        ("chat", Some(viewed.clone())),
        ("plain", Some(module(&[("ducktape.schema", b"only")]))),
        ("bare", Some(module(&[]))),
        ("text", Some(b"not a module".to_vec())),
        ("gone", None),
    ];
    let programs = codes
        .into_iter()
        .map(|(program, code)| Entry {
            program: program.into(),
            code: match code {
                Some(code) => chain.put_blob(CODE_KIND, code).unwrap(),
                None => BlobId::Sha256([9; 32]),
            },
            params: Vec::new(),
        })
        .collect();
    let genesis = Genesis {
        programs,
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(PROGRAM, &genesis).unwrap();
    let Reply::Sections(page) = chain
        .query(
            PROGRAM,
            &Query::Sections {
                page: store::PageRequest::every(),
            },
        )
        .unwrap()
    else {
        panic!("Sections answers Sections")
    };
    let layout: Vec<(String, SectionLayout)> = page
        .items
        .into_iter()
        .map(
            |Sectioned {
                 program, layout, ..
             }| (program, layout),
        )
        .collect();
    let names: Vec<&str> = layout.iter().map(|(program, _)| program.as_str()).collect();
    assert_eq!(names, ["bare", "chat", "gone", "plain", "text"]);
    assert_eq!(layout[0].1, SectionLayout::Module(Vec::new()));
    let SectionLayout::Module(sections) = &layout[1].1 else {
        panic!("chat's code is a module: {layout:?}")
    };
    let read: Vec<(&str, &[u8])> = sections
        .iter()
        .map(|section| (section.name.as_str(), payload(&viewed, section)))
        .collect();
    assert_eq!(
        read,
        [
            ("ducktape.view", &b"the view"[..]),
            ("ducktape.notify", &b"the notifier"[..]),
            ("ducktape.schema", &b"after"[..]),
        ]
    );
    assert!(
        matches!(&layout[2].1, SectionLayout::Unread(why) if why.contains("is not held here")),
        "{layout:?}"
    );
    let SectionLayout::Module(plain) = &layout[3].1 else {
        panic!("plain's code is a module: {layout:?}")
    };
    let plain: Vec<&str> = plain.iter().map(|section| section.name.as_str()).collect();
    assert_eq!(plain, ["ducktape.schema"]);
    assert_eq!(layout[4].1, SectionLayout::NoModule);
}

#[test]
fn sections_is_asked_after_every_older_query() {
    assert_eq!(abi::encode(&Query::Renames(0))[0], 12);
    let query = Query::Sections {
        page: Default::default(),
    };
    assert_eq!(abi::encode(&query)[0], 13);
    let answered = Reply::Sections(store::PageResponse {
        height: 3,
        items: Vec::new(),
        next: None,
    });
    assert_eq!(abi::encode(&answered)[0], 10);
}

#[test]
fn sections_pages_and_rejects_truncated_section_bodies() {
    let mut chain = MockChain::default();
    chain.seat::<Programs>(PROGRAM);
    let bytes = vec![7; 256];
    let long_name = "視".repeat(60);
    let valid = module(&[(&long_name, &bytes)]);
    let mut truncated = valid.clone();
    truncated.pop();
    let codes = [("a", valid.clone()), ("b", truncated), ("c", module(&[]))];
    let programs = codes
        .into_iter()
        .map(|(program, body)| Entry {
            program: program.into(),
            code: chain.put_blob(CODE_KIND, body).unwrap(),
            params: Vec::new(),
        })
        .collect();
    chain
        .init(
            PROGRAM,
            &Genesis {
                programs,
                blobs: Vec::new(),
                hooks: Vec::new(),
                roles: Roles::default(),
                founder: None,
                params: Vec::new(),
            },
        )
        .unwrap();
    let query = |page| Query::Sections { page };
    let Reply::Sections(first) = chain
        .query(PROGRAM, &query(store::PageRequest::first(2)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(first.items.len(), 2);
    assert_eq!(first.items[1].layout, SectionLayout::NoModule);
    let SectionLayout::Module(sections) = &first.items[0].layout else {
        panic!()
    };
    assert_eq!(sections[0].name, long_name);
    assert_eq!(payload(&valid, &sections[0]), bytes);
    assert!(first.next.is_some());
    let Reply::Sections(last) = chain
        .query(PROGRAM, &query(store::PageRequest::resume(first.next, 2)))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(last.items[0].program, "c");
    assert_eq!(last.items.len(), 1);
    assert_eq!(last.next, None);
}
