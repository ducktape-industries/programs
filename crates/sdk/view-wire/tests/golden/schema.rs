//! The wire's shape, committed as `tests/golden/schema.txt`, which deploy
//! checks read at the commit an app pins. The bytes hold what the fixtures
//! sample; the shape holds what the types declare, sampled or not: every
//! field, one `skip_serializing_if` leaves out of the bytes too, every
//! variant of every enum the wire reaches, and every method kind with its
//! target, request and reply. A shape change fails here until regenerated
//! with `WIRE_GOLDEN_WRITE=1`.
//!
//! The tree half is serde's, traced from the `Deserialize` side as the host
//! reads it: `Frame`, `Event`, `WidgetCommand` and the `Call` envelope, and
//! every container they reach. No name of it crosses: a struct is its
//! fields in the order listed here, a variant its index, and a sparse
//! struct (`Interactivity`, `Aria`) the fields it sets, each under its
//! index. So the shape is all that says which field a byte is, and a field
//! added or moved shows in this file.
//!
//! A style crosses as a table entry, bytes to the tree (`Frame.styles`).
//! The style half is what an entry holds: gpui's `StyleRefinement` and
//! every container under it, traced the same way. An entry's bitmaps count
//! each refinement's fields in the order listed here (a test below holds
//! the entry codec to it), and an enum under it crosses as its index here.
//!
//! The method half is borsh's own schema of each method's request and
//! reply: the fields and variants a body crosses in, by position as the
//! tree's do, and whole for a view built before `BODIES_LEVEL`, whose bodies
//! are that borsh. A field added since is `#[borsh(skip)]`, so `bodies.bin`
//! shows it and this half stays as it is. What no half holds: the encode
//! functions (`Call` wrapping a node method's body, `program.changes` sending
//! the program's name) are `bodies.bin`'s and `methods.bin`'s alone, an
//! entry's own value grammar (a length, a colour: `styles/entry.rs`) is
//! `frame.bin`'s, and a type the tree writes as a string (a colour in a text
//! run) is `STR` whatever its grammar.
//!
//! The former half names, for each kind that took over older ones, those an
//! older host is asked by where it refuses that kind (`Method::former`). A deploy
//! reads there that an app without the kind answers a view all the same.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use borsh::schema::{Declaration, Definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use gpui::{FontFeatures, StyleRefinement};
use node_wire::tells::Tell;
use serde::de::DeserializeOwned;
use serde_reflection::{
    ContainerFormat, Format, FormatHolder, Named, Registry, Samples, Tracer, TracerConfig,
    VariantFormat,
};
use view_wire::methods::{self, Method, Program};
use view_wire::{Event, Frame, Node, Patch, WidgetCommand};

use super::golden;
use super::shallow::Shallow;

fn tracer() -> Tracer {
    Tracer::new(
        TracerConfig::default()
            .default_string_value("#000".into())
            .default_borrowed_str_value("#000"),
    )
}

fn trace<T: DeserializeOwned>(tracer: &mut Tracer) -> Format {
    let samples = Samples::new();
    let mut refusal = None;
    for _ in 0..1000 {
        match tracer.trace_type::<Shallow<T>>(&samples) {
            Ok((format, _)) => return format,
            Err(error) => refusal = Some(error),
        }
    }
    panic!("{} does not trace: {refusal:?}", std::any::type_name::<T>())
}

type Trace = fn(&mut Tracer) -> Format;

fn registry(traces: &[Trace]) -> Registry {
    let mut tracer = tracer();
    for trace in traces {
        trace(&mut tracer);
    }
    let mut registry = tracer.registry_unchecked();
    font_features(&mut registry);
    action_data(&mut registry);
    let partial: Vec<&String> = registry
        .iter_mut()
        .filter_map(|(name, container)| {
            let whole = container.normalize().is_ok()
                && match container {
                    ContainerFormat::Enum(variants) => {
                        variants.keys().copied().eq(0..variants.len() as u32)
                    }
                    _ => true,
                };
            (!whole).then_some(name)
        })
        .collect();
    assert!(
        partial.is_empty(),
        "the wire does not trace whole: trace each of {partial:?} on its own"
    );
    registry
}

