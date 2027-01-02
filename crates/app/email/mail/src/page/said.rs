//! A page read as a document: its blocks, its marked words and the pictures it carries, each where it
//! stands. Its looks are its writer's and are left out, and nothing it names is fetched.
use prose::{Block, Marker, Marks, Text};

use super::places::host;
use super::{
    BLOCKS, BOXES, BULLET, CID, Reads, address, attribute, begins, goes_through, is_one_of, signs,
};
use crate::reading::drawn_as_read;

/// How much of a page is told apart: one of more blocks, marked words, cells and pictures is read as
/// its text alone.
const MOST: usize = 10_000;
/// How deep its lists and quotes stand in each other; what stands deeper stands there.
const DEEPEST: usize = 16;
/// The most columns of a table; one of more is no table for a person.
const COLUMNS: usize = 32;

/// One piece of what a mail says, from its first word to its last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Said(Block),
    /// A picture the mail carries under this id, and what it shows in words.
    Picture {
        id: String,
        words: String,
    },
}

/// What a mail says itself, and what it quotes of the mails before it at its end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub own: Vec<Piece>,
    pub quoted: Vec<Piece>,
}

enum Frame {
    Quote,
    /// A list, with the number of its next item where it counts them.
    List(Option<u64>),
    Item(Marker),
}

/// A table while it is read: its cells, as long as they hold words alone. One that holds more lays its
/// page out, and what stands in it is read as any words are.
#[derive(Default)]
struct Grid {
    rows: Vec<Vec<Text>>,
    in_cell: bool,
    lays_out: bool,
}

#[derive(Default)]
struct Open {
    bold: usize,
    italic: usize,
    strike: usize,
    code: usize,
    link: Option<String>,
    /// The link holds a picture and no words yet.
    is_pictured: bool,
}

#[derive(Default)]
struct Reader {
    /// Each piece, and whether it is a picture in a quote.
    pieces: Vec<(Piece, bool)>,
    frames: Vec<(Frame, Vec<Block>)>,
    /// How many lists, items and quotes are open beyond [`DEEPEST`].
    too_deep: usize,
    grids: Vec<Grid>,
    words: Text,
    heading: Option<usize>,
    open: Open,
    /// The language and the lines of the code that is open.
    code: Option<(String, String)>,
    told_apart: usize,
}

fn word(written: &str) -> String {
    drawn_as_read(signs::read(written).into_owned())
}

/// Words with the spaces and the lines they are written in.
fn as_laid(written: &str) -> String {
    let mut laid = String::with_capacity(written.len());
    for piece in written.split_inclusive(char::is_whitespace) {
        let bare = piece.trim_end();
        laid.push_str(&word(bare));
        laid.push_str(&piece[bare.len()..]);
    }
    laid.retain(|c| c != '\r');
    laid
}

/// A Content-ID as a page's address writes it, its `%XX` read.
pub(crate) fn named(written: &str) -> String {
    let mut bytes = Vec::with_capacity(written.len());
    let mut rest = written.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let digits = after.get(..2).filter(|_| *first == b'%');
        let digits = digits.and_then(|digits| std::str::from_utf8(digits).ok());
        let read = digits.and_then(|digits| u8::from_str_radix(digits, 16).ok());
        bytes.push(read.unwrap_or(*first));
        rest = if read.is_some() { &after[2..] } else { after };
    }
    String::from_utf8(bytes).unwrap_or_else(|_| written.to_owned())
}

/// An item, its box read where it begins with one in place of a number.
fn item(marker: Marker, mut body: Vec<Block>) -> Block {
    let words = match body.first_mut() {
        Some(Block::Paragraph(words)) if marker == Marker::Sign(BULLET.to_owned()) => words,
        _ => return Block::Item(marker, body),
    };
    let mut boxes = BOXES.into_iter();
    let Some((sign, done)) = boxes.find(|(sign, _)| words.text.starts_with(*sign)) else {
        return Block::Item(marker, body);
    };
    *words = words.after(sign.len_utf8()).trimmed();
    Block::Item(Marker::Task { done }, body)
}

