# secrets

The refs of the secrets kept in the network's vault, and who may use each. A secret is `secret/<owner>/<name>`: its value (or, for a key, its private key) lives only in the vault, OpenBao behind the secrets gateway (services `secrets/`), and never on chain. This program holds what the gateway judges each request by: the secret's kind and label, and the ownership policy each of its three permissions follows.

## Params

The program reads none. A network names its vault gateway's public URL there, as UTF-8 (`programs` `Program`'s `params`), and a host sends a view's `store.secret_*` and the Secrets view's `vault.call` to that gateway; with none named, a host refuses them `no_secret_store`.

## Rows

- `s/` (owner, name) → `SecretRow { kind, label, access, created }`, an owned row of kind `secrets.secret`, claimed by the owner at `Create`. Who may write the secret's value in the vault is this row's own ownership policy (`effective` on its key), so the owner shares writing the same way as any owned row.
- `o/` (owner, name, account) and `t/` (account, owner, name): the offers an owner made of a secret, kept both ways so `OfferedTo` and `Offered` page in key order.

## Permissions

`Access { read, sign, inject }` names an ownership policy id for each, or null for the owner alone. The gateway admits a caller when ownership's policy admits them (its owner, or a listed party, or anyone):

- `read`: the value itself, over a direct connection to the gateway only.
- `sign`: a signature by a `Key` secret; the key never leaves the vault.
- `inject`: a value put into one run by an executor (the pods service). Both the executor and the account that asked for the run must be admitted.

Sharing is ownership: list an account on the policy (`ownership edit`), or link a policy that already lists the people meant. `Offer` only tells accounts, so the secret lists in their `Offered`; it grants nothing.

## Who may call each op

Every op acts on the sender's own secret, keyed by `sender_account`: anyone may call any op, and it reaches only secrets under their own account.

- `Create { name, kind, label, access }`: anyone. A blank name, or one the sender already holds, is refused.
- `SetAccess { name, access }`, `Relabel { name, label }`: the owner of the secret. Unchanged writes nothing.
- `Remove { name }`: the owner. Drops the ref and every offer of it; the gateway's `/v1/destroy` then deletes the value.
- `Offer { name, accounts }`: the owner of an existing secret. `Withdraw { name, accounts }`: the owner.

## Queries

Answered for anyone, each bounded by its page: `Ref { owner, name }`, `Refs { owner, page }`, `Offered { account, page }`, `OfferedTo { owner, name, page }`.
