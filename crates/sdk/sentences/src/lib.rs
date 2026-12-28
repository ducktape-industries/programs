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

/// What the pack of a view's manifest is known by, after its crate's own name.
const MANIFEST: &str = "/manifest";

/// What `pack/en.json` holds. No network words what a person allows, signs, votes for, shows or gives away, nor what tells
/// them who may: whoever worded that button could have a person press it for another. A sentence stands under one of the
/// two, so none is added without a word on which it is. What a view's manifest shows, its name among them, stands apart:
/// the app draws it and asks a network for it alone, and any network may word it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct English {
    a_network_may_word: BTreeMap<String, String>,
    no_network_may_word: BTreeMap<String, String>,
    #[serde(default)]
    the_manifest_says: BTreeMap<String, String>,
}

/// A crate's pack: each sentence's English by name, those of them a network may word, those its view's manifest shows, and
/// each line in each other language by the language's tag.
struct Pack {
    english: BTreeMap<String, String>,
    open: BTreeSet<String>,
    manifest: BTreeSet<String>,
    others: Vec<(String, BTreeMap<String, String>)>,
}

/// What a crate's build puts in `OUT_DIR`.
struct Built {
    /// The names its code says its sentences by, which `sentences!` includes.
    module: String,
    /// The lines of JSON its wasm carries, for whoever translates what a network runs (sdk/pack).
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
            the_manifest_says: shown,
        } = read(&folder.join("en.json"))?;
        let manifest: BTreeSet<String> = shown.keys().cloned().collect();
        let mut wrong = wrong_in_a_manifest(&shown);
        let drawn_too = shown.keys().filter(|name| english.contains_key(*name));
        wrong.extend(drawn_too.map(|name| {
            format!(
                "en.json, {name}: the manifest says it, and code says that one by the same name"
            )
        }));
        english.extend(shown);
        let open: BTreeSet<String> = english.keys().cloned().collect();
        let both = closed.keys().filter(|name| open.contains(*name));
        wrong.extend(
            both.map(|name| format!("en.json, {name}: a network may word it, and may not")),
        );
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
                manifest,
                others,
            }),
            false => Err(wrong.join("\n")),
        }
    }

    fn tags(&self) -> impl Iterator<Item = &str> {
        let others = self.others.iter().map(|(tag, _)| tag.as_str());
        std::iter::once(ENGLISH).chain(others)
    }

    /// The sentence `name` in every language, as its code holds it.
    fn line(&self, name: &str) -> String {
        let others = self.others.iter().map(|(_, lines)| lines[name].as_str());
        let lines: Vec<&str> = std::iter::once(self.english[name].as_str())
            .chain(others)
            .collect();
        let is_open = self.open.contains(name);
        let pack = match self.manifest.contains(name) {
            true => "MANIFEST",
            false => "PACK",
        };
        format!(
            "kit::Line {{ pack: &{pack}, name: {name:?}, lines: &{lines:?}, is_open: {is_open} }}"
        )
    }

    fn build(&self, of: &str) -> Result<Built, String> {
        let mut module = String::from("const LANGUAGES: &[(&str, kit::Written<'static>)] = &[\n");
        for tag in self.tags() {
            let written = known::written(tag).expect("a known language's rules");
            let _ = writeln!(module, "({tag:?}, kit::{written:?}),");
        }
        module.push_str("];\n");
        let of_the_manifest = format!("{of}{MANIFEST}");
        if !self.manifest.is_empty() {
            let _ = writeln!(
                module,
                "const MANIFEST: kit::Pack = kit::Pack {{ of: {of_the_manifest:?}, languages: LANGUAGES, manifest: &[] }};"
            );
        }
        let shown: Vec<String> = self.manifest.iter().map(|name| self.line(name)).collect();
        let _ = writeln!(
            module,
            "pub const PACK: kit::Pack = kit::Pack {{ of: {of:?}, languages: LANGUAGES, manifest: &[{}] }};",
            shown.join(", ")
        );
        for (name, english) in &self.english {
            let takes = Pattern::read(english)?;
            say(&mut module, name, english, &self.line(name), &takes.takes());
        }
        let mut words = self.words(of, |name| !self.manifest.contains(name));
        if !self.manifest.is_empty() {
            words += &self.words(&of_the_manifest, |name| self.manifest.contains(name));
        }
        Ok(Built { module, words })
    }

    /// One pack's line of JSON: `of`, with the sentences that are `its`.
    fn words(&self, of: &str, its: impl Fn(&str) -> bool) -> String {
        let tags: Vec<&str> = self.tags().collect();
        let sentences: BTreeMap<_, _> = self.english.iter().filter(|(name, _)| its(name)).collect();
        let closed = sentences.keys().filter(|name| !self.open.contains(**name));
        let words = serde_json::json!({
            "of": of,
            "languages": tags,
            "closed": closed.collect::<Vec<_>>(),
            "sentences": sentences,
        });
        format!("{words}\n")
    }
}

