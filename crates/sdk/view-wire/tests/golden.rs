//! The wire's samples: every `Node`, style, `Event`, `WidgetCommand` and unit variant (`frame.bin`)
//! and a request and reply through every method (`bodies.bin`, and `methods.bin` as a view built
//! before `BODIES_LEVEL` reads them), written under `WIRE_GOLDEN_OUT` and held to what the base
//! wrote, the commit a landing stands on, under `WIRE_GOLDEN_BASE` (`gates.toml#tests`);
//! `golden/schema.rs`: the shape.
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::PathBuf;

use gpui::{Bounds, Pixels, StyleRefinement, point, px, size};
use node_wire::tells::Tell;
use view_wire::list::{
    ListCommand, UniformListHorizontalSizing, UniformListScrollRequest, UniformListScrollStrategy,
    UniformListSizing,
};
use view_wire::manifest::{Manifest, Tint};
use view_wire::methods::{self, Method, Program};
use view_wire::{
    Action, ActionData, Anchor, AnchoredFitMode, AnchoredPositionMode, Aria, AriaCurrent,
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
    ContainerNode, DispatchPhase, Edit, ElementIdAtom, ElementIdWire, Error, Event, Frame,
    GroupRefinement, HasPopup, ImageData, ImageObjectFit, ImageStyle, Interactivity, Invalid,
    KeyClaim, ListAlignment, ListOffset, ListRequest, ListScroll, ListSizingBehavior, Live,
    MediaState, MediaStatus, MicCommand, Node, Patch, PlayCommand, Playback, Plays, RemoteMedia,
    Request, RichTextHighlightStyle, RichTextHover, RichTextRuns, Style, StyleId, SvgSource,
    SvgTransformation, TakenEdit, TextChange, TextNode, TextRange, TextToken, TextTransform,
    Tooltip, TooltipResponse, TrackState, WIRE_LEVEL, WebCommand, WebState, WidgetCommand, click,
    interactivity, keyboard, mouse,
};

#[path = "golden/storage.rs"]
mod storage_fixture;
#[path = "golden/traffic.rs"]
mod traffic_fixture;

const MESSAGE: &str = "the wire changed in place: a sample written at the base, the commit this landing stands on (main, or the squash tested ahead of it), reads otherwise here; append instead (a field with a default, a variant at its enum's end, a new method kind)";

fn written(name: &str, bytes: &[u8]) {
    if let Some(out) = std::env::var_os("WIRE_GOLDEN_OUT") {
        let out = PathBuf::from(out);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join(name), bytes).unwrap();
    }
}

fn base_wrote(name: &str) -> Option<Vec<u8>> {
    let path = PathBuf::from(std::env::var_os("WIRE_GOLDEN_BASE")?).join(name);
    let read = std::fs::read(&path);
    if read.is_err() {
        println!(
            "{}: the base wrote no {name}, nothing to compare",
            path.display()
        );
    }
    read.ok()
}

fn holds(base: &serde_json::Value, here: &serde_json::Value) -> bool {
    match (base, here) {
        (serde_json::Value::Object(base), serde_json::Value::Object(here)) => base
            .iter()
            .all(|(key, was)| here.get(key).is_some_and(|now| holds(was, now))),
        (serde_json::Value::Array(base), serde_json::Value::Array(here)) => {
            base.len() == here.len() && base.iter().zip(here).all(|(was, now)| holds(was, now))
        }
        _ => base == here,
    }
}

fn without_what_went(wrote: &mut serde_json::Value) {
    match wrote {
        serde_json::Value::Object(fields) => {
            if fields.contains_key("hoverable") {
                fields.remove("delay_ms");
            }
            if let Some(serde_json::Value::Array(named)) = fields.get_mut("capabilities") {
                named.retain(|name| name != "Socket");
            }
            for (was, now) in [
                ("answers", "retired_answers"),
                ("letter_spacing", "retired_letter_spacing"),
                ("on_open", "retired_on_open"),
                ("scroll_overlay", "retired_scroll_overlay"),
                ("WebOpen", "RetiredWebOpen"),
            ] {
                if let Some(kept) = fields.remove(was) {
                    fields.insert(now.into(), kept);
                }
            }
            for commands in ["commands", "WebCommand"] {
                let commands = fields
                    .get_mut(commands)
                    .and_then(|named| named.as_array_mut());
                for command in commands.into_iter().flatten() {
                    match command.as_str() {
                        Some("StopFinding") => *command = "RetiredStopFinding".into(),
                        Some("Print") => *command = "RetiredPrint".into(),
                        _ => {}
                    }
                }
            }
            let motion = fields.get("motion");
            if motion.is_some_and(|motion| motion.get("layout").is_some()) {
                fields.remove("motion");
            }
            fields.values_mut().for_each(without_what_went);
        }
        serde_json::Value::Array(items) => {
            items.iter_mut().for_each(without_what_went);
        }
        _ => {}
    }
}

fn as_written(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::from_str(&serde_json::to_string(value).unwrap()).unwrap()
}

fn units_gone(base: &serde_json::Value, here: &serde_json::Value) -> Vec<String> {
    let mut gone = Vec::new();
    for (of, units) in base.as_object().into_iter().flatten() {
        let now = here.get(of).and_then(serde_json::Value::as_array);
        for unit in units.as_array().into_iter().flatten() {
            let kept = now.is_some_and(|now| now.contains(unit));
            if !kept {
                gone.push(format!("{of}::{unit}"));
            }
        }
    }
    gone
}

#[test]
fn a_frame_the_base_wrote_holds_when_read_here_and_fails_when_moved() {
    let base = serde_json::json!({ "root": { "a": 1, "b": [1, 2] } });
    assert!(holds(
        &base,
        &serde_json::json!({ "root": { "a": 1, "b": [1, 2], "c": 3 } })
    ));
    assert!(!holds(
        &base,
        &serde_json::json!({ "root": { "a": 2, "b": [1, 2] } })
    ));
    assert!(!holds(
        &base,
        &serde_json::json!({ "root": { "b": [1, 2] } })
    ));
    assert!(!holds(
        &base,
        &serde_json::json!({ "root": { "a": 1, "b": [1] } })
    ));
    let units = serde_json::json!({ "Cursor": ["Arrow", "Hand"] });
    assert!(
        units_gone(
            &units,
            &serde_json::json!({ "Cursor": ["Arrow", "Hand", "Grab"] })
        )
        .is_empty()
    );
    assert_eq!(
        units_gone(&units, &serde_json::json!({ "Cursor": ["Arrow"] })),
        ["Cursor::\"Hand\""]
    );
}

#[test]
fn a_float_the_base_wrote_reads_back_as_its_text_does() {
    let text = serde_json::to_vec(&[0.1f32]).unwrap();
    let wrote: serde_json::Value = serde_json::from_slice(&text).unwrap();
    assert!(holds(&wrote, &as_written(&[0.1f32])));
    assert!(!holds(&wrote, &serde_json::to_value([0.1f32]).unwrap()));
}

/// Bumped by hand with the enum: `node_variant` and `event_variant` fail to compile until
/// the fixture names the new one, and this count keeps the fixture honest.
const NODE_VARIANTS: usize = 27;
const EVENT_VARIANTS: usize = 50;

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn id(name: &str) -> ElementIdWire {
    ElementIdWire::Name(name.into())
}

fn style() -> StyleId {
    StyleId(0)
}

fn text(content: &str) -> Node {
    Node::Text(TextNode {
        id: Some(id(content)),
        style: style(),
        content: content.into(),
        transform: None,
    })
}

fn boxed(content: &str) -> Box<Node> {
    Box::new(text(content))
}

fn key_state() -> keyboard::KeyState {
    keyboard::KeyState {
        key: keyboard::Key::Named(keyboard::Named::Enter),
        modified_key: keyboard::Key::Character("\n".into()),
        physical_key: keyboard::Physical::Unidentified(keyboard::NativeCode::MacOS(36)),
        location: keyboard::Location::Standard,
        modifiers: gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
    }
}

fn key_state_on(physical: keyboard::NativeCode) -> keyboard::KeyState {
    keyboard::KeyState {
        physical_key: keyboard::Physical::Unidentified(physical),
        ..key_state()
    }
}

fn at(x: f32, y: f32) -> gpui::Point<Pixels> {
    point(px(x), px(y))
}

#[path = "golden/coverage.rs"]
mod coverage;
#[path = "golden/events.rs"]
mod events_fixture;
#[path = "golden/grown.rs"]
mod grown;
#[path = "golden/nodes.rs"]
mod nodes;
#[path = "golden/schema.rs"]
mod schema;
#[path = "golden/shallow.rs"]
mod shallow;
#[path = "golden/units.rs"]
mod units_fixture;
#[path = "golden/widget.rs"]
mod widget_fixture;
use events_fixture::{event_variant, every_event, every_frame};
use nodes::{every_node, every_style, node_variant};
use units_fixture::{Units, every_unit};
use widget_fixture::every_widget_command;

type Sample = (Frame, Vec<Event>, Vec<WidgetCommand>);

#[test]
fn frame_and_events_the_base_wrote_read_the_same_here() {
    let frame = every_frame();
    let events = every_event();
    let widget_commands = every_widget_command();
    let units = every_unit(&schema::wire());
    let root = frame.root.as_ref().unwrap();
    let Node::Container(ContainerNode { children, .. }) = root else {
        unreachable!()
    };
    let nodes: BTreeSet<_> = children.iter().chain([root]).map(node_variant).collect();
    assert_eq!(nodes.len(), NODE_VARIANTS, "every Node variant: {nodes:?}");
    let kinds: BTreeSet<_> = events.iter().map(event_variant).collect();
    assert_eq!(
        kinds.len(),
        EVENT_VARIANTS,
        "every Event variant: {kinds:?}"
    );

    for (entry, style) in frame.styles.iter().zip(every_style()) {
        assert_eq!(entry.read(), Ok(style));
    }

    let value: Sample = (frame, events, widget_commands);
    let bytes = view_wire::encode(&value);
    let units_named = serde_json::to_value(&units).unwrap();
    written("frame.bin", &bytes);
    written(
        "frame.json",
        serde_json::to_string(&value).unwrap().as_bytes(),
    );
    written("units.json", units_named.to_string().as_bytes());
    assert_eq!(view_wire::decode::<Sample>(&bytes).unwrap(), value);
    assert_eq!(
        view_wire::decode::<Units>(&view_wire::encode(&units)).unwrap(),
        units
    );

    if let Some(base) = base_wrote("frame.bin") {
        let read = view_wire::decode::<Sample>(&base)
            .unwrap_or_else(|error| panic!("{MESSAGE} (the base's frame.bin: {error})"));
        let mut wrote: serde_json::Value =
            serde_json::from_slice(&base_wrote("frame.json").expect("the base's frame.json"))
                .unwrap();
        without_what_went(&mut wrote);
        let reads = as_written(&read);
        assert!(
            holds(&wrote, &reads),
            "{MESSAGE} (the base's frame.bin reads as another frame here)"
        );
    }
    if let Some(base) = base_wrote("units.json") {
        let mut wrote: serde_json::Value = serde_json::from_slice(&base).unwrap();
        without_what_went(&mut wrote);
        assert_eq!(
            units_gone(&wrote, &units_named),
            Vec::<String>::new(),
            "{MESSAGE}"
        );
    }
}

struct Golden;
impl Tell for Golden {
    const NAME: &'static str = "golden";
    const ROUTE: &'static str = "/v1/tells/golden";
    type Ask = (u64, String);
    type Answer = Vec<u32>;
}
impl Program for Golden {
    const NAME: &'static str = "golden";
    type Op = String;
    type Query = (u64, String);
    type Reply = Vec<u32>;

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}

type Exchange = (String, Vec<u8>, Vec<u8>);

struct Sampled {
    exchange: Exchange,
    reads: fn(&[u8], &[u8]) -> Result<serde_json::Value, String>,
}

