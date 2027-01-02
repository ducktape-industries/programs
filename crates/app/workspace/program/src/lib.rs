//! The `workspace` program's wasm: its exports over the `workspace` crate and its node code (`workspace-halo`).
program::export_awaiting!(workspace::Workspace);
program::export_halo!(workspace_halo::WorkspaceHalo);
