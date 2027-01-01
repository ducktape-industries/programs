//! The cities a person finds a clock by, in the language they read: which zone each one goes by and
//! which country it is in. The tables beside it hold a column a language, and any of its names finds
//! a city.
use std::collections::BTreeSet;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use view::sentence::spoken;

const CITIES: &str = include_str!("places/cities.tsv");
const COUNTRIES: &str = include_str!("places/countries.tsv");

/// What stands between two names of one thing.
const OR: char = '|';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct City {
    pub(crate) zone: &'static str,
    pub(crate) name: &'static str,
    pub(crate) country: &'static str,
}

impl City {
    fn of(line: Line) -> City {
        let (zone, country) = line.city();
        City {
            zone,
            name: line.name(),
            country: country_named(country),
        }
    }
}

/// A line of a table: what its thing is known by, then its names in each language.
#[derive(Clone, Copy)]
struct Line {
    keys: &'static str,
    names: &'static str,
    /// Which of the languages the reader's is.
    language: usize,
}

/// The lines of a table whose first `keys` columns say what each is known by.
fn lines(table: &'static str, keys: usize) -> impl Iterator<Item = Line> {
    let mut lines = table.lines().filter(|line| !line.starts_with('#'));
    let parted = move |line: &'static str| {
        let (at, _) = line.match_indices('\t').nth(keys - 1)?;
        Some((&line[..at], &line[at + 1..]))
    };
    let languages = lines.next().and_then(parted).map(|(_, names)| names);
    let language =
        languages.and_then(|all| all.split('\t').position(|one| one == spoken().language()));
    lines.filter_map(parted).map(move |(keys, names)| Line {
        keys,
        names,
        language: language.unwrap_or(0),
    })
}

impl Line {
    /// Its name in the reader's language, else in the first that has one.
    fn name(self) -> &'static str {
        let mut names = self.names.split('\t');
        let own = names.clone().nth(self.language);
        let own = own.filter(|names| !names.is_empty());
        let names = own.or_else(|| names.find(|names| !names.is_empty()));
        names
            .and_then(|names| names.split(OR).next())
            .unwrap_or_default()
    }

    /// How well what was typed names it: 0 begins one of its names, 1 a later word of one.
    fn answers(self, typed: &str) -> Option<usize> {
        let close: String = typed.split(' ').collect();
        let ranks = self.names.split(['\t', OR]).filter_map(|name| {
            let name = folded(name);
            let is_its_beginning = name.split(' ').collect::<String>().starts_with(&close);
            let mut words = name.match_indices(' ').map(|(at, _)| &name[at + 1..]);
            match is_its_beginning {
                true => Some(0),
                false => words.any(|word| word.starts_with(typed)).then_some(1),
            }
        });
        ranks.min()
    }

    fn city(self) -> (&'static str, &'static str) {
        self.keys.split_once('\t').unwrap_or((self.keys, ""))
    }
}

/// A name as it is compared: without the marks on its letters and with its syllables taken apart, so
/// that `sao` begins São Paulo and `서우` 서울.
fn folded(text: &str) -> String {
    let letters = text.nfkd().filter(|letter| !is_combining_mark(*letter));
    let letters = letters.flat_map(char::to_lowercase);
    let letters = letters.filter_map(|letter| match letter {
        '-' | '_' | '/' => Some(' '),
        '.' | '\'' | '’' => None,
        letter => Some(letter),
    });
    let text: String = letters.collect();
    text.split_whitespace().collect::<Vec<&str>>().join(" ")
}

/// The city each zone is called by, in the order of the table.
fn heads() -> impl Iterator<Item = Line> {
    let mut before = "";
    lines(CITIES, 2).filter(move |line| {
        let zone = line.city().0;
        std::mem::replace(&mut before, zone) != zone
    })
}

fn country_named(code: &str) -> &'static str {
    let found = lines(COUNTRIES, 1).find(|line| line.keys == code);
    found.map(Line::name).unwrap_or_default()
}

/// The city a zone is called by.
pub(crate) fn head_of(zone: &'static str) -> City {
    let head = heads().find(|head| head.city().0 == zone);
    head.map(City::of).unwrap_or(City {
        zone,
        name: zone,
        country: "",
    })
}

/// What a zone is called: the name of its city.
pub(crate) fn name(zone: &str) -> Option<&'static str> {
    let head = heads().find(|head| head.city().0 == zone);
    head.map(Line::name)
}

/// The zones of a country, by its two letters.
pub(crate) fn zones_of(country: &str) -> Vec<&'static str> {
    let theirs = heads().map(Line::city);
    let theirs = theirs.filter(|(_, code)| *code == country);
    theirs.map(|(zone, _)| zone).collect()
}

