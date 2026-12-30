use super::*;
use ducklink::{Brings, Computer, Lets};

#[test]
fn only_an_invite_that_names_a_computer_says_where_one_is() {
    let invite = |computers: Vec<Computer>| {
        let link = NetworkLink {
            network: "garage-0a1b2c3d".parse().unwrap(),
            brings: Some(Brings {
                lets: Lets::Invited([3; 32]),
                genesis: [0; 32],
                set: [0; 16],
                introducers: Vec::new(),
                computers,
            }),
        };
        link.to_string()
    };
    let named = invite(vec![Computer {
        key: vec![8; 32],
        at: vec!["192.168.0.7:9100".to_owned()],
    }]);
    assert!(says_where(&named), "{named}");
    let unnamed = invite(Vec::new());
    for text in [unnamed.as_str(), "duck://garage-0a1b2c3d", "duck://#B7K2Q9"] {
        assert!(!says_where(text), "{text}");
    }
}
