use super::*;

fn listed(paths: &[&str]) -> Vec<Rc<Listed>> {
    let listed = paths.iter().map(|path| Listed {
        path: (*path).to_owned(),
        file: BlobId::Sha256([0; 32]),
        changed: None,
    });
    listed.map(Rc::new).collect()
}

fn read(lines: &[Line]) -> Vec<String> {
    let read = lines.iter().map(|line| match line {
        Line::Folder { name, count, .. } => format!("{name}/ {count}"),
        Line::Canvas { canvas, folder } => match folder {
            Some(folder) => format!("{} in {folder}", canvas.name()),
            None => canvas.name().to_owned(),
        },
    });
    read.collect()
}

fn some() -> Vec<Rc<Listed>> {
    listed(&[
        "/shared/design/till.grida",
        "/shared/design/Board.grida",
        "/shared/design/menu/lunch.grida",
        "/shared/design/menu/dinner.grida",
        "/shared/design/door/out.grida",
        "/shared/jobs/12/runs/a/canvas.grida",
        "/shared/jobs/12/runs/b/canvas.grida",
        "/shared/jobs/7/out/canvas.grida",
        "/home/river/boats/north.grida",
        "/home/river/boats/east.grida",
    ])
}

#[test]
fn the_first_screen_has_the_folders_of_everybody_and_every_other_by_its_path() {
    let first = ["design/ 5", "home/river/boats/ 2", "jobs/ 3"];
    assert_eq!(read(&level(&some(), "")), first);
    let alone = listed(&["/shared/design/till.grida", "/shared/loose.grida"]);
    assert_eq!(read(&level(&alone, "")), ["design/ 1", "loose"]);
}

#[test]
fn a_folder_has_its_folders_then_its_canvases_and_one_canvas_in_a_folder_stands_for_it() {
    let design = ["menu/ 2", "till", "Board", "out in door"];
    assert_eq!(read(&level(&some(), "/shared/design/")), design);
    let jobs = ["12/runs/ 2", "canvas in 7/out"];
    assert_eq!(read(&level(&some(), "/shared/jobs/")), jobs);
    assert_eq!(level(&some(), "/shared/nowhere/"), []);
}

#[test]
fn back_from_a_folder_leads_to_the_list_it_stood_in() {
    let above = |folder: &str| above(&some(), folder);
    assert_eq!(above("/shared/jobs/12/runs/"), "/shared/jobs/");
    assert_eq!(above("/shared/jobs/12/runs/a/"), "/shared/jobs/12/runs/");
    assert_eq!(above("/shared/jobs/"), "");
    assert_eq!(above("/home/river/boats/"), "");
    assert_eq!(above("/shared/nowhere/at/all/"), "");
}

#[test]
fn what_is_typed_finds_a_canvas_by_its_name_first_and_then_by_its_folder() {
    let found = |folder: &str, typed: &str| read(&found(&some(), folder, typed));
    let men = ["lunch in design/menu", "dinner in design/menu"];
    assert_eq!(found("", "MENU"), men);
    assert_eq!(found("", "menu din"), ["dinner in design/menu"]);
    let boards = ["Board in design"];
    assert_eq!(found("", "board"), boards);
    let out = ["out in design/door", "canvas in jobs/7/out"];
    assert_eq!(found("", "out"), out);
    assert_eq!(found("/shared/jobs/", "out"), ["canvas in jobs/7/out"]);
    assert_eq!(found("", "grida"), [""; 0]);
    assert_eq!(found("", "shared"), [""; 0]);
}

#[test]
fn folders_that_begin_alike_are_not_one() {
    let held = listed(&["/shared/a/봄/one.grida", "/shared/a/봉/two.grida"]);
    let held: Vec<&Rc<Listed>> = held.iter().collect();
    assert_eq!(common(&held), "/shared/a/");
}
