use crate::view::label;

#[test]
fn a_row_is_named_by_its_program_its_outcome_and_its_place() {
    let named = |applied| label("chat", applied, "1,234", 3);
    assert_eq!(named(true), "chat, Accepted, block 1,234 · 3");
    assert_eq!(named(false), "chat, Rejected, block 1,234 · 3");
}

#[test]
fn a_row_to_a_kernel_namespace_is_named_by_its_kernel_name() {
    assert_eq!(
        label("$reads", true, "7", 0),
        "kernel/reads, Accepted, block 7 · 0"
    );
}
