use super::*;
use store::sizes::Size;

const FRONT: &str = "+++\nmodel = \"opus\"\nmax_tokens = 8\n";

fn parsed(more: &str) -> Result<PromptConfig, Malformed> {
    PromptConfig::parse(format!("{FRONT}{more}+++\nPrompt.\n").as_bytes())
}

#[test]
fn sizes_parse_and_survive_every_rewrite_of_the_file() {
    let sizes = "[sizes.small]\nmodel = \"sonnet\"\n[sizes.middle]\nmodel = \"gpt\"\nprovider = \"openai\"\nmax_tokens = 9\nthinking = \"xhigh\"\ncompact_at = 160000\n";
    let sized = parsed(&format!("keep_at_work = 2\n{sizes}")).unwrap();
    let of = |size| sized.sizes.0.of(size).cloned();
    let small = ForSize {
        model: Some("sonnet".into()),
        ..ForSize::default()
    };
    let middle = ForSize {
        model: Some("gpt".into()),
        provider: Some("openai".into()),
        max_tokens: Some(9),
        thinking: Some(Thinking::Xhigh),
        compact_at: Some(160_000),
    };
    assert_eq!(of(Size::Small), Some(small));
    assert_eq!(of(Size::Middle), Some(middle));
    assert_eq!(of(Size::Large), None);

    let file = sized.write();
    assert_eq!(PromptConfig::parse(file.as_bytes()), Ok(sized.clone()));
    let front = with_front(file.as_bytes(), &sized.config, "another").unwrap();
    let body = with_body(front.as_bytes(), "New body").unwrap();
    let rewritten = PromptConfig::parse(body.as_bytes()).unwrap();
    assert_eq!(rewritten.sizes, sized.sizes);
    assert_eq!(rewritten.keep_at_work, Some(2));
    assert!(!parsed("").unwrap().write().contains(SIZES));
}

#[test]
fn a_size_or_a_key_nobody_reads_makes_the_file_malformed() {
    for typo in [
        "[sizes.tiny]\nmodel = \"sonnet\"\n",
        "[sizes.small]\nmodle = \"sonnet\"\n",
        "[sizes.small]\nlisten = [\"room\"]\n",
    ] {
        let read = parsed(typo);
        let is_refused = matches!(read, Err(Malformed::FrontMatter(_)));
        assert!(is_refused, "{typo}: {read:?}");
    }
    let none = parsed("[sizes.small]\nmax_tokens = 0\n");
    assert_eq!(none, Err(Malformed::NoTokens));
    let at_none = parsed("[sizes.small]\ncompact_at = 0\n");
    assert_eq!(at_none, Err(Malformed::NoCompactAt));
}
