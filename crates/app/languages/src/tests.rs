use std::collections::BTreeSet;

#[derive(serde::Deserialize)]
struct Index {
    languages: Vec<Language>,
}

#[derive(serde::Deserialize)]
struct Language {
    language: String,
    names: Vec<String>,
}

#[test]
fn a_name_means_one_language_and_each_module_has_an_entry() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let index = std::fs::read(assets.join("languages.json")).unwrap();
    let index: Index = serde_json::from_slice(&index).unwrap();
    let mut said = BTreeSet::new();
    for Language { language, names } in &index.languages {
        for name in std::iter::once(language).chain(names) {
            assert_eq!(*name, name.to_lowercase(), "the app looks names up so");
            assert!(said.insert(name), "{name} is said twice");
        }
    }
    let files = std::fs::read_dir(assets).unwrap();
    let modules = files.map(|file| file.unwrap().path()).filter(|file| {
        let kind = file.extension();
        kind.is_some_and(|kind| kind == "wasm")
    });
    let entries = env!("CARGO_MANIFEST_DIR").to_owned() + "/program/src/lib.rs";
    let program = std::fs::read_to_string(entries).unwrap();
    for module in modules {
        let language = module.file_stem().unwrap().to_str().unwrap().to_owned();
        assert!(said.contains(&language), "{language} has no entry");
        let section = format!("section!(\"ducktape.language.{language}\", ");
        assert!(program.contains(&section), "{language} is not packed");
    }
}
