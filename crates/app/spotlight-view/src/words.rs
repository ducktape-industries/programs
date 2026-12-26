//! What the window says of its own, in the languages it is written in; the reader's own picks one.
use view::prelude::Window;

use crate::order::Heading;

#[derive(Clone, Copy)]
pub(crate) enum Tongue {
    English,
    Korean,
}

impl Tongue {
    pub(crate) fn of(window: &Window) -> Self {
        match window.language("en", &["ko"]) {
            "ko" => Self::Korean,
            _ => Self::English,
        }
    }

    pub(crate) fn heading(self, heading: &Heading) -> Option<String> {
        let said = match (heading, self) {
            (Heading::None, _) => return None,
            (Heading::Found(title), _) => return Some(title.clone()),
            (Heading::Recent, Self::English) => "Recent",
            (Heading::Recent, Self::Korean) => "최근",
            (Heading::All, Self::English) => "All",
            (Heading::All, Self::Korean) => "전체",
        };
        Some(said.to_owned())
    }

    pub(crate) fn searching(self) -> &'static str {
        match self {
            Self::English => "Searching messages and pages",
            Self::Korean => "메시지와 페이지에서 찾는 중",
        }
    }

    pub(crate) fn nothing(self, typed: &str) -> String {
        match self {
            Self::English => format!("Nothing matches \u{201c}{typed}\u{201d}"),
            Self::Korean => format!("\u{201c}{typed}\u{201d}와(과) 맞는 항목이 없습니다"),
        }
    }

    pub(crate) fn missed(self) -> &'static str {
        match self {
            Self::English => "Some messages or pages could not be searched.",
            Self::Korean => "검색하지 못한 메시지나 페이지가 있습니다.",
        }
    }
}