fn told<D: Method>(request: &D::Request, reply: &D::Reply) -> serde_json::Value
where
    D::Request: serde::Serialize,
    D::Reply: serde::Serialize,
{
    as_written(&serde_json::json!({ "request": request, "reply": reply }))
}

fn voice_open() -> methods::VoiceOpen {
    methods::VoiceOpen {
        call: 1,
        input: None,
        output: None,
        channel: "oai-events".into(),
    }
}

fn exchange<D: Method>(request: D::Request, reply: D::Reply) -> Sampled
where
    D::Request: serde::Serialize,
    D::Reply: serde::Serialize,
{
    let reads = |request: &[u8], reply: &[u8]| {
        let (request, reply) = (D::decode_request(request)?, D::decode_reply(reply)?);
        Ok(told::<D>(&request, &reply))
    };
    let (asked, answered) = (D::encode_request(&request), D::encode_reply(&reply));
    assert_eq!(
        reads(&asked, &answered),
        Ok(told::<D>(&request, &reply)),
        "{}",
        D::KIND
    );
    Sampled {
        exchange: (D::KIND.into(), asked, answered),
        reads,
    }
}

fn every_method() -> Vec<Sampled> {
    use methods::former::{storage, traffic};
    use methods::*;
    vec![
        exchange::<Query<Golden>>((7, "q".into()), vec![1, 2, 3]),
        exchange::<Tells<Golden>>((7, "q".into()), vec![1, 2, 3]),
        exchange::<Submit<Golden>>(
            "op".into(),
            Submitted::Applied {
                frame: [7; 32],
                until: 1_300,
                output: b"receipt".to_vec(),
            },
        ),
        exchange::<ChainStatus>(
            (),
            NodeStatus {
                chain_id: "local#1".into(),
                time: 1,
                block_time_ms: 500,
                epoch_length: 100,
                height: 9,
                tip: [1; 32],
                root: [2; 32],
                epoch: 0,
                identity: vec![3; 32],
                contract: 1,
            },
        ),
        exchange::<former::ChainNetwork>(
            (),
            former::node::NetworkStatus {
                height: 9,
                members: vec![
                    former::node::Peer {
                        key: vec![3; 32],
                        signed: Some(9),
                    },
                    former::node::Peer {
                        key: vec![4; 32],
                        signed: None,
                    },
                ],
            },
        ),
        exchange::<InviteCreate>(
            CreateInvite { ttl_days: 7 },
            Invite {
                invite: "duck://invite/x".into(),
                notes: vec![Error {
                    code: "not_yet".into(),
                    message: "the invite is not indexed yet".into(),
                }],
            },
        ),
        exchange::<methods::InviteDevice>(
            (),
            methods::DeviceInvite {
                key: vec![5; 32],
                text: "ducktape-access:x".into(),
            },
        ),
        exchange::<methods::Changes<Golden>>(
            (),
            Some(methods::Change {
                height: 9,
                keys: vec![b"a/1".to_vec(), b"b".to_vec()],
            }),
        ),
        exchange::<methods::Changes<Golden>>((), None),
        exchange::<ChainBlocks>(
            BlockPage {
                before: Some(10),
                limit: 2,
                most: 1,
            },
            BlockList {
                blocks: vec![Block {
                    height: 9,
                    id: [4; 32],
                    parent: [5; 32],
                    time: 1,
                    epoch: 0,
                    proposer: Some(vec![6; 32]),
                    txs: vec![Tx {
                        hash: [7; 32],
                        signer: vec![8; 32],
                        anchor: Tip {
                            height: 8,
                            id: [3; 32],
                        },
                        target: "chat".into(),
                        size: 1,
                        payload: Some(vec![9]),
                        receipt: Some(Receipt {
                            program: "chat".into(),
                            outcome: Outcome::Rejected(Error {
                                code: "unauthorized".into(),
                                message: "not a member".into(),
                            }),
                            events: vec![vec![1]],
                            nested: vec![Receipt {
                                program: "identity".into(),
                                outcome: Outcome::Applied { output: vec![2] },
                                events: Vec::new(),
                                nested: Vec::new(),
                            }],
                        }),
                    }],
                }],
                listed_from: Some(3),
            },
        ),
        exchange::<ChainBlock>(
            BlockAsk {
                by: BlockRef::Id([4; 32]),
                most: 0,
            },
            None,
        ),
        exchange::<ChainBlock>(
            BlockAsk {
                by: BlockRef::Height(9),
                most: u32::MAX,
            },
            Some(Block {
                height: 9,
                id: [4; 32],
                parent: [5; 32],
                time: 1,
                epoch: 0,
                proposer: None,
                txs: vec![Tx {
                    hash: [7; 32],
                    signer: vec![8; 32],
                    anchor: Tip {
                        height: 7,
                        id: [2; 32],
                    },
                    target: "chat".into(),
                    size: 5000,
                    payload: None,
                    receipt: None,
                }],
            }),
        ),
        exchange::<ChainTx>(
            TxAsk {
                tx: TxRef::At {
                    height: 9,
                    position: 0,
                },
                most: u32::MAX,
            },
            Some(Located {
                height: 9,
                position: 0,
                time: 1,
                tx: Tx {
                    hash: [7; 32],
                    signer: vec![8; 32],
                    anchor: Tip {
                        height: 7,
                        id: [2; 32],
                    },
                    target: "chat".into(),
                    size: 2,
                    payload: Some(vec![9, 9]),
                    receipt: None,
                },
            }),
        ),
        exchange::<ChainTx>(
            TxAsk {
                tx: TxRef::Hash([7; 32]),
                most: 0,
            },
            None,
        ),
        exchange::<BlobGet>("sha256:00".into(), Some(b"blob".to_vec())),
        exchange::<methods::BlobSection>(
            methods::SectionAsk {
                id: "sha256:02".into(),
                name: "ducktape.schema".into(),
            },
            Some(methods::Sectioned {
                section: Some(vec![5, 6]),
            }),
        ),
        exchange::<methods::BlobSection>(
            methods::SectionAsk {
                id: "sha256:03".into(),
                name: "ducktape.schema".into(),
            },
            Some(methods::Sectioned { section: None }),
        ),
        exchange::<methods::BlobSection>(
            methods::SectionAsk {
                id: "sha256:04".into(),
                name: "ducktape.schema".into(),
            },
            None,
        ),
        exchange::<BlobManifest>(
            "sha256:01".into(),
            Some(Manifested {
                size: 512,
                view: Some(CarriedView {
                    size: 256,
                    manifest: None,
                }),
            }),
        ),
        exchange::<BlobManifest>(
            "sha256:02".into(),
            Some(Manifested {
                size: 128,
                view: None,
            }),
        ),
        exchange::<BlobManifest>("sha1:03".into(), None),
        exchange::<LinkRead>(
            LinkAsk {
                link: "duck://local-0a1b2c3d/egress/photos/a.png".into(),
                offset: 0,
                limit: 4,
            },
            LinkContent {
                status: 206,
                content_type: Some("image/png".into()),
                total: Some(1024),
                body: vec![0x89, 0x50, 0x4e, 0x47],
                next: Some(4),
            },
        ),
        exchange::<HostSession>(
            (),
            Session {
                connected: true,
                chain_id: "local#1".into(),
                signer: "ab01".into(),
                account: Some(3),
                endpoint: "http://127.0.0.1:1".into(),
                runs_as: vec![("acme/notes".into(), "notes".into())],
                lead: Some(methods::Lead::Link("duck://local-00000001".into())),
            },
        ),
        exchange::<HostVisible>((), true),
        exchange::<HostFloat>(
            Float {
                width: 320,
                height: 200,
                min_width: 240,
                min_height: 150,
                on_top: true,
            },
            Placement {
                floating: true,
                on_top: true,
            },
        ),
        exchange::<HostFloat>(
            Float {
                width: 320,
                height: 200,
                min_width: 240,
                min_height: 150,
                on_top: false,
            },
            Placement {
                floating: true,
                on_top: false,
            },
        ),
        exchange::<HostUnfloat>((), ()),
        exchange::<CodeOpen>(
            CodeSource {
                text: "fn main() {}\n".into(),
                language: "main.rs".into(),
            },
            7,
        ),
        exchange::<CodeClose>(7, ()),
        exchange::<HostPlacement>(
            (),
            Placement {
                floating: false,
                on_top: false,
            },
        ),
        exchange::<HostBadge>(3, ()),
        exchange::<HostNetworkMark>(Some([7; 32]), ()),
        exchange::<HostNetworkMark>(None, ()),
        exchange::<HostNetworkAway>((), None),
        exchange::<HostNetworkAway>(
            (),
            Some(NetworkAway {
                title: "home-net's computer doesn't answer".into(),
                note: "It is asleep, off or not on the internet.".into(),
            }),
        ),
        exchange::<HostWordsWanted>(
            (),
            WordsWanted {
                languages: vec!["ja".into()],
                of: vec!["ducktape-app".into()],
                language: "this_language".into(),
                own: vec!["en".into(), "ko".into()],
            },
        ),
        exchange::<HostNetworkWords>(NetworkWords::default(), ()),
        exchange::<HostNetworkWords>(
            NetworkWords {
                languages: vec![("de".into(), None), ("ja".into(), Some("日本語".into()))],
                said: Some(NetworkSaid {
                    language: "ja".into(),
                    numbers: NumbersWritten {
                        plurals: String::new(),
                        between: ",".into(),
                        zero: "0".into(),
                        last: 3,
                        others: 3,
                        least: 1,
                    },
                    lines: vec![NetworkLine {
                        of: "ducktape-app".into(),
                        name: "save".into(),
                        english: "Save".into(),
                        line: "保存".into(),
                    }],
                }),
            },
            (),
        ),
        exchange::<HostTitle>("general".into(), ()),
        exchange::<HostShow>(Place::Account, ()),
        exchange::<HostShow>(Place::CameraSettings, ()),
        exchange::<HostShow>(Place::MicrophoneSettings, ()),
        exchange::<HostShow>(Place::AddDevice, ()),
        exchange::<HostShow>(Place::Page("appearance".into()), ()),
        exchange::<methods::WatchHostPages>(
            (),
            methods::HostPages {
                pages: vec![methods::HostPage {
                    key: "appearance".into(),
                    name: "Appearance".into(),
                    beside: "Theme, dark mode".into(),
                }],
            },
        ),
        exchange::<CameraDevices>(
            (),
            vec![
                CameraDevice {
                    id: "0".into(),
                    name: "FaceTime HD Camera".into(),
                    default: true,
                    facing: Facing::Front,
                },
                CameraDevice {
                    id: "1".into(),
                    name: "Back Camera".into(),
                    default: false,
                    facing: Facing::Back,
                },
                CameraDevice {
                    id: "2".into(),
                    name: "USB Camera".into(),
                    default: false,
                    facing: Facing::External,
                },
            ],
        ),
        exchange::<MicrophoneDevices>(
            (),
            AudioDevices {
                inputs: vec![
                    AudioDevice {
                        id: "Built-in Microphone".into(),
                        name: "Built-in Microphone".into(),
                        default: true,
                        kind: AudioKind::Other,
                    },
                    AudioDevice {
                        id: "AirPods".into(),
                        name: "AirPods".into(),
                        default: false,
                        kind: AudioKind::Headphones,
                    },
                ],
                outputs: vec![
                    AudioDevice {
                        id: "Speaker".into(),
                        name: "Speaker".into(),
                        default: true,
                        kind: AudioKind::Speaker,
                    },
                    AudioDevice {
                        id: "Earpiece".into(),
                        name: "iPhone".into(),
                        default: false,
                        kind: AudioKind::Earpiece,
                    },
                    AudioDevice {
                        id: "Headphones".into(),
                        name: "Headphones".into(),
                        default: false,
                        kind: AudioKind::Headphones,
                    },
                ],
            },
        ),
        exchange::<MicrophoneChime>(Some("Headphones".into()), ()),
        exchange::<MicrophoneChime>(None, ()),
        exchange::<FilePick>(
            Pick { multiple: true },
            vec![
                Picked {
                    name: "tape.png".into(),
                    size: 3,
                    file: 1,
                },
                Picked {
                    name: "film.mov".into(),
                    size: 1 << 30,
                    file: 2,
                },
            ],
        ),
        exchange::<FilePick>(Pick { multiple: false }, Vec::new()),
        exchange::<OpPut>(
            PutBlobs {
                blobs: vec![
                    NewBlob {
                        kind: "chunk".into(),
                        body: BlobBody::Picked {
                            file: 1,
                            offset: 0,
                            len: 1 << 20,
                        },
                    },
                    NewBlob {
                        kind: "chunk".into(),
                        body: BlobBody::Bytes(b"tape".to_vec()),
                    },
                ],
            },
            Putting::Held(vec![[0x11; 32], [0x22; 32]]),
        ),
        exchange::<OpPut>(
            PutBlobs {
                blobs: vec![NewBlob {
                    kind: "chunk".into(),
                    body: BlobBody::Bytes(b"tape".to_vec()),
                }],
            },
            Putting::Sent(12),
        ),
        exchange::<OpPut>(
            PutBlobs {
                blobs: vec![NewBlob {
                    kind: "chunk".into(),
                    body: BlobBody::Sealed {
                        file: 1,
                        index: 0,
                        key: [0x33; 32],
                    },
                }],
            },
            Putting::Held(vec![[0x44; 32]]),
        ),
        exchange::<methods::BlobUnseal>(
            methods::Unseal {
                key: [0x33; 32],
                blobs: vec![[0x44; 32]],
            },
            (),
        ),
        exchange::<OpPut>(
            PutBlobs {
                blobs: vec![NewBlob {
                    kind: "program".into(),
                    body: BlobBody::Offered {
                        blob: format!("sha256:{}", "07".repeat(32)),
                        len: 9,
                    },
                }],
            },
            Putting::Held(vec![[7; 32]]),
        ),
        exchange::<FileRelease>(vec![1, 2], ()),
        exchange::<methods::FileRead>(
            methods::ReadFile {
                file: 1,
                offset: 1,
                len: 2,
            },
            b"ap".to_vec(),
        ),
        exchange::<methods::CallLane>(
            methods::LaneCall {
                node: vec![7; 32],
                lane: "files/search".into(),
                meta: Vec::new(),
                body: vec![1, 2, 3],
            },
            vec![4, 5],
        ),
        exchange::<methods::FollowLane>(
            methods::LaneFollow {
                lane: "model/live-model-feed".into(),
                node: vec![7; 32],
                ask: vec![1, 2, 3],
            },
            methods::LaneHeard::Opened,
        ),
        exchange::<methods::FollowLane>(
            methods::LaneFollow {
                lane: "model/live-model-feed".into(),
                node: vec![7; 32],
                ask: vec![1, 2, 3],
            },
            methods::LaneHeard::Bytes(vec![4, 5]),
        ),
        exchange::<methods::FollowLane>(
            methods::LaneFollow {
                lane: "model/live-model-feed".into(),
                node: vec![7; 32],
                ask: vec![1, 2, 3],
            },
            methods::LaneHeard::Finished,
        ),
        exchange::<methods::VoiceConnect>(
            methods::VoiceOpen {
                call: 1,
                input: None,
                output: Some("speaker-2".into()),
                channel: "oai-events".into(),
            },
            methods::VoiceItem::Offer { sdp: "v=0".into() },
        ),
        exchange::<methods::VoiceConnect>(
            methods::VoiceOpen {
                call: 1,
                input: None,
                output: None,
                channel: "oai-events".into(),
            },
            methods::VoiceItem::Event("{\"type\":\"session.started\"}".into()),
        ),
        exchange::<methods::VoiceConnect>(voice_open(), methods::VoiceItem::Connected),
        exchange::<methods::VoiceConnect>(
            voice_open(),
            methods::VoiceItem::Microphone {
                problem: "denied".into(),
            },
        ),
        exchange::<methods::VoiceConnect>(
            voice_open(),
            methods::VoiceItem::Closed {
                reason: "remote_hangup".into(),
            },
        ),
        exchange::<methods::VoiceConnect>(voice_open(), methods::VoiceItem::Reconnecting),
        exchange::<methods::VoiceConnect>(
            voice_open(),
            methods::VoiceItem::Speaker {
                problem: "No speaker found.".into(),
            },
        ),
        exchange::<methods::VoiceSendEvent>(
            methods::VoiceSend {
                call: 1,
                event: "{}".into(),
            },
            (),
        ),
        exchange::<methods::VoiceMuting>(
            methods::VoiceMute {
                call: 1,
                muted: true,
            },
            (),
        ),
        exchange::<methods::VoiceSealOffer>(
            methods::VoiceSeal {
                call: 1,
                node: vec![7; 32],
                program: "ducktape-industries/speech".into(),
            },
            methods::VoiceSealed {
                offer: b"age-encryption.org/v1\n".to_vec(),
                to: vec![9; 32],
            },
        ),
        exchange::<methods::VoiceAcceptAnswer>(
            methods::VoiceAccept {
                call: 1,
                sealed: b"age-encryption.org/v1\n".to_vec(),
            },
            (),
        ),
        exchange::<methods::VoiceFarewellEvent>(
            methods::VoiceFarewell {
                call: 1,
                event: r#"{"type":"session.close"}"#.into(),
            },
            (),
        ),
        exchange::<methods::VoiceOutputRoute>(
            methods::VoiceOutput {
                call: 1,
                output: Some("earpiece".into()),
            },
            (),
        ),
        exchange::<methods::VoiceLendRoom>(
            methods::VoiceLend {
                room: "call-1".into(),
                track: "voice/18".into(),
                to: "ducktape-industries/speech".into(),
                hears: vec!["mic/".into()],
                tracks: vec!["words/18".into()],
            },
            methods::VoiceLent::Claimed,
        ),
        exchange::<methods::VoiceLendRoom>(
            methods::VoiceLend {
                room: "call-1".into(),
                track: "voice/18".into(),
                to: "ducktape-industries/speech".into(),
                hears: vec!["mic/".into()],
                tracks: Vec::new(),
            },
            methods::VoiceLent::Ended {
                reason: "the call ended".into(),
            },
        ),
        exchange::<methods::VoiceJoinRoom>(
            methods::VoiceJoin {
                call: 1,
                channel: "oai-events".into(),
                program: "huddle".into(),
                room: "call-1".into(),
            },
            methods::VoiceItem::Room {
                here: vec![15, 18],
                speaking: vec![18],
                at_ms: 1240,
            },
        ),
        exchange::<methods::OpAllow>("chat".into(), ()),
        exchange::<methods::OpBulk>(
            vec![
                methods::BulkStep {
                    target: "identity".into(),
                    body: vec![1, 2],
                    fills: Vec::new(),
                },
                methods::BulkStep {
                    target: "identity".into(),
                    body: vec![3; 9],
                    fills: vec![methods::BulkFill {
                        step: 0,
                        len: 8,
                        at: 1,
                    }],
                },
            ],
            methods::Bulked::Applied {
                frame: [4; 32],
                until: 9,
                outputs: vec![vec![5; 8], Vec::new()],
            },
        ),
        exchange::<methods::OpBulk>(
            Vec::new(),
            methods::Bulked::Refused {
                frame: [4; 32],
                until: 9,
                step: 1,
                refusal: Error::new("invalid_input", "step 1: no"),
            },
        ),
        exchange::<methods::OpBulk>(
            Vec::new(),
            methods::Bulked::InDoubt {
                frame: [4; 32],
                until: 9,
            },
        ),
        exchange::<methods::HostRandom>(4, vec![9, 8, 7, 6]),
        exchange::<methods::StoreSecretGet>("dc/2".into(), Some(vec![1, 2, 3])),
        exchange::<methods::StoreSecretSet>(("dc/2".into(), Some(vec![1, 2, 3])), ()),
        exchange::<methods::HostDebug>((), true),
        exchange::<methods::PerfViews>(methods::PerfAsk::default(), methods::PerfPage::default()),
        exchange::<methods::PerfViews>(
            methods::PerfAsk {
                after: Some(methods::Seat {
                    program: "chat".into(),
                    instance: 1,
                }),
                limit: 2,
            },
            methods::PerfPage {
                recording: true,
                app_memory: Some(512 << 20),
                views: vec![
                    methods::ViewCost {
                        seat: methods::Seat {
                            program: "monitor".into(),
                            instance: 2,
                        },
                        memory: Some(8 << 20),
                        fuel: methods::Samples {
                            n: 3,
                            sum: 9000,
                            max: 4000,
                        },
                        tick_micros: methods::Samples {
                            n: 3,
                            sum: 600,
                            max: 300,
                        },
                        host_calls: vec![methods::HostCalls {
                            kind: "chain.status".into(),
                            micros: methods::Samples {
                                n: 2,
                                sum: 80_000,
                                max: 50_000,
                            },
                        }],
                        ..Default::default()
                    },
                    methods::ViewCost {
                        seat: methods::Seat {
                            program: "town".into(),
                            instance: 3,
                        },
                        ..Default::default()
                    },
                ],
                next: Some(methods::Seat {
                    program: "monitor".into(),
                    instance: 2,
                }),
            },
        ),
        exchange::<methods::PerfRecord>((), true),
        exchange::<methods::KeySign>(
            methods::Signing {
                purpose: "seal-device/v1".into(),
                message: vec![1, 2, 3],
            },
            vec![7; 64],
        ),
        exchange::<methods::FilePreview>(
            methods::PreviewFiles::new(
                vec![SaveFile {
                    name: "second.png".into(),
                    blobs: vec![[0x11; 32]],
                }],
                0,
            ),
            true,
        ),
        exchange::<methods::FileShrink>(
            methods::ShrinkPicture {
                blobs: vec![[0x11; 32], [0x22; 32]],
                columns: 1,
                rows: 2,
            },
            vec![[205, 230, 238, 255], [123, 179, 208, 255]],
        ),
        exchange::<former::SoundPlay>(
            SaveFile {
                name: "quack.wav".into(),
                blobs: vec![[0x11; 32]],
            },
            (),
        ),
        exchange::<methods::ClipboardImage>(
            SaveFile {
                name: "tape.png".into(),
                blobs: vec![[0x11; 32]],
            },
            (),
        ),
        exchange::<FileSave>(
            SaveFile {
                name: "tape.png".into(),
                blobs: vec![[0x11; 32]],
            },
            true,
        ),
        exchange::<FileSave>(
            SaveFile {
                name: "tape.png".into(),
                blobs: Vec::new(),
            },
            false,
        ),
        exchange::<methods::FileSaveBytes>(
            methods::SaveBytes {
                name: "invoice.pdf".into(),
                bytes: vec![0x25, 0x50, 0x44, 0x46],
            },
            true,
        ),
        exchange::<ClipboardFiles>(
            (),
            Pasted {
                files: vec![Picked {
                    name: "image.png".into(),
                    size: 3,
                    file: 3,
                }],
                text: String::new(),
            },
        ),
        exchange::<HostMethods>(
            (),
            Hosted {
                level: 1,
                kinds: vec!["link.open".into(), "host.methods".into()],
            },
        ),
        exchange::<former::LinkOpen>("duck://chat/room".into(), ()),
        exchange::<LinkVisit>(Visit::to("duck://chat/room", LinkPlace::Here), ()),
        exchange::<LinkVisit>(Visit::to("duck://chat/room", LinkPlace::Beside), ()),
        exchange::<LinkVisit>(Visit::to("duck://chat/room", LinkPlace::Window), ()),
        exchange::<LinkVisit>(
            Visit {
                origin: Some(3),
                ..Visit::to("duck://chat/room", LinkPlace::Here)
            },
            (),
        ),
        exchange::<LinkCatch>(
            CatchAsk {
                url: "https://accounts.example.com/authorize?state=s1".into(),
                back: "http://127.0.0.1:1457/callback".into(),
            },
            "http://127.0.0.1:1457/callback?code=c1&state=s1".into(),
        ),
        exchange::<LinkPage>(
            "https://example.com/post".into(),
            Some(LinkedPage {
                title: "How the post came about".into(),
                description: Some("What the post is about.".into()),
                picture: Some(PagePicture {
                    jpeg: vec![255, 216, 255, 217],
                    width: 720,
                    height: 378,
                }),
            }),
        ),
        exchange::<LinkPage>(
            "https://example.com/plain".into(),
            Some(LinkedPage {
                title: "Plain".into(),
                description: None,
                picture: None,
            }),
        ),
        exchange::<LinkPage>("https://example.com/silent".into(), None),
        exchange::<OpFarewell>(
            Some(Call {
                target: "chat".into(),
                body: vec![5],
            }),
            (),
        ),
        exchange::<OpFarewell>(None, ()),
        exchange::<OpOut>(7, true),
        exchange::<methods::RaiseHostCard>(
            methods::CardAsk {
                path: vec!["1961".into()],
                query: 33,
                reply: 25,
            },
            (),
        ),
        exchange::<methods::LowerHostCard>(vec!["1961".into()], ()),
        exchange::<methods::WatchHostCards>((), vec![vec!["call".into(), "c1".into()]]),
        exchange::<HostHaptic>(Haptic::Tap, ()),
        exchange::<HostHaptic>(Haptic::Touch, ()),
        exchange::<HostHaptic>(Haptic::Tick, ()),
        exchange::<HostHaptic>(Haptic::Catch, ()),
        exchange::<HostHaptic>(Haptic::Done, ()),
        exchange::<HostHaptic>(Haptic::Failed, ()),
        exchange::<HostHaptic>(Haptic::Murmur, ()),
        exchange::<HostFelt>(Haptic::Murmur, true),
        exchange::<former::FrameGiven>(
            (),
            former::Framed {
                given: vec![1, 2],
                hears: true,
                flows: true,
            },
        ),
        exchange::<methods::FramingGiven>(
            (),
            methods::Framing {
                given: vec![1, 2],
                hears: true,
                layout: methods::FrameLayout::Fill,
            },
        ),
        exchange::<methods::FramingGiven>(
            (),
            methods::Framing {
                given: vec![3],
                hears: false,
                layout: methods::FrameLayout::Flow,
            },
        ),
        exchange::<methods::FramingGiven>(
            (),
            methods::Framing {
                given: Vec::new(),
                hears: true,
                layout: methods::FrameLayout::Fit,
            },
        ),
        exchange::<methods::FrameAsk>(
            methods::FrameAsking {
                kind: "thread.open".into(),
                body: vec![3],
            },
            vec![4],
        ),
        exchange::<methods::FrameTell>(
            methods::FrameAsking {
                kind: "thread.shown".into(),
                body: vec![7],
            },
            (),
        ),
        exchange::<methods::FrameAnswer>(
            methods::FrameAnswering {
                ask: 5,
                body: vec![6],
            },
            (),
        ),
        exchange::<former::LinkWindow>("duck://chat/room".into(), ()),
        exchange::<former::LinkPane>("duck://chat/room".into(), ()),
        exchange::<LinkPress>("duck://chat/room".into(), methods::Pressed::Opened),
        exchange::<LinkPress>(
            "duck://chat/room".into(),
            methods::Pressed::Preview {
                at: Some((12.0, 34.0)),
            },
        ),
        exchange::<LinkPress>(
            "duck://chat/room".into(),
            methods::Pressed::Preview { at: None },
        ),
        exchange::<HostRoute>((), "tx/00ff".into()),
        exchange::<former::HostId>("msg".into(), "msg-1".into()),
        exchange::<ClockTicks>(1000, ()),
        exchange::<HostLog>("hello".into(), ()),
        exchange::<HostWidget>(
            WidgetCommand::Focus {
                target: vec![id("input")],
            },
            (),
        ),
        exchange::<ClipboardRead>(
            (),
            Clipboard {
                text: "copied".into(),
            },
        ),
        exchange::<ClipboardWrite>("copied".into(), ()),
        exchange::<NotifyPost>(notification(), Delivery::Banner),
        exchange::<NotifyPost>(notification(), Delivery::Logged),
        exchange::<NotifyPost>(notification(), Delivery::Blocked),
        exchange::<NotifyPost>(
            Notification {
                title: "alice is calling".into(),
                body: "Huddle with 3 people".into(),
                tag: "call/c-1".into(),
                link: "duck://local/huddle/call/c-1".into(),
                kind: NoticeKind::Call,
                until: 1_700_000_045,
                end_link: "duck://local/huddle/call/c-1/leave".into(),
                ..Notification::default()
            },
            Delivery::Banner,
        ),
        exchange::<NotifyPost>(
            Notification {
                title: "tech asks you in #j-212".into(),
                body: "Which cache size?".into(),
                tag: "ask/j-212/12".into(),
                link: "duck://local/chat/j-212/12".into(),
                attention: true,
                retired_answers: vec![
                    NoticeAnswer {
                        key: "pick:0".into(),
                        label: "128 MB".into(),
                        typed: false,
                    },
                    NoticeAnswer {
                        key: "words".into(),
                        label: "Answer…".into(),
                        typed: true,
                    },
                ],
                ..Notification::default()
            },
            Delivery::Banner,
        ),
        exchange::<StoreGet>("reads/alice".into(), Some(vec![1, 2])),
        exchange::<StoreSet>(("reads/alice".into(), None), ()),
        exchange::<StoreSet>(("reads/alice".into(), Some(vec![1, 2])), ()),
        exchange::<NotifySeen>("#design".into(), ()),
        exchange::<StoreChanges>((), "reads/alice".into()),
        exchange::<StoreList>("rooms/".into(), vec!["rooms/collapsed".into()]),
        exchange::<methods::StoreTurn>("mls/state".into(), ()),
        exchange::<methods::WatchReadParts>(
            vec![methods::ReadPart {
                conversation: "chat/room/engineering".into(),
                thread: Some(9),
            }],
            vec![methods::PartRead {
                read_to: Some(14),
                display_after: Some(8),
                unread_notices: 1,
                unseen_notices: 2,
            }],
        ),
        exchange::<methods::StartReadDisplay>(
            vec![methods::ReadStart {
                conversation: "chat/room/engineering".into(),
                display_after: 8,
            }],
            (),
        ),
        exchange::<methods::SlotOldestUnread>(
            methods::SlotItem {
                program: "chat".into(),
                item: "engineering".into(),
            },
            Some("duck://net/chat/engineering/15".into()),
        ),
        exchange::<methods::WatchReadPlaces>(
            "chat".into(),
            methods::ReadPlaces {
                places: vec![methods::ReadPlace {
                    conversation: "chat/room/engineering".into(),
                    read_to: 12,
                    threads: vec![(9, 14)],
                    since: 8,
                    ..methods::ReadPlace::default()
                }],
            },
        ),
        exchange::<methods::WatchNoticeCounts>(
            "chat".into(),
            methods::NoticeCounts {
                counts: vec![methods::NoticeCount {
                    conversation: "chat/room/engineering".into(),
                    unread: 2,
                }],
            },
        ),
        exchange::<methods::TellShown>(
            methods::ReadPlace {
                conversation: "chat/room/engineering".into(),
                read_to: 12,
                threads: vec![(9, 14)],
                since: 8,
                ..methods::ReadPlace::default()
            },
            (),
        ),
        exchange::<methods::NotifyChange>(
            methods::NoticeOfChange {
                seq: 309670,
                fresh: true,
                notice: methods::Notification {
                    title: "chief mentioned you".into(),
                    body: "in #engineering".into(),
                    ..methods::Notification::default()
                },
                item: "engineering".into(),
                title: "engineering".into(),
            },
            methods::Delivery::Banner,
        ),
        exchange::<methods::NotifyTold>(
            methods::NoticeTold {
                seq: 309671,
                news: methods::NoticeNews::Received,
                notice: methods::Notification {
                    title: "chief mentioned you".into(),
                    body: "in #engineering".into(),
                    ..methods::Notification::default()
                },
                item: "engineering".into(),
                title: "engineering".into(),
            },
            methods::Delivery::Logged,
        ),
        exchange::<methods::NotifyTold>(
            methods::NoticeTold {
                seq: 309672,
                news: methods::NoticeNews::New,
                notice: methods::Notification::default(),
                item: String::new(),
                title: String::new(),
            },
            methods::Delivery::Banner,
        ),
        exchange::<methods::NotifyTold>(
            methods::NoticeTold {
                seq: 309673,
                news: methods::NoticeNews::Past,
                notice: methods::Notification::default(),
                item: String::new(),
                title: String::new(),
            },
            methods::Delivery::Logged,
        ),
        exchange::<methods::WatchReadsOwed>(
            (),
            methods::ReadsOwed {
                taken: 41,
                marks: vec![
                    methods::ReadMark::Conversation(methods::ReadPlace {
                        conversation: "chat/room/engineering".into(),
                        read_to: 12,
                        threads: vec![(9, 14)],
                        since: 8,
                        unseen: methods::Unseen {
                            timeline: methods::Spans::of(4, 6),
                            threads: vec![(9, methods::Spans::default())],
                            elsewhere: methods::Spans::from(vec![(1, 2), (5, 8)]),
                        },
                    }),
                    methods::ReadMark::Item {
                        program: "forge".into(),
                        item: "app/change/7".into(),
                        seen: 309_671,
                        closed: 0,
                    },
                    methods::ReadMark::Notice {
                        program: "release".into(),
                        tag: "arrival/12".into(),
                        seen: 309_672,
                    },
                ],
            },
        ),
        exchange::<methods::TakeReads>(
            methods::ReadsTaken {
                through: 42,
                marks: vec![methods::ReadMark::Everything { through: 309_671 }],
            },
            (),
        ),
        exchange::<methods::TellReads>(
            vec![methods::SealedMark {
                mark: methods::ReadMark::Everything { through: 309_671 },
                place: [7; 32],
                sealed: b"sealed".to_vec(),
            }],
            true,
        ),
        exchange::<methods::NotifySeenAll>((), ()),
        exchange::<methods::WatchKey>((), methods::KeyState::Closed),
        exchange::<methods::WatchKey>((), methods::KeyState::Opening),
        exchange::<methods::WatchKey>((), methods::KeyState::Open("ab12".into())),
        exchange::<methods::WatchKey>((), methods::KeyState::Password),
        exchange::<methods::WatchKey>((), methods::KeyState::Locked),
        exchange::<methods::WatchKey>((), methods::KeyState::Absent),
        exchange::<methods::WatchKey>(
            (),
            methods::KeyState::Failed("the key store refused".into()),
        ),
        exchange::<HostShowing>("general".into(), ()),
        exchange::<WatchSlotWindows>(
            (),
            SlotWindows {
                here: 2,
                front: Some(2),
                windows: vec![SlotWindow {
                    window: 2,
                    panes: vec![SlotPane {
                        program: "chat".into(),
                        item: "general".into(),
                        title: "#general".into(),
                    }],
                    front_pane: 0,
                }],
            },
        ),
        exchange::<WatchSlotRail>(
            (),
            SlotRail {
                rows: vec![SlotRow {
                    program: "chat".into(),
                    label: "Chat".into(),
                    group: None,
                    badge: 3,
                    face: Some(SlotFace {
                        icon: "icons/messages-square.svg".into(),
                        tint: Tint::Blue,
                    }),
                    places: vec![methods::SlotPlace {
                        route: "invites".into(),
                        icon: "icons/user-plus.svg".into(),
                        name: "Invites".into(),
                        also: String::new(),
                    }],
                    group_said: None,
                    also: String::new(),
                }],
            },
        ),
        exchange::<WatchSlotRail>(
            (),
            SlotRail {
                rows: vec![SlotRow {
                    program: "chat".into(),
                    label: "채팅".into(),
                    group: Some("Monitor".into()),
                    badge: 3,
                    face: Some(SlotFace {
                        icon: "icons/messages-square.svg".into(),
                        tint: Tint::Blue,
                    }),
                    places: vec![methods::SlotPlace {
                        route: "invites".into(),
                        icon: "icons/user-plus.svg".into(),
                        name: "초대".into(),
                        also: "Invites".into(),
                    }],
                    group_said: Some("모니터링".into()),
                    also: "Chat".into(),
                }],
            },
        ),
        exchange::<WatchSlotDoorless>(
            (),
            SlotDoorless {
                programs: vec!["conversations".into()],
            },
        ),
        exchange::<methods::WatchSlotChoices>(
            (),
            methods::Choices {
                choices: vec![methods::Choice {
                    name: "language".into(),
                    number: 2,
                    value: "\"ko\"".into(),
                }],
            },
        ),
        exchange::<methods::TakeChoices>(
            methods::Choices {
                choices: vec![methods::Choice {
                    name: "look".into(),
                    number: 3,
                    value: "{\"preset\":\"paper\"}".into(),
                }],
            },
            (),
        ),
        exchange::<WatchSlotUnread>(
            (),
            SlotUnread {
                items: vec![SlotUnreadItem {
                    program: "chat".into(),
                    item: "general".into(),
                    title: "#general".into(),
                    unread: 2,
                    posted: 1_700,
                }],
            },
        ),
        exchange::<SetSlotFindable>(
            SlotFindable {
                rows: vec![Findable {
                    title: "#general".into(),
                    link: "duck://chat/general".into(),
                }],
            },
            (),
        ),
        exchange::<methods::WatchSlotTyped>(
            (),
            methods::SlotTyped {
                text: "desk".into(),
                asks: vec![methods::SlotAsk {
                    id: 7,
                    text: "plan".into(),
                }],
            },
        ),
        exchange::<methods::SetSlotFound>(
            methods::SlotFound {
                ask: Some(7),
                text: "desk".into(),
                rows: vec![methods::SlotFoundRow {
                    title: "#desk".into(),
                    meta: "Direct message".into(),
                    link: "duck://testnet-0a1b2c3d/chat/desk".into(),
                    program: "chat".into(),
                    by_name: true,
                }],
                searching: true,
                missed: true,
            },
            (),
        ),
        exchange::<methods::HostLocale>((), vec!["ko-KR".into(), "en".into()]),
        exchange::<methods::NotifyFiled>(
            methods::FiledNotice {
                account: 7,
                seq: 309674,
                news: methods::NoticeNews::New,
                program: "chat".into(),
                notice: methods::Notification {
                    title: "chief mentioned you".into(),
                    body: "in #engineering".into(),
                    tag: "message/m1".into(),
                    link: "duck://testnet-0a1b2c3d/chat/engineering/12".into(),
                    ..methods::Notification::default()
                },
                item: "engineering".into(),
                title: "engineering".into(),
                thread: Some(9),
                at: None,
            },
            methods::Delivery::Banner,
        ),
        exchange::<methods::NotifyUnfiled>(
            methods::UnfiledNotices {
                account: 7,
                tag: "message/m1".into(),
            },
            (),
        ),
        exchange::<methods::NotifyUnseal>(
            methods::SealedNotice {
                account: 7,
                form: "conversations/sealed-post/1".into(),
                message: vec![1, 0, 255],
                by: Some(21),
                item: "engineering".into(),
            },
            Some(methods::UnsealedNotice {
                by: None,
                text: "The boat is in".into(),
            }),
        ),
        exchange::<methods::NotifyUnseal>(
            methods::SealedNotice {
                account: 7,
                form: "ducktape-email/1/noted".into(),
                message: vec![2, 0, 255],
                by: None,
                item: "3/41".into(),
            },
            Some(methods::UnsealedNotice {
                by: Some("Mina Park".into()),
                text: "Invoice for December".into(),
            }),
        ),
        exchange::<methods::NotifyUnseal>(
            methods::SealedNotice {
                account: 7,
                form: "ducktape-email/1/noted".into(),
                message: Vec::new(),
                by: None,
                item: "3/41".into(),
            },
            None,
        ),
        exchange::<methods::SetSlotAskable>(methods::SlotAskable::Nobody, ()),
        exchange::<methods::SetSlotAskable>(
            methods::SlotAskable::These(vec![methods::SlotAskee {
                account: 21,
                name: "tech".into(),
            }]),
            (),
        ),
        exchange::<methods::SetSlotAskable>(
            methods::SlotAskable::Unread("the node is away".into()),
            (),
        ),
        exchange::<methods::WatchSlotQuestions>(
            (),
            methods::SlotQuestions {
                open: vec![methods::SlotQuestion {
                    key: "0a1b".into(),
                    account: 21,
                    text: "why is it slow?".into(),
                }],
            },
        ),
        exchange::<methods::WatchSlotReports>(
            (),
            methods::SlotReports {
                open: vec![methods::SlotReport {
                    key: "2c3d".into(),
                    title: "View crash: chat".into(),
                    details: "trap stack".into(),
                }],
            },
        ),
        exchange::<methods::SlotSend>(
            methods::SlotOp {
                key: "0a1b".into(),
                call: methods::Call {
                    target: "chat".into(),
                    body: vec![1, 2],
                },
            },
            methods::Submitted::InDoubt {
                frame: [7; 32],
                until: 9,
            },
        ),
        exchange::<methods::EndSlotErrand>(
            methods::SlotDone {
                key: "0a1b".into(),
                end: methods::SlotEnd::Done {
                    link: "duck://testnet-0a1b2c3d/quickchat/9".into(),
                    place: "#qa".into(),
                },
            },
            (),
        ),
        exchange::<methods::EndSlotErrand>(
            methods::SlotDone {
                key: "0a1b".into(),
                end: methods::SlotEnd::Refused("Not your agent.".into()),
            },
            (),
        ),
        exchange::<methods::EndSlotErrand>(
            methods::SlotDone {
                key: "0a1b".into(),
                end: methods::SlotEnd::InDoubt,
            },
            (),
        ),
        exchange::<methods::WatchNotifyHeld>(
            (),
            methods::HeldNotices {
                now: 1_798_000_060,
                put: vec![methods::HeldNotice {
                    id: 41,
                    program: "chat".into(),
                    name: "Chat".into(),
                    icon: "icons/message-circle.svg".into(),
                    tint: Tint::Blue,
                    title: "chief mentioned you".into(),
                    body: "in #engineering".into(),
                    link: "duck://testnet-0a1b2c3d/chat/engineering/12".into(),
                    item: "engineering".into(),
                    item_title: "engineering".into(),
                    thread: Some(9),
                    seq: Some(309674),
                    at: 1_798_000_000,
                    count: 2,
                    read: false,
                    attention: true,
                    waits: true,
                    rings: true,
                }],
                gone: vec![40],
            },
        ),
        exchange::<methods::NotifyOpen>(
            methods::OpenHeld {
                id: 41,
                place: methods::LinkPlace::Window,
            },
            (),
        ),
        exchange::<methods::NotifyRead>(methods::HeldRead::All, ()),
        exchange::<methods::NotifyRead>(methods::HeldRead::These(vec![41]), ()),
        exchange::<methods::NotifyClear>(vec![40, 41], ()),
        exchange::<methods::SetNotifyMenu>(
            methods::NoticeMenu {
                parts: vec![methods::NoticeMenuPart {
                    title: "Unread".into(),
                    rows: vec![methods::NoticeMenuRow {
                        opens: Some(41),
                        words: "engineering".into(),
                        tip: "chief mentioned you: in #engineering".into(),
                        count: 2,
                        since: Some(1_798_000_000),
                    }],
                }],
            },
            (),
        ),
        exchange::<methods::SetSlotTrails>(
            methods::SlotTrails {
                rows: vec![methods::Trail {
                    program: "ducktape-industries/pages".into(),
                    item: "1796975458".into(),
                    within: vec!["Specs".into(), "Workspace".into()],
                }],
            },
            (),
        ),
        exchange::<WatchItemAsks>(
            (),
            ItemAsk {
                ask: 1,
                route: "general/40".into(),
            },
        ),
        exchange::<AnswerItem>(
            ItemIs {
                ask: 1,
                item: "general".into(),
            },
            (),
        ),
        exchange::<WatchSlotListed>(
            (),
            SlotListed {
                programs: vec!["chat".into()],
            },
        ),
        exchange::<SlotList>(
            ListAsk {
                program: "chat".into(),
                limit: 2,
            },
            Listing::Page(ListPage {
                rows: vec![ListRow {
                    item: "general".into(),
                    title: "#general".into(),
                    only_here: false,
                }],
                more: true,
            }),
        ),
        exchange::<SlotList>(ListAsk::default(), Listing::Failed("node_failed".into())),
        exchange::<SlotList>(ListAsk::default(), Listing::Unlisted),
        exchange::<SlotList>(ListAsk::default(), Listing::Gone),
        exchange::<WatchListAsks>((), ListAsked::Open { ask: 1, limit: 2 }),
        exchange::<WatchListAsks>((), ListAsked::Closed { ask: 1 }),
        exchange::<AnswerList>(
            ListAnswer {
                ask: 1,
                listing: Listing::Page(ListPage::default()),
            },
            (),
        ),
        exchange::<former::WatchSlotShowing>(
            (),
            SlotShowing {
                window: 2,
                program: "chat".into(),
                item: "general".into(),
                title: "#general".into(),
                retitled: false,
                before: "random".into(),
            },
        ),
        exchange::<WatchSlotCreatables>(
            (),
            Creatables {
                rows: vec![
                    Creatable {
                        program: "chat".into(),
                        label: "Chat".into(),
                        said: Some("채팅".into()),
                    },
                    Creatable {
                        program: "pages".into(),
                        label: "Page".into(),
                        said: None,
                    },
                ],
            },
        ),
        exchange::<SlotCreate>(
            Creatable {
                program: "chat".into(),
                label: "Chat".into(),
                said: None,
            },
            Created::Made("general".into()),
        ),
        exchange::<SlotCreate>(
            Creatable {
                program: "pages".into(),
                label: "Page".into(),
                said: None,
            },
            Created::Cancelled,
        ),
        exchange::<WatchCreateAsks>(
            (),
            CreateAsk {
                ask: 7,
                label: "Chat".into(),
            },
        ),
        exchange::<AnswerCreated>(
            CreateAnswer {
                ask: 7,
                item: Some("general".into()),
            },
            (),
        ),
        exchange::<AnswerCreated>(CreateAnswer { ask: 8, item: None }, ()),
        exchange::<methods::OfferActs>(
            methods::ActsOffered {
                whole: true,
                put: vec![
                    methods::ActOffer {
                        key: 1,
                        target: "QA".into(),
                        name: "Unstar".into(),
                        place: "Desk".into(),
                        inputs: Vec::new(),
                    },
                    methods::ActOffer {
                        key: 2,
                        target: "QA".into(),
                        name: "Note".into(),
                        place: "Desk".into(),
                        inputs: vec![methods::ActInput {
                            name: "note".into(),
                            about: "one line beside the row".into(),
                        }],
                    },
                ],
                gone: Vec::new(),
            },
            (),
        ),
        exchange::<methods::OfferActs>(
            methods::ActsOffered {
                whole: false,
                put: Vec::new(),
                gone: vec![1],
            },
            (),
        ),
        exchange::<methods::WatchActRuns>(
            (),
            methods::ActRun {
                run: 11,
                key: 2,
                values: vec!["ship it".into()],
            },
        ),
        exchange::<methods::AnswerActRun>(
            methods::ActRan {
                run: 11,
                outcome: methods::ActOutcome::Done("noted".into()),
            },
            (),
        ),
        exchange::<methods::AnswerActRun>(
            methods::ActRan {
                run: 12,
                outcome: methods::ActOutcome::Refused("QA is no longer on Desk".into()),
            },
            (),
        ),
        exchange::<methods::AnswerActRun>(
            methods::ActRan {
                run: 13,
                outcome: methods::ActOutcome::Cancelled,
            },
            (),
        ),
        exchange::<former::LinkOpenFrom>(
            former::LinkFrom {
                link: "duck://net/chat/general".into(),
                origin: 3,
            },
            (),
        ),
        exchange::<methods::WatchSlotShowingFrom>(
            (),
            methods::SlotShowingFrom {
                showing: SlotShowing {
                    window: 2,
                    program: "chat".into(),
                    item: "general".into(),
                    title: "#general".into(),
                    retitled: false,
                    before: "random".into(),
                },
                origin: Some(3),
            },
        ),
        exchange::<methods::MeasureText>(
            vec![methods::TextRun {
                text: "흐름도".into(),
                family: "Inter".into(),
                size: 13.,
                weight: 400.,
            }],
            vec![methods::TextSize {
                width: 39.,
                height: 16.,
            }],
        ),
        exchange::<OpHeld>(
            (),
            Held::Now {
                holding: vec![Call {
                    target: "chat".into(),
                    body: vec![1, 2],
                }],
                ended: vec![
                    HeldEnd {
                        call: Call {
                            target: "chat".into(),
                            body: vec![3],
                        },
                        answer: Ok(Submitted::Applied {
                            frame: [5; 32],
                            until: 300,
                            output: vec![6],
                        }),
                    },
                    HeldEnd {
                        call: Call {
                            target: "chat".into(),
                            body: vec![7],
                        },
                        answer: Ok(Submitted::Refused {
                            frame: [8; 32],
                            until: 301,
                            refusal: view_wire::Error::new("not_member", "not a member"),
                        }),
                    },
                    HeldEnd {
                        call: Call {
                            target: "chat".into(),
                            body: vec![9],
                        },
                        answer: Ok(Submitted::InDoubt {
                            frame: [10; 32],
                            until: 302,
                        }),
                    },
                ],
            },
        ),
        exchange::<OpHeld>(
            (),
            Held::Ended(HeldEnd {
                call: Call {
                    target: "chat".into(),
                    body: vec![4],
                },
                answer: Err(view_wire::Error::new("session_locked", "locked")),
            }),
        ),
        exchange::<KeyMls>(
            KeysAsk {
                program: "chat".into(),
                call: vec![9, 1],
            },
            vec![2, 3],
        ),
        exchange::<KeyMlsTurn>("chat".into(), ()),
        exchange::<methods::KeepDevice>(
            vec![24, 4, 5],
            methods::Submitted::Applied {
                frame: [7; 32],
                until: 9,
                output: Vec::new(),
            },
        ),
        exchange::<methods::AskDevice>(
            methods::DeviceAsk {
                to: "encryption".into(),
                body: vec![1, 6],
            },
            vec![2, 7],
        ),
        exchange::<methods::WaitDevice>(
            methods::DeviceAsk {
                to: "encryption".into(),
                body: vec![4, 6],
            },
            vec![2, 7],
        ),
        exchange::<methods::WatchDeviceAsks>(
            (),
            methods::DeviceAsked::Open {
                ask: 4,
                from: "acme/letters".into(),
                body: vec![1, 6],
            },
        ),
        exchange::<methods::WatchDeviceAsks>((), methods::DeviceAsked::Closed { ask: 4 }),
        exchange::<methods::AnswerDevice>(
            methods::DeviceAnswer {
                ask: 4,
                answer: Ok(vec![2, 7]),
            },
            (),
        ),
        exchange::<methods::AnswerDevice>(
            methods::DeviceAnswer {
                ask: 5,
                answer: Err(view_wire::Error::new("not_allowed", "the person said no")),
            },
            (),
        ),
        exchange::<methods::ConfirmDevice>(
            methods::DeviceConfirm {
                ask: 4,
                what: "the letter from Ada about Friday".into(),
            },
            true,
        ),
        exchange::<methods::SignForProgram>(
            vec![24, 4, 5],
            methods::Submitted::Applied {
                frame: [7; 32],
                until: 9,
                output: Vec::new(),
            },
        ),
        exchange::<methods::OpSubmitEach>(
            vec![
                vec![methods::BulkStep {
                    target: "approvals".into(),
                    body: vec![1, 2],
                    fills: Vec::new(),
                }],
                Vec::new(),
            ],
            vec![
                methods::EachEnd {
                    answer: Some(Ok(methods::Bulked::Applied {
                        frame: [4; 32],
                        until: 9,
                        outputs: vec![vec![5; 8]],
                    })),
                },
                methods::EachEnd {
                    answer: Some(Err(Error::new("invalid_input", "no step"))),
                },
                methods::EachEnd { answer: None },
            ],
        ),
        exchange::<methods::WatchGuard>((), methods::GuardHere::default()),
        exchange::<methods::WatchGuard>(
            (),
            methods::GuardHere {
                check: Some(methods::PersonCheck::Face),
                key: Some(vec![6; 4]),
            },
        ),
        exchange::<methods::WatchGuard>(
            (),
            methods::GuardHere {
                check: Some(methods::PersonCheck::Finger),
                key: None,
            },
        ),
        exchange::<methods::WatchGuard>(
            (),
            methods::GuardHere {
                check: Some(methods::PersonCheck::Passkey),
                key: None,
            },
        ),
        exchange::<methods::NewGuard>(vec![vec![6; 2]], vec![7, 1]),
        exchange::<HostNavigate>(Navigation::Visit(b"general/9".to_vec()), ()),
        exchange::<HostNavigate>(Navigation::Replace(b"general".to_vec()), ()),
        exchange::<HostNavigate>(Navigation::Back, ()),
        exchange::<HostReturn>((), b"general/9".to_vec()),
        exchange::<HostBefore>((), true),
        exchange::<methods::WatchOverAll>((), methods::OverAll::Nowhere),
        exchange::<methods::WatchOverAll>((), methods::OverAll::Elsewhere),
        exchange::<methods::WatchOverAll>((), methods::OverAll::Here { calls: 2 }),
        exchange::<methods::WatchSpotlightFound>(
            (),
            methods::SpotlightFound {
                text: "pl".into(),
                sources: vec![methods::SpotlightSource {
                    in_front: true,
                    searching: true,
                    missed: true,
                    sections: vec![methods::SpotlightSection {
                        title: "Pages".into(),
                        rows: vec![methods::SpotlightRow {
                            row: 7,
                            title: "Plan".into(),
                            meta: "Roadmap".into(),
                            kind: "Page".into(),
                            network: "dognet".into(),
                            app: true,
                            used: 3,
                            last_used: Some(1),
                            also: "Agenda".into(),
                        }],
                    }],
                    earlier: true,
                }],
            },
        ),
        exchange::<methods::WatchSpotlightAsk>((), None),
        exchange::<methods::WatchSpotlightAsk>(
            (),
            Some(methods::SpotlightAsk {
                networks: vec![
                    methods::SpotlightAskable {
                        network: "dognet".into(),
                        agents: methods::SpotlightAgents::These(vec![methods::SpotlightRow {
                            row: 9,
                            title: "tech".into(),
                            meta: "Ask sends here".into(),
                            kind: "Agent".into(),
                            network: "dognet".into(),
                            app: false,
                            used: 0,
                            last_used: None,
                            also: String::new(),
                        }]),
                    },
                    methods::SpotlightAskable {
                        network: "acme".into(),
                        agents: methods::SpotlightAgents::Reading,
                    },
                    methods::SpotlightAskable {
                        network: "zeta".into(),
                        agents: methods::SpotlightAgents::Unread("the node is away".into()),
                    },
                ],
                to: Some(9),
                choosing: true,
                stands: methods::SpotlightAsked::NotSent,
            }),
        ),
        exchange::<methods::WatchSpotlightAsk>(
            (),
            Some(methods::SpotlightAsk {
                stands: methods::SpotlightAsked::Sending,
                ..Default::default()
            }),
        ),
        exchange::<methods::WatchSpotlightAsk>(
            (),
            Some(methods::SpotlightAsk {
                stands: methods::SpotlightAsked::Refused("not an agent".into()),
                ..Default::default()
            }),
        ),
        exchange::<methods::WatchSpotlightAsk>(
            (),
            Some(methods::SpotlightAsk {
                stands: methods::SpotlightAsked::InDoubt,
                ..Default::default()
            }),
        ),
        exchange::<CloseSlotItem>(
            SlotItem {
                program: "chat".into(),
                item: "general".into(),
            },
            (),
        ),
        exchange::<WatchSlotFolderListed>(
            (),
            SlotListed {
                programs: vec!["chat".into()],
            },
        ),
        exchange::<SlotFolderList>(
            FolderAsk {
                program: "chat".into(),
                folder: None,
                limit: 3,
            },
            FolderListing::Page(FolderPage {
                rows: vec![
                    FolderRow::Folder {
                        path: "jobs".into(),
                        title: "jobs".into(),
                        own: None,
                    },
                    FolderRow::Folder {
                        path: "extra".into(),
                        title: "extra".into(),
                        own: Some("extra".into()),
                    },
                    FolderRow::Item(ListRow {
                        item: "general".into(),
                        title: "#general".into(),
                        only_here: false,
                    }),
                ],
                more: true,
            }),
        ),
        exchange::<SlotFolderList>(
            FolderAsk {
                program: "chat".into(),
                folder: Some("jobs".into()),
                limit: 2,
            },
            FolderListing::Failed("node_failed".into()),
        ),
        exchange::<SlotFolderList>(FolderAsk::default(), FolderListing::Unlisted),
        exchange::<SlotFolderList>(FolderAsk::default(), FolderListing::Gone),
        exchange::<WatchFolderAsks>(
            (),
            FolderAsked::Open {
                ask: 1,
                folder: Some("jobs".into()),
                limit: 2,
            },
        ),
        exchange::<WatchFolderAsks>(
            (),
            FolderAsked::Open {
                ask: 2,
                folder: None,
                limit: 2,
            },
        ),
        exchange::<WatchFolderAsks>((), FolderAsked::Closed { ask: 1 }),
        exchange::<AnswerFolderList>(
            FolderAnswer {
                ask: 1,
                listing: FolderListing::Page(FolderPage::default()),
            },
            (),
        ),
        exchange::<WatchSlotTitled>(
            (),
            SlotListed {
                programs: vec!["pages".into()],
            },
        ),
        exchange::<SlotTitles>(
            TitleAsk {
                program: "pages".into(),
                items: vec!["7".into(), "8".into()],
            },
            Titles {
                rows: vec![ListRow {
                    item: "7".into(),
                    title: "Plans".into(),
                    only_here: false,
                }],
            },
        ),
        exchange::<WatchTitleAsks>(
            (),
            TitleAsked::Open {
                ask: 1,
                items: vec!["7".into()],
            },
        ),
        exchange::<WatchTitleAsks>((), TitleAsked::Closed { ask: 1 }),
        exchange::<AnswerTitles>(
            TitleAnswer {
                ask: 1,
                rows: vec![ListRow {
                    item: "7".into(),
                    title: "Untitled".into(),
                    only_here: false,
                }],
            },
            (),
        ),
        exchange::<SlotEndings>(
            TitleAsk {
                program: "chat".into(),
                items: vec!["jobs".into(), "lobby".into()],
            },
            Endings {
                items: vec!["jobs".into()],
            },
        ),
        exchange::<WatchEndingAsks>(
            (),
            TitleAsked::Open {
                ask: 1,
                items: vec!["jobs".into()],
            },
        ),
        exchange::<WatchEndingAsks>((), TitleAsked::Closed { ask: 1 }),
        exchange::<AnswerEnded>(
            EndedAnswer {
                ask: 1,
                items: vec!["jobs".into()],
            },
            (),
        ),
        exchange::<methods::WatchSlotItemed>(
            (),
            methods::SlotListed {
                programs: vec!["pages".into()],
            },
        ),
        exchange::<methods::SlotItemsOf>(
            methods::TitleAsk {
                program: "pages".into(),
                items: vec!["7/2".into(), "elsewhere".into()],
            },
            methods::ItemsOf {
                rows: vec![
                    methods::ItemOf {
                        address: "7/2".into(),
                        item: "7".into(),
                    },
                    methods::ItemOf {
                        address: "elsewhere".into(),
                        item: String::new(),
                    },
                ],
            },
        ),
        exchange::<methods::WatchItemsOfAsks>(
            (),
            methods::TitleAsked::Open {
                ask: 1,
                items: vec!["7/2".into()],
            },
        ),
        exchange::<methods::AnswerItemsOf>(
            methods::ItemsOfAnswer {
                ask: 1,
                rows: vec![methods::ItemOf {
                    address: "7/2".into(),
                    item: "7".into(),
                }],
            },
            (),
        ),
        exchange::<ChainHeads>(
            (),
            Head {
                height: 9,
                time: 1,
                id: [4; 32],
            },
        ),
        exchange::<ProgramDescribe>(
            ("chat".into(), vec![1, 2]),
            Some(Description {
                title: "Post in #design".into(),
                fields: vec![Field {
                    label: "from".into(),
                    value: Value::List(vec![Value::Account(3), Value::bytes(&[7; 40])]),
                }],
            }),
        ),
        exchange::<ProgramDescribe>(
            ("chat".into(), vec![1, 2]),
            Some(Description {
                title: "Post in #design".into(),
                fields: vec![
                    Field {
                        label: "from".into(),
                        value: Value::List(vec![Value::Account(3), Value::bytes(&[7; 40])]),
                    },
                    Field {
                        label: "text".into(),
                        value: Value::text("hi"),
                    },
                    Field {
                        label: "signer".into(),
                        value: Value::Key(vec![1; 32]),
                    },
                    Field {
                        label: "program".into(),
                        value: Value::Program("chat".into()),
                    },
                    Field {
                        label: "commit".into(),
                        value: Value::Hash(vec![2; 32]),
                    },
                    Field {
                        label: "sent".into(),
                        value: Value::Time(1_700_000_000_000),
                    },
                    Field {
                        label: "quantity".into(),
                        value: Value::Amount {
                            value: 1_000,
                            decimals: 2,
                        },
                    },
                ],
            }),
        ),
        exchange::<ProgramDescribe>(("chat".into(), vec![3]), None),
        exchange::<ProgramDescribe>(
            ("valset".into(), vec![4]),
            Some(Description {
                title: "Vote · halo".into(),
                fields: vec![
                    Field {
                        label: "op".into(),
                        value: Value::Op {
                            to: methods::To::Role("halo".into()),
                            op: vec![1, 2],
                        },
                    },
                    Field {
                        label: "then".into(),
                        value: Value::Op {
                            to: methods::To::Program("chat".into()),
                            op: vec![3],
                        },
                    },
                ],
            }),
        ),
        exchange::<ProgramDescribe>(
            ("chat".into(), vec![5]),
            Some(Description {
                title: "Archive channel".into(),
                fields: vec![Field {
                    label: "channel".into(),
                    value: Value::Item {
                        program: "chat".into(),
                        path: vec!["design".into()],
                        said: "#design".into(),
                    },
                }],
            }),
        ),
        exchange::<LivePublishTrack>(
            LivePublish {
                track: live_track("presence/3"),
                mode: LiveMode::Datagram,
                priority: 128,
            },
            Publishing::Waiting,
        ),
        exchange::<LivePublishTrack>(
            LivePublish {
                track: live_track("presence/3"),
                mode: LiveMode::Datagram,
                priority: 128,
            },
            Publishing::Subscribers(2),
        ),
        exchange::<LivePublishTrack>(
            LivePublish {
                track: live_track("doc"),
                mode: LiveMode::Stream,
                priority: 128,
            },
            Publishing::Cut { group: 4 },
        ),
        exchange::<LiveSendObject>(
            LiveSend {
                track: live_track("doc"),
                group: 4,
                object: 0,
                body: vec![1, 2],
                end: true,
            },
            (),
        ),
        exchange::<LiveSubscribeTrack>(
            LiveSubscribe {
                track: live_track("doc"),
                from: LiveStart::Latest,
            },
            LiveItem::Waiting,
        ),
        exchange::<LiveSubscribeTrack>(
            LiveSubscribe {
                track: live_track("doc"),
                from: LiveStart::Latest,
            },
            LiveItem::Opened {
                by: 3,
                mode: LiveMode::Stream,
                latest: Some(4),
            },
        ),
        exchange::<LiveSubscribeTrack>(
            LiveSubscribe {
                track: live_track("presence/3"),
                from: LiveStart::Next,
            },
            LiveItem::Opened {
                by: 3,
                mode: LiveMode::Datagram,
                latest: None,
            },
        ),
        exchange::<LiveSubscribeTrack>(
            LiveSubscribe {
                track: live_track("doc"),
                from: LiveStart::Latest,
            },
            LiveItem::Object {
                group: 4,
                object: 1,
                body: vec![7],
            },
        ),
        exchange::<LiveSubscribeTrack>(
            LiveSubscribe {
                track: live_track("doc"),
                from: LiveStart::Latest,
            },
            LiveItem::GroupEnd {
                group: 4,
                complete: false,
            },
        ),
        exchange::<LiveTracks>("lobby".into(), Watching::Waiting),
        exchange::<LiveTracks>(
            "lobby".into(),
            Watching::Announce(LiveAnnounce {
                name: "presence/3".into(),
                by: 3,
                mode: LiveMode::Datagram,
                up: true,
            }),
        ),
        exchange::<SessionWatch>(
            "plaza".into(),
            SessionItem::Reset {
                tick: 4,
                state: vec![SessionEntry {
                    key: b"p/5".to_vec(),
                    value: vec![1, 2],
                }],
                at_micros: 1_000,
            },
        ),
        exchange::<SessionWatch>(
            "plaza".into(),
            SessionItem::Tick {
                tick: 9,
                inputs: vec![
                    SessionInput {
                        account: 5,
                        event: SessionEvent::Joined,
                    },
                    SessionInput {
                        account: 5,
                        event: SessionEvent::Sent {
                            seq: 3,
                            key: vec![7; 4],
                            body: vec![1],
                        },
                    },
                    SessionInput {
                        account: 6,
                        event: SessionEvent::Left,
                    },
                ],
                writes: vec![
                    SessionWrite {
                        key: b"p/5".to_vec(),
                        value: Some(vec![3]),
                    },
                    SessionWrite {
                        key: b"p/6".to_vec(),
                        value: None,
                    },
                ],
                at_micros: 2_000,
            },
        ),
        exchange::<SessionWatch>(
            "plaza".into(),
            SessionItem::Rejected {
                reason: "bad_signature".into(),
            },
        ),
        exchange::<SessionWatch>("plaza".into(), SessionItem::Reopening),
        exchange::<SessionSendInput>(
            SessionSend {
                room: "plaza".into(),
                body: vec![1, 0],
            },
            Queued {
                key: vec![7; 4],
                seq: 3,
            },
        ),
        exchange::<Watch<Golden>>((7, "q".into()), Some(vec![1, 2, 3])),
        exchange::<Watch<Golden>>((7, "q".into()), None),
        exchange::<former::ChainTraffic>(traffic::Ask::default(), traffic_fixture::page(false)),
        exchange::<former::ChainTraffic>(
            traffic::Ask {
                halo_after: Some(traffic::HaloKey {
                    lane: "blocks".into(),
                    peer: vec![1],
                }),
                halo_limit: 2,
                peer_after: Some(vec![1]),
                peer_limit: 3,
                egress_after: Some("alpha".into()),
                egress_limit: 4,
            },
            traffic_fixture::page(true),
        ),
        exchange::<former::ChainStorage>(
            storage::StorageAsk::default(),
            storage_fixture::page(false),
        ),
        exchange::<former::ChainStorage>(
            storage::StorageAsk {
                namespace_after: Some("blobs".into()),
                namespace_limit: 2,
            },
            storage_fixture::page(true),
        ),
        exchange::<former::ChainCatalog>(
            former::catalog::CatalogAsk {
                after: Some("chat".into()),
                limit: 2,
            },
            former::catalog::CatalogPage {
                offered: vec![former::catalog::Offered {
                    id: "ducktape-industries/town".into(),
                    title: "Town".into(),
                    summary: "A field everyone walks".into(),
                    roles: Vec::new(),
                    view: false,
                    founded: false,
                    required: false,
                    needs: vec!["ducktape-industries/sessions".into()],
                    needed_by: Vec::new(),
                    code: format!("sha256:{}", "ab".repeat(32)),
                    code_len: 9,
                    params: vec![1, 2],
                }],
                next: Some("ducktape-industries/town".into()),
            },
        ),
        exchange::<former::ChainPacked>(
            former::catalog::CatalogAsk {
                after: None,
                limit: 2,
            },
            former::catalog::PackPage {
                packed: vec![former::catalog::Packed {
                    name: "web".into(),
                    kind: "web".into(),
                    blob: format!("sha256:{}", "cd".repeat(32)),
                    len: 12,
                }],
                next: Some("web".into()),
            },
        ),
        exchange::<methods::ChainDoor>(
            methods::HaloAt::Node,
            Some(methods::HaloDoor {
                address: Some("http://127.0.0.1:7001".into()),
                halo: Some(vec![0xa7; 32]),
                ends_with_app: Some(false),
            }),
        ),
        exchange::<methods::ChainDoor>(
            methods::HaloAt::Node,
            Some(methods::HaloDoor {
                address: Some("https://node.example".into()),
                halo: None,
                ends_with_app: None,
            }),
        ),
        exchange::<methods::ChainDoor>(
            methods::HaloAt::Node,
            Some(methods::HaloDoor {
                address: None,
                halo: Some(vec![0xa7; 32]),
                ends_with_app: None,
            }),
        ),
        exchange::<methods::ChainDoor>(methods::HaloAt::Computer, None),
        exchange::<methods::ChainDoor>(
            methods::HaloAt::Computer,
            Some(methods::HaloDoor {
                address: Some("http://127.0.0.1:9100".into()),
                halo: Some(vec![0xa8; 32]),
                ends_with_app: Some(true),
            }),
        ),
        exchange::<former::OpCatalogPut>(
            former::CatalogPut {
                codes: vec![former::CatalogCode {
                    code: format!("sha256:{}", "07".repeat(32)),
                    len: 9,
                    kind: String::new(),
                }],
            },
            (),
        ),
        exchange::<former::ChainCore>(
            (),
            former::catalog::CoreOffer {
                node: vec![4; 32],
                executes: 5,
                commit: Some(format!("sha1:{}", "0a".repeat(20))),
                platforms: vec![former::catalog::CorePlatform {
                    name: "linux-x86_64".into(),
                    node: former::catalog::CoreBinary {
                        blob: format!("sha256:{}", "05".repeat(32)),
                        len: 9,
                    },
                    halo: former::catalog::CoreBinary {
                        blob: format!("sha256:{}", "06".repeat(32)),
                        len: 7,
                    },
                }],
            },
        ),
        exchange::<former::ChainCoreSource>((), Some(vec![4, 5, 6])),
        exchange::<former::OpCorePut>(format!("sha256:{}", "05".repeat(32)), ()),
        exchange::<former::ChainSlowBlocks>(
            former::slow_blocks::SlowBlocksAsk::default(),
            former::slow_blocks::SlowBlocksPage::default(),
        ),
        exchange::<former::ChainSlowBlocks>(
            former::slow_blocks::SlowBlocksAsk {
                since: 2,
                before: Some(10),
                limit: 3,
            },
            former::slow_blocks::SlowBlocksPage {
                observed_at_ms: 1000,
                node_started_at_ms: 1,
                node_started_at_height: 1,
                tip_height: 12,
                block_time_ms: 50,
                oldest_remembered: Some(3),
                blocks: vec![
                    former::slow_blocks::SlowBlock {
                        height: 9,
                        total_ms: 300,
                        slowest: Some(former::slow_blocks::SlowestTransaction {
                            ms: 100,
                            program: "chat".into(),
                            position: 1,
                            tx: "abcd".into(),
                        }),
                        commit_step: Some(former::slow_blocks::SlowestCommitStep {
                            step: "merkleize".into(),
                            program: Some("chat".into()),
                            ms: 50,
                        }),
                        ..Default::default()
                    },
                    former::slow_blocks::SlowBlock {
                        height: 8,
                        total_ms: 200,
                        ..Default::default()
                    },
                    former::slow_blocks::SlowBlock {
                        height: 7,
                        total_ms: 80,
                        commit_step: Some(former::slow_blocks::SlowestCommitStep {
                            step: "sync".into(),
                            program: None,
                            ms: 20,
                        }),
                        ..Default::default()
                    },
                ],
                next_before: Some(7),
            },
        ),
        exchange::<methods::ChainFacts>(
            methods::FactsAsk {
                before: Some(10),
                limit: 2,
            },
            methods::FactsPage {
                blocks: vec![methods::Facts {
                    height: 9,
                    id: [4; 32],
                    parent: [5; 32],
                    time: 1,
                    epoch: 0,
                    proposer: Some(vec![6; 32]),
                    txs: 3,
                }],
                listed_from: Some(0),
            },
        ),
        exchange::<methods::ChainTxs>(
            methods::TxRange {
                before: Some(methods::TxPlace {
                    height: 9,
                    position: 2,
                }),
                oldest: 0,
                target: Some("chat".into()),
                limit: 1,
            },
            methods::TxPage {
                txs: vec![methods::TxSummary {
                    height: 9,
                    position: 1,
                    time: 1,
                    hash: [7; 32],
                    signer: vec![8; 32],
                    anchor: methods::Tip {
                        height: 8,
                        id: [3; 32],
                    },
                    target: "chat".into(),
                    size: 1,
                    applied: Some(false),
                }],
                next: Some(methods::TxPlace {
                    height: 9,
                    position: 1,
                }),
            },
        ),
        exchange::<methods::ChainTxs>(
            methods::TxRange {
                before: None,
                oldest: 9,
                target: None,
                limit: 1,
            },
            methods::TxPage {
                txs: vec![methods::TxSummary {
                    height: 9,
                    position: 0,
                    time: 1,
                    hash: [7; 32],
                    signer: vec![8; 32],
                    anchor: methods::Tip {
                        height: 8,
                        id: [3; 32],
                    },
                    target: "chat".into(),
                    size: 1,
                    applied: None,
                }],
                next: None,
            },
        ),
    ]
    .into_iter()
    .chain(
        Tint::ALL
            .map(|tint| carried_view(tint, None))
            .into_iter()
            .chain([carried_view(Tint::Blue, Some(1_200))])
            .map(|view| exchange::<BlobManifest>("sha256:00".into(), Some(view))),
    )
    .collect()
}

