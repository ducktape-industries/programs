//! Formulas over the cells of one row, in the words Excel has for them: reading one, working it out, and
//! writing it with its columns called by name or by number.
use std::fmt::Write as _;

use crate::day::{Date, Day, DayOrder, clock, weekday};
use crate::model::Cell;
use crate::number::Number;

/// Why a formula comes to nothing for a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    DividesByNought,
    /// A division by nought where the divisor was this empty cell.
    DividesByEmpty(u32),
    /// Something of the wrong kind stands where it reads a number or a date.
    Value,
    /// It reads a column that is not there, or itself.
    Reference,
    TooLarge,
}

impl Fault {
    /// As a spreadsheet says it.
    pub fn code(self) -> &'static str {
        match self {
            Fault::DividesByNought | Fault::DividesByEmpty(_) => "#DIV/0!",
            Fault::Value => "#VALUE!",
            Fault::Reference => "#REF!",
            Fault::TooLarge => "#NUM!",
        }
    }
}

type Worked = Result<Cell, Fault>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Plus,
    Less,
    Times,
    Over,
    Power,
    Join,
    Equal,
    Differs,
    Below,
    AtMost,
    Above,
    AtLeast,
}

const SIGNS: [(&str, Sign); 12] = [
    ("<>", Sign::Differs),
    ("<=", Sign::AtMost),
    (">=", Sign::AtLeast),
    ("+", Sign::Plus),
    ("-", Sign::Less),
    ("*", Sign::Times),
    ("/", Sign::Over),
    ("^", Sign::Power),
    ("&", Sign::Join),
    ("=", Sign::Equal),
    ("<", Sign::Below),
    (">", Sign::Above),
];

impl Sign {
    fn written(self) -> &'static str {
        SIGNS
            .iter()
            .find(|(_, sign)| *sign == self)
            .map_or("", |(written, _)| written)
    }

    fn binds(self) -> u8 {
        match self {
            Sign::Power => 5,
            Sign::Times | Sign::Over => 4,
            Sign::Plus | Sign::Less => 3,
            Sign::Join => 2,
            _ => 1,
        }
    }
}

macro_rules! functions {
    ($($name:ident $written:literal $least:literal $most:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Function { $($name),+ }

        impl Function {
            /// Each as it is written, with the fewest and the most it takes.
            const ALL: &'static [(Function, &'static str, usize, usize)] =
                &[$((Function::$name, $written, $least, $most)),+];
        }
    };
}

functions! {
    If "IF" 2 3,
    Ifs "IFS" 2 0xFFFF,
    And "AND" 1 0xFFFF,
    Or "OR" 1 0xFFFF,
    Not "NOT" 1 1,
    IfError "IFERROR" 2 2,
    IsBlank "ISBLANK" 1 1,
    Sum "SUM" 1 0xFFFF,
    Average "AVERAGE" 1 0xFFFF,
    Min "MIN" 1 0xFFFF,
    Max "MAX" 1 0xFFFF,
    Count "COUNT" 1 0xFFFF,
    CountA "COUNTA" 1 0xFFFF,
    Round "ROUND" 1 2,
    RoundUp "ROUNDUP" 1 2,
    RoundDown "ROUNDDOWN" 1 2,
    Int "INT" 1 1,
    Abs "ABS" 1 1,
    Mod "MOD" 2 2,
    Sqrt "SQRT" 1 1,
    Power "POWER" 2 2,
    Len "LEN" 1 1,
    Left "LEFT" 1 2,
    Right "RIGHT" 1 2,
    Mid "MID" 3 3,
    Upper "UPPER" 1 1,
    Lower "LOWER" 1 1,
    Proper "PROPER" 1 1,
    Trim "TRIM" 1 1,
    Concat "CONCAT" 1 0xFFFF,
    Concatenate "CONCATENATE" 1 0xFFFF,
    Substitute "SUBSTITUTE" 3 3,
    Rept "REPT" 2 2,
    Search "SEARCH" 2 2,
    Find "FIND" 2 2,
    Value "VALUE" 1 1,
    Today "TODAY" 0 0,
    MakeDate "DATE" 3 3,
    Year "YEAR" 1 1,
    Month "MONTH" 1 1,
    DayOf "DAY" 1 1,
    Weekday "WEEKDAY" 1 2,
    Days "DAYS" 2 2,
    Edate "EDATE" 2 2,
    Eomonth "EOMONTH" 2 2,
    Hour "HOUR" 1 1,
    Minute "MINUTE" 1 1,
}

/// A formula that was read. Columns are by number.
#[derive(Clone, Debug, PartialEq)]
pub enum Formula {
    Number(Number),
    Text(String),
    Yes(bool),
    Column(u32),
    Negative(Box<Formula>),
    /// A hundredth of it.
    Percent(Box<Formula>),
    Both(Sign, Box<Formula>, Box<Formula>),
    Call(Function, Vec<Formula>),
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(Number),
    Text(String),
    /// In braces.
    Column(String),
    Word(String),
    Sign(Sign),
    Open,
    Close,
    Comma,
    Percent,
}

