# logo-view

A network's logo as a page shows and changes it: the picture profile holds, and for a member of the
network's owners group a press that takes another file or clears it. `Logo` is an entity a page makes
(`cx.new`) and draws as its child. profile-view and Network settings (crates/app/network-view) both do, so
the logo reads and changes the same in each. The page follows the session itself and hands it on
(`Logo::seated`), so one view holds one follower of it.

`Set` goes out only after the network holds the picture's bytes, and the picture is drawn from the network,
never from the file picker. The program still authorizes each write.