fn carried_view(tint: Tint, width: Option<u32>) -> methods::Manifested {
    methods::Manifested {
        size: 2_048,
        view: Some(methods::CarriedView {
            size: 1_024,
            manifest: Some(Manifest {
                wire_id: "0123abcd".into(),
                name: "Chat".into(),
                description: "Rooms and threads.".into(),
                capabilities: methods::Capability::ALL.to_vec(),
                min_width: 480,
                targets: vec!["chat".into()],
                icon: "icons/chat.svg".into(),
                tint,
                width,
            }),
        }),
    }
}

fn live_track(name: &str) -> methods::LiveTrack {
    methods::LiveTrack {
        room: "lobby".into(),
        name: name.into(),
    }
}

fn notification() -> methods::Notification {
    methods::Notification {
        title: "alice mentioned you".into(),
        body: "@bob hi".into(),
        tag: "room".into(),
        link: "duck://chat/room".into(),
        kind: methods::NoticeKind::Notice,
        until: 0,
        end_link: String::new(),
        ..methods::Notification::default()
    }
}

type Methods = BTreeMap<String, Vec<(Vec<u8>, Vec<u8>)>>;

#[test]
fn every_body_the_base_wrote_reads_the_same_here() {
    let samples = every_method();
    let reads = |kind: &str, request: &[u8], reply: &[u8]| {
        let here = samples.iter().find(|sample| sample.exchange.0 == kind);
        let here = here.unwrap_or_else(|| panic!("{MESSAGE} ({kind} is gone)"));
        (here.reads)(request, reply)
            .unwrap_or_else(|error| panic!("{MESSAGE} (the base's {kind}: {error})"))
    };
    let bodies: Vec<(Exchange, String)> = samples
        .iter()
        .map(|sample| {
            let (kind, request, reply) = &sample.exchange;
            let told = reads(kind, request, reply).to_string();
            (sample.exchange.clone(), told)
        })
        .collect();
    written("bodies.bin", &methods::encode(&bodies));
    let base = base_wrote("bodies.bin").map(|base| methods::decode(&base).unwrap());
    let base: Vec<(Exchange, String)> = base.unwrap_or_default();
    let kept = |(kind, ..): &Exchange| !methods::GONE.contains(&kind.as_str());
    for ((kind, request, reply), told) in base.into_iter().filter(|(sample, _)| kept(sample)) {
        let mut wrote: serde_json::Value = serde_json::from_str(&told).unwrap();
        without_what_went(&mut wrote);
        assert!(
            holds(&wrote, &reads(&kind, &request, &reply)),
            "{MESSAGE} (the base's {kind} reads as another here)"
        );
    }
}

