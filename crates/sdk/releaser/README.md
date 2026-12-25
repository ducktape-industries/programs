# releaser

The program that fills release's role on a network, as a page asks and tells it. A page reads who that is
from programs' `Roles` (`releaser::here`, or `Releaser::among` over roles it has read), so an app that
fills the role under another name is asked and told in release's place. `Releaser::all` reads a listing to
its last page, `Releaser::call` names an op for it, and `send` sends one or several, as one where the
network runs bulks. Apps (crates/app/apps-view) reads what others sent by it, and Network settings
(crates/app/network-view) whom the network follows.
