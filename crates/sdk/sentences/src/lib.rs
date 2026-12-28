//! A crate's build script over its pack: the English of each sentence by its name (`pack/en.json`), under whether a
//! network may word it, and beside it each other language the crate brings (`pack/ko.json`, a sentence's name with the
//! English it was translated from and its line). Code says a sentence by its name, so a wrong name or a value left out does
//! not compile; a language that leaves a sentence out, or translates an English that is no longer said, does not build.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use language::{Pattern, Takes, known};
use serde::Deserialize;

const ENGLISH: &str = "en";

/// What `pack/en.json` holds. No network words what a person allows, signs, votes for, shows or gives away, nor what tells
/// them who may: whoever worded that button could have a person press it for another. A sentence stands under one of the
/// two, so none is added without a word on which it is.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct English {
    a_network_may_word: BTreeMap<String, String>,
    no_network_may_word: BTreeMap<String, String>,
}

/// A crate's pack: each sentence's English by name, those of them a network may word, and each line in each other language
/// by the language's tag.
struct Pack {
    english: BTreeMap<String, String>,
    open: BTreeSet<String>,
    others: Vec<(String, BTreeMap<String, String>)>,
}

/// What a crate's build puts in `OUT_DIR`.
struct Built {
    /// The names its code says its sentences by, which `sentences!` includes.
    module: String,
    /// The line of JSON its wasm carries, for whoever translates what a network runs (sdk/pack).
    words: String,
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let named = |why: String| format!("{}: {why}", path.display());
    let text = std::fs::read_to_string(path).map_err(|why| named(why.to_string()))?;
    serde_json::from_str(&text).map_err(|why| named(why.to_string()))
}

fn languages(folder: &Path) -> Result<Vec<String>, String> {
    let named = |why: std::io::Error| format!("{}: {why}", folder.display());
    let mut languages = Vec::new();
    for entry in std::fs::read_dir(folder).map_err(named)? {
        let path = entry.map_err(named)?.path();
        let tag = path.file_stem().and_then(|name| name.to_str());
        let tag = tag.unwrap_or_default().to_owned();
        if known::tag(&tag).as_ref() != Some(&tag) {
            return Err(format!("{}: {tag:?} is no language's tag", path.display()));
        }
        if tag != ENGLISH {
            languages.push(tag);
        }
    }
    languages.sort();
    Ok(languages)
}

impl Pack {
    fn read(folder: &Path) -> Result<Self, String> {
        let English {
            a_network_may_word: mut english,
            no_network_may_word: closed,
        } = read(&folder.join("en.json"))?;
        let open: BTreeSet<String> = english.keys().cloned().collect();
        let both = closed.keys().filter(|name| open.contains(*name));
        let mut wrong: Vec<String> = both
            .map(|name| format!("en.json, {name}: a network may word it, and may not"))
            .collect();
        english.extend(closed);
        let misread = (english.iter()).filter_map(|(name, line)| {
            wrong_in(name, line)
                .and_then(|()| is_english(name, line))
                .err()
        });
        wrong.extend(misread);
        let mut others = Vec::new();
        for tag in languages(folder)? {
            let pairs: BTreeMap<String, (String, String)> =
                read(&folder.join(format!("{tag}.json")))?;
            let misfits = misfits(&english, &pairs);
            wrong.extend(misfits.into_iter().map(|why| format!("{tag}.json, {why}")));
            let lines = pairs.into_iter().map(|(name, (_, line))| (name, line));
            others.push((tag, lines.collect()));
        }
        match wrong.is_empty() {
            true => Ok(Self {
                english,
                open,
                others,
            }),
            false => Err(wrong.join("\n")),
        }
    }

    fn tags(&self) -> impl Iterator<Item = &str> {
        let others = self.others.iter().map(|(tag, _)| tag.as_str());
        std::iter::once(ENGLISH).chain(others)
    }

    fn build(&self, of: &str) -> Result<Built, String> {
        let mut module = String::new();
        let _ = writeln!(
            module,
            "pub const PACK: kit::Pack = kit::Pack {{ of: {of:?}, languages: &["
        );
        for tag in self.tags() {
            let written = known::written(tag).expect("a known language's rules");
            let _ = writeln!(module, "({tag:?}, kit::{written:?}),");
        }
        module.push_str("] };\n");
        for (name, english) in &self.english {
            let others = self.others.iter().map(|(_, lines)| lines[name].as_str());
            let lines: Vec<&str> = std::iter::once(english.as_str()).chain(others).collect();
            let is_open = self.open.contains(name);
            let line = format!(
                "kit::Line {{ pack: &PACK, name: {name:?}, lines: &{lines:?}, is_open: {is_open} }}"
            );
            let takes = Pattern::read(english)?;
            say(&mut module, name, english, &line, &takes.takes());
        }
        let tags: Vec<&str> = self.tags().collect();
        let closed: BTreeSet<&String> = self
            .english
            .keys()
            .filter(|name| !self.open.contains(*name))
            .collect();
        let words = serde_json::json!({
            "of": of,
            "languages": tags,
            "sentences": self.english,
            "closed": closed,
        });
        Ok(Built {
            module,
            words: format!("{words}\n"),
        })
    }
}