fn joined(cells: Vec<Text>) -> Text {
    let mut line = Text::default();
    for cell in cells.into_iter().filter(|cell| !cell.text.is_empty()) {
        if !line.text.is_empty() {
            line.push(" ", Marks::default());
        }
        line.append(cell);
    }
    line
}

impl Grid {
    fn is_a_table(&self) -> bool {
        let filled = |row: &&Vec<Text>| {
            let cells = row.iter().filter(|cell| !cell.text.is_empty());
            cells.count() > 1
        };
        let is_narrow = self.rows.iter().all(|row| row.len() <= COLUMNS);
        is_narrow & (self.rows.iter().filter(filled).count() > 1)
    }
}

impl Reader {
    fn is_full(&self) -> bool {
        self.told_apart > MOST
    }

    fn marks(&self) -> Marks {
        Marks {
            bold: self.open.bold > 0,
            italic: self.open.italic > 0,
            strike: self.open.strike > 0,
            code: self.open.code > 0,
            quiet: false,
            link: self.open.link.clone(),
        }
    }

    fn push(&mut self, words: &str, marks: Marks) {
        if words.is_empty() {
            return;
        }
        self.told_apart += usize::from(marks != Marks::default());
        self.open.is_pictured &= marks.link.is_none();
        self.words.push(words, marks);
    }

    fn put(&mut self, block: Block) {
        self.told_apart += 1;
        match self.frames.last_mut() {
            Some((_, blocks)) => blocks.push(block),
            None => self.pieces.push((Piece::Said(block), false)),
        }
    }

    fn drops_the_last_line_if_blank(&mut self) {
        let at = self.words.text.rfind('\n').map_or(0, |at| at + 1);
        if signs::is_blank(&self.words.text[at..]) {
            self.words.truncate(at);
        }
    }

    fn flush(&mut self) {
        self.drops_the_last_line_if_blank();
        let words = std::mem::take(&mut self.words).trimmed();
        if words.text.is_empty() {
            return;
        }
        self.put(match self.heading {
            Some(level) => Block::Heading(level, words),
            None => Block::Paragraph(words),
        });
    }

    fn gap(&mut self) {
        let is_apart = self.words.text.is_empty() | self.words.text.ends_with([' ', '\n']);
        if !is_apart {
            self.words.push(" ", Marks::default());
        }
    }

    fn line(&mut self) {
        let goes_on = !self.words.text.is_empty() & !self.words.text.ends_with('\n');
        if goes_on {
            self.line_ends();
        }
    }

    fn line_ends(&mut self) {
        self.drops_the_last_line_if_blank();
        let is_said = !self.words.text.is_empty() & !self.words.text.ends_with("\n\n");
        if is_said {
            self.words.push("\n", Marks::default());
        }
        let ends = self.words.text.ends_with("\n\n") & !self.collects();
        if ends {
            self.flush();
        }
    }

    fn collects(&self) -> bool {
        self.grids.last().is_some_and(|grid| !grid.lays_out)
    }

    fn cell_ends(&mut self) {
        let grid = self.grids.last_mut();
        let is_open = grid.is_some_and(|grid| std::mem::take(&mut grid.in_cell));
        let holds_words = is_open & self.collects();
        if !holds_words {
            return;
        }
        self.drops_the_last_line_if_blank();
        let cell = std::mem::take(&mut self.words).trimmed();
        self.told_apart += 1;
        let Some(grid) = self.grids.last_mut() else {
            return;
        };
        match grid.rows.last_mut() {
            Some(row) => row.push(cell),
            None => grid.rows.push(vec![cell]),
        }
    }

    fn row(&mut self) {
        self.cell_ends();
        if !self.collects() {
            return self.line();
        }
        if let Some(grid) = self.grids.last_mut() {
            let is_new = grid.rows.last().is_none_or(|row| !row.is_empty());
            if is_new {
                grid.rows.push(Vec::new());
            }
        }
    }

    /// Before what no cell of words holds: the table it stands in lays the page out, and the cells
    /// read so far are lines of it.
    fn lays_out(&mut self) {
        let Some(grid) = self.grids.last_mut().filter(|grid| !grid.lays_out) else {
            return;
        };
        grid.lays_out = true;
        let rows = std::mem::take(&mut grid.rows);
        let words = std::mem::take(&mut self.words);
        self.put_lines(rows);
        self.words = words;
    }

