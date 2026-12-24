# programs

The ducktape program SDK, system programs and applications.
The host and kernel ABI come from the revision pinned in `Cargo.toml`. Native consumers
that link core alongside the SDK use that same revision so their ABI types agree.

## Guides

- [Development and builds](docs/development.md)
- [Opt-in agent-ready founding and default agents](crates/sdk/founding/agents/README.md)
- [Writing a program](crates/system/programs/README.md)
- [Roles and accounts](docs/roles.md)
- [SDK](docs/sdk.md)
- [Building an agent workspace](docs/ducktape-for-self-improvement.md)
- [Tool files](docs/tool-files.md)
- [Widgets](docs/widgets.md)

## Crate contracts

- [abi (from the pinned host)](docs/abi.md)
- `borsh-json`, `ducklink` and `gitcore`: core's, each with its README at the pinned commit
- [crates/sdk/error](crates/sdk/error/README.md)
- [crates/sdk/program](crates/sdk/program/README.md)
- [crates/sdk/store](crates/sdk/store/README.md)
- [crates/sdk/moves](crates/sdk/moves/README.md)
- [crates/sdk/conformance](crates/sdk/conformance/README.md)
- [crates/sdk/describe](crates/sdk/describe/README.md)
- [crates/sdk/view-wire](crates/sdk/view-wire/README.md)
- [crates/sdk/view](crates/sdk/view/README.md)
- [crates/sdk/view-derive](crates/sdk/view-derive/README.md)
- [crates/sdk/design](crates/sdk/design/README.md)
- [crates/sdk/policy-view](crates/sdk/policy-view/README.md)
- [crates/sdk/trust-view](crates/sdk/trust-view/README.md)
- [crates/sdk/markdown](crates/sdk/markdown/README.md)
- [crates/sdk/fence-view](crates/sdk/fence-view/README.md)
- [crates/sdk/newest-view](crates/sdk/newest-view/README.md)
- [crates/system/programs](crates/system/programs/README.md)
- [crates/system/valset](crates/system/valset/README.md)
- [crates/system/identity](crates/system/identity/README.md)
- [crates/system/blobs](crates/system/blobs/README.md)
- [crates/system/awaits](crates/system/awaits/README.md)
- [crates/system/halo](crates/system/halo/README.md)
- [crates/system/scheduler](crates/system/scheduler/README.md)
- [crates/system/access](crates/system/access/README.md)
- [crates/system/ownership](crates/system/ownership/README.md)
- [crates/system/crosspond](crates/system/crosspond/README.md)
- [crates/app/chat](crates/app/chat/README.md)
- [crates/app/chat-view](crates/app/chat-view/README.md)
- [crates/app/forge](crates/app/forge/README.md)
- [crates/app/forge-view](crates/app/forge-view/README.md)
- [crates/app/forge-ci](crates/app/forge-ci/README.md)
- [crates/app/activity](crates/app/activity/README.md)
- [crates/app/files](crates/app/files/README.md)
- [crates/app/files-view](crates/app/files-view/README.md)
- [crates/app/attribution](crates/app/attribution/README.md)
- [crates/app/connect](crates/app/connect/README.md)
- [crates/app/wake](crates/app/wake/README.md)
- [crates/app/egress](crates/app/egress/README.md)
- [crates/halo-extension-speech/chain](crates/halo-extension-speech/chain/README.md)
- [crates/app/speech-view](crates/app/speech-view/README.md)
- [crates/app/harness](crates/app/harness/README.md)
- [crates/app/members-view](crates/app/members-view/README.md)
- [crates/app/node-view](crates/app/node-view/README.md)
- [crates/app/explorer-view](crates/app/explorer-view/README.md)
- [crates/app/apps-view](crates/app/apps-view/README.md)
- [crates/app/subscriptions-view](crates/app/subscriptions-view/README.md)
- [crates/app/updates](crates/app/updates/README.md)
- [crates/app/approvals-view](crates/app/approvals-view/README.md)
- [crates/app/settings-view](crates/app/settings-view/README.md)

## License

[Apache-2.0](LICENSE). What others made keeps its own license, beside it: each crate under `crates/vendor`,
the typefaces in `crates/sdk/design/assets/fonts`, Phaser in `crates/app/town-view/web/vendor`, and
Unicode's emoji list in `crates/app/conversations/src/emoji.rs`.