fn tokens(written: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut rest = written.trim_start();
    while let Some(first) = rest.chars().next() {
        let (token, len) = token(rest, first)?;
        out.push(token);
        rest = rest[len..].trim_start();
    }
    Ok(out)
}

fn token(rest: &str, first: char) -> Result<(Token, usize), String> {
    let one = |token| Ok((token, first.len_utf8()));
    match first {
        '(' => return one(Token::Open),
        ')' => return one(Token::Close),
        ',' | ';' => return one(Token::Comma),
        '%' => return one(Token::Percent),
        '{' => {
            let end = rest
                .find('}')
                .ok_or("a { has no } after it: a column is written {Name}")?;
            return Ok((Token::Column(rest[1..end].to_owned()), end + 1));
        }
        '"' => return quoted(rest),
        _ => {}
    }
    let sign = SIGNS.iter().find(|(written, _)| rest.starts_with(written));
    if let Some((written, sign)) = sign {
        return Ok((Token::Sign(*sign), written.len()));
    }
    let starts_a_number = first.is_ascii_digit() | (first == '.');
    if starts_a_number {
        let len = number_len(rest);
        let number = Number::read(&rest[..len]);
        let number = number.ok_or_else(|| format!("{} is no number", &rest[..len]))?;
        return Ok((Token::Number(number), len));
    }
    let len = rest
        .find(|c: char| !(c.is_alphanumeric() | (c == '_') | (c == '#')))
        .unwrap_or(rest.len());
    match len {
        0 => Err(format!("{first} means nothing in a formula")),
        len => Ok((Token::Word(rest[..len].to_owned()), len)),
    }
}

fn number_len(rest: &str) -> usize {
    let bytes = rest.as_bytes();
    let digits_from = |from: usize| {
        let more = bytes[from..].iter();
        from + more
            .take_while(|byte| byte.is_ascii_digit() | (**byte == b'.'))
            .count()
    };
    let whole = digits_from(0);
    let has_power = bytes
        .get(whole)
        .is_some_and(|byte| [b'e', b'E'].contains(byte));
    if !has_power {
        return whole;
    }
    let signed = bytes
        .get(whole + 1)
        .is_some_and(|byte| [b'+', b'-'].contains(byte));
    let from = whole + 1 + usize::from(signed);
    match digits_from(from.min(bytes.len())) {
        end if end > from => end,
        _ => whole,
    }
}

fn quoted(rest: &str) -> Result<(Token, usize), String> {
    let mut text = String::new();
    let mut chars = rest.char_indices().skip(1).peekable();
    while let Some((at, c)) = chars.next() {
        let is_doubled = chars.peek().is_some_and(|(_, next)| *next == '"');
        match (c, is_doubled) {
            ('"', true) => {
                chars.next();
                text.push('"');
            }
            ('"', false) => return Ok((Token::Text(text), at + 1)),
            _ => text.push(c),
        }
    }
    Err("a \" has no \" after it".to_owned())
}

struct Reader<'r> {
    tokens: Vec<Token>,
    at: usize,
    column: &'r dyn Fn(&str) -> Option<u32>,
}

/// How many brackets and calls may stand inside each other.
const DEEPEST: usize = 64;

