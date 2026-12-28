# logo-view

A network's logo as a page shows and changes it: the picture profile holds, and for a member of the
network's owners group a press that takes another file or clears it. `Logo` is an entity a page makes
(`cx.new`) and draws as its child. profile-view and Network settings (crates/app/network-view) both do, so
the logo reads and changes the same in each. The page follows the session itself and hands it on
(`Logo::seated`), so one view holds one follower of it.

`Set` goes out only after the network holds the picture's bytes, and the picture is drawn from the network,
never from the file picker. The program still authorizes each write.

By ear the picture says whose logo it is, or that the network has none and which letter stands for it, and a
logo changed or removed is said as it lands, since the picture alone shows it.

Remove asks first, since nothing brings the picture back: Remove and Keep stand in the presses' place, with
what everyone will see instead, until it is kept or the network has answered. The question is about the logo
it was asked of, so it ends where that one is gone or another stands.

While another picture goes up the logo that stands stays drawn and nothing under it moves: the press
that took the file says how far it is (Choosing, Uploading, Saving), with Cancel beside it until the
picture is being saved. The new one is drawn once its bytes are here, over the one before it.