#[test]
fn a_view_built_before_the_bodies_level_is_answered_the_bytes_the_base_wrote() {
    let mut built = Methods::new();
    for Sampled { exchange, .. } in every_method() {
        let (kind, request, reply) = exchange;
        let asked = methods::older::asked(&kind, &request).unwrap();
        let turned = methods::older::request(&kind, &asked).unwrap();
        assert_eq!(turned, request, "{kind}");
        let answered = methods::older::reply(&kind, &reply).unwrap();
        built.entry(kind).or_default().push((asked, answered));
    }
    let kinds: BTreeSet<&str> = built.keys().map(String::as_str).collect();
    let all = methods::ALL.iter().chain(methods::former::ALL);
    let all: BTreeSet<&str> = all.copied().collect();
    assert_eq!(kinds, all, "an exchange per method in ALL");
    let gone: BTreeSet<&str> = methods::GONE.iter().copied().collect();
    assert!(all.is_disjoint(&gone), "a gone kind's name is taken again");
    written("methods.bin", &methods::encode(&built));
    if let Some(base) = base_wrote("methods.bin") {
        let mut base: Methods = methods::decode(&base).unwrap();
        for (_, answered) in base.get_mut("blob.manifest").into_iter().flatten() {
            without_the_socket(answered);
        }
        assert_eq!(moved(&base, &built), Vec::<String>::new(), "{MESSAGE}");
    }
}