impl Reader<'_> {
    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        token
    }

    fn takes(&mut self, token: &Token) -> bool {
        let is_next = self.tokens.get(self.at) == Some(token);
        self.at += usize::from(is_next);
        is_next
    }

    fn whole(&mut self, least: u8, depth: usize) -> Result<Formula, String> {
        let mut left = self.part(depth)?;
        while let Some(Token::Sign(sign)) = self.tokens.get(self.at).cloned() {
            if sign.binds() < least {
                break;
            }
            self.at += 1;
            let right = self.whole(sign.binds() + 1, depth + 1)?;
            left = Formula::Both(sign, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn part(&mut self, depth: usize) -> Result<Formula, String> {
        if depth > DEEPEST {
            return Err("too many brackets stand inside each other".to_owned());
        }
        let Some(token) = self.next() else {
            return Err("it stops before it is whole".to_owned());
        };
        let mut part = match token {
            Token::Number(number) => Formula::Number(number),
            Token::Text(text) => Formula::Text(text),
            Token::Column(name) => self.named(&name)?,
            Token::Word(word) => self.word(&word, depth)?,
            Token::Sign(Sign::Less) => Formula::Negative(Box::new(self.part(depth + 1)?)),
            Token::Sign(Sign::Plus) => self.part(depth + 1)?,
            Token::Open => {
                let inside = self.whole(0, depth + 1)?;
                self.closed()?;
                inside
            }
            Token::Sign(sign) => {
                return Err(format!("nothing stands before {}", sign.written()));
            }
            Token::Close => return Err("a ) closes nothing".to_owned()),
            Token::Comma => return Err("a comma stands where a value should".to_owned()),
            Token::Percent => return Err("nothing stands before %".to_owned()),
        };
        while self.takes(&Token::Percent) {
            part = Formula::Percent(Box::new(part));
        }
        Ok(part)
    }

    fn closed(&mut self) -> Result<(), String> {
        match self.takes(&Token::Close) {
            true => Ok(()),
            false => Err("a ( has no ) after it".to_owned()),
        }
    }

    fn named(&self, name: &str) -> Result<Formula, String> {
        let column = (self.column)(name.trim());
        let column = column.ok_or_else(|| format!("there is no column {name}"))?;
        Ok(Formula::Column(column))
    }

    fn word(&mut self, word: &str, depth: usize) -> Result<Formula, String> {
        let is_called = self.takes(&Token::Open);
        if !is_called {
            return match word.to_ascii_uppercase().as_str() {
                "TRUE" => Ok(Formula::Yes(true)),
                "FALSE" => Ok(Formula::Yes(false)),
                _ => self.named(word),
            };
        }
        let known = Function::ALL
            .iter()
            .find(|(_, written, _, _)| word.eq_ignore_ascii_case(written));
        let Some((function, written, least, most)) = known else {
            return Err(format!(
                "there is no function {word}: the guide's ## Formulas lists them"
            ));
        };
        let mut given = Vec::new();
        let is_empty = self.takes(&Token::Close);
        if !is_empty {
            given.push(self.whole(0, depth + 1)?);
            while self.takes(&Token::Comma) {
                given.push(self.whole(0, depth + 1)?);
            }
            self.closed()?;
        }
        if (*least..=*most).contains(&given.len()) {
            return Ok(Formula::Call(*function, given));
        }
        Err(match given.len() < *least {
            true => format!("{written} takes {least} values at the least"),
            false => format!("{written} takes {most} values at the most"),
        })
    }
}

impl Formula {
    /// Reads `{Spent} / {Orders}`, with an = before it or without. `column` answers the number a name
    /// stands for. What is wrong with it is said in words.
    pub fn read(written: &str, column: &dyn Fn(&str) -> Option<u32>) -> Result<Formula, String> {
        let written = written.trim();
        let written = written.strip_prefix('=').unwrap_or(written);
        let mut reader = Reader {
            tokens: tokens(written)?,
            at: 0,
            column,
        };
        let formula = reader.whole(0, 0)?;
        match reader.tokens.get(reader.at) {
            None => Ok(formula),
            Some(Token::Close) => Err("a ) closes nothing".to_owned()),
            Some(_) => Err("two values stand beside each other with no sign between".to_owned()),
        }
    }

    pub fn reads(&self, seen: &mut Vec<u32>) {
        match self {
            Formula::Column(column) => seen.push(*column),
            Formula::Negative(of) | Formula::Percent(of) => of.reads(seen),
            Formula::Both(_, left, right) => {
                left.reads(seen);
                right.reads(seen);
            }
            Formula::Call(_, given) => given.iter().for_each(|one| one.reads(seen)),
            Formula::Number(_) | Formula::Text(_) | Formula::Yes(_) => {}
        }
    }

    /// Whether what it comes to is another thing on another day.
    pub fn goes_by_the_day(&self) -> bool {
        match self {
            Formula::Call(Function::Today, _) => true,
            Formula::Call(_, given) => given.iter().any(Formula::goes_by_the_day),
            Formula::Negative(of) | Formula::Percent(of) => of.goes_by_the_day(),
            Formula::Both(_, left, right) => left.goes_by_the_day() | right.goes_by_the_day(),
            Formula::Number(_) | Formula::Text(_) | Formula::Yes(_) | Formula::Column(_) => false,
        }
    }

    /// Written again, each column as `column` calls it.
    pub fn written(&self, column: &dyn Fn(u32) -> String) -> String {
        let mut out = String::new();
        self.write(&mut out, column, 0);
        out
    }

    fn write(&self, out: &mut String, column: &dyn Fn(u32) -> String, within: u8) {
        match self {
            Formula::Number(number) => {
                let _ = write!(out, "{number}");
            }
            Formula::Text(text) => {
                let _ = write!(out, "\"{}\"", text.replace('"', "\"\""));
            }
            Formula::Yes(yes) => out.push_str(if *yes { "TRUE" } else { "FALSE" }),
            Formula::Column(number) => out.push_str(&column(*number)),
            Formula::Negative(of) => {
                out.push('-');
                of.write(out, column, Sign::Power.binds() + 1);
            }
            Formula::Percent(of) => {
                of.write(out, column, Sign::Power.binds() + 1);
                out.push('%');
            }
            Formula::Both(sign, left, right) => {
                let is_within = sign.binds() < within;
                if is_within {
                    out.push('(');
                }
                left.write(out, column, sign.binds());
                let _ = write!(out, " {} ", sign.written());
                right.write(out, column, sign.binds() + 1);
                if is_within {
                    out.push(')');
                }
            }
            Formula::Call(function, given) => {
                let written = (Function::ALL.iter())
                    .find(|(one, ..)| one == function)
                    .map_or("", |(_, written, _, _)| written);
                out.push_str(written);
                out.push('(');
                for (at, one) in given.iter().enumerate() {
                    if at > 0 {
                        out.push_str(", ");
                    }
                    one.write(out, column, 0);
                }
                out.push(')');
            }
        }
    }

    /// What it comes to for one row, whose cells `cell` answers. `today` is the day it is for whoever
    /// asks.
    pub fn worked(&self, cell: &dyn Fn(u32) -> Worked, today: i32) -> Worked {
        match (Work { cell, today }).of(self)? {
            Cell::Number(number) => number.rounded(10).map(Cell::Number).ok_or(Fault::TooLarge),
            worked => Ok(worked),
        }
    }
}

struct Work<'w> {
    cell: &'w dyn Fn(u32) -> Worked,
    today: i32,
}

fn kept(number: Option<Number>) -> Worked {
    number.map(Cell::Number).ok_or(Fault::TooLarge)
}

fn text(cell: &Cell) -> String {
    match cell {
        Cell::Empty | Cell::Missing(_) => String::new(),
        Cell::Text(text) | Cell::Link(text) => text.clone(),
        Cell::Number(number) => number.to_string(),
        Cell::Day(day) => day.to_string(),
        Cell::Time(at) => clock(*at),
        Cell::Yes(yes) => if *yes { "yes" } else { "no" }.to_owned(),
        Cell::Choice(choice) => choice.to_string(),
        Cell::Person(account) => format!("<@{account}>"),
    }
}

fn number(cell: &Cell) -> Result<Number, Fault> {
    match cell {
        Cell::Empty | Cell::Missing(_) => Ok(Number::NOUGHT),
        Cell::Number(number) => Ok(*number),
        Cell::Yes(yes) => Ok(Number::from(i64::from(*yes))),
        Cell::Time(at) => Number::from(i64::from(*at))
            .over(Number::from(86_400))
            .ok_or(Fault::TooLarge),
        Cell::Text(text) => Number::read(text).ok_or(Fault::Value),
        _ => Err(Fault::Value),
    }
}

fn whole(cell: &Cell) -> Result<i64, Fault> {
    Ok(number(cell)?.floor())
}

fn day(cell: &Cell) -> Result<Day, Fault> {
    match cell {
        Cell::Day(day) => Ok(*day),
        Cell::Text(text) => Day::read(text, DayOrder::DayFirst, None).ok_or(Fault::Value),
        _ => Err(Fault::Value),
    }
}

fn date(cell: &Cell) -> Result<Date, Fault> {
    Ok(Date::of(day(cell)?.day))
}

fn is_blank(cell: &Cell) -> bool {
    match cell {
        Cell::Empty | Cell::Missing(_) => true,
        Cell::Text(text) => text.is_empty(),
        _ => false,
    }
}

/// Whether it stands for yes.
pub fn holds(cell: &Cell) -> bool {
    match cell {
        Cell::Yes(yes) => *yes,
        Cell::Number(number) => !number.is_nought(),
        cell => !is_blank(cell),
    }
}

fn day_after(from: Day, days: Number) -> Worked {
    let moved = i64::from(from.day).checked_add(days.floor());
    let moved = moved.and_then(|day| i32::try_from(day).ok());
    let day = moved.ok_or(Fault::TooLarge)?;
    Ok(Cell::Day(Day { day, at: from.at }))
}

fn seconds(day: Day) -> i64 {
    i64::from(day.day) * 86_400 + i64::from(day.at.unwrap_or(0))
}

fn first_chars(text: &str, count: i64) -> String {
    let count = usize::try_from(count).unwrap_or(0);
    text.chars().take(count).collect()
}

/// How many letters a text a formula makes may have, as many as a cell of Excel holds: each column
/// that puts another to itself doubles it.
const LONGEST: usize = 32_767;

fn joined(texts: &[String]) -> Worked {
    let long: usize = texts.iter().map(|text| text.chars().count()).sum();
    fits(long, || texts.concat())
}

fn fits(long: usize, text: impl FnOnce() -> String) -> Worked {
    match long <= LONGEST {
        true => Ok(Cell::Text(text())),
        false => Err(Fault::TooLarge),
    }
}

fn replaced(text: &str, wanted: &str, by: &str) -> Worked {
    if wanted.is_empty() {
        return Ok(Cell::Text(text.to_owned()));
    }
    let letters = |text: &str| text.chars().count();
    let times = text.matches(wanted).count();
    let left = letters(text) - times * letters(wanted);
    let long = times.saturating_mul(letters(by)).saturating_add(left);
    fits(long, || text.replace(wanted, by))
}

fn divided(worked: Worked, empty: Option<u32>) -> Worked {
    match (worked, empty) {
        (Err(Fault::DividesByNought), Some(column)) => Err(Fault::DividesByEmpty(column)),
        (worked, _) => worked,
    }
}

impl Work<'_> {
    fn of(&self, formula: &Formula) -> Worked {
        self.operand(formula).map(|(cell, _)| cell)
    }

    /// A value and, only if it is an empty cell, which column it came from. A conditional passes on
    /// the cell it chose; arithmetic produces a number of its own, even when that number is zero.
    fn operand(&self, formula: &Formula) -> Result<(Cell, Option<u32>), Fault> {
        let worked = match formula {
            Formula::Number(number) => Ok(Cell::Number(*number)),
            Formula::Text(text) => Ok(Cell::Text(text.clone())),
            Formula::Yes(yes) => Ok(Cell::Yes(*yes)),
            Formula::Column(column) => {
                let cell = (self.cell)(*column)?;
                let empty = (cell == Cell::Empty).then_some(*column);
                return Ok((cell, empty));
            }
            Formula::Negative(of) => Ok(Cell::Number(number(&self.of(of)?)?.negative())),
            Formula::Percent(of) => {
                let hundredth = Number {
                    digits: 1,
                    places: 2,
                };
                kept(number(&self.of(of)?)?.times(hundredth))
            }
            Formula::Both(sign, left, right) => {
                let left = self.of(left)?;
                let (right, empty) = self.operand(right)?;
                divided(both(*sign, &left, &right), empty)
            }
            Formula::Call(Function::If, given) => {
                let holds = holds(&self.of(&given[0])?);
                match (holds, given.get(2)) {
                    (true, _) => return self.operand(&given[1]),
                    (false, Some(other)) => return self.operand(other),
                    (false, None) => Ok(Cell::Empty),
                }
            }
            Formula::Call(Function::Ifs, given) => {
                for pair in given.chunks(2) {
                    let [asked, then] = pair else {
                        return Err(Fault::Value);
                    };
                    if holds(&self.of(asked)?) {
                        return self.operand(then);
                    }
                }
                Ok(Cell::Empty)
            }
            Formula::Call(Function::IfError, given) => {
                return self.operand(&given[0]).or_else(|_| self.operand(&given[1]));
            }
            Formula::Call(Function::Today, _) => Ok(Cell::Day(self.today.into())),
            Formula::Call(Function::Mod, given) => {
                let left = self.of(&given[0])?;
                let (right, empty) = self.operand(&given[1])?;
                divided(called(Function::Mod, &[left, right]), empty)
            }
            Formula::Call(function, given) => {
                let cells: Result<Vec<Cell>, Fault> =
                    given.iter().map(|one| self.of(one)).collect();
                called(*function, &cells?)
            }
        };
        worked.map(|cell| (cell, None))
    }
}

