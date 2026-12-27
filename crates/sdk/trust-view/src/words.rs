//! What the dialogs that report, block and suspend someone say, and the lines a view shows of
//! whom they stopped.
use view::particle;
use view::prelude::*;

pub const REPORT: Words = Words::new("Report", "신고");
pub const REPORT_MESSAGE: Words = Words::new("Report message", "메시지 신고");
pub const BLOCK: Words = Words::new("Block", "차단");
pub const UNBLOCK: Words = Words::new("Unblock", "차단 해제");
pub const SUSPEND: Words = Words::new("Suspend", "정지");
pub const RESUME: Words = Words::new("Resume", "정지 해제");
pub const BLOCKED: Words = Words::new("Blocked", "차단됨");
pub const SUSPENDED: Words = Words::new("Suspended", "정지됨");
pub const CANCEL: Words = Words::new("Cancel", "취소");

pub(crate) const UNBLOCKED: Words = Words::new("Unblocked", "차단을 해제했습니다");
pub(crate) const RESUMED: Words = Words::new("Resumed", "정지를 해제했습니다");
pub(crate) const REPORT_THIS_MESSAGE: Words = Words::new("Report this message", "이 메시지 신고");
pub(crate) const NOTE: Words = Words::new(
    "What is wrong with it? (optional)",
    "무엇이 문제인가요? (선택)",
);
pub(crate) const SEND: Words = Words::new("Send report", "신고 보내기");
pub(crate) const SENT: Words = Words::new("Report sent", "신고를 보냈습니다");
pub(crate) const DONE: Words = Words::new("Done", "완료");

pub fn block(name: &str) -> String {
    says!(format!("{BLOCK} {name}"), format!("{name} {BLOCK}"))
}

pub fn suspend(name: &str) -> String {
    says!(format!("{SUSPEND} {name}"), format!("{name} {SUSPEND}"))
}

pub(crate) fn report(name: &str) -> String {
    says!(format!("{REPORT} {name}"), format!("{name} {REPORT}"))
}

pub(crate) fn ask_block(name: &str) -> String {
    says!(
        format!("{BLOCK} {name}?"),
        format!("{} 차단할까요?", particle::object(name))
    )
}

pub(crate) fn ask_suspend(name: &str) -> String {
    says!(
        format!("{SUSPEND} {name}?"),
        format!("{} 정지할까요?", particle::object(name))
    )
}

pub(crate) fn blocked_now(name: &str) -> String {
    says!(
        format!("{BLOCKED} {name}"),
        format!("{} 차단했습니다", particle::object(name))
    )
}

pub(crate) fn suspended_now(name: &str) -> String {
    says!(
        format!("{SUSPENDED} {name}"),
        format!("{} 정지했습니다", particle::object(name))
    )
}

pub fn resume(name: &str) -> String {
    says!(format!("{RESUME} {name}"), format!("{name} {RESUME}"))
}

pub fn blocked(name: &str) -> String {
    says!(
        format!(
            "You blocked {name}. Their messages are hidden from you, and they can’t message, mention or call you."
        ),
        format!(
            "{} 차단했습니다. 내 화면에서 이 사람의 메시지가 숨겨집니다. 이 사람은 내게 메시지를 보내거나 전화를 걸거나 나를 언급할 수 없습니다.",
            particle::object(name)
        )
    )
}

pub fn suspended(name: &str, network: &str) -> String {
    says!(
        format!(
            "{name} can’t post, sign or call until someone who runs {network} resumes the account."
        ),
        format!(
            "{} 계정 정지로 글을 올리거나 서명하거나 통화할 수 없습니다. {} 운영하는 사람이 정지를 해제하면 다시 할 수 있습니다.",
            particle::topic(name),
            particle::object(network)
        )
    )
}

pub(crate) fn who_sees_a_message(network: &str) -> String {
    says!(
        format!(
            "The people who run {network} see the message, who sent it, and your name and note. Notes are kept on the network, where anyone can read them."
        ),
        format!(
            "{} 운영하는 사람들은 메시지 내용과 보낸 사람, 내 이름과 메모를 봅니다. 메모는 네트워크에 남아 누구나 읽을 수 있습니다.",
            particle::object(network)
        )
    )
}

pub(crate) fn who_sees_a_sealed_message(network: &str) -> String {
    says!(
        format!(
            "This conversation is sealed, so the people who run {network} see who sent the message, and your name and note, not what it says. Notes are kept on the network, where anyone can read them."
        ),
        format!(
            "봉인된 대화입니다. {} 운영하는 사람들은 보낸 사람과 내 이름, 메모를 볼 수 있지만 메시지 내용은 볼 수 없습니다. 메모는 네트워크에 남아 누구나 읽을 수 있습니다.",
            particle::object(network)
        )
    )
}

pub(crate) fn who_sees_an_account(network: &str) -> String {
    says!(
        format!(
            "The people who run {network} see the account, and your name and note. Notes are kept on the network, where anyone can read them."
        ),
        format!(
            "{} 운영하는 사람들은 신고 대상 계정과 내 이름, 메모를 봅니다. 메모는 네트워크에 남아 누구나 읽을 수 있습니다.",
            particle::object(network)
        )
    )
}

pub(crate) fn what_they_can_do(network: &str, message: bool) -> String {
    match message {
        true => says!(
            format!(
                "The people who run {network} can take the message down or suspend the account."
            ),
            format!(
                "{} 운영하는 사람들은 메시지를 내리거나 계정을 정지할 수 있습니다.",
                particle::object(network)
            )
        ),
        false => says!(
            format!("The people who run {network} can suspend the account."),
            format!(
                "{} 운영하는 사람들은 계정을 정지할 수 있습니다.",
                particle::object(network)
            )
        ),
    }
}

pub(crate) const WHAT_A_BLOCK_DOES: Words = Words::new(
    "Their messages are hidden from you, and they can’t message, mention or call you. Everyone else still sees them. You can unblock them in Account.",
    "내 화면에서 이 사람의 메시지가 숨겨집니다. 다른 사람에게는 그대로 보입니다. 이 사람은 내게 메시지를 보내거나 전화를 걸거나 나를 언급할 수 없습니다. ‘계정’에서 차단을 해제할 수 있습니다.",
);

pub(crate) fn what_a_suspension_does(name: &str, network: &str) -> String {
    says!(
        format!(
            "{name} and any agents they manage can’t post, sign or call until you or someone else who runs {network} resumes the account."
        ),
        format!(
            "{name} 계정과 이 계정이 관리하는 모든 에이전트는 글을 올리거나 서명하거나 통화할 수 없습니다. 나 또는 {} 운영하는 다른 사람이 계정 정지를 해제하면 다시 할 수 있습니다.",
            particle::object(network)
        )
    )
}
