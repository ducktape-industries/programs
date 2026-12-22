//! The page a viewer runs: Grida's embed joined to its room's socket, drawn by the page itself
//! under a finger.
use base64::Engine as _;
use serde_json::Value;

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

fn given_to(page: &str) -> Value {
    let html = html_of(page);
    let (_, given) = html.split_once(" colours } = ").unwrap();
    let (given, _) = given.split_once(";\n").unwrap();
    serde_json::from_str(given).unwrap()
}

fn plan(touch: bool) -> String {
    page("plan", "plan.grida", touch, &Theme::light())
}

#[test]
fn the_viewer_page_joins_its_rooms_socket() {
    assert_eq!(given_to(&plan(false))["socket"], format!("{VIEWS}plan"));
}

#[test]
fn only_a_page_under_a_finger_draws_the_frames_itself() {
    assert_eq!(given_to(&plan(true))["touch"], true);
    assert_eq!(given_to(&plan(false))["touch"], false);
}

#[test]
fn no_name_of_a_room_or_a_file_reads_as_the_page_itself() {
    let names = ["GIVEN", "PROFILE", "a\"</script>", "TRY_AGAIN", "}} = ;\n"];
    for name in names {
        let file = format!("{name}.grida");
        let page = page(name, &file, false, &Theme::light());
        let given = given_to(&page);
        assert_eq!(given["socket"], format!("{VIEWS}{name}"));
        assert_eq!(given["file"], file);
        assert_eq!(html_of(&page).matches("</script>").count(), 1);
    }
}

#[test]
fn the_page_speaks_in_the_look_the_host_gave_the_view() {
    let colours =
        |theme: &Theme| given_to(&page("plan", "plan.grida", false, theme))["colours"].clone();
    let theme = Theme {
        background: view::rgb(0x102030).into(),
        ..Theme::dark()
    };
    assert_eq!(colours(&theme)["ground"], "rgb(16 32 48 / 1)");
    assert_eq!(colours(&theme)["ink"], colours(&Theme::dark())["ink"]);
    assert_ne!(colours(&Theme::dark()), colours(&Theme::light()));
}

#[test]
fn under_a_finger_the_page_shows_the_pixels_grida_renders_at_the_screens_density() {
    let html = html_of(&plan(true));
    assert!(html.contains("const density = devicePixelRatio;"));
    assert!(
        html.contains(
            r#"format: { format: "PNG", constraints: { type: "scale", value: density } }"#
        )
    );
    assert!(html.contains(r#"new Blob([data], { type: "image/png" })"#));
    assert!(html.contains("image.naturalWidth / density"));
    assert!(!html.contains("SVG"));
    assert!(!html.contains("svg"));
}

#[test]
fn under_a_finger_the_embed_is_out_of_sight_and_still_rendered() {
    let html = html_of(&plan(true));
    assert!(html.contains("body.touch iframe { position: absolute; left: 0; top: 0; opacity: 0;"));
    assert!(
        !html.contains("visibility: hidden"),
        "a browser renders no hidden frame of another site, so Grida never says it is ready"
    );
}

#[test]
fn a_viewer_shown_no_canvas_is_told_why() {
    let told = |unshown| -> Value {
        serde_json::from_str(&Told::refused("plan.grida", unshown).text()).unwrap()
    };
    let gone = told(Unshown::NoFile);
    assert_eq!(gone["type"], "refused");
    assert_eq!(gone["head"], "plan.grida is not in files");
    assert_eq!(
        told(Unshown::NoDocument)["head"],
        "plan.grida holds no canvas"
    );
    let unread = told(Unshown::Unread("no node answers".into()));
    assert_eq!(unread["head"], "plan.grida could not be read");
    assert_eq!(unread["why"], "no node answers");
    assert_eq!(unread["again"], true);
    assert_eq!(gone["again"], false, "nothing to read until files change");
    let asked: Asked = serde_json::from_str(r#"{"type":"again"}"#).unwrap();
    assert_eq!(asked, Asked::Again);
    let html = html_of(&plan(false));
    assert!(html.contains(r#"socket.send(JSON.stringify({ type: "again" }))"#));
}