fn both(sign: Sign, left: &Cell, right: &Cell) -> Worked {
    match (sign, left, right) {
        (Sign::Join, _, _) => joined(&[text(left), text(right)]),
        (Sign::Less, Cell::Day(until), Cell::Day(from)) => {
            let is_timed = until.at.is_some() | from.at.is_some();
            let between = Number::from(seconds(*until) - seconds(*from));
            match is_timed {
                true => kept(between.over(Number::from(86_400))),
                false => Ok(Cell::Number(i64::from(until.day - from.day).into())),
            }
        }
        (Sign::Plus, Cell::Day(from), days) | (Sign::Plus, days, Cell::Day(from)) => {
            day_after(*from, number(days)?)
        }
        (Sign::Less, Cell::Day(from), days) => day_after(*from, number(days)?.negative()),
        (Sign::Less, Cell::Time(until), Cell::Time(from)) => match until >= from {
            true => Ok(Cell::Time(until - from)),
            false => Ok(Cell::Time(until + 86_400 - from)),
        },
        (Sign::Plus, ..) => kept(number(left)?.plus(number(right)?)),
        (Sign::Less, ..) => kept(number(left)?.less(number(right)?)),
        (Sign::Times, ..) => kept(number(left)?.times(number(right)?)),
        (Sign::Over, ..) => {
            let (left, right) = (number(left)?, number(right)?);
            match right.is_nought() {
                true => Err(Fault::DividesByNought),
                false => kept(left.over(right)),
            }
        }
        (Sign::Power, ..) => kept(number(left)?.raised(number(right)?)),
        _ => Ok(Cell::Yes(compared(sign, left, right))),
    }
}

