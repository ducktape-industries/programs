use view::methods::catalog::Offered;

use crate::names::as_run_here;
use crate::pack::Runs;

#[test]
fn an_app_is_the_one_that_runs_without_its_owner_or_by_the_name_the_network_gave_it() {
    let offered = |id: &str| Offered {
        id: id.to_owned(),
        ..Offered::default()
    };
    let runs = |id: &str| {
        let runs = Runs {
            code: String::new(),
            params: Vec::new(),
        };
        (id.to_owned(), runs)
    };
    let pack = [
        "valset", "x/valset", "x/chat", "x/files", "x/wake", "x/forge", "explorer", "canvas",
    ];
    let live = [
        "valset",
        "chat",
        "files",
        "x/files",
        "y/git",
        "y/explorer",
        "y/canvas",
    ];
    let renamed = |(from, to): (&str, &str)| (from.to_owned(), to.to_owned());
    let renames = [("forge", "y/git"), ("explorer", "y/explorer")].map(renamed);
    let (here, names) = as_run_here(
        pack.map(offered).into(),
        &live.map(runs).into(),
        &renames.into(),
    );
    let here: Vec<&str> = here.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(
        here,
        [
            "valset",
            "x/valset",
            "chat",
            "x/files",
            "x/wake",
            "y/git",
            "y/explorer",
            "canvas"
        ]
    );
    let names: Vec<(&str, &str)> = names
        .iter()
        .map(|(here, in_the_pack)| (here.as_str(), in_the_pack.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("chat", "x/chat"),
            ("y/explorer", "explorer"),
            ("y/git", "x/forge")
        ]
    );
}
