use super::*;

#[test]
fn op_variants_keep_their_places_and_tags_6_and_8_stay_retired() {
    let variants = ::describe::variants::<Op>();
    let (of_the_role, own) = variants.split_at(128);
    assert_eq!(
        own,
        [
            "Unpaired",
            "SetDoor",
            "ConnectWith",
            "Accept",
            "Refuse",
            "AskToJoin",
            "Founded",
            "Declined",
            "Unreached",
            "Decline",
            "AskOwners",
            "Voted",
            "LookAgain"
        ]
    );
    let newest = of_the_role.iter().rposition(|name| name != "-").unwrap();
    assert_eq!(
        of_the_role[..=newest],
        [
            "Open",
            "Repin",
            "Close",
            "Port",
            "Send",
            "SendFor",
            "-",
            "Header",
            "-",
            "DeliverProven",
            "Hold",
            "Acked",
            "Relays",
            "Join",
            "Door",
            "Confirm",
            "Halos",
            "Genesis",
            "Link",
            "Introduce",
            "Connect",
            "Discovered",
            "DiscoveryFailed",
            "SendAbout",
            "DeliverCarded",
            "PeerReads",
            "DeliverPictures",
            "Spoken",
            "Heard",
            "Offer",
            "Withdraw",
            "Request",
            "Claim",
            "Serve",
            "Received",
            "Failed",
            "Cancel",
            "Said",
            "Unspoken",
            "Period",
            "Meet",
            "Meets",
            "Reported",
            "Letters",
            "Written",
            "Learn",
            "Recorded",
            "Unrecorded",
            "Stands",
            "Stand",
            "Stuck",
            "Closed",
            "End",
            "Told",
            "Later",
            "Settle",
            "Watch",
            "Wrote",
            "Rows",
            "ServeRows",
            "BringCard",
            "BringCards",
            "CarryOn",
            "Run",
            "Ended",
            "JoinFounded",
            "Reach",
            "Seek",
            "CloseAll",
            "Decide",
            "OpenDoor",
            "OpenLike"
        ]
    );
}

#[test]
fn a_send_is_described_by_its_port_link_and_deadline() {
    let send = Op::Send {
        to: LINK,
        port: PORT.into(),
        op: vec![1, 2],
        deadline: Some(9_000),
    };
    let described = describe(&send);
    assert_eq!(described.title, "Send to chat on another workspace");
    let names: Vec<&str> = described
        .fields
        .iter()
        .map(|field| field.label.as_str())
        .collect();
    assert_eq!(names, ["link", "op", "deadline"]);
}

#[test]
fn a_port_with_no_links_is_described_as_closing_it() {
    let closing = Op::Port {
        role: PORT.into(),
        from: Vec::new(),
    };
    assert_eq!(describe(&closing).title, "Close the chat port");
}