fn compared(sign: Sign, left: &Cell, right: &Cell) -> bool {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let order = match (left, right) {
        (Cell::Day(day), other) | (other, Cell::Day(day)) if !matches!(other, Cell::Day(_)) => {
            let read = crate::formula::day(other).ok();
            let order = read.map(|other| day.cmp(&other));
            let is_turned = matches!(right, Cell::Day(_));
            match (order, is_turned) {
                (Some(order), true) => Some(order.reverse()),
                (order, _) => order,
            }
        }
        (Cell::Day(left), Cell::Day(right)) => Some(left.cmp(right)),
        (Cell::Text(_), other) | (other, Cell::Text(_)) if is_blank(other) => {
            Some(text(left).cmp(&text(right)))
        }
        (Cell::Text(_) | Cell::Link(_), _) | (_, Cell::Text(_) | Cell::Link(_)) => {
            Some(text(left).to_lowercase().cmp(&text(right).to_lowercase()))
        }
        (Cell::Person(left), Cell::Person(right)) => Some(left.cmp(right)),
        _ => match (number(left), number(right)) {
            (Ok(left), Ok(right)) => Some(left.cmp(&right)),
            _ => None,
        },
    };
    match (sign, order) {
        (Sign::Equal, order) => order == Some(Equal),
        (Sign::Differs, order) => order != Some(Equal),
        (_, None) => false,
        (Sign::Below, Some(order)) => order == Less,
        (Sign::AtMost, Some(order)) => order != Greater,
        (Sign::Above, Some(order)) => order == Greater,
        (_, Some(order)) => order != Less,
    }
}