/// The country a device is set to, out of the languages it reads in: `NZ` of `en-NZ`.
pub(crate) fn country_of(locales: &[String]) -> Option<String> {
    let parts = locales.first()?.split(['-', '_']).skip(1);
    let country = parts
        .take_while(|part| part.len() > 1)
        .find(|part| part.len() == 2)?;
    Some(country.to_ascii_uppercase())
}

/// The cities that what was typed names, those it begins first. A country answers with the city each
/// of its zones is called by, since that is all there is to choose in it, and cities that read alike
/// on one clock answer as one.
pub(crate) fn found(typed: &str, most: usize) -> Vec<City> {
    let typed = folded(typed);
    if typed.is_empty() {
        return Vec::new();
    }
    let countries = lines(COUNTRIES, 1).filter(|line| line.answers(&typed).is_some());
    let countries: Vec<&str> = countries.map(|line| line.keys).collect();
    let mut before = "";
    let mut found: Vec<(usize, Line)> = lines(CITIES, 2)
        .filter_map(|line| {
            let (zone, country) = line.city();
            let is_head = std::mem::replace(&mut before, zone) != zone;
            let by_country = is_head & countries.contains(&country);
            let rank = line.answers(&typed).or(by_country.then_some(2))?;
            Some((rank, line))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    let mut told = BTreeSet::new();
    let cities = found.into_iter().map(|(_, line)| line);
    let cities = cities.filter(|line| told.insert((line.city().0, line.name())));
    cities.take(most).map(City::of).collect()
}

#[cfg(test)]
mod tests {
    use view::sentence::Speech;

    use super::*;

    fn told(typed: &str) -> Vec<(&'static str, &'static str)> {
        let found = found(typed, 40).into_iter();
        found.map(|city| (city.name, city.zone)).collect()
    }

    #[test]
    fn every_zone_has_a_city_it_is_called_by_in_a_country_that_has_a_name() {
        let named: BTreeSet<&str> = heads().map(|head| head.city().0).collect();
        let zones: BTreeSet<&str> = recurring::zones::all().collect();
        assert_eq!(named, zones);
        assert_eq!(
            heads().count(),
            zones.len(),
            "the lines of a zone stand together"
        );
        for line in lines(CITIES, 2) {
            let (zone, country) = line.city();
            assert!(!line.name().is_empty(), "a line of {zone} has no name");
            assert!(!country_named(country).is_empty(), "{country} has no name");
        }
    }

    #[test]
    fn a_city_is_found_by_any_of_its_names_and_by_the_beginning_of_one() {
        let seoul = ("Seoul", "Asia/Seoul");
        for typed in ["Seoul", "seo", "서울", "서우", " SEOUL "] {
            assert_eq!(told(typed).first(), Some(&seoul), "{typed}");
        }
        assert!(told("sao pau").contains(&("São Paulo", "America/Sao_Paulo")));
        assert!(told("hochiminh").contains(&("Ho Chi Minh", "Asia/Ho_Chi_Minh")));
        assert!(told("kiev").contains(&("Kyiv", "Europe/Kyiv")));
        assert_eq!(told("nowhere at all"), []);
        assert_eq!(told(" "), []);
    }

    #[test]
    fn a_country_answers_with_one_city_for_each_clock_it_has() {
        assert_eq!(
            told("new zeal"),
            [
                ("Auckland", "Pacific/Auckland"),
                ("Chatham", "Pacific/Chatham")
            ]
        );
        assert_eq!(told("대한민국"), [("Seoul", "Asia/Seoul")]);
        assert_eq!(found("Seoul", 1)[0].country, "South Korea");
    }

    #[test]
    fn cities_that_read_alike_on_one_clock_answer_as_one() {
        assert_eq!(told("taizhou"), [("Taizhou", "Asia/Shanghai")]);
        let two = [
            ("Changzhou", "Asia/Shanghai"),
            ("Cangzhou", "Asia/Shanghai"),
        ];
        assert_eq!(told("창저우"), two);
        let korean = Speech::brought("ko").saying(|| told("창저우"));
        assert_eq!(korean, [("창저우", "Asia/Shanghai")]);
    }

    #[test]
    fn the_country_of_a_device_stands_in_its_first_language() {
        let of = |tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|tag| (*tag).to_owned()).collect();
            country_of(&tags)
        };
        assert_eq!(of(&["en-NZ", "ko-KR"]).as_deref(), Some("NZ"));
        assert_eq!(of(&["zh-Hant-TW"]).as_deref(), Some("TW"));
        assert_eq!(of(&["ko_kr"]).as_deref(), Some("KR"));
        assert_eq!(of(&["ko"]), None);
        assert_eq!(of(&["en-u-ca-iso8601"]), None);
        assert_eq!(of(&[]), None);
    }
}