#[test]
fn a_kind_the_base_has_not_comes_at_a_level_of_its_own() {
    written("level.bin", &methods::encode(&WIRE_LEVEL));
    let level = base_wrote("level.bin").map(|level| methods::decode::<u32>(&level).unwrap());
    let base = base_wrote("methods.bin").map(|base| methods::decode::<Methods>(&base).unwrap());
    for kind in methods::ALL.iter().chain(methods::former::ALL) {
        let since = methods::since(kind).unwrap();
        assert!((1..=WIRE_LEVEL).contains(&since), "{kind} at {since}");
        let is_new = (base.as_ref()).is_some_and(|base| !base.contains_key(*kind));
        assert!(
            !is_new || level.is_none_or(|base| base < since),
            "{kind} is new: its row says a level past that of the base, the commit this landing stands on ({level:?}), and WIRE_LEVEL is that level"
        );
    }
    assert!(
        methods::GONE
            .iter()
            .all(|gone| methods::since(gone).is_none())
    );
}

#[test]
fn a_view_built_before_the_bodies_level_hears_no_capability_it_cannot_read() {
    let answer = Some(carried_view(Tint::Blue, None));
    let told =
        methods::older::reply(methods::BlobManifest::KIND, &view_wire::encode(&answer)).unwrap();
    let told: Option<methods::Manifested> = methods::decode(&told).unwrap();
    let named = told.unwrap().view.unwrap().manifest.unwrap().capabilities;
    let all = methods::Capability::ALL;
    let last = all
        .iter()
        .position(|named| *named == methods::Capability::Text);
    assert_eq!(named, all[..=last.unwrap()]);
    assert!(!named.contains(&methods::Capability::Recording));
}