fn numbers(given: &[Cell]) -> Vec<Number> {
    given
        .iter()
        .filter_map(|cell| match cell {
            Cell::Number(number) => Some(*number),
            _ => None,
        })
        .collect()
}

fn summed(numbers: &[Number]) -> Result<Number, Fault> {
    numbers
        .iter()
        .try_fold(Number::NOUGHT, |sum, one| sum.plus(*one))
        .ok_or(Fault::TooLarge)
}

fn end_of(function: Function, given: &[Cell]) -> Worked {
    let days = given.iter().filter_map(|cell| match cell {
        Cell::Day(day) => Some(*day),
        _ => None,
    });
    let is_least = function == Function::Min;
    let day = match is_least {
        true => days.min(),
        false => days.max(),
    };
    let numbers = numbers(given).into_iter();
    let number = match is_least {
        true => numbers.min(),
        false => numbers.max(),
    };
    Ok(match (day, number) {
        (Some(day), None) => Cell::Day(day),
        (_, number) => Cell::Number(number.unwrap_or(Number::NOUGHT)),
    })
}

fn months_on(given: &[Cell]) -> Result<Date, Fault> {
    let months = whole(&given[1])?;
    date(&given[0])?.months_on(months).ok_or(Fault::TooLarge)
}

fn counted(date: Date) -> Worked {
    let day = date.count().ok_or(Fault::TooLarge)?;
    Ok(Cell::Day(day.into()))
}

fn places(given: &[Cell]) -> Result<i32, Fault> {
    let places = given.get(1).map_or(Ok(0), whole)?;
    i32::try_from(places).map_err(|_| Fault::TooLarge)
}

fn place_in(given: &[Cell], folds: bool) -> Worked {
    let (wanted, within) = (text(&given[0]), text(&given[1]));
    let (wanted, within) = match folds {
        true => (wanted.to_lowercase(), within.to_lowercase()),
        false => (wanted, within),
    };
    let at = within.find(&wanted).ok_or(Fault::Value)?;
    let before = within[..at].chars().count() as i64;
    Ok(Cell::Number((before + 1).into()))
}

fn proper(text: &str) -> String {
    let mut starts = true;
    text.chars()
        .flat_map(|c| {
            let turned: Vec<char> = match starts {
                true => c.to_uppercase().collect(),
                false => c.to_lowercase().collect(),
            };
            starts = !c.is_alphabetic();
            turned
        })
        .collect()
}

