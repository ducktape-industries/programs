# Pulse Arena

Race to ten points: one per knockout, two per core. Shoot the gold shield three times and get there first. Anybody can steal an exposed core, even if someone else opened it. A pickup repairs the hull and sends the next core to a side lane. A knockout respawns the victim at the pad farthest from the nearest ship. No timer or permanent score submission.

Join the public court (Enter), or play solo (P). Move with WASD or the phone direction buttons. Hold a point, drag to aim or use arrow keys. Let go early to rearm without moving. After five shots, aim at the desired landing and release to dash across incoming fire. The ship previews the landing. The board shows your score and your highest scoring rival. The aiming surface is a named group with instructions before the first snapshot. The arena holds keyboard focus. Esc leaves. So does the window's Back: a round is a place of the window's history over the lobby, and a return to it shows the lobby, since a round left is over.

## Fight over the rings

Move or dash into a ring alone to take its power. Keep it when you leave the ring. Several pilots sharing a ring cannot transfer it. Hold multiple rings to combine their effects. A knockout or departure releases the pilot's rings. Each core pickup rotates all three powers and drops all claims. Pilots alone on a ring immediately take its new power.

- Rail doubles launch speed. Ships always cross the four screens. Bolts inside them are absorbed unless the shooter holds Rail **at collision**, including bolts already airborne when the ring changes hands.
- Twin launches parallel bolts, each three quarters of a hull radius off the aim line. Both can hit a centered target. Stealing Twin changes the next salvo, not the bolts already in flight.
- Warp doubles a two-tile dash and clears hostile bolts within a tile of the landing. Ownership at release decides, before the landing can steal a ring or core. There is no immunity on arrival.

## Chain contract

Anyone may call `Open`. It grants players their own input track and the state subscription, and declares the public pulse room through the sessions role, which keeps the running tip, leader and any recovery work on redeclaration. The room uses the Town cadence (one millisecond ticks, 60 blocks per commit). `Court` reads the sessions role: closed means open it, opening means waiting for a leader, recovering means replay is outstanding, ready means join. `Lobby` answers the same word with the reason no node leads the court, as the sessions role keeps it (`abi::session::Failure`), once one tried and could not. The lobby shows that reason with Try again, which opens the court once more: the nodes try again once each of them has had its turn, and the reason stands until one commits. A view installed before `Lobby` still asks `Court`. The game is not stored in this chain row. The view keeps `Lobby` as a standing query, separate from the live session. In a view test, stand the query on the fake host before connecting and move its answer when the leader changes. Only joining starts the session watch.

An Open on its way reads as opening until a block says how it ended, and why it failed stays until the next press, whatever the court has moved to. Another account or another network drops both. A pilot whose account is no longer told leaves the public court, and the same pilot reached through another node keeps playing.

## Play and recovery

The session calls the same arena rules that settlement replays. Track arrival and departure own presence. Each signed input remains the Borsh pair of version 1 (u8) and Control: two axes (each -1, 0 or 1), a target within the original court and trigger held or released. An input that ran already or was signed in an earlier stay does nothing (`sessions_contract::turns`, which keeps one number for each player in the room under `floor/1/`), so the arena keeps nothing of a player who left; numbers an older arena kept under `input/1/` are dropped as players join. A malformed input cannot steer a ship or end the room.

The arena session writes three values together. The court/1 Game still carries pilots, knockouts and projectiles (owner, position, velocity). The rush/1 Rush still carries the core, armor, captures, pickup and dash marks and previous public victory. The new relays/1 Relays stores the owner of Rail, Twin and Warp and their order on the left, right and bottom rings. Screen and ring positions are fixed game geometry. Missing extensions start with the default shield, no captures or no owners respectively. Old readers still decode pilots, shots and points, but cannot show the equipment or predict the new rules. Use the accompanying view to play.

The same 960 by 640 coordinate range with eight fractional bits now spans 18 by 12 tiles and 48 hull diameters across. Each ten-tick step moves a ship 1.5 units, an ordinary bolt 4.5. Twenty steps between shots let a pilot cross a hull diameter and half again. Extra presses cannot bypass recovery. A knockout cancels a charge.

Move, settle uncontested rings, fire, then resolve bolts in launch order against screens, ships and finally the half-tile core shield. Each hit takes one hull or shield segment. The first lethal shot across the finish wins before collection. Otherwise the closest pilot within half a tile takes the open core, breaking ties in pilot order. A charged release resolves the landing and any steal in that input. Never skip a moving pilot's passage over a ring, even with no shots and a closed core. Once motion, bursts, shots and possible pickups end, jump to the boundary tick.

Leaving takes the ship, shots and points out of play. The last departure resets the contest. A lone pilot can win through captures. Public victory restores hulls, clears scores and projectiles, rotates the powers once and starts again with pilots in place. Public controls change on input, not acknowledgments. Between session events the view projects movement, aim, dash and ballistics with confirmed equipment. Only the leader awards rings, hits, captures and victories. A reset replaces all three values and projections even at an earlier tick. Never resubmit an old shot to repair a rollback.

## Practice

Practice opens no room and ranks or records nothing. It works offline. The player is pilot 0. The runner pursues cores with Warp on the way, the hunter seeks Rail and pursues ships, and the guard prefers Twin and nearby threats. They abandon detours for an open core. They decide from the same pre-step state, use the same controls and cannot start until the player acts. Input and animation frames sample the game at the corresponding tick; sampling frequency never changes the result. The first victory freezes play. Review the winning action and the breakdown, then press Enter or Play again for a fresh race with unclaimed rings. Leaving or hiding the view ends it.
