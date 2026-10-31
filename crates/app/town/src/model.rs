//! Pure Town session movement. No SDK, host clock, transport, storage or hashing.
//!
//! One millisecond is one tick. Inputs change anchors; sampling never changes
//! state. All authoritative arithmetic is integer-only. The SDK adapter must
//! supply the authenticated account and preserve the sequencer's log order.

use borsh::{BorshDeserialize, BorshSerialize};

pub type Account = abi::role::identity::AccountNumber;
pub type Tick = u64;

pub const TICK_MICROS: u64 = 1_000;
pub const UNITS_PER_PIXEL: i64 = 1_000_000_000;
pub const LEFT: i64 = 32 * UNITS_PER_PIXEL;
pub const RIGHT: i64 = 1888 * UNITS_PER_PIXEL;
pub const TOP: i64 = 96 * UNITS_PER_PIXEL;
pub const BOTTOM: i64 = 1280 * UNITS_PER_PIXEL;
/// 192 logical pixels per second, at one millisecond per tick.
pub const AXIAL_PER_TICK: i64 = 192_000_000;
/// Rounded once from AXIAL_PER_TICK / sqrt(2), not recomputed by a host.
pub const DIAGONAL_PER_TICK: i64 = 135_764_502;
/// Gait uses rational path length, with DIAGONAL_PER_TICK as denominator.
/// This makes pose exactly independent of how a straight run is partitioned,
/// including the point at which diagonal movement starts sliding along a wall.
pub const PHASE_PER_FRAME: u64 = 16 * UNITS_PER_PIXEL as u64 * DIAGONAL_PER_TICK as u64;
pub const PHASE_PER_CYCLE: u64 = 4 * PHASE_PER_FRAME;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub enum Facing {
    #[default]
    Down,
    Left,
    Right,
    Up,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Vector {
    pub x: i8,
    pub y: i8,
}

impl Vector {
    pub const ZERO: Self = Self { x: 0, y: 0 };

    pub fn is_zero(self) -> bool {
        self == Self::ZERO
    }

    pub fn validates(self) -> bool {
        (-1..=1).contains(&self.x) && (-1..=1).contains(&self.y)
    }

    pub fn contributes(self, facing: Facing) -> bool {
        match facing {
            Facing::Down => self.y > 0,
            Facing::Left => self.x < 0,
            Facing::Right => self.x > 0,
            Facing::Up => self.y < 0,
        }
    }

    fn component_speed(self) -> i64 {
        if self.x != 0 && self.y != 0 {
            DIAGONAL_PER_TICK
        } else {
            AXIAL_PER_TICK
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Position {
    pub x: i64,
    pub y: i64,
}

impl Position {
    pub const SPAWN: Self = Self {
        x: 960 * UNITS_PER_PIXEL,
        y: 640 * UNITS_PER_PIXEL,
    };

    fn validates(self) -> bool {
        (LEFT..=RIGHT).contains(&self.x) && (TOP..=BOTTOM).contains(&self.y)
    }
}

/// The only Town body a client may submit. Never accepts position, speed,
/// elapsed time, player identity or gait phase from a client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Intent {
    pub vector: Vector,
    /// Moving: the most recently pressed direction that contributes to vector.
    /// Stopped: None; the previous facing is retained.
    pub facing: Option<Facing>,
}

impl Intent {
    pub const STOP: Self = Self {
        vector: Vector::ZERO,
        facing: None,
    };

    pub fn validate(self) -> Result<(), Error> {
        if !self.vector.validates() {
            return Err(Error::InvalidVector);
        }
        if self.vector.is_zero() {
            if self.facing.is_some() {
                return Err(Error::InvalidFacing);
            }
        } else if !self.facing.is_some_and(|f| self.vector.contributes(f)) {
            return Err(Error::InvalidFacing);
        }
        Ok(())
    }
}

/// Transport Joined/Left are authenticated by the session host, not by Town.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub enum Event {
    Joined,
    Sent(Intent),
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Player {
    pub account: Account,
    pub anchor: Position,
    pub anchor_tick: Tick,
    pub vector: Vector,
    pub facing: Facing,
    /// Rational distance modulo a four-frame gait cycle, at anchor_tick.
    pub phase: u64,
    /// Offline rows retain a stopped position, but are not drawn.
    pub present: bool,
    /// Separate from anchor_tick: duplicate/facing-only input must not change
    /// the movement anchor, but an older event must still be refused.
    pub last_event_tick: Tick,
}

impl Player {
    fn joined(account: Account, tick: Tick) -> Self {
        Self {
            account,
            anchor: Position::SPAWN,
            anchor_tick: tick,
            vector: Vector::ZERO,
            facing: Facing::Down,
            phase: 0,
            present: true,
            last_event_tick: tick,
        }
    }

    pub fn validate(self) -> Result<(), Error> {
        if self.account == 0
            || !self.anchor.validates()
            || !self.vector.validates()
            || self.phase >= PHASE_PER_CYCLE
            || self.anchor_tick > self.last_event_tick
            || (!self.present && !self.vector.is_zero())
            || (!self.vector.is_zero() && !self.vector.contributes(self.facing))
        {
            return Err(Error::InvalidState);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Pose {
    pub position: Position,
    pub facing: Facing,
    pub phase: u64,
    pub frame: u8,
    pub present: bool,
    /// False at rest and at a fully blocked corner; the view need not request
    /// another display frame for this player. Wall sliding remains true.
    pub moving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Write {
    /// The adapter writes exactly this player's key, never a key from the body.
    pub account: Account,
    pub player: Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub enum Error {
    InvalidAccount,
    WrongAccount,
    InvalidVector,
    InvalidFacing,
    InvalidState,
    NotJoined,
    StaleTick,
}

/// A per-key reducer: None means no write. It cannot change another player.
/// A rejected event returns no replacement state. The adapter must not write
/// on Err, and must not turn a malformed signed input into a presence event.
pub fn transition(
    account: Account,
    previous: Option<Player>,
    tick: Tick,
    event: Event,
) -> Result<Option<Write>, Error> {
    if account == 0 {
        return Err(Error::InvalidAccount);
    }
    if let Event::Sent(intent) = event {
        intent.validate()?;
    }
    if let Some(player) = previous {
        player.validate()?;
        if player.account != account {
            return Err(Error::WrongAccount);
        }
        if tick < player.last_event_tick {
            return Err(Error::StaleTick);
        }
    }

    let mut player = match (previous, event) {
        (None, Event::Joined) => Player::joined(account, tick),
        (None, Event::Left) => return Ok(None),
        (None, Event::Sent(_)) => return Err(Error::NotJoined),
        (Some(player), _) => player,
    };

    match event {
        Event::Joined => {
            if !player.present {
                // Left already stopped it. Do not charge the offline interval.
                player.anchor_tick = tick;
                player.vector = Vector::ZERO;
                player.present = true;
            }
            // Repeated Joined on an active track never interrupts a walk.
        }
        Event::Sent(intent) => {
            if !player.present {
                return Err(Error::NotJoined);
            }
            if player.vector != intent.vector {
                let pose = sample(&player, tick)?;
                player.anchor = pose.position;
                player.phase = pose.phase;
                player.anchor_tick = tick;
                player.vector = intent.vector;
            }
            if let Some(facing) = intent.facing {
                player.facing = facing;
            }
        }
        Event::Left => {
            if player.present {
                let pose = sample(&player, tick)?;
                player.anchor = pose.position;
                player.phase = pose.phase;
                player.anchor_tick = tick;
                player.vector = Vector::ZERO;
                player.present = false;
            }
            // Even a redundant Left advances the ordering watermark below.
        }
    }
    player.last_event_tick = tick;
    debug_assert!(player.validate().is_ok());
    if previous == Some(player) {
        Ok(None)
    } else {
        Ok(Some(Write { account, player }))
    }
}

/// Read-only projection used by both the authoritative reducer and the view.
/// Old history must use an old snapshot: a row cannot be sampled backwards.
/// Tick gaps, including u64::MAX, take constant work with no per-tick loop.
pub fn sample(player: &Player, tick: Tick) -> Result<Pose, Error> {
    player.validate()?;
    if tick < player.last_event_tick {
        return Err(Error::StaleTick);
    }
    let ticks = tick - player.anchor_tick;
    let speed = player.vector.component_speed();
    let project = |at: i64, direction: i8, min: i64, max: i64| {
        (i128::from(at) + i128::from(direction) * i128::from(speed) * i128::from(ticks))
            .clamp(i128::from(min), i128::from(max)) as i64
    };
    let position = Position {
        x: project(player.anchor.x, player.vector.x, LEFT, RIGHT),
        y: project(player.anchor.y, player.vector.y, TOP, BOTTOM),
    };
    let dx = u128::from(position.x.abs_diff(player.anchor.x));
    let dy = u128::from(position.y.abs_diff(player.anchor.y));
    // Equal displacement on both axes is a diagonal segment, followed by an
    // axial slide if one boundary was reached first. No hypotenuse shortcut:
    // that would change the gait depending on how input divides the interval.
    let travelled =
        dx.min(dy) * AXIAL_PER_TICK as u128 + dx.abs_diff(dy) * DIAGONAL_PER_TICK as u128;
    let phase = ((u128::from(player.phase) + travelled) % u128::from(PHASE_PER_CYCLE)) as u64;
    let can_move_x =
        (player.vector.x < 0 && position.x > LEFT) || (player.vector.x > 0 && position.x < RIGHT);
    let can_move_y =
        (player.vector.y < 0 && position.y > TOP) || (player.vector.y > 0 && position.y < BOTTOM);
    Ok(Pose {
        position,
        facing: player.facing,
        phase,
        frame: (phase / PHASE_PER_FRAME) as u8,
        present: player.present,
        moving: player.present && (can_move_x || can_move_y),
    })
}
