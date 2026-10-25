//! Display names for citations retained within their recorded frame.
pub(crate) fn cited_sources(citations: &[String]) -> Vec<String> {
    let mut sources: Vec<String> = Vec::new();
    for citation in citations {
        let citation: serde_json::Value = serde_json::from_str(citation).unwrap_or_default();
        let named = ["title", "document_title", "url"]
            .iter()
            .find_map(|key| citation[*key].as_str().filter(|name| !name.is_empty()));
        if let Some(named) = named.filter(|named| !sources.iter().any(|source| source == named)) {
            sources.push(named.to_owned());
        }
    }
    sources
}