/// The app finds what a manifest says in another language by its English, and has no values for it.
fn wrong_in_a_manifest(shown: &BTreeMap<String, String>) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut said = BTreeMap::new();
    for (name, english) in shown {
        if let Some(before) = said.insert(english, name) {
            wrong.push(format!(
                "en.json, {name}: the manifest says {english:?} as {before} too, and a text is found by its English"
            ));
        }
        let takes_none = |pattern: Pattern| pattern.takes().is_empty();
        if !Pattern::read(english).is_ok_and(takes_none) {
            wrong.push(format!(
                "en.json, {name}: a manifest gives no value for {english:?}"
            ));
        }
    }
    wrong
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

fn given(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("a build script has {name}"))
}

/// A crate's whole build script.
pub fn build() {
    build_as(&given("CARGO_PKG_NAME"), "pack");
}

/// The build script of a crate that compiles the source of the one named `name`, whose pack is at `pack` from here.
pub fn build_as(name: &str, pack: &str) {
    println!("cargo::rerun-if-changed={pack}");
    let folder = Path::new(&given("CARGO_MANIFEST_DIR")).join(pack);
    let built = Pack::read(&folder).and_then(|pack| {
        let tags: Vec<&str> = pack.tags().collect();
        println!("cargo::rustc-env=SENTENCES={}", tags.join(","));
        pack.build(name)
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
    fn a_language_is_added_by_its_file_alone() {
        let english =
            open(r#"{"left": "{by} left {rooms, plural, one {# room} other {# rooms}}"}"#);
        let said = |line: &str| {
            let over = "{by} left {rooms, plural, one {# room} other {# rooms}}";
            serde_json::json!({ "left": [over, line] }).to_string()
        };
        let korean = said("{by, particle, 이/가} 방 {rooms}개에서 나갔습니다");
        let polish =
            said("{by} opuszcza {rooms, plural, one {# pokój} few {# pokoje} other {# pokoi}}");
        let packs = [("en", &*english), ("ko", &*korean), ("pl", &*polish)];
        let names = |module: &str| {
            let code = module.lines().skip_while(|line| *line != "];").skip(1);
            let code = code.map(|line| line.split("kit::Line {").next().unwrap().to_owned());
            code.collect::<Vec<_>>()
        };
        let [two, three] = [2, 3].map(|languages| built(&packs[..languages]).unwrap());
        assert_eq!(names(&two.module), names(&three.module));
        assert!(!two.module.contains("pokoje") && three.module.contains("pokoje"));
        let words: serde_json::Value = serde_json::from_str(&three.words).unwrap();
        assert_eq!(words["languages"], serde_json::json!(["en", "ko", "pl"]));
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
    fn what_a_manifest_shows_is_a_pack_of_its_own() {
        let english = r#"{
            "a_network_may_word": { "search": "Search" },
            "no_network_may_word": { "send": "Send" },
            "the_manifest_says": { "chat": "Chat", "rooms": "Rooms and calls." }
        }"#;
        let korean = r#"{
            "search": ["Search", "찾기"],
            "send": ["Send", "보내기"],
            "chat": ["Chat", "채팅"],
            "rooms": ["Rooms and calls.", "방과 통화."]
        }"#;
        let Built { module, words } = built(&[("en", english), ("ko", korean)]).unwrap();
        let chat = r#"kit::Line { pack: &MANIFEST, name: "chat", lines: &["Chat", "채팅"], is_open: true }"#;
        let holds = [
            r#"const MANIFEST: kit::Pack = kit::Pack { of: "a-view/manifest", languages: LANGUAGES, manifest: &[] };"#,
            &format!(r#"of: "a-view", languages: LANGUAGES, manifest: &[{chat}, "#),
            &format!("pub const chat: kit::Words = kit::Words::of({chat});"),
        ];
        assert!(holds.iter().all(|holds| module.contains(holds)), "{module}");
        let packs: Vec<serde_json::Value> = (words.lines())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(
            packs,
            [
                serde_json::json!({
                    "of": "a-view",
                    "languages": ["en", "ko"],
                    "sentences": { "search": "Search", "send": "Send" },
                    "closed": ["send"],
                }),
                serde_json::json!({
                    "of": "a-view/manifest",
                    "languages": ["en", "ko"],
                    "sentences": { "chat": "Chat", "rooms": "Rooms and calls." },
                    "closed": [],
                }),
            ]
        );
    }

    #[test]
    fn a_manifest_says_each_text_once_and_without_a_value() {
        let english = r#"{
            "a_network_may_word": { "chat": "Chat" },
            "no_network_may_word": {},
            "the_manifest_says": { "chat": "Chat", "room": "Chat", "left": "{by} left" }
        }"#;
        let wrong = wrong(&[("en", english)]);
        let said = [
            "chat: the manifest says it, and code says that one by the same name",
            r#"room: the manifest says "Chat" as chat too"#,
            r#"left: a manifest gives no value for "{by} left""#,
        ];
        assert!(said.iter().all(|said| wrong.contains(said)), "{wrong}");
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
