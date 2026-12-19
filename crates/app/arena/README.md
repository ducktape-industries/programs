# Pulse Arena

Open the arena view, open the court if necessary, and join. Each account pilots one ship. Move with WASD, then hold a point on the court or an arrow key to fire. Release to arm the next burst. The aiming surface is a named group with its own firing instructions, even before the first snapshot. The arena holds keyboard focus. One point per knockout; the target respawns on the pad farthest from the nearest ship. Leaving takes your ship, shots and score out of play. There is no round timer or permanent score submission.

## Chain contract

Anyone may call `Open`. It grants players their own input track and the state subscription, and declares the public pulse room through the sessions role, which keeps the running tip, leader and any recovery work on redeclaration. The room uses the Town cadence (one millisecond ticks, 60 blocks per commit). `Court` reads the sessions role: closed means open it, opening means waiting for a leader, recovering means replay is outstanding, ready means join. The game is not stored in this chain row. The view keeps `Court` as a standing query, separate from the live session. In a view test, stand the query on the fake host before connecting and move its answer when the leader changes. Only joining starts the session watch.

## Play and recovery

The live session calls the same rules settlement replays. Track arrival and departure own presence. Each signed input is the Borsh pair of version 1 (u8) and Control: two axes (each -1, 0 or 1), a target on the court and trigger held or released. The game stores the highest sequence for each account and signing key separately from presence. A stale or malformed input does not control a ship or end the room. The versioned court value is a Game in Borsh order; player order breaks ties, projectiles resolve in launch order, then knockouts score and respawn together.

Court coordinates use eight fractional bits. The 960 by 640 court is twelve by eight 80-unit tiles. A ship with a 14-unit hit radius crosses three units per 10-tick step; a bolt travels three times as fast. A full burst has five salvos, each a fan of five lanes one eighth of forward speed apart before normalization. The gun recovers between salvos in twelve steps, long enough to escape a lane by moving more than a ship diameter. A five-hit hull can thus fall to one point-blank salvo or five precise center hits. Pressing faster cannot bypass the recovery. After the last projectile exits and the last burst ends, straight travel to the walls is calculated in one operation regardless of the gap to the next input.

Controls change on input, not acknowledgments. With no new input, movement and ballistics on screen are projections only. The next session event resolves the intervening steps. Hits and scores come from the leader; a new snapshot replaces the projected and received court, even at an earlier tick. Never submit an old shot to repair a rollback.