    fn put_lines(&mut self, rows: Vec<Vec<Text>>) {
        for row in rows {
            self.words = joined(row);
            self.flush();
        }
    }

    fn table_ends(&mut self) {
        self.cell_ends();
        let Some(mut grid) = self.grids.pop() else {
            return;
        };
        if grid.lays_out {
            return self.flush();
        }
        grid.rows
            .retain(|row| row.iter().any(|cell| !cell.text.is_empty()));
        self.flush();
        match grid.is_a_table() {
            true => self.put(Block::Table(grid.rows)),
            false => self.put_lines(grid.rows),
        }
    }

    fn stands_apart(&mut self) {
        self.lays_out();
        self.flush();
    }

    fn goes_in(&mut self, frame: Frame) {
        match self.frames.len() < DEEPEST {
            true => self.frames.push((frame, Vec::new())),
            false => self.too_deep += 1,
        }
    }

    /// Closes the innermost list, item or quote.
    fn closes_one(&mut self) {
        self.flush();
        let Some((frame, blocks)) = self.frames.pop() else {
            return;
        };
        match frame {
            Frame::List(_) => self.put_items(blocks),
            _ if blocks.is_empty() => {}
            Frame::Quote => self.put(Block::Quote(blocks)),
            Frame::Item(marker) => self.put(item(marker, blocks)),
        }
    }

    /// A list right in a list stands under the item before it.
    fn put_items(&mut self, items: Vec<Block>) {
        let before = match self.frames.last_mut() {
            Some((Frame::List(_), before)) => before.last_mut(),
            _ => None,
        };
        match before {
            Some(Block::Item(_, body)) => body.extend(items),
            _ => items.into_iter().for_each(|item| self.put(item)),
        }
    }

    fn closes_to(&mut self, stay: usize) {
        while self.frames.len() > stay {
            self.closes_one();
        }
    }

    fn goes_out(&mut self, of: impl Fn(&Frame) -> bool) {
        self.stands_apart();
        if self.too_deep > 0 {
            self.too_deep -= 1;
            return;
        }
        let at = self.frames.iter().rposition(|(frame, _)| of(frame));
        self.closes_to(at.unwrap_or(self.frames.len()));
    }

    fn item(&mut self) {
        self.stands_apart();
        let is_list = |(frame, _): &(Frame, Vec<Block>)| matches!(frame, Frame::List(_));
        let is_item = |(frame, _): &(Frame, Vec<Block>)| matches!(frame, Frame::Item(_));
        let list = self.frames.iter().rposition(is_list).map(|at| at + 1);
        let stay = list.or_else(|| self.frames.iter().rposition(is_item));
        if self.too_deep == 0 {
            self.closes_to(stay.unwrap_or(self.frames.len()));
        }
        let marker = match self.frames.last_mut() {
            Some((Frame::List(Some(next)), _)) => {
                let number = *next;
                *next = next.saturating_add(1);
                format!("{number}.")
            }
            _ => BULLET.to_owned(),
        };
        self.goes_in(Frame::Item(Marker::Sign(marker)));
    }

    /// Puts what the open lists and quotes hold so far before what comes, and has them go on after it.
    fn breaks_open(&mut self) {
        let mut said = Vec::new();
        for (frame, blocks) in self.frames.iter_mut().rev() {
            let mut held = std::mem::take(blocks);
            held.append(&mut said);
            said = match frame {
                Frame::List(_) => held,
                _ if held.is_empty() => held,
                Frame::Quote => vec![Block::Quote(held)],
                Frame::Item(marker) => {
                    let goes_on = Marker::Sign(String::new());
                    vec![item(std::mem::replace(marker, goes_on), held)]
                }
            };
        }
        let said = said.into_iter().map(|block| (Piece::Said(block), false));
        self.pieces.extend(said);
    }

    /// A picture the mail does not carry, by what it shows in words.
    fn unseen(&mut self, words: &str) {
        let marks = Marks {
            quiet: true,
            ..self.marks()
        };
        if words.is_empty() {
            self.open.is_pictured = self.open.link.is_some();
            return;
        }
        self.gap();
        self.push(words, marks);
        self.gap();
    }

