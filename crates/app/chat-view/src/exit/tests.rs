use super::At;

#[test]
fn an_exit_route_names_its_owner_and_name_and_nothing_else_is_one() {
    let at = At::of_route("exit/eddy/fra").unwrap();
    assert_eq!(at.path(), "/home/eddy/exit/fra.json");
    for other in [
        "exit",
        "exit/eddy",
        "exit/eddy/fra/1",
        "exit//fra",
        "general/4",
        "exits/a/b",
    ] {
        assert_eq!(At::of_route(other), None, "{other}");
    }
}
