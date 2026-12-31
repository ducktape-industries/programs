use super::{Begun, Frames, Said, Telling};
use encryption_role::Sealed;

const KEY: [u8; 32] = [7; 32];

fn begun(salt: u8) -> Begun {
    Begun {
        item: "21/heard".into(),
        key: Sealed {
            version: 3,
            bytes: vec![1; 73],
        },
        salt: [salt; 32],
    }
}

#[test]
fn a_feed_reads_back_however_its_bytes_are_cut() {
    let (mut bytes, mut telling) = Telling::begin(&KEY, &begun(1));
    let said = [
        Said::Words(b"the 3rd".to_vec()),
        Said::Words(Vec::new()),
        Said::Answer(b"whole".to_vec()),
    ];
    bytes.extend(said.iter().flat_map(|said| telling.say(said)));
    for cut in [1, 7, bytes.len()] {
        let mut frames = Frames::default();
        let read = bytes.chunks(cut).flat_map(|piece| frames.read(piece));
        let read: Vec<Vec<u8>> = read.collect();
        let first = Begun::read(&read[0]).expect("the first frame says how it begins");
        assert_eq!(first, begun(1));
        let mut hearing = first.hears(&KEY);
        let heard: Vec<_> = read[1..].iter().map(|frame| hearing.read(frame)).collect();
        assert_eq!(heard, said.clone().map(Some));
    }
}

#[test]
fn two_answers_to_one_telling_share_no_bytes_and_neither_reads_as_the_other() {
    let words = Said::Words(b"the same words".to_vec());
    let of = |salt| Telling::begin(&KEY, &begun(salt)).1.say(&words);
    let (one, other) = (of(1), of(2));
    assert_ne!(one, other);
    let frame = Frames::default().read(&other).remove(0);
    assert_eq!(begun(1).hears(&KEY).read(&frame), None);
    assert_eq!(begun(2).hears(&KEY).read(&frame), Some(words));
}

#[test]
fn a_frame_out_of_its_place_is_none_of_the_feed() {
    let (_, mut telling) = Telling::begin(&KEY, &begun(1));
    telling.say(&Said::Words(b"left out".to_vec()));
    let second = telling.say(&Said::Words(b"and then".to_vec()));
    let frame = Frames::default().read(&second).remove(0);
    assert_eq!(begun(1).hears(&KEY).read(&frame), None);
}
