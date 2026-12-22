use super::*;

fn with_thinking(matter: &str) -> Result<Config, Malformed> {
    Config::parse(format!("+++\nmodel = \"sonnet\"\nmax_tokens = 1\n{matter}+++\nbody").as_bytes())
}

#[test]
fn thinking_is_optional_and_names_one_level() {
    assert_eq!(with_thinking("").map(|config| config.thinking), Ok(None));
    for level in Thinking::ALL {
        let matter = format!("thinking = \"{}\"\n", level.word());
        assert_eq!(
            with_thinking(&matter).map(|config| config.thinking),
            Ok(Some(*level))
        );
    }
    for matter in [
        "thinking = \"huge\"\n",
        "thinking = 3\n",
        "thinking = \"High\"\n",
    ] {
        assert!(
            matches!(with_thinking(matter), Err(Malformed::FrontMatter(_))),
            "{matter:?}"
        );
    }
}

#[test]
fn the_wire_reads_every_thinking_level_harness_writes() {
    for level in Thinking::ALL {
        let read: model_wire::Thinking =
            serde_json::from_value(serde_json::json!(level.word())).unwrap();
        assert_eq!(serde_json::json!(read), level.word());
    }
}

#[test]
fn a_kept_thinking_level_reads_back_as_the_level_it_was() {
    let kept = [
        Thinking::Off,
        Thinking::Low,
        Thinking::Medium,
        Thinking::High,
        Thinking::Max,
        Thinking::Xhigh,
    ];
    for (byte, level) in (0u8..).zip(kept) {
        assert_eq!(borsh::to_vec(&level).unwrap(), [byte]);
    }
    assert_eq!(kept.len(), Thinking::ALL.len());
}

#[test]
fn every_thinking_level_writes_and_parses_back() {
    let plain = Config {
        model: "sonnet".into(),
        max_tokens: 64,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: Vec::new(),
        compact_at: None,
        single_conversation: false,
        system: "Think.".into(),
    };
    assert!(!plain.write(&Pin::default()).contains("thinking"));
    for level in Thinking::ALL {
        let config = Config {
            thinking: Some(*level),
            ..plain.clone()
        };
        assert_eq!(
            Config::parse(config.write(&Pin::default()).as_bytes()),
            Ok(config)
        );
    }
}