fn is_a_name(name: &str) -> bool {
    let is_written_as_one = |letter: u8| matches!(letter, b'a'..=b'z' | b'0'..=b'9' | b'_');
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name.bytes().all(is_written_as_one)
}

fn wrong_in(name: &str, english: &str) -> Result<(), String> {
    let named = |why: String| format!("en.json, {name}: {why}");
    let pattern = Pattern::read(english).map_err(named)?;
    language::fits(english, english).map_err(named)?;
    let takes = pattern.takes();
    let mut names = std::iter::once(name).chain(takes.keys().copied());
    if let Some(wrong) = names.find(|name| !is_a_name(name)) {
        return Err(named(format!("{wrong:?} is no name: a to z, 0 to 9 and _")));
    }
    let is_said_as_written = !takes.is_empty() || pattern.plain() == Some(english);
    match is_said_as_written {
        true => Ok(()),
        false => Err(named(format!(
            "{english:?} takes no value, so its signs stand as they are and none is quoted"
        ))),
    }
}

fn is_english(name: &str, line: &str) -> Result<(), String> {
    let latin = '\0'..='\u{24f}';
    let mut letters = line.chars().filter(|sign| sign.is_alphabetic());
    match letters.find(|letter| !latin.contains(letter)) {
        None => Ok(()),
        Some(letter) => Err(format!(
            "en.json, {name}: {letter:?} is no letter of English, and every language is translated from it"
        )),
    }
}

fn misfits(
    english: &BTreeMap<String, String>,
    pairs: &BTreeMap<String, (String, String)>,
) -> Vec<String> {
    let unsaid = english.keys().filter(|name| !pairs.contains_key(*name));
    let unsaid = unsaid.map(|name| format!("{name}: not said, {:?}", english[name]));
    let misfit = |(name, (over, line)): (&String, &(String, String))| match english.get(name) {
        None => Some(format!("{name}: en.json has no such sentence")),
        Some(now) if now != over => Some(format!(
            "{name}: translates {over:?}, and the English is {now:?} now"
        )),
        Some(now) => {
            let fits = language::fits(line, now);
            let fits = fits.and_then(|()| match Pattern::read(now)?.takes().is_empty() {
                true => wrong_in(name, line),
                false => Ok(()),
            });
            fits.err().map(|why| format!("{name}: {why}"))
        }
    };
    unsaid.chain(pairs.iter().filter_map(misfit)).collect()
}

fn say(module: &mut String, name: &str, english: &str, line: &str, takes: &BTreeMap<&str, Takes>) {
    let _ = writeln!(module, "#[doc = {english:?}]");
    if takes.is_empty() {
        let _ = writeln!(
            module,
            "pub const {name}: kit::Words = kit::Words::of({line});"
        );
        return;
    }
    let (mut kinds, mut fields, mut given) = (String::new(), String::new(), String::new());
    for (at, (value, takes)) in takes.iter().enumerate() {
        let (bound, gives) = match takes {
            Takes::Anything => ("kit::Shown", format!("Shown(&self.{value})")),
            Takes::ANumber => (
                "kit::Number",
                format!("Number(kit::Number::number(&self.{value}))"),
            ),
        };
        let _ = write!(kinds, "T{at}: {bound}, ");
        let _ = write!(fields, "pub {value}: T{at}, ");
        let _ = write!(given, "({value:?}, kit::Given::{gives}), ");
    }
    let names: String = (0..takes.len()).map(|at| format!("T{at}, ")).collect();
    let _ = writeln!(
        module,
        "pub struct {name}<{kinds}> {{ {fields}}}\n\
         impl<{kinds}> {name}<{names}> {{\n    \
         pub fn said(self) -> kit::Sentence {{ kit::said_with({line}, &[{given}]) }}\n}}"
    );
}

/// A crate's whole build script.
pub fn build() {
    println!("cargo::rerun-if-changed=pack");
    let given =
        |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("a build script has {name}"));
    let folder = Path::new(&given("CARGO_MANIFEST_DIR")).join("pack");
    let built = Pack::read(&folder).and_then(|pack| {
        let tags: Vec<&str> = pack.tags().collect();
        println!("cargo::rustc-env=SENTENCES={}", tags.join(","));
        pack.build(&given("CARGO_PKG_NAME"))
    });
    let Built { module, words } = built.unwrap_or_else(|wrong| panic!("\n{wrong}\n"));
    let out = given("OUT_DIR");
    for (name, holds) in [("sentences.rs", module), ("words.json", words)] {
        let put = std::fs::write(Path::new(&out).join(name), holds);
        put.unwrap_or_else(|why| panic!("{name}: {why}"));
    }
}

