//! How a task is named on screen and in the sidebar, and the route that opens one.

pub fn task_title(id: u32, title: &str) -> String {
    format!("T-{id} · {title}")
}

pub fn route_of(route: &str) -> Option<u32> {
    route.trim_matches('/').parse().ok()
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
}
