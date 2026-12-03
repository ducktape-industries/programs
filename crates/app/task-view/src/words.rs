//! How a task is named on screen, the route that opens one, and how a linked address reads.

pub fn task_title(id: u32, title: &str) -> String {
    format!("T-{id} · {title}")
}

pub fn route_of(route: &str) -> Option<u32> {
    route.trim_matches('/').parse().ok()
}

pub fn link_label(link: &str) -> String {
    let path = link
        .strip_prefix("duck://")
        .and_then(|rest| rest.split_once('/'))
        .map_or(link, |(_, path)| path);
    let path = path.strip_prefix('@').unwrap_or(path);
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        ["forge", repo, "change", n] => format!("{repo} change {n}"),
        [_, "pages", page] => format!("page {page}"),
        [_, "task", task] => format!("T-{task}"),
        ["files", rest @ ..] => format!("/{}", rest.join("/")),
        ["chat", "channel", room, ..] | ["chat", room, ..] => format!("chat {room}"),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_reads_as_its_number_and_title_and_its_route_is_its_number() {
        assert_eq!(task_title(1111, "Op cards"), "T-1111 · Op cards");
        assert_eq!(route_of("1111"), Some(1111));
        assert_eq!(route_of("/1112/"), Some(1112));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("tasks"), None);
    }

    #[test]
    fn a_link_reads_as_what_it_names() {
        let net = "duck://duckpond-725bcad1";
        assert_eq!(
            link_label(&format!("{net}/forge/programs/change/1500")),
            "programs change 1500"
        );
        assert_eq!(
            link_label(&format!("{net}/@ducktape-industries/pages/1796200001")),
            "page 1796200001"
        );
        assert_eq!(
            link_label(&format!("{net}/@ducktape-industries/task/1148")),
            "T-1148"
        );
        assert_eq!(
            link_label(&format!("{net}/files/shared/jobs/x.md")),
            "/shared/jobs/x.md"
        );
        assert_eq!(link_label("https://example.com"), "https://example.com");
    }
}