fn without_the_socket(answered: &mut Vec<u8>) {
    const SOCKET: u8 = 17;
    let kept = methods::Capability::ALL;
    let next = kept
        .iter()
        .position(|named| *named == methods::Capability::Key);
    let kept = methods::encode(&kept.to_vec());
    let mut wrote = kept.clone();
    wrote[0] += 1;
    wrote.insert(4 + next.unwrap(), SOCKET);
    let from = answered
        .windows(wrote.len())
        .position(|bytes| bytes == wrote);
    if let Some(from) = from {
        answered.splice(from..from + wrote.len(), kept);
    }
}

fn moved(committed: &Methods, built: &Methods) -> Vec<String> {
    committed
        .iter()
        .filter(|(kind, _)| !methods::GONE.contains(&kind.as_str()))
        .filter(|(kind, samples)| {
            let here = built.get(*kind).map(Vec::as_slice).unwrap_or_default();
            !samples.iter().all(|sample| here.contains(sample))
        })
        .map(|(kind, _)| kind.clone())
        .collect()
}

#[test]
fn a_new_method_or_sample_passes_and_a_moved_or_dropped_one_fails() {
    let method = |kind: &str, byte: u8| (kind.to_string(), vec![(vec![byte], vec![])]);
    let committed: Methods = [method("a.one", 1), method("a.two", 2)].into();
    let grown: Methods = [method("a.one", 1), method("a.two", 2), method("a.new", 3)].into();
    assert!(moved(&committed, &grown).is_empty());
    let sampled: Methods = [
        (
            "a.one".to_string(),
            vec![(vec![1], vec![]), (vec![4], vec![])],
        ),
        method("a.two", 2),
    ]
    .into();
    assert!(moved(&committed, &sampled).is_empty());
    let changed: Methods = [method("a.one", 9), method("a.two", 2)].into();
    assert_eq!(moved(&committed, &changed), ["a.one"]);
    let dropped: Methods = [method("a.one", 1)].into();
    assert_eq!(moved(&committed, &dropped), ["a.two"]);
}

#[test]
fn the_newest_level_is_named_on_the_line_where_two_changes_that_take_it_conflict() {
    let level = view_wire::WIRE_LEVEL;
    let newest = format!("pub const WIRE_LEVEL: u32 = {level};");
    let lines = include_str!("../src/lib.rs").lines();
    let under = lines.skip_while(|line| *line != newest).nth(1);
    let is_named = under.is_some_and(|line| line.ends_with(&format!("_LEVEL: u32 = {level};")));
    assert!(is_named, "under WIRE_LEVEL stands {under:?}");
}