    /// A link that holds a picture alone is read by the place it leads to.
    fn link_ends(&mut self) {
        let is_unsaid = std::mem::take(&mut self.open.is_pictured);
        let link = self.open.link.clone().filter(|_| is_unsaid);
        if let Some(place) = link.as_deref().and_then(host) {
            self.gap();
            self.push(place, self.marks());
        }
        self.open.link = None;
    }

    fn picture(&mut self, tag: &str) {
        let words = attribute(tag, "alt").map(drawn_as_read).unwrap_or_default();
        let source = attribute(tag, "src").unwrap_or_default();
        let id = begins(&source, CID).then(|| named(&source[CID.len()..]));
        let Some(id) = id.filter(|id| !id.is_empty()) else {
            return self.unseen(&words);
        };
        self.stands_apart();
        let is_quoted = matches!(self.frames.first(), Some((Frame::Quote, _)));
        self.breaks_open();
        self.told_apart += 1;
        self.open.is_pictured = self.open.link.is_some();
        let picture = Piece::Picture { id, words };
        self.pieces.push((picture, is_quoted));
    }

    fn code_ends(&mut self) {
        let Some((lang, lines)) = self.code.take() else {
            return;
        };
        let lines = lines.strip_prefix('\n').unwrap_or(&lines);
        let lines = lines.trim_end_matches('\n');
        if !lines.is_empty() {
            self.put(Block::Code(lang, lines.to_owned()));
        }
    }

    fn opens_in_code(&mut self, name: &str, tag: &str) {
        let Some((lang, lines)) = &mut self.code else {
            return;
        };
        let is_said = !lines.is_empty() & !lines.ends_with('\n');
        let ends_the_line = (name == "br") | (is_one_of(BLOCKS, name) & is_said);
        if ends_the_line {
            lines.push('\n');
        }
        let class = attribute(tag, "class").filter(|_| (name == "code") & lang.is_empty());
        let named = class
            .as_deref()
            .and_then(|class| class.strip_prefix("language-"));
        if let Some(named) = named {
            *lang = named.to_owned();
        }
    }

    fn weight(&mut self, name: &str) -> Option<&mut usize> {
        match name {
            "b" | "strong" => Some(&mut self.open.bold),
            "i" | "em" => Some(&mut self.open.italic),
            "s" | "strike" | "del" => Some(&mut self.open.strike),
            "code" | "tt" | "kbd" | "samp" => Some(&mut self.open.code),
            _ => None,
        }
    }

    /// Ends the line, or the whole block, at a tag that only parts words.
    fn parts(&mut self, name: &str) {
        let in_a_cell = self.collects();
        match name {
            "td" | "th" => self.gap(),
            "p" if !in_a_cell => self.flush(),
            "p" => self.line(),
            _ if is_one_of(BLOCKS, name) => self.line(),
            _ => {}
        }
    }

    /// Ends all that is open at the end of a page.
    fn ends(&mut self) {
        self.code_ends();
        while !self.grids.is_empty() {
            self.table_ends();
        }
        self.closes_to(0);
        self.flush();
        self.heading = None;
        self.too_deep = 0;
        self.open = Open::default();
    }
}

fn heading(name: &str) -> Option<usize> {
    let level = name.strip_prefix('h')?.parse().ok()?;
    (1..=6).contains(&level).then_some(level)
}

impl Reads for Reader {
    fn words(&mut self, words: &str) {
        if self.is_full() {
            return;
        }
        if let Some((_, lines)) = &mut self.code {
            lines.push_str(&as_laid(words));
            return;
        }
        let is_apart = self.words.text.is_empty() | self.words.text.ends_with([' ', '\n']);
        let mut follows = words.starts_with(char::is_whitespace) & !is_apart;
        let mut said = String::with_capacity(words.len());
        for one in words.split_whitespace() {
            if follows {
                said.push(' ');
            }
            follows = true;
            said.push_str(&word(one));
        }
        if follows & words.ends_with(char::is_whitespace) {
            said.push(' ');
        }
        let marks = match said.trim().is_empty() {
            true => Marks::default(),
            false => self.marks(),
        };
        self.push(&said, marks);
    }