fn called(function: Function, given: &[Cell]) -> Worked {
    let count = |count: usize| Ok(Cell::Number((count as i64).into()));
    let words = |at: usize| given.get(at).map(text).unwrap_or_default();
    let many = || given.get(1).map_or(Ok(1), whole);
    match function {
        Function::And => Ok(Cell::Yes(given.iter().all(holds))),
        Function::Or => Ok(Cell::Yes(given.iter().any(holds))),
        Function::Not => Ok(Cell::Yes(!holds(&given[0]))),
        Function::IsBlank => Ok(Cell::Yes(is_blank(&given[0]))),
        Function::Sum => Ok(Cell::Number(summed(&numbers(given))?)),
        Function::Average => {
            let numbers = numbers(given);
            let of = Number::from(numbers.len() as i64);
            summed(&numbers)?
                .over(of)
                .map(Cell::Number)
                .ok_or(Fault::DividesByNought)
        }
        Function::Min | Function::Max => end_of(function, given),
        Function::Count => count(numbers(given).len()),
        Function::CountA => count(given.iter().filter(|cell| !is_blank(cell)).count()),
        Function::Round => kept(number(&given[0])?.rounded(places(given)?)),
        Function::RoundUp => kept(number(&given[0])?.cut_long(places(given)?)),
        Function::RoundDown => kept(number(&given[0])?.cut_short(places(given)?)),
        Function::Int => Ok(Cell::Number(number(&given[0])?.floor().into())),
        Function::Abs => Ok(Cell::Number(number(&given[0])?.size())),
        Function::Mod => {
            let (of, by) = (number(&given[0])?, number(&given[1])?);
            let times = of.over(by).ok_or(Fault::DividesByNought)?.floor();
            kept(by.times(times.into()).and_then(|whole| of.less(whole)))
        }
        Function::Sqrt => kept(number(&given[0])?.root()),
        Function::Power => kept(number(&given[0])?.raised(number(&given[1])?)),
        Function::Len => count(words(0).chars().count()),
        Function::Left => Ok(Cell::Text(first_chars(&words(0), many()?))),
        Function::Right => {
            let text = words(0);
            let left_out = text.chars().count() as i64 - many()?;
            let left_out = usize::try_from(left_out).unwrap_or(0);
            Ok(Cell::Text(text.chars().skip(left_out).collect()))
        }
        Function::Mid => {
            let from = usize::try_from(whole(&given[1])? - 1).map_err(|_| Fault::Value)?;
            let rest: String = words(0).chars().skip(from).collect();
            Ok(Cell::Text(first_chars(&rest, whole(&given[2])?)))
        }
        Function::Upper => Ok(Cell::Text(words(0).to_uppercase())),
        Function::Lower => Ok(Cell::Text(words(0).to_lowercase())),
        Function::Proper => Ok(Cell::Text(proper(&words(0)))),
        Function::Trim => {
            let text = words(0);
            let parts: Vec<&str> = text.split_whitespace().collect();
            Ok(Cell::Text(parts.join(" ")))
        }
        Function::Concat | Function::Concatenate => {
            joined(&given.iter().map(text).collect::<Vec<_>>())
        }
        Function::Substitute => replaced(&words(0), &words(1), &words(2)),
        Function::Rept => {
            let times = usize::try_from(whole(&given[1])?).map_err(|_| Fault::Value)?;
            let long = words(0).chars().count().saturating_mul(times);
            fits(long, || words(0).repeat(times))
        }
        Function::Search => place_in(given, true),
        Function::Find => place_in(given, false),
        Function::Value => Ok(Cell::Number(number(&given[0])?)),
        Function::MakeDate => {
            let year = i32::try_from(whole(&given[0])?).map_err(|_| Fault::TooLarge)?;
            let first = Date {
                year,
                month: 1,
                day: 1,
            };
            let months = whole(&given[1])? - 1;
            let month = first.months_on(months).ok_or(Fault::TooLarge)?;
            let day = month.count().ok_or(Fault::TooLarge)?;
            day_after(day.into(), Number::from(whole(&given[2])? - 1))
        }
        Function::Year => Ok(Cell::Number(i64::from(date(&given[0])?.year).into())),
        Function::Month => Ok(Cell::Number(i64::from(date(&given[0])?.month).into())),
        Function::DayOf => Ok(Cell::Number(i64::from(date(&given[0])?.day).into())),
        Function::Weekday => {
            let from_monday = i64::from(weekday(day(&given[0])?.day));
            let starts = given.get(1).map_or(Ok(1), whole)?;
            Ok(Cell::Number(
                match starts {
                    1 => (from_monday + 1) % 7 + 1,
                    2 => from_monday + 1,
                    3 => from_monday,
                    _ => return Err(Fault::Value),
                }
                .into(),
            ))
        }
        Function::Days => {
            let between = i64::from(day(&given[0])?.day) - i64::from(day(&given[1])?.day);
            Ok(Cell::Number(between.into()))
        }
        Function::Edate => counted(months_on(given)?),
        Function::Eomonth => {
            let month = months_on(given)?;
            let first = Date { day: 1, ..month };
            let next = first.months_on(1).ok_or(Fault::TooLarge)?;
            day_after(
                next.count().ok_or(Fault::TooLarge)?.into(),
                Number::from(-1),
            )
        }
        Function::Hour => Ok(Cell::Number(i64::from(second_of(&given[0])? / 3600).into())),
        Function::Minute => Ok(Cell::Number(
            i64::from(second_of(&given[0])? / 60 % 60).into(),
        )),
        Function::If | Function::Ifs | Function::IfError | Function::Today => Err(Fault::Value),
    }
}