fn font_features(registry: &mut Registry) {
    let features = FontFeatures(Arc::new(vec![("calt".into(), 1)]));
    let (written, _) = tracer()
        .trace_value(&mut Samples::new(), &features)
        .unwrap();
    let optional = Format::Option(Box::new(written.clone()));
    for (container, format) in [("TextRun", written), ("TextStyleRefinement", optional)] {
        if let Some(ContainerFormat::Struct(fields)) = registry.get_mut(container) {
            let field = fields
                .iter_mut()
                .find(|field| field.name == "font_features")
                .expect("font_features");
            let traced = format!("{:?}", field.value);
            assert!(
                traced.contains("Map {"),
                "{container}.font_features is {traced}"
            );
            field.value = format;
        }
    }
}

fn action_data(registry: &mut Registry) {
    if registry.remove("ActionData").is_none() {
        return;
    }
    let mut tracer = tracer();
    trace::<accesskit::ScrollUnit>(&mut tracer);
    trace::<accesskit::ScrollHint>(&mut tracer);
    trace::<accesskit::ActionData>(&mut tracer);
    let own = tracer.registry().expect("ActionData traces whole alone");
    merge(registry, own, "accesskit");
}

fn merge(registry: &mut Registry, own: Registry, prefix: &str) {
    let clash: BTreeSet<String> = own
        .iter()
        .filter(|&(name, container)| registry.get(name).is_some_and(|tree| tree != container))
        .map(|(name, _)| name.clone())
        .collect();
    for (name, mut container) in own {
        container
            .visit_mut(&mut |format| {
                if let Format::TypeName(name) = format
                    && clash.contains(name)
                {
                    *name = format!("{prefix}::{name}");
                }
                Ok(())
            })
            .unwrap();
        let name = match clash.contains(&name) {
            true => format!("{prefix}::{name}"),
            false => name,
        };
        registry.insert(name, container);
    }
}

fn backgrounds(tracer: &mut Tracer) -> Format {
    let color = gpui::black();
    let stop = gpui::linear_color_stop(color, 0.);
    let mut samples = Samples::new();
    for background in [
        gpui::solid_background(color),
        gpui::linear_gradient(0., stop, stop),
        gpui::pattern_slash(color, 1., 1.),
        gpui::checkerboard(color, 1.),
    ] {
        tracer.trace_value(&mut samples, &background).unwrap();
    }
    trace::<gpui::Background>(tracer)
}

struct Bin;

impl<'de> serde::Deserialize<'de> for Bin {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bytes;
        impl serde::de::Visitor<'_> for Bytes {
            type Value = Bin;
            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("bytes")
            }
            fn visit_bytes<E: serde::de::Error>(self, _: &[u8]) -> Result<Bin, E> {
                Ok(Bin)
            }
        }
        deserializer.deserialize_bytes(Bytes)
    }
}

