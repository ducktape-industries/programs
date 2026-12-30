use super::*;

#[test]
fn primitive_geometry_and_state_children_are_bounded_in_the_main_walk() {
    let image = Node::Image {
        id: Some(ElementIdWire::Integer(1)),
        hash: 1,
        data: Some(ImageData::Refusal("x".into())),
        label: None,
        image_style: ImageStyle {
            grayscale: false,
            object_fit: ImageObjectFit::Contain,
        },
        loading: true,
        fallback: true,
        state_children: vec![text("loading"), text("fallback"), text("extra")],
        style: StyleId(0),
        interactivity: Default::default(),
        plays: None,
    };
    let svg = Node::Svg {
        id: Some(ElementIdWire::Integer(2)),
        source: SvgSource::External("x".into()),
        transformation: SvgTransformation {
            scale: [f32::NAN, f32::INFINITY],
            translate: [f32::NEG_INFINITY, f32::INFINITY],
            rotate: f32::NAN,
        },
        label: None,
        style: StyleId(0),
        interactivity: Default::default(),
    };
    let anchored = Node::Anchored {
        anchor: Anchor::TopLeft,
        fit: AnchoredFitMode::SnapToWindowWithMargin([f32::NAN, f32::INFINITY, -1., 4.]),
        position: Some([f32::INFINITY, f32::NEG_INFINITY]),
        position_mode: AnchoredPositionMode::Local,
        offset: Some([f32::NAN, 3.]),
        children: vec![Node::Deferred {
            priority: usize::MAX,
            content: Box::new(text("child")),
        }],
    };
    let children = sanitized_children(column(vec![image, svg, anchored]));
    let Node::Image { state_children, .. } = &children[0] else {
        panic!()
    };
    assert_eq!(state_children.len(), 2);
    let Node::Svg { transformation, .. } = &children[1] else {
        panic!()
    };
    assert_eq!(transformation.scale, [0., f32::MAX]);
    assert_eq!(transformation.translate, [f32::MIN, f32::MAX]);
    assert_eq!(transformation.rotate, 0.);
    let Node::Anchored {
        fit,
        position,
        offset,
        children,
        ..
    } = &children[2]
    else {
        panic!()
    };
    assert_eq!(*position, Some([f32::MAX, f32::MIN]));
    assert_eq!(*offset, Some([0., 3.]));
    assert_eq!(
        *fit,
        AnchoredFitMode::SnapToWindowWithMargin([0., f32::MAX, 0., 4.])
    );
    assert!(matches!(
        children[0],
        Node::Deferred {
            priority: usize::MAX,
            ..
        }
    ));
}

#[test]
fn an_unset_aria_field_sends_no_bytes() {
    assert_eq!(encode(&Aria::default()), [0x80]);
    let one_each = [
        Aria {
            live: Some(Live::Polite),
            ..Default::default()
        },
        Aria {
            busy: true,
            ..Default::default()
        },
        Aria {
            required: true,
            ..Default::default()
        },
        Aria {
            read_only: true,
            ..Default::default()
        },
        Aria {
            invalid: Some(Invalid::True),
            ..Default::default()
        },
        Aria {
            has_popup: Some(HasPopup::Menu),
            ..Default::default()
        },
        Aria {
            current: Some(AriaCurrent::False),
            ..Default::default()
        },
        Aria {
            actions: vec![(Action::Increment, 1)],
            ..Default::default()
        },
        Aria {
            custom_actions: vec![(1, "Pin".into())],
            ..Default::default()
        },
    ];
    for aria in one_each {
        let bytes = encode(&aria);
        assert_eq!(bytes[0], 0x81, "one key for {aria:?}");
        assert_eq!(decode::<Aria>(&bytes).unwrap(), aria);
    }
}

