//! What Email says.
use email_sealed::Unopened;
use view::design;

pub(crate) const TO_HINT: &str = "name@example.com";

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn shut(why: &Unopened) -> String {
    let said = match why {
        Unopened::AppTooOld => say!(this_app_cant_open_sealed),
        Unopened::NoKey => say!(open_app_where_you_read),
        Unopened::KeyBehind => say!(someone_left_this_address_so),
        Unopened::NotAllowed => say!(you_cant_open_this_address),
        Unopened::Damaged => say!(this_device_cant_open_this_mail),
        Unopened::Failed(refusal) => return design::sentence(refusal),
    };
    said.to_owned()
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => say!(account_number, number),
    }
}

pub(crate) fn no_mail_hint(address: &str) -> String {
    say!(what_people_write_to_address, address)
}

pub(crate) fn no_names_hint(ending: &str) -> String {
    say!(mail_to_any_address_ending_in, ending)
}

pub(crate) fn names_under(ending: &str) -> String {
    say!(addresses_under_ending, ending)
}

pub(crate) fn shows_inboxes(list: &str) -> String {
    say!(pick_another_inbox_than, list)
}

pub(crate) fn more_about(address: &str) -> String {
    say!(more_about_address, address)
}

pub(crate) fn unread_count(count: &str) -> String {
    say!(count_unread, count)
}

pub(crate) fn not_yours(address: &str) -> String {
    say!(address_isnt_yours_to_read, address)
}

pub(crate) fn written_by(who: &str, first_words: &str) -> String {
    format!("{who}: {first_words}")
}

pub(crate) fn as_address(who: &str, address: &str) -> String {
    say!(who_as_address, who, address)
}

pub(crate) fn to_whom(names: &str) -> String {
    say!(to_names, names)
}

pub(crate) fn also_sent_to(addresses: &str) -> String {
    say!(also_sent_to_addresses, addresses)
}

pub(crate) fn answer_too(addresses: &str) -> String {
    say!(answer_addresses_too, addresses)
}

pub(crate) fn from_whom(address: &str) -> String {
    say!(goes_out_from_address, address)
}

pub(crate) fn answer(who: &str) -> String {
    say!(answer_who, who)
}

pub(crate) fn pictures_left_out(count: u32) -> String {
    say!(pictures_would_tell_sender_you, count)
}

pub(crate) fn unknown_said(who: &str) -> String {
    say!(computer_that_carried_it_stopped, who)
}

pub(crate) fn wrote(who: &str) -> String {
    say!(who_wrote, who)
}

pub(crate) fn the_rest_is_sealed(size: &str) -> String {
    say!(its_text_and_files_size, size)
}

pub(crate) fn no_carrier(domain: &str) -> String {
    say!(nothing_carries_mail_for_domain, domain)
}

pub(crate) fn no_address(written: &str) -> String {
    say!(written_isnt_address, written)
}

pub(crate) fn take_off_named(who: &str) -> String {
    say!(take_who_off, who)
}

pub(crate) fn take_off_ask(who: &str) -> String {
    say!(take_who_off_this_address, who)
}

pub(crate) fn your_own(name: &str) -> String {
    say!(who_you, who = name)
}

pub(crate) fn hand_over_to(who: &str) -> String {
    say!(hand_over_to_who, who)
}

pub(crate) fn will_decide(who: &str) -> String {
    say!(from_then_on_who_says, who)
}

pub(crate) fn close_ask(address: &str) -> String {
    say!(close_address_ask, address)
}

pub(crate) fn save_named(file: &str) -> String {
    say!(save_file, file)
}

pub(crate) fn leave_out_named(file: &str) -> String {
    say!(leave_file_out, file)
}

pub(crate) fn put_in_again(file: &str) -> String {
    say!(put_in_again, file)
}

pub(crate) fn too_large(room: u64) -> String {
    let size = design::byte_size(room);
    say!(there_is_room_for_size, size)
}

pub(crate) fn room_for(size: &str) -> String {
    say!(room_for_size_more, size)
}

pub(crate) fn too_large_by(size: &str) -> String {
    say!(this_letter_is_size_too, size)
}

pub(crate) fn ending_hint(domain: &str) -> String {
    let ending = format!("+orders@{domain}");
    say!(ending_takes_mail_to_every, ending)
}

pub(crate) fn address_on(domain: &str) -> String {
    format!("support@{domain}")
}

pub(crate) fn show_to(who: &str) -> String {
    say!(show_to_who, who)
}

pub(crate) fn picks_another_than(who: &str) -> String {
    say!(pick_another_agent_than, who)
}

pub(crate) fn newest_of(count: usize) -> String {
    say!(count_mails_newest_first, count)
}

pub(crate) fn subject_line(subject: &str) -> String {
    say!(subject_is, subject)
}

pub(crate) fn came_to(address: &str) -> String {
    say!(mailbox_is, address)
}

pub(crate) fn from_line(who: &str) -> String {
    say!(from_is, who)
}

pub(crate) fn to_line(who: &str) -> String {
    say!(to_is, who)
}

pub(crate) fn copied_line(who: &str) -> String {
    say!(cc_is, who)
}

pub(crate) fn date_line(when: &str) -> String {
    say!(date_is, when)
}

pub(crate) fn files_left_out(files: &str) -> String {
    say!(files_came_with_it, files)
}

pub(crate) fn sends_from(address: &str) -> String {
    say!(it_sends_from_address, address)
}

/// How many letters it may send, and how many of a day's it sent today.
pub(crate) fn app_sends(letters: u32, sent: u32, a_day: u32) -> String {
    say!(n_approved_sent_of_a_day, n = letters, sent, a_day)
}

pub(crate) fn of_a_day(sent: u32, a_day: u32) -> String {
    say!(sent_of_a_day, sent, a_day)
}

pub(crate) fn approved_by(who: &str, day: &str) -> String {
    say!(approved_by_who_on_day, who, day)
}

pub(crate) fn stop_ask(app: &str) -> String {
    say!(stop_all_email_from_app, app)
}