const TREE: &[Trace] = &[
    trace::<Frame>,
    trace::<Event>,
    trace::<WidgetCommand>,
    trace::<methods::Call>,
    trace::<Node>,
    trace::<Patch>,
    trace::<Result<Bin, view_wire::Error>>,
    trace::<view_wire::ElementIdWire>,
    trace::<view_wire::Anchor>,
    trace::<view_wire::AnchoredFitMode>,
    trace::<view_wire::AnchoredPositionMode>,
    trace::<view_wire::Autocapitalize>,
    trace::<view_wire::VirtualKeyboard>,
    trace::<view_wire::TextInputAction>,
    trace::<view_wire::TextTransform>,
    trace::<view_wire::Edge>,
    trace::<view_wire::Mark>,
    trace::<view_wire::ChangedBy>,
    trace::<view_wire::CanvasCommand>,
    trace::<view_wire::CanvasLineCap>,
    trace::<view_wire::CanvasLineJoin>,
    trace::<view_wire::CanvasSegment>,
    trace::<view_wire::CanvasShape>,
    trace::<view_wire::DispatchPhase>,
    trace::<view_wire::ElementIdAtom>,
    trace::<view_wire::HoldAxis>,
    trace::<view_wire::HoldSide>,
    trace::<view_wire::HoverListenerMode>,
    trace::<view_wire::ImageData>,
    trace::<view_wire::ImageObjectFit>,
    trace::<view_wire::ListAlignment>,
    trace::<view_wire::ListCommand>,
    trace::<view_wire::ListSizingBehavior>,
    trace::<view_wire::Pans>,
    trace::<view_wire::ScrollOverlay>,
    trace::<view_wire::RichTextRuns>,
    trace::<view_wire::SvgSource>,
    trace::<view_wire::WebCommand>,
    trace::<view_wire::SocketEvent>,
    trace::<view_wire::MicCommand>,
    trace::<view_wire::PlayCommand>,
    trace::<view_wire::MediaStatus>,
    trace::<view_wire::Playback>,
    trace::<view_wire::RemoteMedia>,
    trace::<view_wire::TrackState>,
    trace::<view_wire::click::Click>,
    trace::<view_wire::click::KeyboardButton>,
    trace::<view_wire::click::MouseButton>,
    trace::<view_wire::interactivity::PressureStage>,
    trace::<view_wire::interactivity::TouchPhase>,
    trace::<view_wire::keyboard::Key>,
    trace::<view_wire::keyboard::Location>,
    trace::<view_wire::keyboard::Named>,
    trace::<view_wire::keyboard::NativeCode>,
    trace::<view_wire::keyboard::Physical>,
    trace::<view_wire::list::UniformListHorizontalSizing>,
    trace::<view_wire::list::UniformListScrollStrategy>,
    trace::<view_wire::list::UniformListSizing>,
    trace::<view_wire::mouse::Cursor>,
    trace::<view_wire::mouse::ScrollDelta>,
    trace::<view_wire::shortcuts::Act>,
    trace::<view_wire::shortcuts::Which>,
    trace::<accesskit::Action>,
    trace::<accesskit::AriaCurrent>,
    trace::<accesskit::HasPopup>,
    trace::<accesskit::Invalid>,
    trace::<accesskit::Live>,
    trace::<accesskit::Orientation>,
    trace::<accesskit::Role>,
    trace::<accesskit::Toggled>,
    trace::<gpui::FontStyle>,
];

const STYLE: &[Trace] = &[
    backgrounds,
    trace::<gpui::AlignContent>,
    trace::<gpui::AlignItems>,
    trace::<gpui::BorderStyle>,
    trace::<gpui::ColorSpace>,
    trace::<gpui::CursorStyle>,
    trace::<gpui::Display>,
    trace::<gpui::Fill>,
    trace::<gpui::FlexDirection>,
    trace::<gpui::FlexWrap>,
    trace::<gpui::FontStyle>,
    trace::<gpui::GridPlacement>,
    trace::<gpui::GridTemplateMinSize>,
    trace::<gpui::Overflow>,
    trace::<gpui::Position>,
    trace::<gpui::TextAlign>,
    trace::<gpui::TextOverflow>,
    trace::<gpui::Visibility>,
    trace::<gpui::WhiteSpace>,
    trace::<StyleRefinement>,
];

pub(super) fn tree() -> (Registry, Registry) {
    let tree = registry(TREE);
    let mut style = registry(STYLE);
    let Some(ContainerFormat::Struct(fields)) = style.get_mut("StyleRefinement") else {
        unreachable!("StyleRefinement is a struct")
    };
    fields.retain(|field| !["debug", "debug_below"].contains(&field.name.as_str()));
    style.retain(|name, container| tree.get(name) != Some(container));
    (tree, style)
}

const PATTERNS: [&str; 2] = ["PatternSlash", "Checkerboard"];

