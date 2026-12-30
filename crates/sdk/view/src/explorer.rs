//! Where the network's explorer shows a block, an account or a transaction, and the words a transaction
//! is listed by. The explorer is the view a network keeps under this bare name, whichever it chose, and
//! a link that names no network is followed on the one the reader is on.

pub fn block(height: u64) -> String {
    format!("duck://explorer/block/{height}")
}

pub fn account(number: u64) -> String {
    format!("duck://explorer/account/{number}")
}

/// A transaction among those an account sent.
pub fn sent(account: u64, height: u64, position: u32) -> String {
    format!("duck://explorer/account/{account}/tx/{height}/{position}")
}

pub fn verdict(applied: bool) -> &'static str {
    match applied {
        true => "Accepted",
        false => "Rejected",
    }
}

/// The name a transaction's row is read by.
pub fn row(target: &str, applied: bool, height: &str, position: u32) -> String {
    let word = verdict(applied);
    let target = abi::shown_name(target);
    format!("{target}, {word}, block {height} · {position}")
}

#[cfg(test)]
mod tests {
    use super::row;

    #[test]
    fn a_row_is_named_by_its_program_its_outcome_and_its_place() {
        let named = |applied| row("chat", applied, "1,234", 3);
        assert_eq!(named(true), "chat, Accepted, block 1,234 · 3");
        assert_eq!(named(false), "chat, Rejected, block 1,234 · 3");
    }

    #[test]
    fn a_row_to_a_kernel_namespace_is_named_by_its_kernel_name() {
        let read = row("$reads", true, "7", 0);
        assert_eq!(read, "kernel/reads, Accepted, block 7 · 0");
    }
}
