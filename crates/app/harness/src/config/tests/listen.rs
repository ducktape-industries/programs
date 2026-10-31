use super::*;

fn with(matter: &str) -> Result<Config, Malformed> {
    Config::parse(format!("+++\nmodel = \"sonnet\"\nmax_tokens = 1\n{matter}+++\nbody").as_bytes())
}

#[test]
fn listen_names_channels_and_absent_names_none() {
    assert_eq!(with("").map(|config| config.listen), Ok(Vec::new()));
    let both = "listen = [\"engineering\", \"dm-1-2\"]\n";
    assert_eq!(
        with(both).map(|config| config.listen),
        Ok(vec!["engineering".to_owned(), "dm-1-2".to_owned()])
    );
    for matter in ["listen = \"engineering\"\n", "listen = [1]\n"] {
        assert!(
            matches!(with(matter), Err(Malformed::FrontMatter(_))),
            "{matter:?}"
        );
    }
}

#[test]
fn settle_is_not_a_frontmatter_setting() {
    assert!(matches!(
        with(concat!(r#"settle = "10s""#, "\n")),
        Err(Malformed::FrontMatter(_))
    ));
}

#[test]
fn listen_writes_and_parses_back() {
    let plain = Config {
        model: "sonnet".into(),
        max_tokens: 64,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: Vec::new(),
        compact_at: None,
        single_conversation: false,
        system: "Hear.".into(),
    };
    let written = plain.write(&Pin::default());
    assert!(!written.contains("listen") && !written.contains("settle"));
    let config = Config {
        listen: vec!["engineering".into(), "a \"quoted\" id".into()],
        ..plain.clone()
    };
    assert_eq!(
        Config::parse(config.write(&Pin::default()).as_bytes()),
        Ok(config)
    );
}