fn second_of(cell: &Cell) -> Result<u32, Fault> {
    match cell {
        Cell::Time(at) => Ok(*at),
        Cell::Day(day) => Ok(day.at.unwrap_or(0)),
        _ => Err(Fault::Value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 4] = ["Spent", "Orders", "Last order", "Name"];

    fn column(name: &str) -> Option<u32> {
        let at = NAMES.iter().position(|one| one.eq_ignore_ascii_case(name));
        at.map(|at| at as u32 + 1)
    }

    fn cell(column: u32) -> Worked {
        Ok(match column {
            1 => Cell::Number(Number::read("18240").unwrap()),
            2 => Cell::Number(152.into()),
            3 => Cell::Day(Day::read("2026-08-28", DayOrder::DayFirst, None).unwrap()),
            _ => Cell::Text("Northside Dental".into()),
        })
    }

    fn today() -> i32 {
        Day::read("2026-12-30", DayOrder::DayFirst, None)
            .unwrap()
            .day
    }

    fn comes_to(written: &str) -> String {
        let formula =
            Formula::read(written, &column).unwrap_or_else(|why| panic!("{written}: {why}"));
        match formula.worked(&cell, today()) {
            Ok(cell) => text(&cell),
            Err(fault) => fault.code().to_owned(),
        }
    }

    #[test]
    fn a_formula_comes_to_what_a_spreadsheet_makes_of_it() {
        for (written, says) in [
            ("={Spent}/{Orders}", "120"),
            ("Spent / Orders", "120"),
            ("1 + 2 * 3 ^ 2", "19"),
            ("-2 ^ 2", "4"),
            ("2 ^ -1", "0.5"),
            ("(1 + 2) * 3", "9"),
            ("10 - 4 - 3", "3"),
            ("50%", "0.5"),
            ("1/3*3", "1"),
            ("{Spent}/0", "#DIV/0!"),
            ("{Name}*2", "#VALUE!"),
            ("9^99", "#NUM!"),
            ("IF({Spent}>10000, \"big\", \"small\")", "big"),
            ("IFS({Orders}<100,\"few\",{Orders}<200,\"some\")", "some"),
            ("IFERROR(1/0, \"none\")", "none"),
            ("{Name}&\" (\"&{Orders}&\")\"", "Northside Dental (152)"),
            ("\"say \"\"hi\"\"\"", "say \"hi\""),
            ("{Name}=\"northside dental\"", "yes"),
            ("AND({Orders}>1, NOT({Orders}>200))", "yes"),
            ("ROUND(2.345, 2)", "2.35"),
            ("ROUNDDOWN(2.349, 2)", "2.34"),
            ("ROUNDUP(2.341, 2)", "2.35"),
            ("INT(-2.5)", "-3"),
            ("MOD(-3, 2)", "1"),
            ("SQRT(16)", "4"),
            ("SUM(1, {Orders}, \"x\")", "153"),
            ("AVERAGE(1, 2)", "1.5"),
            ("MIN(3, 1, 2)", "1"),
            ("LEFT({Name}, 5)", "North"),
            ("RIGHT({Name}, 6)", "Dental"),
            ("MID({Name}, 6, 4)", "side"),
            ("LEN({Name})", "16"),
            ("PROPER(\"kai's TEA\")", "Kai'S Tea"),
            ("SUBSTITUTE({Name}, \"Dental\", \"Cafe\")", "Northside Cafe"),
            ("SEARCH(\"DENTAL\", {Name})", "11"),
            ("REPT(\"ab\", 3)", "ababab"),
            ("LEN(REPT(\"a\", 32767))", "32767"),
            ("REPT(\"a\", 32768)", "#NUM!"),
            ("REPT(\"a\", 20000)&REPT(\"a\", 20000)", "#NUM!"),
            ("CONCAT(REPT(\"a\", 20000), REPT(\"a\", 20000))", "#NUM!"),
            ("SUBSTITUTE(REPT(\"a\", 20000), \"a\", \"aa\")", "#NUM!"),
            (
                "LEN(SUBSTITUTE(REPT(\"aa\", 16000), \"aa\", \"b\"))",
                "16000",
            ),
        ] {
            assert_eq!(comes_to(written), says, "{written}");
        }
    }

    #[test]
    fn dates_add_up_by_the_calendar() {
        for (written, says) in [
            ("TODAY()-{Last order}", "124"),
            ("{Last order}+7", "2026-09-04"),
            ("DAYS(TODAY(), {Last order})", "124"),
            ("EDATE({Last order}, 6)", "2027-02-28"),
            ("EOMONTH({Last order}, 0)", "2026-08-31"),
            ("YEAR({Last order})*100+MONTH({Last order})", "202608"),
            ("DATE(2026, 13, 1)", "2027-01-01"),
            ("WEEKDAY({Last order})", "6"),
            ("WEEKDAY({Last order}, 2)", "5"),
            ("{Last order}>\"2026-01-01\"", "yes"),
            ("\"2026-01-01\">{Last order}", "no"),
            ("TODAY()-{Last order}>90", "yes"),
        ] {
            assert_eq!(comes_to(written), says, "{written}");
        }
    }

    #[test]
    fn what_is_wrong_with_a_formula_is_said_in_words() {
        for (written, why) in [
            ("{Spend}", "there is no column Spend"),
            ("Spent +", "it stops before it is whole"),
            ("(1 + 2", "a ( has no ) after it"),
            (
                "1 2",
                "two values stand beside each other with no sign between",
            ),
            (
                "VLOOKUP(1)",
                "there is no function VLOOKUP: the guide's ## Formulas lists them",
            ),
            ("IF(1)", "IF takes 2 values at the least"),
            ("ABS(1, 2)", "ABS takes 1 values at the most"),
            ("\"open", "a \" has no \" after it"),
            ("", "it stops before it is whole"),
        ] {
            assert_eq!(
                Formula::read(written, &column),
                Err(why.to_owned()),
                "{written}"
            );
        }
        let deep = "(".repeat(5000);
        assert!(Formula::read(&deep, &column).is_err());
    }

    #[test]
    fn written_again_it_reads_as_the_same_formula() {
        let named = |column: u32| format!("{{{}}}", NAMES[column as usize - 1]);
        for written in [
            "{Spent} / {Orders}",
            "(1 + 2) * 3",
            "10 - (4 - 3)",
            "-(1 + 2)",
            "-2 ^ 2",
            "-(2 ^ 2)",
            "2 ^ (3 ^ 2)",
            "IF({Spent} > 100, \"a \"\"b\"\"\", TRUE)",
            "(1 + 2)%",
            "{Name} & \"!\"",
        ] {
            let formula = Formula::read(written, &column).unwrap();
            assert_eq!(formula.written(&named), written);
        }
        let numbered = Formula::read("Spent/Orders", &column).unwrap();
        assert_eq!(
            numbered.written(&|column| format!("{{#{column}}}")),
            "{#1} / {#2}"
        );
    }
}
