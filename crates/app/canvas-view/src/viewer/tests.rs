//! The page a viewer runs: Grida's embed joined to its room's socket, drawn by the page itself
//! under a finger.
use base64::Engine as _;

use super::*;

fn html_of(page: &str) -> String {
    let html = page.strip_prefix("data:text/html;base64,").unwrap();
    String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(html)
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn the_viewer_page_joins_its_rooms_socket() {
    let html = html_of(&page("plan", false));
    assert!(html.contains(&format!("\"{VIEWS}plan\"")));
}

#[test]
fn only_a_page_under_a_finger_draws_the_frames_itself() {
    let under_a_finger = html_of(&page("plan", true));
    let under_a_mouse = html_of(&page("plan", false));
    assert!(under_a_finger.contains("const touch = true;"));
    assert!(under_a_mouse.contains("const touch = false;"));
    assert!(!under_a_finger.contains("TOUCH"));
    assert!(under_a_finger.contains(&format!("\"{VIEWS}plan\"")));
}