    fn opens(&mut self, name: &str, tag: &str) {
        if self.is_full() {
            return;
        }
        if self.code.is_some() {
            return self.opens_in_code(name, tag);
        }
        if let Some(open) = self.weight(name) {
            *open += 1;
            return;
        }
        let level = heading(name);
        match name {
            "a" => {
                self.link_ends();
                self.open.link = address(tag);
            }
            "img" => self.picture(tag),
            "br" => self.line_ends(),
            "hr" => {
                self.stands_apart();
                self.put(Block::Rule);
            }
            "pre" => {
                self.stands_apart();
                self.code = Some((String::new(), String::new()));
            }
            "blockquote" => {
                self.stands_apart();
                self.goes_in(Frame::Quote);
            }
            "ul" => {
                self.stands_apart();
                self.goes_in(Frame::List(None));
            }
            "ol" => {
                self.stands_apart();
                let first = attribute(tag, "start").and_then(|first| first.parse().ok());
                self.goes_in(Frame::List(Some(first.unwrap_or(1))));
            }
            "li" => self.item(),
            "table" => {
                self.stands_apart();
                self.told_apart += 1;
                self.grids.push(Grid::default());
            }
            "tr" => self.row(),
            "td" | "th" if self.collects() => {
                self.cell_ends();
                if let Some(grid) = self.grids.last_mut() {
                    grid.in_cell = true;
                }
            }
            _ if level.is_some() => {
                self.stands_apart();
                self.heading = level;
            }
            _ => self.parts(name),
        }
    }

    fn closes(&mut self, name: &str) {
        if self.is_full() {
            return;
        }
        if self.code.is_some() {
            if name == "pre" {
                self.code_ends();
            }
            return;
        }
        if let Some(open) = self.weight(name) {
            *open = open.saturating_sub(1);
            return;
        }
        match name {
            "a" => self.link_ends(),
            "blockquote" => self.goes_out(|frame| matches!(frame, Frame::Quote)),
            "ul" | "ol" => self.goes_out(|frame| matches!(frame, Frame::List(_))),
            "li" => self.goes_out(|frame| matches!(frame, Frame::Item(_))),
            "table" => self.table_ends(),
            "tr" => self.row(),
            "td" | "th" if self.collects() => self.cell_ends(),
            _ if heading(name).is_some() => {
                self.flush();
                self.heading = None;
            }
            _ => self.parts(name),
        }
    }
}

/// The pieces of a page with the quotes at its end apart, and the line that says whose they are.
fn parted(pieces: Vec<(Piece, bool)>) -> Page {
    let is_a_quote = |(piece, is_in_a_quote): &(Piece, bool)| {
        *is_in_a_quote | matches!(piece, Piece::Said(Block::Quote(_)))
    };
    let last_own = pieces.iter().rposition(|piece| !is_a_quote(piece));
    let own = last_own.map_or(0, |last| last + 1);
    let is_whole = (own == 0) | (own == pieces.len());
    let says_whose = match pieces.get(own.wrapping_sub(1)) {
        Some((Piece::Said(Block::Paragraph(words)), _)) => {
            words.text.ends_with(':') & !words.text.contains('\n') & (own > 1)
        }
        _ => false,
    };
    let own = match is_whole {
        true => pieces.len(),
        false => own - usize::from(says_whose),
    };
    let mut pieces = pieces.into_iter().map(|(piece, _)| piece);
    Page {
        own: pieces.by_ref().take(own).collect(),
        quoted: pieces.collect(),
    }
}

/// The pages of a mail as one document; none for one of so many parts that its text alone is read.
pub fn read(pages: impl IntoIterator<Item = impl AsRef<str>>) -> Option<Page> {
    let mut reader = Reader::default();
    for html in pages {
        goes_through(html.as_ref(), &mut reader);
        reader.ends();
    }
    (!reader.is_full()).then(|| parted(reader.pieces))
}

#[cfg(test)]
#[path = "../tests/said.rs"]
mod tests;