pub(super) fn wire() -> Registry {
    let (mut registry, style) = tree();
    merge(&mut registry, style, "style");
    let Some(ContainerFormat::Struct(frame)) = registry.get_mut("Frame") else {
        unreachable!("Frame is a struct")
    };
    let styles = frame
        .iter_mut()
        .find(|field| field.name == "styles")
        .expect("Frame.styles");
    assert_eq!(styles.value, Format::Seq(Box::new(Format::Bytes)));
    styles.value = Format::Seq(Box::new(Format::TypeName("StyleRefinement".into())));
    let Some(ContainerFormat::Enum(tags)) = registry.get_mut("BackgroundTag") else {
        unreachable!("BackgroundTag is an enum")
    };
    let before = tags.len();
    tags.retain(|_, tag| !PATTERNS.contains(&tag.name.as_str()));
    assert_eq!(tags.len() + PATTERNS.len(), before);
    registry
}

#[test]
fn a_style_entry_counts_its_fields_as_the_shape_lists_them() {
    let (_, style) = tree();
    let first = view_wire::entry_fields().map(|(name, first, _)| (name, first));
    assert_eq!(
        first,
        [
            ("StyleRefinement", 36),
            ("TextStyleRefinement", 16),
            ("EdgesRefinement", 4),
            ("SizeRefinement", 2),
            ("PointRefinement", 2),
            ("CornersRefinement", 4),
        ],
        "an entry's bitmap never widens: a later field crosses numbered, after it"
    );
    for (name, _, fields) in view_wire::entry_fields() {
        let ContainerFormat::Struct(listed) = &style[name] else {
            panic!("{name} is a struct")
        };
        let listed: Vec<&str> = listed.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(listed, fields, "{name}");
    }
}

struct P;
impl Tell for P {
    const NAME: &'static str = "P";
    const ROUTE: &'static str = "/v1/tells/P";
    type Ask = ProgramQuery;
    type Answer = ProgramReply;
}
impl Program for P {
    const NAME: &'static str = "P";
    type Op = ProgramOp;
    type Query = ProgramQuery;
    type Reply = ProgramReply;
    const TABLES: &'static [program::schema::Table] = &[];

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct ProgramOp;
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct ProgramQuery;
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
struct ProgramReply;

pub(super) type Definitions = BTreeMap<Declaration, Definition>;

pub(super) struct Shape {
    pub(super) target: Option<&'static str>,
    pub(super) request: String,
    pub(super) reply: String,
    pub(super) borsh: bool,
}

fn borsh<M: Method>(definitions: &mut Definitions) -> (&'static str, Shape)
where
    M::Request: BorshSchema,
    M::Reply: BorshSchema,
{
    M::Request::add_definitions_recursively(definitions);
    M::Reply::add_definitions_recursively(definitions);
    let shape = Shape {
        target: M::TARGET,
        request: M::Request::declaration(),
        reply: M::Reply::declaration(),
        borsh: true,
    };
    (M::KIND, shape)
}

struct Borsh<'a> {
    definitions: &'a mut Definitions,
    shapes: &'a mut BTreeMap<&'static str, Shape>,
}

impl methods::Listed for Borsh<'_> {
    fn method<M: Method>(&mut self)
    where
        M::Request: BorshSchema,
        M::Reply: BorshSchema,
    {
        let (kind, shape) = borsh::<M>(self.definitions);
        self.shapes.insert(kind, shape);
    }
}

