mod buffs;
mod snapshot;
mod state;
mod static_squad;

pub(crate) use self::buffs::*;
pub use self::state::*;
pub use self::static_squad::*;

pub const MAX_SP_MILLI: i64 = 300_000;
pub const COLD_START_SP_MILLI: i64 = 200_000;
pub const NATURAL_SP_PER_COMBAT_MS: i64 = 8; // 8.0 SP/s