#[test]
fn an_undeclared_piece_is_found_in_the_tree_a_patch_and_a_tooltip() {
    use crate::methods::Capability;
    let web = Node::Web {
        id: ElementIdWire::Name("page".into()),
        url: "https://example.com/".into(),
        style: StyleId(0),
        revision: 0,
        commands: Vec::new(),
        on_state: None,
        serves: Vec::new(),
        on_socket: None,
        retired_on_open: None,
    };
    let microphone = Node::Microphone {
        id: ElementIdWire::Name("mic".into()),
        style: StyleId(0),
        device: None,
        output: None,
        monitor: false,
        revision: 0,
        commands: Vec::new(),
        on_state: None,
        publish: None,
        muted: false,
        on_level: None,
    };
    let camera = Node::Camera {
        id: ElementIdWire::Name("camera".into()),
        style: StyleId(0),
        device: None,
        mirror: false,
        object_fit: ImageObjectFit::Contain,
        on_state: None,
        publish: None,
    };
    let artifact = Node::Artifact {
        id: ElementIdWire::Name("artifact".into()),
        link: "duck://dognet-b5b6ea90/files/shared/plan.html".into(),
        style: StyleId(0),
        open: false,
    };
    let in_tree = Frame {
        root: Some(column(vec![text("a"), column(vec![web])])),
        ..Frame::default()
    };
    let in_list = Frame {
        root: Some(column(vec![artifact])),
        ..Frame::default()
    };
    // a view that draws pages is not one that embeds artifacts
    assert_eq!(
        in_list.undeclared(&[Capability::Web]),
        Some(Capability::Artifact)
    );
    let in_patch = Frame {
        patches: vec![Patch::Insert {
            path: Vec::new(),
            index: 0,
            node: microphone,
        }],
        ..Frame::default()
    };
    let in_tooltip = Frame {
        tooltip_responses: vec![TooltipResponse {
            request: 0,
            character_index: None,
            content: Some(Box::new(column(vec![camera]))),
        }],
        ..Frame::default()
    };
    for (frame, gate) in [
        (in_tree, Capability::Web),
        (in_patch, Capability::Microphone),
        (in_tooltip, Capability::Camera),
        (in_list, Capability::Artifact),
    ] {
        assert_eq!(frame.undeclared(&[Capability::Host]), Some(gate));
        assert_eq!(frame.undeclared(&[Capability::Host, gate]), None);
    }
}

fn voice(room: &str, name: &str) -> Node {
    Node::Remote {
        id: ElementIdWire::Name("voice".into()),
        style: StyleId(0),
        track: crate::methods::LiveTrack {
            room: room.into(),
            name: name.into(),
        },
        media: RemoteMedia::Audio { output: None },
        on_state: None,
    }
}

fn voices(room: &str) -> Node {
    Node::Voices {
        id: ElementIdWire::Name("voices".into()),
        room: room.into(),
        hears: vec!["mic/".into()],
        except: vec!["mic/1".into()],
    }
}

fn sound(room: &str, name: &str) -> Node {
    Node::Screen {
        id: ElementIdWire::Name("screen".into()),
        style: StyleId(0),
        object_fit: crate::ImageObjectFit::Contain,
        on_state: None,
        publish: Some(crate::methods::LiveTrack {
            room: "call".into(),
            name: "screen/2".into(),
        }),
        audio: Some(crate::methods::LiveTrack {
            room: room.into(),
            name: name.into(),
        }),
    }
}

#[test]
fn a_piece_on_a_live_track_needs_the_live_capability() {
    use crate::methods::Capability::{Live, Microphone};
    let remote = Frame {
        root: Some(column(vec![voice("call", "mic/2")])),
        ..Frame::default()
    };
    assert_eq!(remote.undeclared(&[Microphone]), Some(Live));
    assert_eq!(remote.undeclared(&[Live]), None);
    let everyone = Frame {
        root: Some(column(vec![voices("call")])),
        ..Frame::default()
    };
    assert_eq!(everyone.undeclared(&[Microphone]), Some(Live));
    assert_eq!(everyone.undeclared(&[Live]), None);
    let publishing = Frame {
        root: Some(Node::Microphone {
            id: ElementIdWire::Name("me".into()),
            style: StyleId(0),
            device: None,
            output: None,
            monitor: false,
            revision: 0,
            commands: Vec::new(),
            on_state: None,
            publish: Some(crate::methods::LiveTrack {
                room: "call".into(),
                name: "mic/1".into(),
            }),
            muted: true,
            on_level: None,
        }),
        ..Frame::default()
    };
    assert_eq!(publishing.undeclared(&[Microphone]), Some(Live));
    assert_eq!(publishing.undeclared(&[Live]), Some(Microphone));
    assert_eq!(publishing.undeclared(&[Microphone, Live]), None);
    let sound = Frame {
        root: Some(Node::Screen {
            id: ElementIdWire::Name("screen".into()),
            style: StyleId(0),
            object_fit: crate::ImageObjectFit::Contain,
            on_state: None,
            publish: None,
            audio: Some(crate::methods::LiveTrack {
                room: "call".into(),
                name: "sound/1".into(),
            }),
        }),
        ..Frame::default()
    };
    use crate::methods::Capability::Screen;
    assert_eq!(sound.undeclared(&[Screen]), Some(Live));
    assert_eq!(sound.undeclared(&[Screen, Live]), None);
}

