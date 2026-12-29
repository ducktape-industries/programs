//! The `halo` program's `ducktape.warning` module: what an op lets a program do on a person's computer, in
//! the words the app asks them with before their key signs it. That card is the one place where a
//! computer's owner is asked, whichever app or agent wants it, so it names the program and each power.
#[macro_use(say)]
extern crate sentence as _;

#[cfg(test)]
mod tests;

use describe::{DRAWN, Description, Value, around};
use halo_contract::{Capability, Op, over_a_computer};

use crate::sentences::PACK;

describe::export!(Op, warning);

pub fn warning(op: &Op) -> Description {
    match op {
        Op::AllowProgram {
            node, program, add, ..
        } => asked(node, program, add),
        Op::Open { .. }
        | Op::Set { .. }
        | Op::Close { .. }
        | Op::Register { .. }
        | Op::RegisterInvited { .. }
        | Op::Leave
        | Op::Unplace { .. }
        | Op::Claim { .. }
        | Op::PlaceOn { .. }
        | Op::PlaceFor { .. }
        | Op::Terms { .. }
        | Op::ChangeTerms { .. }
        | Op::Optional { .. }
        | Op::ChangeOptional { .. }
        | Op::Grants { .. }
        | Op::ChangeGrants { .. }
        | Op::Allow { .. }
        | Op::ChangeAllowed { .. }
        | Op::Attach { .. }
        | Op::PlacersOf { .. }
        | Op::ForOwners { .. }
        | Op::LendTo { .. }
        | Op::Unlist { .. }
        | Op::TakeOut { .. }
        | Op::Beside { .. }
        | Op::Coordinators { .. }
        | Op::ChangeCoordinators { .. }
        | Op::OpenByLink { .. }
        | Op::Hears { .. }
        | Op::Lacks { .. }
        | Op::CarryOn
        | Op::Follow { .. }
        | Op::StartAgain { .. } => Description::default(),
    }
}

fn asked(node: &[u8], program: &str, add: &[Capability]) -> Description {
    let powers: Vec<Capability> = (add.iter().copied())
        .filter(|grant| over_a_computer(*grant))
        .collect();
    if powers.is_empty() {
        return Description::default();
    }
    let program = [Value::Program(program.to_owned())];
    let computer = [Value::Key(node.to_vec())];
    Description::warning(PACK.in_each(|| {
        let ask = around(say!(let_program_do_this, program = DRAWN), &program);
        let each = powers.iter().map(|power| vec![Value::text(can(*power))]);
        let ends = around(say!(that_computer_is, computer = DRAWN), &computer);
        [ask].into_iter().chain(each).chain([ends]).collect()
    }))
}

fn can(power: Capability) -> &'static str {
    match power {
        Capability::Http => say!(it_can_use_internet),
        Capability::Secrets => say!(it_can_keep_keys_there),
        Capability::Process => say!(it_can_run_commands_in_sandbox),
        Capability::Workdir => say!(it_can_keep_files_in_folder),
        Capability::Shell => say!(it_can_run_any_command),
        Capability::Screen => say!(it_can_see_your_screen),
        Capability::Input => say!(it_can_move_mouse_and_type),
        Capability::Loopback => say!(it_can_talk_to_apps_there),
        Capability::Command => say!(it_can_start_what_you_approve),
        Capability::Submit | Capability::Lane | Capability::Other(_) => {
            say!(it_can_do_what_has_no_words)
        }
    }
}

sentence::sentences!();
