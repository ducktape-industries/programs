//! How a quickchat is named on screen, the route that opens one, and the view's other words.

pub fn route_of(route: &str) -> Option<u64> {
    let taken = view::wire::manifest::Taken::of_taken(
        route.trim_matches('/'),
        quickchat_contract::QUICKCHAT,
    )?;
    taken.id.parse().ok()
}

pub fn item_of(route: &str) -> String {
    route_of(route).map_or_else(String::new, |quickchat| quickchat.to_string())
}

pub fn with(name: &str) -> String {
    say!(with_name, name)
}

pub fn quickchat_with(name: &str) -> String {
    say!(quickchat_with_name, name)
}

pub fn ask(name: &str) -> String {
    say!(ask_name, name)
}

pub fn chooses(name: &str) -> String {
    say!(name_choose_agent, name)
}

pub fn renamed(name: &str) -> String {
    say!(renamed_to_name, name)
}

pub fn opens_on(name: &str) -> String {
    say!(open_quickchat_with_name, name)
}

pub fn by(title: &str, name: &str) -> String {
    say!(title_with_name, title, name)
}

pub fn by_at(name: &str, time: &str) -> String {
    say!(name_at_time, name, time)
}

/// The title the program gives a quickchat that begins with this question.
pub fn title_of(question: &str) -> Option<String> {
    let question = messaging_trait::parse_message(question);
    let title = quickchat_contract::Title::of_a_question(&question);
    title.map(|title| title.text)
}

pub fn not_sent(why: &str) -> String {
    say!(not_sent_why, why)
}

pub fn not_asked(text: &str, why: &str) -> String {
    say!(your_question_text_was_not, text, why)
}

pub fn not_renamed(name: &str, why: &str) -> String {
    say!(renaming_to_name_why, name, why)
}

pub fn account(number: u64) -> String {
    say!(account_number, number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_a_quickchat_number_and_anything_else_opens_none() {
        assert_eq!(route_of("/7"), Some(7));
        assert_eq!(route_of("7"), Some(7));
        assert_eq!(route_of("7/12"), Some(7));
        assert_eq!(route_of("quickchat:7/12"), Some(7));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("room/7"), None);
    }

    #[test]
    fn every_route_to_a_quickchat_names_its_number_as_the_item() {
        for route in ["7", "/7", "7/12", "quickchat:7/12"] {
            assert_eq!(item_of(route), "7", "{route}");
        }
    }

    #[test]
    fn a_route_to_no_quickchat_names_no_item() {
        for route in ["", "room/7", "channel-1"] {
            assert_eq!(item_of(route), "", "{route}");
        }
    }
}

#[cfg(test)]
mod taken_routes {
    #[test]
    fn quickchat_takes_its_quickchat_conversations() {
        let taken = view::wire::manifest::taken_type(quickchat::PROGRAM, quickchat::QUICKCHAT);
        assert_eq!(<crate::Quickchats as view::View>::TAKES, [taken.as_str()]);
    }
}
