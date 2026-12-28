//! A release's checksum: issued with it, told to each network that reads one, worked out again for a
//! release that arrives and refused when it is another, and compared with a file someone holds.
use protocol::Envelope;
use release_protocol::{Checksum, Op as Told};

use super::*;
use crate::Compared;

const SOURCE: &str = "duck://example-0a1b2c3d/@example/forge/apps/commit/4f1c";

fn publish_from(host: &MockHost, source: &str) {
    let op = Op::Publish {
        channel: STABLE.into(),
        what: chat(PUBLISHED, Params::Kept),
        note: "Chat keeps a draft per thread.".into(),
        source: Some(source.into()),
        tag: None,
    };
    run(host, signed(HOLDER), op).unwrap();
}

fn told_over_links(emitted: &[Emitted]) -> Vec<(u64, Told)> {
    sent_to(emitted, CROSSPOND)
        .iter()
        .filter_map(|(_, payload)| match decoded(payload).unwrap() {
            crosspond_contract::Op::SendAbout { to, op, .. } => {
                let envelope: Envelope = abi::decode(&op).unwrap();
                Some((to, abi::decode(&envelope.op).unwrap()))
            }
            _ => None,
        })
        .collect()
}

fn checksum_of(host: &MockHost, code: BlobId) -> Option<String> {
    let asked = Query::Checksums { codes: vec![code] };
    match Release::query(&host.query(base()), asked).unwrap() {
        Reply::Checksums(mut texts) => texts.remove(0),
        other => panic!("{other:?}"),
    }
}

fn compared(host: &MockHost, code: BlobId, text: &str) -> Result<Compared, Error> {
    let asked = Query::Compare {
        code,
        checksum: text.into(),
    };
    match Release::query(&host.query(base()), asked)? {
        Reply::Compared(compared) => Ok(compared),
        other => panic!("{other:?}"),
    }
}

fn from_upstream(what: What) -> (Released, Checksum) {
    let released = Released {
        source: Some(SOURCE.into()),
        ..released(STABLE, what)
    };
    let checksum = Checksum::of(&released, "upstream-3-02020202", vec![vec![0xcc; 32]]);
    (released, checksum)
}

