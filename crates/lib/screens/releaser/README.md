# releaser

The program that fills release's role on a network, as a page asks and tells it. A page reads who that is
from programs' `Filled` (`releaser::here`, or `Releaser::among` over roles it has read), so an app that
fills the role under another name is asked and told in release's place. `Releaser::all` reads a listing to
its last page, `Releaser::checksums` the checksum each code came with, and `Releaser::call` names an op
for it. Software (crates/app/updates/software-view) reads what others sent by it, and release's own screen
(crates/app/release/view) whom the network follows.
