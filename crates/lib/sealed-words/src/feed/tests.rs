use super::{Begun, Frames, Hearing, Telling};
use encryption_role::Sealed;

const KEY: [u8; 32] = [7; 32];

fn begun() -> Begun {
    Begun {
        item: "21/heard".into(),
        key: Sealed {
            version: 3,
            bytes: vec![1; 73],
        },
    }
}

#[test]
fn a_feed_reads_back_however_its_bytes_are_cut() {
    let (mut bytes, mut telling) = Telling::begin(KEY, &begun());
    let said = [&b"the 3rd"[..], b"", b" of May"];
    bytes.extend(said.iter().flat_map(|said| telling.say(said)));
    for cut in [1, 7, bytes.len()] {
        let mut frames = Frames::default();
        let read = bytes.chunks(cut).flat_map(|piece| frames.read(piece));
        let read: Vec<Vec<u8>> = read.collect();
        assert_eq!(Begun::read(&read[0]), Some(begun()));
        let mut hearing = Hearing::by(KEY);
        let heard: Vec<_> = read[1..].iter().map(|frame| hearing.read(frame)).collect();
        assert_eq!(heard, said.map(|said| Some(said.to_vec())));
    }
}

#[test]
fn a_frame_out_of_its_place_or_of_another_feed_is_none_of_this_one() {
    let (_, mut telling) = Telling::begin(KEY, &begun());
    telling.say(b"left out");
    let second = telling.say(b"and then");
    let frame = Frames::default().read(&second).remove(0);
    assert_eq!(Hearing::by(KEY).read(&frame), None);
    let (_, mut other) = Telling::begin([8; 32], &begun());
    let first = Frames::default().read(&other.say(b"the same")).remove(0);
    assert_eq!(Hearing::by(KEY).read(&first), None);
}
