# shareable-view

A program that answers the trait `shareable` (`crates/traits/shareable`) shows one of its things to
somebody with no account. Whether it does is identity's to say: an ephemeral key is a row there
(`AddEphemeralKey`), and whoever holds the key's secret reads that one thing until its day. A link
carries the secret, which people here call the password in the link. This crate is the part of a view
where a person makes such a link, copies it and ends it, the same over every program's things.

Four facts stand here, each on who says it. Whether a link opens the thing now (`ShownOutside`), and which
links it has (`EphemeralKeys`), is identity's, so a stopped opener and a closed network are judged there
and nowhere again. Whether this reader opens one herself or asks the validators for it is valset's
(`QueryPolicy`). Which web page opens this network's links is the network's own word, in its profile
(`links`): that page has to know how to reach it, so until the network names one, no link is offered. The
password is nobody's but its maker's: it is kept among the view's shared
settings (files-sealed), which only her own devices open, before the op leaves, so that a link that
opens is never one nobody can give. What is left where a vote was declined opens nothing.

The secret signs what it is added for, so nobody adds a key that is somebody else's
(`identity_contract::EphemeralUse`). An op the vote sends is signed with no sender, an account's with
that account. Whoever opened a link ends it, or an operator of the network. One that the vote opened can
be ended the same way it was opened by whoever has no such right, so whoever asked for a link also gets
it closed.

A view keeps one `OpenLinks` and says through `Shares` where, who reads and on which network. It calls
`settle` with the `Thing` it shows as it settles, or with none where what it shows is not for everyone
here, puts `kept` among the fields of its shared settings, and draws `ui::line` over the thing and
`ui::sheet` at its root; `open` opens the sheet. `ui::line` stands for everyone here while a link is
open: nobody's work is read outside without its people knowing. No clock runs, so the line may
stand a little after the last link ended.

Everything after the `#` of a link stays in the browser, which asks the network itself.
