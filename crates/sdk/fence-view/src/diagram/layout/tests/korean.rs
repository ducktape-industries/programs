//! Sources written in Korean: every kind draws its names and labels whole, says which line it cannot
//! read, and stops on no letter, since a letter is not one byte and a panic takes the page down.
use super::*;

struct Case {
    kind: &'static str,
    source: &'static str,
    labels: &'static [&'static str],
    /// A line this kind cannot read; `None` where every line names something.
    unread: Option<&'static str>,
}

const CASES: &[Case] = &[
    Case {
        kind: "flowchart",
        source: "flowchart LR\n  시작[\"시작 🚀\"] --> 확인{맞나요?}\n  확인 -->|네| 끝-1\n  subgraph 묶음 하나\n    끝-1\n  end\n  classDef 강조 fill:#f9f\n  class 시작 강조",
        labels: &["시작 🚀", "맞나요?", "네", "끝-1", "묶음 하나"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "state",
        source: "stateDiagram-v2\n  state \"한쪽만 지지함 🚀\" as One\n  state 묶음 {\n    대기 --> 진행\n  }\n  [*] --> One\n  One --> 묶음 : 다음으로\n  note right of One : 메모 하나\n  끝남 : 다 끝남",
        labels: &[
            "한쪽만 지지함 🚀",
            "대기",
            "진행",
            "다음으로",
            "메모 하나",
            "다 끝남",
        ],
        unread: Some("하나 -- 둘"),
    },
    Case {
        kind: "sequence",
        source: "sequenceDiagram\n  participant 고객 as 우리 고객\n  고객->>가게-본점: 주문할게요 🚀\n  loop 날마다\n    가게-본점-->>고객: 여기요\n  end\n  Note over 고객: 메모 하나",
        labels: &[
            "우리 고객",
            "가게-본점",
            "주문할게요 🚀",
            "날마다",
            "여기요",
            "메모 하나",
        ],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "class",
        source: "classDiagram\n  동물 <|-- 오리 : 물려받음\n  동물 : +int 나이\n  class 오리[\"집오리 🚀\"]\n  오리 : +헤엄()",
        labels: &["동물", "집오리 🚀", "물려받음", "+int 나이", "+헤엄()"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "er",
        source: "erDiagram\n  고객 ||--o{ 주문 : 넣는다\n  주문 {\n    string 이름 PK \"메모 🚀\"\n  }",
        labels: &["고객", "주문", "넣는다", "이름"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "requirement",
        source: "requirementDiagram\n  requirement 첫 요구 {\n    id: 1\n    text: 페이지는 꺼지지 않는다 🚀\n  }\n  element 화면 {\n    type: 그림\n  }\n  화면 - satisfies -> 첫 요구",
        labels: &["첫 요구", "화면"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "pie",
        source: "pie title 반려동물 🚀\n  \"강아지\" : 386\n  \"고양이\" : 85",
        labels: &["반려동물 🚀", "강아지", "고양이"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "timeline",
        source: "timeline\n  title 지난 일\n  올해 : 시작했다 🚀",
        labels: &["지난 일", "올해", "시작했다 🚀"],
        unread: None,
    },
    Case {
        kind: "kanban",
        source: "kanban\n  할 일\n    [명세 쓰기 🚀]\n  끝난 일\n    [내보내기]",
        labels: &["할 일", "명세 쓰기 🚀", "끝난 일", "내보내기"],
        unread: None,
    },
    Case {
        kind: "gantt",
        source: "gantt\n  title 계획\n  dateFormat YYYY-MM-DD\n  section 하나\n  첫 일 :a1, 2026-01-01, 3일\n  다음 일 🚀 :after a1, 2d",
        labels: &["계획", "하나", "첫 일", "다음 일 🚀"],
        unread: None,
    },
    Case {
        kind: "gitgraph",
        source: "gitGraph\n  commit id: \"첫 커밋 🚀\"\n  branch 개발\n  checkout 개발\n  commit\n  checkout main\n  merge 개발",
        labels: &["첫 커밋 🚀", "개발"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "xychart",
        source: "xychart-beta\n  title \"매출 🚀\"\n  x-axis [일월, 이월]\n  y-axis \"번 돈\" 0 --> 100\n  bar [10, 50]",
        labels: &["매출 🚀", "일월", "이월"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "mindmap",
        source: "mindmap\n  뿌리 🚀\n    하나\n    [둘]",
        labels: &["뿌리 🚀", "하나", "둘"],
        unread: None,
    },
    Case {
        kind: "sankey",
        source: "sankey-beta\n입구,출구,10\n입구,\"옆문 🚀\",5",
        labels: &["입구", "출구", "옆문 🚀"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "packet",
        source: "packet-beta\n  0-15: \"보내는 곳\"\n  16-31: \"받는 곳 🚀\"",
        labels: &["보내는 곳", "받는 곳 🚀"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "quadrant",
        source: "quadrantChart\n  title 얼마나 닿나\n  x-axis 낮음 --> 높음\n  y-axis 적음 --> 많음\n  quadrant-1 넓히기\n  광고 🚀: [0.3, 0.6]",
        labels: &[
            "얼마나 닿나",
            "낮음",
            "높음",
            "적음",
            "많음",
            "넓히기",
            "광고 🚀",
        ],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "journey",
        source: "journey\n  title 나의 하루\n  section 일\n    차 끓이기 🚀: 5: 나",
        labels: &["나의 하루", "일", "차 끓이기 🚀"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "block",
        source: "block-beta\n  columns 2\n  가[\"왼쪽 🚀\"]\n  나\n  가 --> 나",
        labels: &["왼쪽 🚀", "나"],
        unread: None,
    },
    Case {
        kind: "c4",
        source: "C4Context\n  title 우리 시스템\n  Person(사람, \"쓰는 사람 🚀\")\n  System(앱, \"앱 하나\")\n  Rel(사람, 앱, \"쓴다\")",
        labels: &["우리 시스템", "쓰는 사람 🚀", "앱 하나", "쓴다"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "architecture",
        source: "architecture-beta\n  service 창고(database)[자료 창고 🚀]\n  service 문(server)[앞문]\n  창고:L -- R:문",
        labels: &["자료 창고 🚀", "앞문"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "venn",
        source: "venn-beta\n  title 겹침\n  set 가[\"첫째 🚀\"]:30\n  set 나:20\n  union 가,나[\"같이\"]:8",
        labels: &["겹침", "첫째 🚀", "나", "같이"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "radar",
        source: "radar-beta\ntitle 견줌\naxis 가[\"빠르기 🚀\"], 나[\"힘\"], 다[\"거리\"]\ncurve 하나[\"첫째\"]{1,2,3}\ncurve 둘[\"둘째\"]{3,2,1}",
        labels: &["견줌", "빠르기 🚀", "힘", "거리", "첫째", "둘째"],
        unread: Some("한 줄을 읽지 못한다"),
    },
    Case {
        kind: "treeView",
        source: "treeView-beta\n    뿌리\n        하나 🚀\n        둘",
        labels: &["뿌리", "하나 🚀", "둘"],
        unread: None,
    },
    Case {
        kind: "ishikawa",
        source: "ishikawa-beta\n    늦어짐\n    사람\n        손이 모자람 🚀\n    도구\n        느린 빌드",
        labels: &["늦어짐", "사람", "손이 모자람 🚀", "도구", "느린 빌드"],
        unread: None,
    },
    Case {
        kind: "treemap",
        source: "treemap\n    \"모두\"\n        \"하나 🚀\": 60\n        \"둘\": 40",
        labels: &["모두", "하나 🚀", "둘"],
        unread: None,
    },
];

fn gather(primitive: &Primitive, words: &mut Vec<String>) {
    match primitive {
        Primitive::Text { content, .. } => words.push(content.clone()),
        Primitive::Group { children, .. } => {
            for child in children {
                gather(child, words);
            }
        }
        _ => {}
    }
}

/// The words a source draws, one string per label.
fn words(source: &str) -> Vec<String> {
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
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
    let mut words = Vec::new();
    for element in scene.elements() {
        gather(&element.primitive, &mut words);
    }
    words
}

fn says_unread(source: &str, line: usize, text: &str) {
    let wanted = format!("on line {line}: \"{text}\"");
    match measured(source) {
        Laid::Failed(why) => assert!(why.ends_with(&wanted), "{why}, not {wanted}\n{source}"),
        other => panic!("{text} is read: {other:?}\n{source}"),
    }
}

#[test]
fn every_kind_draws_korean_names_and_labels_whole() {
    let kinds: Vec<&str> = CASES.iter().map(|case| case.kind).collect();
    let examples: Vec<&str> = EXAMPLES.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds, examples, "each kind has a source in Korean");
    for case in CASES {
        let drawn = words(case.source);
        for label in case.labels {
            assert!(
                drawn.iter().any(|word| word.contains(label)),
                "{}: {label} is not in {drawn:?}",
                case.kind
            );
        }
        assert!(matches!(measured(case.source), Laid::Drawn(_)));
    }
}

#[test]
fn the_state_diagram_that_took_a_page_down_draws_every_label() {
    let source = "stateDiagram-v2\n  state \"한쪽만 지지함\" as One\n  state \"서로 다른 안을 지지함\" as Differ\n  state \"합의됨\" as Agreed\n  state \"거절됨\" as Declined\n  state \"상대에게 닿지 못함\" as Unreached\n  [*] --> One\n  One --> Differ: 다른 쪽이 다른 안을 지지\n  One --> Agreed: 다른 쪽도 지지\n  Differ --> Agreed\n  One --> Declined\n  One --> Unreached\n  Agreed --> [*]";
    let drawn = words(source);
    for label in [
        "한쪽만 지지함",
        "서로 다른 안을 지지함",
        "합의됨",
        "거절됨",
        "상대에게 닿지 못함",
        "다른 쪽이 다른 안을 지지",
    ] {
        assert!(drawn.iter().any(|word| word == label), "{label}: {drawn:?}");
    }
    assert!(!drawn.iter().any(|word| word == "One"), "{drawn:?}");
}

#[test]
fn an_edges_words_are_read_whole_and_drawn_without_their_quotes() {
    let source = "flowchart LR\n  subgraph 묶음[\"한 묶음\"]\n    가 -- \"git-remote-duck, https\" --> 나(\"둥근 것\")\n  end\n  나 -- 하나-둘 --> 다\n  다 -. v1.0 .-> 라\n  라 == \"a=b\" ==> 마\n  마 -->|\"그 다음\"| 가";
    let drawn = words(source);
    for label in [
        "한 묶음",
        "git-remote-duck, https",
        "둥근 것",
        "하나-둘",
        "v1.0",
        "a=b",
        "그 다음",
    ] {
        assert!(drawn.iter().any(|word| word == label), "{label}: {drawn:?}");
    }
}

#[test]
fn a_line_no_rule_reads_is_named_and_never_dropped() {
    for case in CASES {
        let Some(unread) = case.unread else { continue };
        let lines = case.source.lines().count();
        says_unread(&format!("{}\n  {unread}\n", case.source), lines + 1, unread);
        let (header, body) = case.source.split_once('\n').unwrap_or_default();
        says_unread(&format!("{header}\n\n  {unread}\n{body}"), 3, unread);
    }
}

#[test]
fn a_line_inside_a_block_is_named_by_its_own_number() {
    says_unread(
        "stateDiagram-v2\n  state 묶음 {\n    대기 --> 진행\n    하나 -> 둘\n  }",
        4,
        "하나 -> 둘",
    );
    says_unread(
        "sequenceDiagram\n  loop 날마다\n    alt 맞으면\n      읽지 못한다\n    end\n  end",
        4,
        "읽지 못한다",
    );
    says_unread(
        "classDiagram\n  namespace 동물원 {\n    class 오리\n    읽지 못한다\n  }",
        4,
        "읽지 못한다",
    );
    says_unread(
        "requirementDiagram\n  requirement 하나 {\n    모르는 값: 1\n  }",
        3,
        "모르는 값: 1",
    );
    says_unread(
        "%%{init: {'theme': 'dark'}}%%\nflowchart LR\n  subgraph 묶음\n    가[닫히지 않음 --> 나\n  end",
        4,
        "가[닫히지 않음 --> 나",
    );
}

#[test]
fn a_body_ends_at_its_brace_on_any_line() {
    let drawn = words("classDiagram\n  class 오리 { +int 나이 }\n  오리 --> 연못");
    assert_eq!(drawn, ["오리", "+int 나이", "연못"]);
    let drawn = words("erDiagram\n  주문 { string 이름 }\n  고객 ||--o{ 주문 : 넣는다");
    for label in ["고객", "string 이름", "넣는다"] {
        assert!(drawn.iter().any(|word| word == label), "{label}: {drawn:?}");
    }
    says_unread(
        "classDiagram\n  동물 --> 오리\n  class 오리 {\n    +int 나이\n  오리 --> 연못",
        3,
        "class 오리 {",
    );
    says_unread(
        "erDiagram\n  고객 ||--o{ 주문 : 넣는다\n  주문 {\n    string 이름",
        3,
        "주문 {",
    );
    says_unread(
        "erDiagram\n  주문 {\n    string 이름\n  고객 ||--o{ 주문 : 넣는다",
        4,
        "고객 ||--o{ 주문 : 넣는다",
    );
}

#[test]
fn a_value_nobody_can_read_is_its_lines_error() {
    for (above, unread, below) in [
        (
            "xychart-beta\n  x-axis [가, 나, 다]",
            "bar [10, 5O, 30]",
            "",
        ),
        ("xychart-beta", "y-axis \"번 돈\" 0 --> 많이", "bar [1, 2]"),
        ("radar-beta\n  axis 가, 나", "curve 하나{1, 둘}", ""),
        ("radar-beta\n  axis 가, 나", "curve 하나{가: 1, 다: 2}", ""),
        ("erDiagram\n  주문 {", "string 이름 XK", "}"),
        (
            "requirementDiagram\n  requirement 하나 {",
            "risk: 조금",
            "}",
        ),
        (
            "requirementDiagram\n  requirement 하나 {",
            "verifymethod: 눈으로",
            "}",
        ),
        ("block-beta", "columns 둘", "가"),
        ("block-beta\n  가", "space:많이", "나"),
        ("block-beta", "가:넓게", ""),
        ("block-beta\n  가", "end", ""),
        (
            "flowchart LR\n  가 --> 나",
            "linkStyle 0,,1 stroke:#f00",
            "",
        ),
        ("gantt", "첫 일 :a1, 언젠가, 3d", ""),
        ("gantt", "마감 :vert, v1, 2024-01-15, 0d", ""),
        (
            "gantt",
            "dateFormat Do MMMM YYYY",
            "첫 일 :1st January 2024, 5d",
        ),
        ("gantt", "dateFormat YYYY-[W]WW", "첫 일 :2024-W01, 5d"),
        ("gitGraph", "commit kind: 1", ""),
        ("venn-beta", "set 가:많이", ""),
        ("treemap\n  \"모두\"", "\"하나\": 많이", ""),
        ("%% 메모", "C4Nothing", ""),
        ("%% 메모", "blocks", ""),
    ] {
        let line = above.lines().count() + 1;
        says_unread(&format!("{above}\n  {unread}\n  {below}"), line, unread);
    }
}

#[test]
fn every_line_of_a_list_or_a_tree_is_drawn() {
    for (source, labels) in [
        (
            "radar-beta\n  axis 가, 나\n  axis 다, 라\n  curve 하나{1, 2, 3, 4}",
            ["가", "나", "다", "라"],
        ),
        (
            "block-beta\n  columns 3\n  가 나[\"둘\"]:2\n  space:99999999999\n  block:묶음\n    다\n  end\n  라",
            ["가", "둘", "다", "라"],
        ),
        (
            "treeView-beta\n  가\n       나\n     다\n      라",
            ["가", "나", "다", "라"],
        ),
        (
            "treemap\n  \"가\"\n       \"나\": 1\n     \"다\"\n      \"라\": 2",
            ["가", "나", "다", "라"],
        ),
        (
            "ishikawa-beta\n  가\n  나\n       다\n     라",
            ["가", "나", "다", "라"],
        ),
        (
            "mindmap\n  가\n       나\n     다\n      라",
            ["가", "나", "다", "라"],
        ),
    ] {
        let drawn = words(source);
        for label in labels {
            assert!(
                drawn.iter().any(|word| word.contains(label)),
                "{label}: {drawn:?}\n{source}"
            );
        }
    }
}

/// Mermaid reads each of these; a line that only names a click, a style or a setting is read past.
#[test]
fn what_mermaid_reads_is_not_an_error() {
    for source in [
        "flowchart LR\n  A-->B-->C;\n  a-b---c\n  v1.0==>B",
        "flowchart LR\n  A:::one --> B\n  classDef one,two fill:#fff,stroke-dasharray:5,5;\n  style A,B fill:#fff",
        "flowchart LR\n  A[/\"a/b\"/] --> B[\\1/2 되는 날/]\n  click A callback \"설명\"\n  click B href \"https://example.com\" _blank\n  click --> A\n  linkStyle 0,1 stroke:#f00",
        "C4Deployment\n  Deployment_Node(n, \"서버\", $tags=\"v1\") {\n    Container(a, \"하나\", , \"설명, 길게\")\n  }",
        "block-beta\n  columns auto\n  a((\"가\")) space b<[\"나\"]>(right) c{{\"다\"}}\n  a -- \"간다\" --> b\n  b --- c\n  c -.-> a\n  a ~~~ c\n  classDef hot fill:#f00\n  class a hot\n  style b fill:#fff",
        "gantt\n  dateFormat DD/MM/YYYY\n  첫 일 :a1, 03/02/2026, 3d\n  다음 일 :crit, after a1, 1w\n  click a1 call 연다()",
        "stateDiagram-v2\n  state One\n  Two\n  Three:::hot --> Two:::hot\n  classDef hot fill:#f00\n  state gate [[fork]]\n  One --> gate",
        "stateDiagram-v2\n  state \"긴 이름\" as X\n  state X {\n    A --> B\n    --\n    C --> D\n  }",
        "stateDiagram-v2\n  # a comment\n  A --> B\n  click A \"https://example.com\"\n  hide empty description\n  scale 350 width\n  note \"떠 있는 메모\" as N1",
        "sequenceDiagram\n  autonumber\n  actor A as 가 나\n  create participant B\n  A->>B: hi\n  destroy B\n  B--xA: bye",
        "sequenceDiagram\n  box Purple 우리 편\n    participant A\n    participant B@{ \"type\": \"queue\" }\n  end\n  rect rgb(0, 0, 0)\n    A<<->>B: both ways\n  end\n  links A: {\"a\": \"b\"}\n  # done",
        "sequenceDiagram\n  par_over 함께\n    A->>B: x\n  and 또\n    B->>+A: y\n  end\n  critical 꼭\n    A-)B: z\n  option 아니면\n    A->B: w\n  end\n  NOTE LEFT OF A: 메모",
        "sequenceDiagram\n  alt 요청 -> 응답\n    end->>loop: 이름이 낱말과 같다\n  else 요청 --> 없음\n    A->>B: x\n  end",
        "classDiagram\n  class A~T~\n  A~T~ <|-- `이름 하나`\n  Bare\n  A-->B\n  click A href \"https://example.com\"\n  cssClass \"A\" hot\n  link A \"https://example.com\"",
        "erDiagram\n  \"고객 명부\" one to zero or more ORDER : 넣는다\n  p[사람]\n  A:::hot |o--|| B : x\n  class A hot\n  classDef hot fill:#f00\n  title 제목",
        "erDiagram\n  A {\n    string \"설명만 있다\"\n    int\n  }",
        "requirementDiagram\n  functionalRequirement \"첫 요구\" {\n    ID: 1\n    verifyMethod: Test\n  }\n  element 화면 {\n    Type: x\n    docRef: y\n  }",
        "gitGraph TB:\n  commit\n  branch \"새 가지\" order: 2\n  commit\n  checkout main\n  merge \"새 가지\" tag: \"v1\"",
        "architecture-beta\n  group g[묶음]\n  service a[하나] in g\n  service b\n  junction j in g\n  a:R <--> L:b\n  a{group}:T -[이름]- B:j",
        "C4Dynamic\n  Deployment_Node(n, \"서버\") {\n    Container(a, \"하나\")\n  }\n  RelIndex(1, a, n, \"쓴다\")\n  UpdateLayoutConfig($c4ShapeInRow=\"3\")",
        "pie showData\n  title 제목\n  '강아지' : 1",
        "quadrantChart\n  광고: [0.3, 0.6] radius: 12, color: #ff3300\n  일:::hot: [1, 0]\n  classDef hot color: #f00",
        "radar-beta\n  axis a, b\n  curve x{1, 2}, y{\n    2,\n    1\n  }\n  showLegend true",
        "journey\n  # 메모\n  title 하루\n  차: 3",
    ] {
        match measured(source) {
            Laid::Drawn(_) => {}
            other => panic!("{other:?}\n{source}"),
        }
    }
}

#[test]
fn a_date_or_an_end_in_any_form_read_here_draws_the_same_gantt() {
    for (form, plain) in [
        (
            "가드 :g1, 2024-01-01, until s1\n  다음 :2d\n  배포 :s1, 2024-01-06, 1d",
            "가드 :g1, 2024-01-01, 5d\n  다음 :2d\n  배포 :s1, 2024-01-06, 1d",
        ),
        ("가드 :g1, 2024-01-01, until s9", "가드 :g1, 2024-01-01, 1d"),
        (
            "dateFormat D MMM YYYY\n  하나 :1 Jan 2024, 2d\n  둘 :1 feb 2024, 2d",
            "하나 :2024-01-01, 2d\n  둘 :2024-02-01, 2d",
        ),
        (
            "dateFormat D MMMM YYYY hh:mm A\n  하나 :1 January 2024 09:30 AM, 2d",
            "하나 :2024-01-01, 2d",
        ),
        (
            "dateFormat X\n  하나 :a1, 1704067200, 2d\n  둘 :b1, 1706745600, 1706918400",
            "하나 :a1, 2024-01-01, 2d\n  둘 :b1, 2024-02-01, 2024-02-03",
        ),
        (
            "dateFormat x\n  하나 :a1, 1704067200000, 2d",
            "하나 :a1, 2024-01-01, 2d",
        ),
    ] {
        let [form, plain] = [form, plain].map(|lines| {
            let source = format!("gantt\n  {lines}");
            match measured(&source) {
                Laid::Drawn(drawing) => format!("{drawing:?}"),
                other => panic!("{other:?}\n{source}"),
            }
        });
        assert_eq!(form, plain);
    }
}

#[test]
fn every_tag_of_a_commit_is_drawn() {
    let drawn = words("gitGraph\n  commit tag: \"v1.0\" tag: \"최신\"");
    assert!(drawn.iter().any(|word| word == "v1.0, 최신"), "{drawn:?}");
}

#[test]
fn a_group_inside_itself_is_an_error_that_names_it() {
    for (source, group, line, text) in [
        (
            "flowchart LR\n  subgraph 묶음\n  subgraph 묶음\n    가\n  end\n  end",
            "묶음",
            2,
            "subgraph 묶음",
        ),
        (
            "flowchart LR\n  가 --> 나\n  subgraph 묶음[\"한 묶음\"]\n    묶음 --> 다\n  end",
            "묶음",
            3,
            "subgraph 묶음[\"한 묶음\"]",
        ),
        (
            "flowchart LR\n  subgraph 하나\n    가 --> 둘\n  end\n  subgraph 둘\n    나 --> 하나\n  end",
            "하나",
            2,
            "subgraph 하나",
        ),
    ] {
        let wanted = format!("\"{group}\" is inside itself on line {line}: \"{text}\"");
        match measured(source) {
            Laid::Failed(why) => assert!(why.ends_with(&wanted), "{why}, not {wanted}\n{source}"),
            other => panic!("{other:?}\n{source}"),
        }
    }
    let drawn = words("classDiagram\n  namespace 동물 {\n    class 동물\n    class 오리\n  }");
    assert_eq!(drawn.iter().filter(|word| *word == "동물").count(), 2);
}

/// Each source with a line written twice, and with each of its names written for each other one.
fn miswritten(source: &str) -> Vec<String> {
    let mut edits = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    for at in 1..lines.len() {
        let mut twice = lines.clone();
        twice.insert(at, lines[at]);
        edits.push(twice.join("\n"));
    }
    let names = source
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|name| !name.is_empty());
    let names: Vec<&str> = names.collect();
    for name in &names {
        let at = name.as_ptr() as usize - source.as_ptr() as usize;
        let (before, after) = (&source[..at], &source[at + name.len()..]);
        for other in &names {
            edits.push(format!("{before}{other}{after}"));
        }
    }
    edits
}

#[test]
fn no_name_or_line_written_again_stops_a_layout() {
    let sources = CASES.iter().map(|case| (case.kind, case.source));
    for (kind, source) in sources.chain(EXAMPLES.iter().copied()) {
        for edited in miswritten(source) {
            let laid = std::panic::catch_unwind(|| measured(&edited));
            assert!(laid.is_ok(), "{kind} stops on\n{edited}");
        }
    }
}

/// Each source cut short, with a letter put in and with one taken out, at every place it has one.
#[test]
fn no_letter_anywhere_stops_a_layout() {
    let sources = CASES.iter().map(|case| (case.kind, case.source));
    for (kind, source) in sources.chain(EXAMPLES.iter().copied()) {
        for (at, letter) in source.char_indices() {
            let (before, after) = source.split_at(at);
            let rest = &after[letter.len_utf8()..];
            for edited in [
                before.to_owned(),
                format!("{before}{rest}"),
                format!("{before}한{after}"),
                format!("{before}🚀{rest}"),
            ] {
                let laid = std::panic::catch_unwind(|| measured(&edited));
                assert!(laid.is_ok(), "{kind} stops on\n{edited}");
            }
        }
    }
}