fn arrive_with(host: &MockHost, released: Released, checksum: &Checksum) -> Result<Taken, Error> {
    let told = Told::ReleasedWithChecksum {
        released,
        validators: checksum.validators.clone(),
        checksum: checksum.sum,
    };
    let answer = host.attempt(|| {
        release_protocol::take::<Release>(&host.exec(delivered()), &peer(THEIRS), told)
    });
    match answer? {
        Answer::Arrival(taken) => Ok(taken),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_published_release_shows_its_checksum_and_what_it_is_made_of() {
    let host = host();
    publish_from(&host, SOURCE);
    let text = checksum_of(&host, PUBLISHED).unwrap();
    let (first, hashed) = text.split_once('\n').unwrap();
    let digits = |byte: &str| byte.repeat(32);
    assert_eq!(
        hashed,
        format!(
            "file {}\nnetwork home-01010101\nvalidator {}\nvalidator {}\nsource {SOURCE}\n",
            digits("0a"),
            digits("aa"),
            digits("bb"),
        )
    );
    let worked_out = Checksum::read(&text).unwrap().worked_out();
    assert_eq!(first, format!("checksum {}", abi::hex(&worked_out)));
    assert_eq!(checksum_of(&host, NEW), None);
}

#[test]
fn a_checksum_is_told_to_each_follower_known_to_read_one_and_the_release_alone_to_any_other() {
    let host = host();
    let older = Peer {
        version: release_protocol::Op::VERSIONS[0],
        ..over(OLDER_LINK)
    };
    followed(&host, &older).unwrap();
    followed(&host, &peer(THEIRS)).unwrap();
    followed(&host, &over(UNHEARD_LINK)).unwrap();
    host.take_emitted();
    publish_from(&host, SOURCE);
    let tells_each = |told: &[(u64, Told)]| {
        let [
            (LINK, checked),
            (OLDER_LINK, Told::Released(alone)),
            (UNHEARD_LINK, Told::Released(to_the_unheard)),
        ] = told
        else {
            panic!("{told:?}");
        };
        let Told::ReleasedWithChecksum {
            released,
            validators,
            checksum,
        } = checked
        else {
            panic!("{checked:?}");
        };
        assert_eq!([released, released], [alone, to_the_unheard]);
        let again = Checksum::of(released, "home-01010101", validators.clone());
        assert_eq!(again.sum, *checksum);
    };
    let published = host.take_emitted();
    tells_each(&told_over_links(&published));
    each_answers(&host, &published);
    followed(&host, &peer(THEIRS)).unwrap();
    followed(&host, &older).unwrap();
    followed(&host, &over(UNHEARD_LINK)).unwrap();
    tells_each(&told_over_links(&host.take_emitted()));
}

#[test]
fn a_network_with_no_name_of_its_own_publishes_with_no_checksum() {
    let host = host();
    IS_NAMED.set(false);
    followed(&host, &peer(THEIRS)).unwrap();
    host.take_emitted();
    publish_from(&host, SOURCE);
    IS_NAMED.set(true);
    assert_eq!(checksum_of(&host, PUBLISHED), None);
    assert!(matches!(
        told_over_links(&host.take_emitted())[..],
        [(LINK, Told::Released(_))]
    ));
}

#[test]
fn a_release_that_matches_its_checksum_is_taken_and_shows_whose_it_is() {
    let host = host();
    follow(&host, STABLE, false);
    let (released, checksum) = from_upstream(chat(NEW, Params::Kept));
    assert_eq!(
        arrive_with(&host, released, &checksum),
        Ok(Taken::Announced)
    );
    assert_eq!(checksum_of(&host, NEW), Some(checksum.text()));
}

#[test]
fn code_that_ran_here_with_no_checksum_takes_the_one_a_release_of_it_brings() {
    let host = host();
    follow(&host, STABLE, false);
    let (released, checksum) = from_upstream(chat(LIVE, Params::Kept));
    assert_eq!(
        arrive_with(&host, released, &checksum),
        Ok(Taken::AlreadyHave)
    );
    assert_eq!(checksum_of(&host, LIVE), Some(checksum.text()));
}

#[test]
fn a_code_stays_whose_it_was_when_another_network_releases_it_again() {
    let host = host();
    follow(&host, STABLE, false);
    let (first, brought) = from_upstream(chat(NEW, Params::Kept));
    arrive_with(&host, first.clone(), &brought).unwrap();
    let again = Released { n: 2, ..first };
    let later = Checksum::of(&again, "upstream-3-02020202", vec![vec![0xdd; 32]]);
    assert_ne!(later, brought);
    arrive_with(&host, again, &later).unwrap();
    assert_eq!(checksum_of(&host, NEW), Some(brought.text()));
}

#[test]
fn code_this_network_published_reads_as_its_own_whoever_else_releases_it() {
    let host = host();
    follow(&host, STABLE, false);
    let (theirs, brought) = from_upstream(chat(PUBLISHED, Params::Kept));
    arrive_with(&host, theirs.clone(), &brought).unwrap();
    assert_eq!(checksum_of(&host, PUBLISHED), Some(brought.text()));
    publish_from(&host, SOURCE);
    let issued = checksum_of(&host, PUBLISHED).unwrap();
    assert_eq!(Checksum::read(&issued).unwrap().network, "home-01010101");
    let again = Released { n: 2, ..theirs };
    arrive_with(&host, again, &brought).unwrap();
    assert_eq!(checksum_of(&host, PUBLISHED), Some(issued));
}

#[test]
fn a_release_whose_checksum_is_another_is_discarded_and_the_one_waiting_stays() {
    let host = host();
    follow(&host, STABLE, false);
    let (waiting, its_own) = from_upstream(chat(NEW, Params::Kept));
    arrive_with(&host, waiting.clone(), &its_own).unwrap();
    host.take_emitted();
    let kept = arrival(&host, 1);
    let newer = |released: Released| Released { n: 2, ..released };
    let other_file = newer(from_upstream(chat(OTHER, Params::Kept)).0);
    let other_source = Released {
        source: Some(format!("{SOURCE}2")),
        ..newer(waiting.clone())
    };
    let no_source = Released {
        source: None,
        ..newer(waiting.clone())
    };
    let other_network = Checksum::of(&waiting, "elsewhere-02020202", its_own.validators.clone());
    let other_validators = Checksum {
        validators: vec![vec![0xdd; 32]],
        ..its_own.clone()
    };
    let discarded = [
        (other_file, &its_own),
        (other_source, &its_own),
        (no_source, &its_own),
        (newer(waiting.clone()), &other_network),
        (newer(waiting), &other_validators),
    ];
    for (released, checksum) in discarded {
        let refused = arrive_with(&host, released, checksum).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
        assert!(refused.message.contains("release 2 of stable is discarded"));
        assert!(refused.message.contains(&abi::hex(&checksum.sum)));
    }
    assert!(host.take_emitted().is_empty());
    assert_eq!(arrival(&host, 1), kept);
    assert_eq!(checksum_of(&host, NEW), Some(its_own.text()));
    assert_eq!(checksum_of(&host, OTHER), None);
}

#[test]
fn a_release_told_with_no_checksum_is_taken_as_before() {
    let host = host();
    follow(&host, STABLE, false);
    let plain = released(STABLE, chat(NEW, Params::Kept));
    assert_eq!(arrive(&host, &peer(THEIRS), plain), Ok(Taken::Announced));
    assert_eq!(checksum_of(&host, NEW), None);
}

#[test]
fn a_file_is_compared_with_a_checksum_no_release_brought_here() {
    let host = host();
    let (_, issued) = from_upstream(chat(NEW, Params::Kept));
    let text = issued.text();
    assert_eq!(
        compared(&host, NEW, &text),
        Ok(Compared::Same(issued.clone()))
    );
    assert_eq!(
        compared(&host, OTHER, &text),
        Ok(Compared::OtherFile(issued))
    );
    let renamed = text.replace("upstream-3", "upstream-4");
    assert!(matches!(
        compared(&host, NEW, &renamed),
        Ok(Compared::Changed { .. })
    ));
    let unread = compared(&host, NEW, "no checksum at all").unwrap_err();
    assert_eq!(unread.code, code::INVALID_INPUT);
}