#[cfg(test)]
mod tests {
    use super::{Built, Pack};

    const ENGLISH: &str = r#"{
        "a_network_may_word": {
            "left": "{by} left {rooms, plural, one {# room} other {# rooms}}"
        },
        "no_network_may_word": { "save": "Save" }
    }"#;

    fn open(english: &str) -> String {
        format!(r#"{{"a_network_may_word": {english}, "no_network_may_word": {{}}}}"#)
    }

    fn built(packs: &[(&str, &str)]) -> Result<Built, String> {
        let folder =
            std::env::temp_dir().join(format!("pack-{}-{:?}", std::process::id(), packs.as_ptr()));
        std::fs::create_dir_all(&folder).unwrap();
        for (language, pack) in packs {
            std::fs::write(folder.join(format!("{language}.json")), pack).unwrap();
        }
        let built = Pack::read(&folder).and_then(|pack| pack.build("a-view"));
        std::fs::remove_dir_all(&folder).unwrap();
        built
    }

    fn wrong(packs: &[(&str, &str)]) -> String {
        match built(packs) {
            Ok(built) => panic!("{}", built.module),
            Err(wrong) => wrong,
        }
    }

    #[test]
    fn a_pack_becomes_the_names_its_sentences_are_said_by() {
        let korean = r#"{
            "save": ["Save", "저장"],
            "left": [
                "{by} left {rooms, plural, one {# room} other {# rooms}}",
                "{by, particle, 이/가} 방 {rooms}개에서 나갔습니다"
            ]
        }"#;
        let Built { module, words } = built(&[("en", ENGLISH), ("ko", korean)]).unwrap();
        let holds = [
            r#"("ko", kit::Written { plurals: "", between: ",", zero: '0', last: 3, others: 3, least: 1 }),"#,
            r#"pub const save: kit::Words = kit::Words::of(kit::Line { pack: &PACK, name: "save", lines: &["Save", "저장"], is_open: false });"#,
            "pub struct left<T0: kit::Shown, T1: kit::Number, > { pub by: T0, pub rooms: T1, }",
        ];
        assert!(holds.iter().all(|holds| module.contains(holds)), "{module}");
        let words: serde_json::Value = serde_json::from_str(&words).unwrap();
        assert_eq!(words["of"], "a-view");
        assert_eq!(words["languages"], serde_json::json!(["en", "ko"]));
        assert_eq!(words["closed"], serde_json::json!(["save"]));
        assert_eq!(words["sentences"]["save"], "Save");
    }

    #[test]
    fn a_sentence_says_whether_a_network_may_word_it_and_says_it_once() {
        let unsaid = r#"{"a_network_may_word": {}, "no_network_may_word": {}, "save": "Save"}"#;
        assert!(wrong(&[("en", unsaid)]).contains("unknown field `save`"));
        let twice = r#"{
            "a_network_may_word": {"save": "Save"},
            "no_network_may_word": {"save": "Save"}
        }"#;
        assert!(wrong(&[("en", twice)]).contains("save: a network may word it, and may not"));
    }

    #[test]
    fn a_language_that_does_not_fit_the_english_is_named_with_each_thing_wrong_in_it() {
        let english = r#"{"save": "Save", "left": "{by} left", "gone": "Gone", "kept": "Kept"}"#;
        let english = open(english);
        let korean = r#"{
            "save": ["Save", "{name} 저장"],
            "left": ["{by} left", "나감"],
            "kept": ["Keep", "보관"],
            "went": ["Went", "감"]
        }"#;
        let wrong = wrong(&[("en", &english), ("ko", korean)]);
        let said = [
            r#"ko.json, gone: not said, "Gone""#,
            r#"ko.json, kept: translates "Keep", and the English is "Kept" now"#,
            r#"ko.json, left: "나감" leaves out {by}"#,
            r#"ko.json, save: "{name} 저장" takes {name}"#,
            "ko.json, went: en.json has no such sentence",
        ];
        assert!(said.iter().all(|said| wrong.contains(said)), "{wrong}");
    }

    #[test]
    fn what_no_code_could_say_is_refused() {
        assert!(wrong(&[("ko", "{}")]).contains("en.json"));
        assert!(wrong(&[("en", ENGLISH), ("korean", "{}")]).contains("no language's tag"));
        let wrong_in = |english: &str| wrong(&[("en", &open(english))]);
        assert!(wrong_in(r#"{"Save": "Save"}"#).contains("is no name"));
        assert!(wrong_in(r#"{"save": "Save '{it}'"}"#).contains("none is quoted"));
        assert!(wrong_in(r#"{"save": "저장"}"#).contains("'저' is no letter of English"));
    }
}
