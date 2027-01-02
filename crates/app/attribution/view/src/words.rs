//! What each step says.
use crate::rings::Step;

pub(crate) fn rings(step: Step) -> (&'static str, &'static str) {
    match step {
        Step::Called => (say!(only_what_calls_me), say!(tag_direct_message_call_to)),
        Step::Answers => (say!(answers_too), say!(also_each_answer_in_thread)),
        Step::Everything => (
            say!(everything_i_listen_to),
            say!(also_every_message_in_rooms),
        ),
    }
}