#[test]
fn a_piece_on_a_track_out_of_its_rule_refuses_the_frame() {
    use program::live::{MAX_NAMESPACE, MAX_TRACK_NAME};
    let longest = "x".repeat(MAX_TRACK_NAME);
    sanitized_root(voice("call", &longest));
    sanitized_root(voice(&"r".repeat(MAX_NAMESPACE), "mic/2"));
    sanitized_root(sound("call", "sound/2"));
    sanitized_root(voices(&"r".repeat(MAX_NAMESPACE)));
    let name =
        Refused::Invalid("a live track's name is `/`-separated segments, none empty or `..`");
    let room = Refused::Invalid("a live room is one line of plain text");
    for (piece, refused) in [
        (voice("call", &format!("{longest}x")), &name),
        (voices(""), &room),
        (voices("two\nlines"), &room),
        (voice("call", ""), &name),
        (voice("call", "mic//2"), &name),
        (voice("call", "mic/../2"), &name),
        (voice("", "mic/2"), &room),
        (voice("call\nroom", "mic/2"), &room),
        (voice("call\u{202e}", "mic/2"), &room),
        (voice(&"r".repeat(MAX_NAMESPACE + 1), "mic/2"), &room),
        (sound("call", "../x"), &name),
        (sound("call\nroom", "sound/2"), &room),
    ] {
        let mut frame = Frame {
            root: Some(column(vec![piece])),
            ..Frame::default()
        };
        assert_eq!(sanitize_plain(&mut frame).as_ref().err(), Some(refused));
    }
}

#[test]
fn a_take_needs_recording_beside_the_microphone() {
    use crate::methods::Capability::{Live, Microphone, Recording};
    let placed = |commands: Vec<crate::MicCommand>, on_level, publish| Frame {
        root: Some(Node::Microphone {
            id: ElementIdWire::Name("me".into()),
            style: StyleId(0),
            device: None,
            output: None,
            monitor: false,
            revision: 1,
            commands,
            on_state: None,
            publish,
            muted: false,
            on_level,
        }),
        ..Frame::default()
    };
    let track = crate::methods::LiveTrack {
        room: "call".into(),
        name: "mic/1".into(),
    };
    let played_back = placed(vec![crate::MicCommand::Record { seconds: 5 }], None, None);
    assert_eq!(played_back.undeclared(&[Microphone]), None);
    let taken = placed(vec![crate::MicCommand::Take], None, None);
    assert_eq!(taken.undeclared(&[Microphone]), Some(Recording));
    assert_eq!(taken.undeclared(&[Recording]), Some(Microphone));
    assert_eq!(taken.undeclared(&[Microphone, Recording]), None);
    let heard = placed(Vec::new(), Some(3), None);
    assert_eq!(heard.undeclared(&[Microphone]), Some(Recording));
    let published = placed(Vec::new(), Some(3), Some(track));
    assert_eq!(published.undeclared(&[Microphone, Recording]), Some(Live));
    assert_eq!(published.undeclared(&[Microphone, Live, Recording]), None);
}

#[test]
fn a_field_draws_one_child_for_each_token_id_it_names() {
    let drawing = |ids: &[&str], children: Vec<Node>| {
        let mut node = field("body", "hi @al", "");
        if let Node::Field {
            drawn_tokens,
            children: drawn,
            ..
        } = &mut node
        {
            *drawn_tokens = ids.iter().map(|id| id.to_string()).collect();
            *drawn = children;
        }
        Frame {
            root: Some(node),
            ..Frame::default()
        }
    };
    let mut whole = drawing(&["<@1>"], vec![text("al")]);
    assert!(sanitize_plain(&mut whole).is_ok());
    assert_eq!(whole.root.unwrap().children(), [text("al")]);
    assert!(sanitize_plain(&mut drawing(&["<@1>"], Vec::new())).is_err());
    assert!(sanitize_plain(&mut drawing(&[], vec![text("al")])).is_err());
}

#[test]
fn a_text_draws_one_child_over_the_words_of_each_range_it_names() {
    let drawing = |ranges: Vec<(usize, usize)>, children: Vec<Node>| Frame {
        root: Some(Node::RichText {
            id: Some(ElementIdWire::Name("said".into())),
            style: StyleId(0),
            text: "hi @al\nand @é".into(),
            runs: Default::default(),
            font_family_overrides: Vec::new(),
            clickable_ranges: Vec::new(),
            on_click: None,
            on_hover: None,
            tooltip: None,
            marks: Default::default(),
            language: None,
            code_line: None,
            drawn_ranges: ranges.into_iter().map(|(start, end)| start..end).collect(),
            children,
            aux_ranges: Default::default(),
        }),
        ..Frame::default()
    };
    let two = || vec![text("al"), text("é")];
    let mut whole = drawing(vec![(3, 6), (11, 14)], two());
    assert!(sanitize_plain(&mut whole).is_ok());
    assert_eq!(whole.root.unwrap().children(), two());
    for (ranges, children) in [
        (vec![(3, 6)], two()),
        (vec![(3, 6), (11, 14)], vec![text("al")]),
        (vec![(11, 14), (3, 6)], two()),
        (vec![(3, 6), (5, 6)], two()),
        (vec![(3, 6), (11, 13)], two()),
        (vec![(3, 6), (11, 99)], two()),
        (vec![(3, 6), (11, 11)], two()),
        (vec![(3, 6), (6, 8)], two()),
    ] {
        let mut frame = drawing(ranges.clone(), children);
        assert!(sanitize_plain(&mut frame).is_err(), "{ranges:?}");
    }
}