fn tree_method<M: Method>() -> (&'static str, Shape)
where
    M::Request: DeserializeOwned,
    M::Reply: DeserializeOwned,
{
    let mut tracer = tracer();
    let shape = Shape {
        target: M::TARGET,
        request: format!("{:?}", trace::<M::Request>(&mut tracer)),
        reply: format!("{:?}", trace::<M::Reply>(&mut tracer)),
        borsh: false,
    };
    (M::KIND, shape)
}

pub(super) fn shapes() -> (BTreeMap<&'static str, Shape>, Definitions) {
    use methods::*;
    let mut definitions = Definitions::new();
    let d = &mut definitions;
    let mut shapes: BTreeMap<&str, Shape> = [
        borsh::<Query<P>>(d),
        borsh::<Tells<P>>(d),
        borsh::<Submit<P>>(d),
        borsh::<Changes<P>>(d),
        tree_method::<HostWidget>(),
        borsh::<HostMethods>(d),
        borsh::<Watch<P>>(d),
    ]
    .into();
    each_listed(&mut Borsh {
        definitions: d,
        shapes: &mut shapes,
    });
    former::each_listed(&mut Borsh {
        definitions: d,
        shapes: &mut shapes,
    });
    let kinds: BTreeSet<&str> = shapes.keys().copied().collect();
    let all: BTreeSet<&str> = ALL.iter().chain(former::ALL).copied().collect();
    assert_eq!(kinds, all, "one line per method in ALL");
    (shapes, definitions)
}

fn formers() -> BTreeSet<(&'static str, &'static str)> {
    use methods::former::{self, HostId, OpCatalogPut, OpCorePut, SoundPlay};
    use methods::{FramingGiven, LinkPlace, LinkVisit, Tells, Visit, WatchSlotShowingFrom};
    use node_wire::{CatalogAsk, tells};

    fn of<M: Method>(ask: M::Request) -> (&'static str, &'static str) {
        let former = M::former(&M::encode_request(&ask));
        let former = former.unwrap_or_else(|| panic!("no older host is asked for {}", M::KIND));
        (M::KIND, former.kind)
    }
    let visit = |place| Visit::to("duck://pond", place);
    let page = || CatalogAsk {
        after: None,
        limit: 1,
    };
    let formers: BTreeSet<_> = [
        of::<LinkVisit>(visit(LinkPlace::Here)),
        of::<LinkVisit>(Visit {
            origin: Some(1),
            ..visit(LinkPlace::Here)
        }),
        of::<LinkVisit>(visit(LinkPlace::Window)),
        of::<LinkVisit>(visit(LinkPlace::Beside)),
        of::<FramingGiven>(()),
        of::<WatchSlotShowingFrom>(()),
        of::<Tells<tells::Network>>(()),
        of::<Tells<tells::SlowBlocks>>(Default::default()),
        of::<Tells<tells::Storage>>(Default::default()),
        of::<Tells<tells::Traffic>>(Default::default()),
        of::<Tells<tells::Catalog>>(page()),
        of::<Tells<tells::Pack>>(page()),
        of::<Tells<tells::Core>>(()),
        of::<Tells<tells::CoreSource>>(()),
    ]
    .into();
    let asked: BTreeSet<&str> = formers.iter().map(|(_, former)| *former).collect();
    let never_asked = [
        HostId::KIND,
        OpCatalogPut::KIND,
        OpCorePut::KIND,
        SoundPlay::KIND,
    ];
    let all = former::ALL.iter().copied();
    let all: BTreeSet<&str> = all.filter(|kind| !never_asked.contains(kind)).collect();
    assert_eq!(asked, all, "an ask for each former name");
    formers
}

fn schema() -> String {
    let (shapes, definitions) = shapes();
    let (tree, style) = tree();
    let mut text = String::from("# methods: kind, target, request -> reply\n");
    for (kind, shape) in &shapes {
        let codec = if shape.borsh { "" } else { " tree" };
        writeln!(
            text,
            "{kind} {:?} {} -> {}{codec}",
            shape.target, shape.request, shape.reply
        )
        .unwrap();
    }
    text.push_str("\n# former: asked first -> what a host that refuses it is asked by\n");
    for (kind, former) in formers() {
        writeln!(text, "{kind} -> {former}").unwrap();
    }
    text.push_str("\n# bodies: every definition the methods reach, its fields in order\n");
    for (declaration, definition) in &definitions {
        writeln!(text, "{declaration} = {definition:?}").unwrap();
    }
    text.push_str(
        "\n# tree: MessagePack by position (a struct its fields in this order, \
         a variant its index), every container by name\n",
    );
    render(&mut text, &tree);
    text.push_str(
        "\n# style: what a table entry holds, a bitmap of each refinement's fields \
         in this order and then the ones set\n",
    );
    render(&mut text, &style);
    text.push_str("\n# notifier: what its tick takes -> what it answers\n");
    let mut notifier = Definitions::new();
    <Vec<view_wire::notifier::Answer>>::add_definitions_recursively(&mut notifier);
    view_wire::notifier::Turn::add_definitions_recursively(&mut notifier);
    writeln!(
        text,
        "tick {} -> {}",
        <Vec<view_wire::notifier::Answer>>::declaration(),
        view_wire::notifier::Turn::declaration()
    )
    .unwrap();
    for (declaration, definition) in &notifier {
        writeln!(text, "{declaration} = {definition:?}").unwrap();
    }
    text.push_str("\n# manifest: one line each, in order\n");
    for line in view_wire::manifest::LINES {
        writeln!(text, "{line}").unwrap();
    }
    text.push_str("\n# refusals: every code a host refuses a method with\n");
    for code in methods::refusal::ALL {
        writeln!(text, "{code}").unwrap();
    }
    text
}

fn render(text: &mut String, registry: &Registry) {
    let fields = |text: &mut String, fields: &[Named<Format>], indent: &str| {
        for field in fields {
            writeln!(text, "{indent}{}: {:?}", field.name, field.value).unwrap();
        }
    };
    for (name, container) in registry {
        match container {
            ContainerFormat::Struct(named) => {
                writeln!(text, "{name} struct").unwrap();
                fields(text, named, "  ");
            }
            ContainerFormat::Enum(variants) => {
                writeln!(text, "{name} enum").unwrap();
                for (index, variant) in variants {
                    match &variant.value {
                        VariantFormat::Struct(named) => {
                            writeln!(text, "  {index} {} struct", variant.name).unwrap();
                            fields(text, named, "    ");
                        }
                        value => writeln!(text, "  {index} {}: {value:?}", variant.name).unwrap(),
                    }
                }
            }
            other => writeln!(text, "{name} {other:?}").unwrap(),
        }
    }
}

#[test]
fn no_bytes_cross_as_an_array_of_integers() {
    let (tree, style) = tree();
    let mut arrays = Vec::new();
    for (name, container) in tree.iter().chain(&style) {
        container
            .visit(&mut |format| {
                if let Format::Seq(content) | Format::TupleArray { content, .. } = format
                    && **content == Format::U8
                {
                    arrays.push(name.as_str());
                }
                Ok(())
            })
            .unwrap();
    }
    assert!(
        arrays.is_empty(),
        "bytes that cross as an array of integers, in {arrays:?}: \
         mark the field `#[serde(with = \"crate::codec::bin\")]`"
    );
}

const MESSAGE: &str = "the wire's shape changed: if intended, regenerate with \
     WIRE_GOLDEN_WRITE=1";

#[test]
fn the_wire_has_the_committed_shape() {
    let path = golden("schema.txt");
    let built = schema();
    if std::env::var_os("WIRE_GOLDEN_WRITE").is_some() {
        std::fs::write(&path, &built).unwrap();
        return;
    }
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}; {MESSAGE}", path.display()));
    if let Some((line, (was, is))) = committed
        .lines()
        .zip(built.lines())
        .enumerate()
        .find(|(_, (was, is))| was != is)
    {
        panic!(
            "{MESSAGE} (schema.txt line {}: `{was}` is now `{is}`)",
            line + 1
        );
    }
    assert!(committed == built, "{MESSAGE} (schema.txt grew or shrank)");
}

#[test]
fn the_shape_names_every_name_on_the_wire() {
    let hashed = schema();
    let (tree, style) = tree();
    let mut names: BTreeSet<&str> = methods::ALL.iter().copied().collect();
    for (name, container) in tree.iter().chain(&style) {
        names.insert(name);
        match container {
            ContainerFormat::Struct(fields) => names.extend(fields.iter().map(|f| f.name.as_str())),
            ContainerFormat::Enum(variants) => {
                for variant in variants.values() {
                    names.insert(&variant.name);
                    if let VariantFormat::Struct(fields) = &variant.value {
                        names.extend(fields.iter().map(|f| f.name.as_str()));
                    }
                }
            }
            _ => {}
        }
    }
    let missing: Vec<_> = names
        .into_iter()
        .filter(|name| !hashed.contains(name))
        .collect();
    assert!(missing.is_empty(), "schema.txt does not name {missing:?}");
}
