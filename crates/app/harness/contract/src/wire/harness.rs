use abi::role::halo::http::{Head, Method};

pub fn json_head(method: Method, target: String) -> Head {
    let headers = match method {
        Method::Post => vec![("content-type".into(), "application/json".into())],
        Method::Get | Method::Delete | Method::Put | Method::Patch => Vec::new(),
    };
    Head {
        method,
        target,
        headers,
    }
}

pub fn summary_head() -> Head {
    let mut head = json_head(Method::Post, model_wire::SUMMARY.into());
    head.headers
        .push(("accept".into(), "text/event-stream".into()));
    head
}

pub fn harness_model(name: &str) -> Head {
    json_head(Method::Get, model_wire::model_path(name))
}

pub(crate) fn awaited(asked: &Head) -> Option<crate::Awaited> {
    if let Some(name) = asked.target.strip_prefix(model_wire::MODELS)
        && *asked == harness_model(name)
    {
        return Some(crate::Awaited::Window {
            name: name.to_owned(),
        });
    }
    (*asked == summary_head()).then_some(crate::Awaited::Summary)
}

pub(crate) fn summary_words(block: &str) -> String {
    serde_json::from_str::<model_wire::Summarized>(block)
        .map(|summary| summary.text)
        .unwrap_or_else(|_| block.to_owned())
}
