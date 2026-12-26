use super::*;

#[path = "tests/korean.rs"]
mod korean;

const EXAMPLES: &[(&str, &str)] = &[
    (
        "flowchart",
        "flowchart LR\n  A[Start] --> B{Is it?}\n  B -->|Yes| C[OK]\n  B -->|No| D[End]",
    ),
    (
        "state",
        "stateDiagram-v2\n  [*] --> Still\n  Still --> Moving\n  Moving --> [*]",
    ),
    (
        "sequence",
        "sequenceDiagram\n  Alice->>Bob: Hello Bob\n  loop Every minute\n    Bob-->>Alice: Hi\n  end",
    ),
    (
        "class",
        "classDiagram\n  Animal <|-- Duck\n  Animal : +int age\n  Duck : +swim()",
    ),
    (
        "er",
        "erDiagram\n  CUSTOMER ||--o{ ORDER : places\n  ORDER ||--|{ LINE-ITEM : contains",
    ),
    (
        "requirement",
        "requirementDiagram\n  requirement test_req {\n    id: 1\n    text: the test text.\n    risk: high\n    verifymethod: test\n  }\n  element test_entity {\n    type: simulation\n  }\n  test_entity - satisfies -> test_req",
    ),
    ("pie", "pie title Pets\n  \"Dogs\" : 386\n  \"Cats\" : 85"),
    (
        "timeline",
        "timeline\n  title History\n  2002 : LinkedIn\n  2004 : Facebook",
    ),
    (
        "kanban",
        "kanban\n  Todo\n    [Write the spec]\n  Done\n    [Ship it]",
    ),
    (
        "gantt",
        "gantt\n  title A plan\n  dateFormat YYYY-MM-DD\n  section One\n  Task a :a1, 2026-01-01, 3d\n  Task b :after a1, 2d",
    ),
    (
        "gitgraph",
        "gitGraph\n  commit\n  branch develop\n  checkout develop\n  commit\n  checkout main\n  merge develop",
    ),
    (
        "xychart",
        "xychart-beta\n  title \"Sales\"\n  x-axis [jan, feb, mar]\n  y-axis \"Revenue\" 0 --> 100\n  bar [10, 50, 80]",
    ),
    ("mindmap", "mindmap\n  root((Root))\n    One\n    Two"),
    ("sankey", "sankey-beta\nA,B,10\nA,C,5"),
    (
        "packet",
        "packet-beta\n  0-15: \"Source Port\"\n  16-31: \"Destination Port\"",
    ),
    (
        "quadrant",
        "quadrantChart\n  title Reach\n  x-axis Low --> High\n  y-axis Low --> High\n  Campaign A: [0.3, 0.6]",
    ),
    (
        "journey",
        "journey\n  title My day\n  section Work\n    Make tea: 5: Me",
    ),
    ("block", "block-beta\n  columns 2\n  a b"),
    (
        "c4",
        "C4Context\n  title A system\n  Person(user, \"User\")\n  System(app, \"App\")\n  Rel(user, app, \"Uses\")",
    ),
    (
        "architecture",
        "architecture-beta\n  service db(database)[Database]\n  service api(server)[API]\n  db:L -- R:api",
    ),
    (
        "venn",
        "venn-beta\n  title Overlap\n  set A:30\n  set B:20\n  union A,B:8",
    ),
    (
        "radar",
        "radar-beta\naxis A[\"Speed\"], B[\"Power\"], C[\"Range\"]\ncurve x{1,2,3}",
    ),
    (
        "treeView",
        "treeView-beta\n    root\n        child1\n        child2",
    ),
    (
        "ishikawa",
        "ishikawa-beta\n    Problem\n    Cat A\n        Cause 1\n    Cat B\n        Cause 2",
    ),
    (
        "treemap",
        "treemap\n    \"Root\"\n        \"A\": 60\n        \"B\": 40",
    ),
];

fn told_sizes(runs: &[Run], sizes: &mut Sizes) {
    for run in runs {
        let lines = run.text.split('\n').count() as f32;
        let letters = run.text.split('\n').map(|line| line.chars().count());
        let widest = letters.max().unwrap_or(0) as f32;
        sizes.insert(
            run.clone(),
            TextSize {
                width: widest * f32::from_bits(run.size_bits) * 0.6,
                height: lines * f32::from_bits(run.size_bits) * 1.6,
            },
        );
    }
}

fn measured(source: &str) -> Laid {
    let theme = mermaid::Theme::light();
    let mut sizes = Sizes::new();
    match lay_out(source, &theme, &sizes) {
        Laid::Missing(runs) => {
            told_sizes(&runs, &mut sizes);
            lay_out(source, &theme, &sizes)
        }
        laid => laid,
    }
}

#[test]
fn every_kind_draws_once_the_labels_it_measures_are_told() {
    let theme = mermaid::Theme::light();
    assert_eq!(EXAMPLES.len(), 25, "rusty-mermaid 0.2.0 reads 25 kinds");
    for (kind, source) in EXAMPLES {
        let mut sizes = Sizes::new();
        if let Laid::Missing(runs) = lay_out(source, &theme, &sizes) {
            told_sizes(&runs, &mut sizes);
        }
        match lay_out(source, &theme, &sizes) {
            Laid::Drawn(drawing) => {
                assert!(!drawing.pieces.is_empty(), "{kind} draws nothing");
                assert!(drawing.width > 0., "{kind}: {drawing:?}");
                assert!(drawing.height > 0., "{kind}: {drawing:?}");
            }
            other => panic!("{kind}: measured, it draws: {other:?}"),
        }
    }
}

