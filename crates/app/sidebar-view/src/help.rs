//! What the app's help says of the sidebar: what each of its places holds, by the names they stand
//! under. The name, search and buttons around it are the app's, which tells of them itself.
use view::HelpSection;

use crate::sentences as says;

pub(crate) const SECTIONS: &[HelpSection] = &[HelpSection {
    title: says::sidebar.english(),
    says: &[
        says::now_is_what_others_just.english(),
        says::while_something_waits_for_your.english(),
        says::under_them_is_workspace_networks.english(),
        says::under_resources_program_with_list.english(),
    ],
}];
