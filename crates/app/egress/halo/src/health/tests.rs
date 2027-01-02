use super::*;

fn head(method: Method, target: &str) -> Head {
    Head {
        method,
        target: target.into(),
        headers: Vec::new(),
    }
}

#[test]
fn only_a_get_of_the_health_itself_or_from_a_block_is_asked() {
    let since = |target| ask(&head(Method::Get, target)).map(|asked| asked.since);
    assert_eq!(since("/").unwrap(), None);
    assert_eq!(since("/?since=5927000").unwrap(), Some(5_927_000));
    for other in ["/?since=", "/?since=tip", "/query", "", "/?until=3"] {
        assert!(since(other).is_err(), "{other}");
    }
    assert!(ask(&head(Method::Post, "/")).is_err());
}
