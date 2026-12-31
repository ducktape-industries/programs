//! What a view says of itself in the app's own places: the rows that open its pages in the app's
//! menus, and its sections of the app's help. Both stand in its manifest, so the app lays them out
//! before the view has run.
use crate::line::Line;
use crate::wire::manifest::is_menu_row;
pub use crate::wire::menus::Menu;

/// A row that opens this view, in a menu of the app's. Its texts are sentences the manifest says, in English, as
/// [`View::NAME`](crate::View::NAME) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuRow {
    pub menu: Menu,
    /// What the view is handed as its `host.route` when the row is picked, `""` for its front.
    pub route: &'static str,
    /// An icon as [`View::ICON`](crate::View::ICON) names one, drawn on a phone.
    pub icon: &'static str,
    pub name: &'static str,
    /// What the row opens, in a line, where its name does not say it, else `""`: under the name on a phone, and
    /// what a screen reader adds.
    pub about: &'static str,
}

/// A section of the app's help about this view: a title over paragraphs, each a sentence the manifest says, in English.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelpSection {
    pub title: &'static str,
    pub says: &'static [&'static str],
}

impl Line<'_> {
    /// The rows of a view, as `wire::manifest::menus` reads them.
    pub(crate) const fn menus(mut self, rows: &[MenuRow], cards: &[&str]) -> usize {
        if rows.is_empty() {
            return self.at;
        }
        let mut i = 0;
        while i < rows.len() {
            let row = &rows[i];
            assert!(
                is_menu_row(row.route, row.icon),
                "MENUS gives each row a route, or \"\", and an icon, with no space or comma (invites, icons/user-plus.svg)"
            );
            self.put(if i == 0 { b"[{" } else { b",{" });
            self.member("menu");
            self.quoted(row.menu.as_str());
            if !row.route.is_empty() {
                self.put(b",");
                self.member("route");
                self.quoted(row.route);
            }
            self.put(b",");
            let mut at = 0;
            while at < cards.len() {
                if crate::line::is_same(cards[at].as_bytes(), row.route.as_bytes()) {
                    self.member("card");
                    self.put(b"true,");
                    break;
                }
                at += 1;
            }
            self.member("icon");
            self.quoted(row.icon);
            self.put(b",");
            self.member("name");
            self.quoted(row.name);
            if !row.about.is_empty() {
                self.put(b",");
                self.member("about");
                self.quoted(row.about);
            }
            self.put(b"}");
            i += 1;
        }
        self.put(b"]");
        self.at
    }

    /// The sections of a view, as `wire::manifest::help` reads them.
    pub(crate) const fn help(mut self, sections: &[HelpSection]) -> usize {
        if sections.is_empty() {
            return self.at;
        }
        let mut i = 0;
        while i < sections.len() {
            let section = &sections[i];
            assert!(!section.says.is_empty(), "a section of HELP says something");
            self.put(if i == 0 { b"[{" } else { b",{" });
            self.member("title");
            self.quoted(section.title);
            self.put(b",");
            self.member("says");
            let mut n = 0;
            while n < section.says.len() {
                self.put(if n == 0 { b"[" } else { b"," });
                self.quoted(section.says[n]);
                n += 1;
            }
            self.put(b"]}");
            i += 1;
        }
        self.put(b"]");
        self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::manifest;
    use crate::wire::menus as read;

    const ROWS: &[MenuRow] = &[
        MenuRow {
            menu: Menu::Account,
            route: "invites",
            icon: "icons/user-plus.svg",
            name: "Invite \"someone\"…",
            about: "A link.",
        },
        MenuRow {
            menu: Menu::Node,
            route: "",
            icon: "icons/activity.svg",
            name: "This node…",
            about: "",
        },
    ];
    const SECTIONS: &[HelpSection] = &[
        HelpSection {
            title: "The sidebar",
            says: &["Now is first.", "Desk is next."],
        },
        HelpSection {
            title: "Inviting",
            says: &["A link."],
        },
    ];

    fn written(line: impl Fn(Line<'_>) -> usize) -> String {
        let mut bytes = vec![0; line(Line { out: None, at: 0 })];
        let len = line(Line {
            out: Some(&mut bytes),
            at: 0,
        });
        assert_eq!(len, bytes.len());
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn a_view_reads_back_in_the_apps_menus_and_help_as_it_said_itself() {
        let line = written(|line| line.menus(ROWS, &["invites"]));
        let rows = manifest::menus(&format!("{}{line}", "\n".repeat(27)));
        let given = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let row = |row: &MenuRow| read::MenuRow {
            menu: row.menu,
            card: row.route == "invites",
            route: given(row.route),
            icon: row.icon.to_owned(),
            name: row.name.to_owned(),
            about: given(row.about),
        };
        assert_eq!(rows, ROWS.iter().map(row).collect::<Vec<_>>(), "{line}");

        let line = written(|line| line.help(SECTIONS));
        let sections = manifest::help(&format!("{}{line}", "\n".repeat(28)));
        let section = |section: &HelpSection| read::HelpSection {
            title: section.title.to_owned(),
            says: section.says.iter().copied().map(str::to_owned).collect(),
        };
        let all: Vec<_> = SECTIONS.iter().map(section).collect();
        assert_eq!(sections, all, "{line}");

        assert_eq!(written(|line| line.menus(&[], &[])), "");
        assert_eq!(written(|line| line.help(&[])), "");
    }
}
