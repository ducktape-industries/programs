use super::*;
use valset::protocol::{Assignment, Founding, History, Import};

#[test]
fn the_row_and_enactment_name_every_term_of_the_import() {
    let proposal = Import {
        network: b"net".to_vec(),
        founding: Founding {
            genesis: [0x55; 32],
            epoch_length: 9,
            version: 2,
        },
        history: History {
            reads: Some(3),
            read_responder: Some(Assignment {
                from: 4,
                key: [0xfa; 32],
            }),
            ..History::default()
        },
        requested: 42,
    };
    let asked = Op::Vote(Motion::ImportProtocol(Box::new(proposal.clone())));
    let pending = |terms| Waiting {
        motion: Open::of(&Motion::ImportProtocol(Box::new(terms))),
        voters: vec![OTHER.to_vec()],
    };
    let mut other = proposal.clone();
    other.founding.epoch_length = 10;
    let mut third = proposal.clone();
    third.history.read_responder.as_mut().unwrap().key[15] = 0xc1;
    let waiting = vec![pending(proposal), pending(other), pending(third)];
    for needed in [2, 3] {
        let mut cx = sheet(&THIS, needed, waiting.clone(), Vec::new());
        let title = texts_of(&cx, "nodes-motion-0")[0].clone();
        assert!(title.contains("Epoch length: 9 blocks"));
        assert!(title.contains("Reads: 3"));
        assert!(title.contains("Read responder: from 4: fafafafa"));
        assert!(title.contains("55555555"));
        assert!(title.contains("6e6574"));
        assert_ne!(title, texts_of(&cx, "nodes-motion-1")[0]);
        assert_ne!(title, texts_of(&cx, "nodes-motion-2")[0]);
        cx.simulate_click("nodes-motion-vote-0");
        cx.run_until_parked();
        if needed == 2 {
            assert!(texts_of(&cx, "nodes-confirm").contains(&title));
            cx.simulate_click("nodes-confirm-yes");
            cx.run_until_parked();
        }
        assert_eq!(submitted(&cx), std::slice::from_ref(&asked));
    }
}
