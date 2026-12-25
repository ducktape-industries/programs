//! What Tidy says in sentences of its own, in the language the app is in: English or Korean. The
//! names of its buttons are the sidebar's, which are English.
use view::Window;

/// A language Tidy speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tongue {
    English,
    Korean,
}

impl Tongue {
    pub(crate) fn of(window: &Window) -> Self {
        match window.language("en", &["ko"]) {
            "ko" => Tongue::Korean,
            _ => Tongue::English,
        }
    }

    pub(crate) fn how(self) -> &'static str {
        match self {
            Tongue::English => "How should it be tidied?",
            Tongue::Korean => "어떻게 정리할까요?",
        }
    }

    pub(crate) fn said_before(self) -> &'static str {
        match self {
            Tongue::English => "What you said before",
            Tongue::Korean => "최근에 적은 말",
        }
    }

    pub(crate) fn who(self) -> &'static str {
        match self {
            Tongue::English => "Who tidies?",
            Tongue::Korean => "누가 정리할까요?",
        }
    }

    pub(crate) fn pick_who(self) -> &'static str {
        match self {
            Tongue::English => "Pick who tidies",
            Tongue::Korean => "누가 정리할지 고르기",
        }
    }

    pub(crate) fn will_tidy(self, agent: &str) -> String {
        match self {
            Tongue::English => format!("{agent} tidies"),
            Tongue::Korean => format!("{} 정리", as_subject(agent)),
        }
    }

    pub(crate) fn reading(self) -> &'static str {
        match self {
            Tongue::English => "Reading",
            Tongue::Korean => "불러오는 중",
        }
    }

    pub(crate) fn nobody_to_ask(self) -> &'static str {
        match self {
            Tongue::English => "There is no agent you can ask",
            Tongue::Korean => "부탁할 수 있는 에이전트가 없습니다",
        }
    }

    pub(crate) fn find_an_agent(self) -> &'static str {
        match self {
            Tongue::English => "Find an agent",
            Tongue::Korean => "에이전트 찾기",
        }
    }

    pub(crate) fn nobody_named(self) -> &'static str {
        match self {
            Tongue::English => "No agent by that name",
            Tongue::Korean => "그 이름의 에이전트가 없습니다",
        }
    }

    pub(crate) fn tidying(self, agent: &str) -> String {
        match self {
            Tongue::English => format!("{agent} is tidying"),
            Tongue::Korean => format!("{} 정리하는 중", as_subject(agent)),
        }
    }

    pub(crate) fn in_doubt(self, agent: &str) -> String {
        match self {
            Tongue::English => format!("{agent}: not yet known whether the ask went through"),
            Tongue::Korean => format!("{agent}: 부탁이 전해졌는지 아직 모릅니다"),
        }
    }

    pub(crate) fn tidied(self, agent: &str) -> String {
        match self {
            Tongue::English => format!("Tidied by {agent}"),
            Tongue::Korean => format!("{} 정리함", as_subject(agent)),
        }
    }

    pub(crate) fn removed(self, rows: usize) -> String {
        match self {
            Tongue::English => format!("{rows} removed"),
            Tongue::Korean => format!("{rows}개 뺌"),
        }
    }

    pub(crate) fn undo(self, agent: &str) -> String {
        match self {
            Tongue::English => format!("Undo {agent}'s tidy"),
            Tongue::Korean => format!("{} 한 정리 되돌리기", as_subject(agent)),
        }
    }

    pub(crate) fn did_not_read(self, agent: &str, why: &str) -> String {
        match self {
            Tongue::English => format!("{agent}'s tidy did not read: {why}"),
            Tongue::Korean => format!("{agent}의 답을 읽지 못했습니다: {why}"),
        }
    }

    pub(crate) fn did_not_tidy(self, agent: &str, words: &str) -> String {
        match self {
            Tongue::English => format!("{agent} did not tidy: {words}"),
            Tongue::Korean => format!("{} 정리하지 않았습니다: {words}", as_subject(agent)),
        }
    }

    pub(crate) fn was_not_asked(self, agent: &str, why: &str) -> String {
        match self {
            Tongue::English => format!("{agent} was not asked: {why}"),
            Tongue::Korean => format!("{agent}에게 부탁하지 못했습니다: {why}"),
        }
    }
}

fn as_subject(name: &str) -> String {
    const SYLLABLES: std::ops::RangeInclusive<char> = '가'..='힣';
    const FINALS: u32 = 28;
    let last = name.chars().last().filter(|last| SYLLABLES.contains(last));
    let ends_closed = last.is_some_and(|last| !(last as u32 - '가' as u32).is_multiple_of(FINALS));
    match ends_closed {
        true => format!("{name}이"),
        false => format!("{name}가"),
    }
}

#[cfg(test)]
mod tests {
    use super::Tongue;

    #[test]
    fn a_korean_name_takes_the_particle_its_last_syllable_asks_for() {
        for (name, says) in [
            ("tech", "tech가 정리함"),
            ("먹구름", "먹구름이 정리함"),
            ("오리", "오리가 정리함"),
        ] {
            assert_eq!(Tongue::Korean.tidied(name), says);
        }
    }
}
