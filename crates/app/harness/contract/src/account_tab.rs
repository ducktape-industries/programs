//! The tab a link would lead to, as the running Agents declares it. A network can take the provider's
//! update before Agents, or start with older programs.
use programs_role::{CarriedSections, PageRequest, PageRows, Section, ask};

pub fn manifest() -> ask::Carries {
    ask::Carries {
        programs: vec![super::PROGRAM.into()],
        sections: vec![program::view::MANIFEST_SECTION.into()],
        page: PageRequest::first(1),
    }
}

pub fn offered(page: PageRows<CarriedSections>) -> bool {
    let [agents] = page.items.as_slice() else {
        return false;
    };
    declared(&agents.sections)
}

pub fn declared(sections: &[Section]) -> bool {
    let [Section::Read(bytes)] = sections else {
        return false;
    };
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let places = view_wire::manifest::places(text);
    places.iter().any(|place| place.route == super::AI_ACCOUNTS)
}
