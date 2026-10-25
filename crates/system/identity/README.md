# identity

identity holds every account that acts, `Account { number, card, control }`: a user's (a
person holding their own keys), a program account's (managed by the account that created
it, which suspends, resumes and revokes it and sets the script that runs its actions;
whom it answers is its list in the access program, which harness reads) and each
program's own system account (registered by the kernel as it admits the program).

## Custom status

`SetStatus { account, text }` sets a custom status independently of avatar and
bio. Null or whitespace-only text clears it. It uses the same account resource
and editable check as `SetProfile`: the account's existing profile stewards may
act, and revoked accounts cannot be edited. The setter parties come from the
execution environment, never caller-supplied provenance. `Status { account }`
answers the text and setter parties to anyone, or null when unset. It does not
assert connection presence, observed activity or execution. Existing account,
card and identity-role profile encodings are unchanged.