#[test]
fn every_kinds_boxes_are_painted_where_its_scene_centers_them() {
    let theme = mermaid::Theme::light();
    for (kind, source) in EXAMPLES {
        let mut sizes = Sizes::new();
        if let Laid::Missing(runs) = lay_out(source, &theme, &sizes) {
            told_sizes(&runs, &mut sizes);
        }
        let measuring = Measuring {
            sizes: &sizes,
            missing: RefCell::default(),
        };
        let scene = rusty_mermaid_diagrams::render_to_scene_with(source, &theme, &measuring)
            .unwrap_or_else(|error| panic!("{kind}: {error}"));
        for element in scene.elements() {
            let Primitive::Rect { bbox, .. } = &element.primitive else {
                continue;
            };
            let mut pieces = Vec::new();
            draw(&element.primitive, Affine::IDENTITY, &theme, &mut pieces);
            for piece in pieces {
                let Piece::Shape(boxed) = piece else {
                    continue;
                };
                let across = boxed.origin[0] + boxed.size[0] / 2. - bbox.x as f32;
                let down = boxed.origin[1] + boxed.size[1] / 2. - bbox.y as f32;
                assert!(
                    across.abs() < 1e-3 && down.abs() < 1e-3,
                    "{kind}: {bbox:?} painted at {boxed:?}"
                );
            }
        }
    }
}

fn framed(source: &str) -> (mermaid::Scene, Drawing) {
    let theme = mermaid::Theme::light();
    let mut sizes = Sizes::new();
    if let Laid::Missing(runs) = lay_out(source, &theme, &sizes) {
        told_sizes(&runs, &mut sizes);
    }
    let measuring = Measuring {
        sizes: &sizes,
        missing: RefCell::default(),
    };
    let scene = rusty_mermaid_diagrams::render_to_scene_with(source, &theme, &measuring)
        .unwrap_or_else(|error| panic!("{source}: {error}"));
    let drawing = Drawing::of(&scene, &theme);
    (scene, drawing)
}

#[test]
fn a_drawings_frame_holds_the_whole_outline_of_the_box_that_ends_its_scene() {
    let (scene, drawing) = framed("flowchart LR\n  A[Start] --> B[End]");
    let ends = drawing.pieces.iter().filter_map(|piece| match piece {
        Piece::Shape(Boxed { origin, size, .. }) => Some(origin[0] + size[0]),
        Piece::Label(_) => None,
    });
    let last = ends.fold(0., f32::max);
    assert!(
        last > scene.width as f32,
        "its outline ends past the scene: {last} of {}",
        scene.width
    );
    let end = drawing.from[0] + drawing.width;
    assert!(last <= end + 1e-3, "{last} of {end}");
}

#[test]
fn a_wide_line_inside_a_drawing_leaves_its_frame_as_the_scene_is() {
    for source in [
        "sankey-beta\nA,B,10\nA,C,5",
        "sankey-beta\nA,B,10",
        "flowchart LR\n  A --> B\n  linkStyle 0 stroke-width:60px",
    ] {
        let (scene, drawing) = framed(source);
        let outline = 2.;
        let (wider, taller) = (
            drawing.width - scene.width as f32,
            drawing.height - scene.height as f32,
        );
        assert!((0. ..=outline).contains(&wider), "{source}: {wider}");
        assert!((0. ..=outline).contains(&taller), "{source}: {taller}");
    }
}

#[test]
fn only_labels_never_measured_are_asked() {
    let theme = mermaid::Theme::light();
    let mut sizes = Sizes::new();
    let Laid::Missing(first) = lay_out("flowchart LR\n  A[Start] --> B[End]", &theme, &sizes)
    else {
        panic!("a first layout measures")
    };
    told_sizes(&first, &mut sizes);
    let Laid::Missing(second) = lay_out("flowchart LR\n  A[Start] --> C[Later]", &theme, &sizes)
    else {
        panic!("a new label is measured")
    };
    let words: Vec<&str> = second.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(words, ["Later"]);
}

#[test]
fn a_label_is_measured_as_the_words_it_draws() {
    let theme = mermaid::Theme::light();
    let Laid::Missing(runs) = lay_out(
        "flowchart LR\n  A[\"**Bold** words\"]",
        &theme,
        &Sizes::new(),
    ) else {
        panic!("a first layout measures")
    };
    assert!(runs.iter().all(|run| !run.text.contains("**")), "{runs:?}");
}

#[test]
fn a_flowchart_joins_every_node_on_each_side_of_an_ampersand() {
    let source = "flowchart LR\n  A & B --> C & D --> E";
    let diagram = rusty_mermaid_diagrams::flowchart::parser::parse(source)
        .unwrap_or_else(|error| panic!("{error}"));
    let edges: Vec<String> = diagram
        .edges
        .iter()
        .map(|edge| format!("{}{}", edge.src, edge.dst))
        .collect();
    assert_eq!(edges.join(" "), "AC AD BC BD CE DE");
    let theme = mermaid::Theme::light();
    let source = "flowchart TD\n  A[Start] --> B[One]&C[Two] -.-> D[End]";
    let mut sizes = Sizes::new();
    if let Laid::Missing(runs) = lay_out(source, &theme, &sizes) {
        told_sizes(&runs, &mut sizes);
    }
    match lay_out(source, &theme, &sizes) {
        Laid::Drawn(drawing) => assert!(!drawing.pieces.is_empty(), "{drawing:?}"),
        other => panic!("measured, it draws: {other:?}"),
    }
}

#[test]
fn a_source_no_kind_reads_fails_in_the_parsers_words() {
    let failed = lay_out("not a diagram", &mermaid::Theme::light(), &Sizes::new());
    assert!(
        matches!(&failed, Laid::Failed(words) if !words.is_empty()),
        "{failed:?}"
    );
}
