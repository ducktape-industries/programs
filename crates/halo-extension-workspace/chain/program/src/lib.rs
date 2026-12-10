//! The `workspace` program's wasm: its exports over the `workspace` crate and its node code (`halo-extension-workspace-halo`).
program::export_awaiting!(workspace::Workspace);
program::export_halo!(halo_extension_workspace_halo::WorkspaceHalo);
