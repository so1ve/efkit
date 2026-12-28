use crate::combat::api::Elem;

use super::OperatorId;
use super::types::{AttackChainSpec, AttackStageSpec};

#[inline]
pub(crate) fn instruction_id_matches_operator(id: &str, op_id: &str) -> bool {
    let id = id.trim();
    if id.is_empty() {
        return false;
    }
    if id == op_id {
        return true;
    }
    OperatorId::from_id_or_alias(id).is_some_and(|resolved| resolved.as_char_id() == op_id)
}

/// Match an instruction to a dense squad slot index, preferring exact `(slot, operator_id)`
/// before pure `operator_id` and pure `slot` fallbacks (handles duplicate-operator squads cleanly).
#[inline]
pub(crate) fn resolve_instruction_slot<T>(
    squad: &[T],
    inst_slot: u8,
    inst_operator_id: &str,
    get_slot: impl Fn(&T) -> u8,
    get_op_id: impl Fn(&T) -> &str,
) -> Option<usize> {
    squad
        .iter()
        .position(|s| {
            get_slot(s) == inst_slot
                && instruction_id_matches_operator(inst_operator_id, get_op_id(s))
        })
        .or_else(|| {
            squad
                .iter()
                .position(|s| instruction_id_matches_operator(inst_operator_id, get_op_id(s)))
        })
        .or_else(|| squad.iter().position(|s| get_slot(s) == inst_slot))
}

pub fn standard_attack_chain(
    op: &crate::combat::catalog::CatalogOperator,
    level: u8,
    elem: Elem,
) -> AttackChainSpec {
    let (_, final_poise, final_atb, n, _, _) = op.standard_attack_compile(level);
    let weapon_type = op.weapon_type;
    let total_ms: u32 = match weapon_type {
        3 => {
            if n <= 3 {
                2950
            } else if n == 4 {
                if final_poise >= 22.0 { 3450 } else { 3300 }
            } else {
                3150
            }
        }
        5 => {
            if n <= 4 {
                2850
            } else {
                3050
            }
        }
        2 => {
            if n <= 4 {
                2800
            } else {
                3050
            }
        }
        6 => {
            if n <= 4 {
                2600
            } else {
                2900
            }
        }
        _ => {
            if n <= 3 {
                2350
            } else if n == 4 {
                2550
            } else {
                2800
            }
        }
    };
    let dummy = AttackStageSpec {
        duration_combat_ms: 500,
        hit_offset_combat_ms: 300,
        elem,
        mult: 0.0,
        poise: 0.0,
        sp_gain_milli: 0,
        is_final_strike: false,
        extra_dmg_bonus: 0.0,
        hit_segments: 1,
    };
    let mut stages = [dummy; 6];
    // Timing is estimated independently of the catalog damage distribution.
    let light_cnt = (n - 1) as u32;
    let final_dur = (total_ms * 34) / 100;
    let rem_dur = total_ms.saturating_sub(final_dur);
    let per_light_dur = rem_dur / light_cnt.max(1);

    let mut used_dur = 0u32;
    for (i, (mult, hit_segments, _, _)) in op.attack_stages(level).enumerate() {
        let is_last = i + 1 == (n as usize);
        let dur = if is_last {
            total_ms.saturating_sub(used_dur)
        } else {
            per_light_dur
        };
        used_dur += dur;
        let hit_off = if is_last {
            ((dur * 62) / 100).max(120)
        } else {
            ((dur * 55) / 100).max(90)
        };
        stages[i] = AttackStageSpec {
            duration_combat_ms: dur,
            hit_offset_combat_ms: hit_off.min(dur.saturating_sub(20)),
            elem,
            mult,
            poise: if is_last { final_poise } else { 0.0 },
            sp_gain_milli: if is_last {
                (final_atb * 1000.0).round() as i64
            } else {
                0
            },
            is_final_strike: is_last,
            extra_dmg_bonus: 0.0,
            hit_segments,
        };
    }
    AttackChainSpec {
        stages,
        stage_count: n,
        is_enhanced_form: false,
    }
}

#[inline]
pub fn hash_remain_bucket(expires_ms: u64, now_ms: u64, hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    let bucket = if expires_ms <= now_ms {
        0u64
    } else {
        1 + (expires_ms - now_ms) / 500
    };
    bucket.hash(hasher);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TimedWindow {
    pub expires_ms: u64,
}

impl TimedWindow {
    pub fn open(&mut self, now_ms: u64, duration_ms: u64) {
        self.expires_ms = now_ms + duration_ms;
    }

    pub fn clear(&mut self) {
        self.expires_ms = 0;
    }

    pub fn is_active(self, now_ms: u64) -> bool {
        self.expires_ms > now_ms
    }

    pub fn remain_ms(self, now_ms: u64) -> u64 {
        self.expires_ms.saturating_sub(now_ms)
    }

    pub fn remain_u32(self, now_ms: u64) -> u32 {
        self.remain_ms(now_ms).min(u64::from(u32::MAX)) as u32
    }

    pub fn remain_sec(self, now_ms: u64) -> f64 {
        self.remain_ms(now_ms) as f64 / 1000.0
    }

    pub fn hash_bucket(self, now_ms: u64, hasher: &mut impl std::hash::Hasher) {
        hash_remain_bucket(self.expires_ms, now_ms, hasher);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TimedCounter {
    pub window: TimedWindow,
    pub current: u8,
    target: u8,
}

impl TimedCounter {
    pub fn arm(&mut self, now_ms: u64, duration_ms: u64, target: u8) {
        self.window.open(now_ms, duration_ms);
        self.current = 0;
        self.target = target;
    }

    pub fn remaining(self) -> u8 {
        self.target - self.current
    }

    /// Inactive or complete counters ignore hits. An accepted hit reports
    /// whether it completed the counter.
    pub fn increment(&mut self, now_ms: u64) -> Option<bool> {
        if !self.window.is_active(now_ms) || self.remaining() == 0 {
            return None;
        }
        self.current += 1;
        Some(self.current == self.target)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PreciseWindow {
    pub window: TimedWindow,
    precise_until_ms: u64,
}

impl PreciseWindow {
    pub fn open(&mut self, now_ms: u64, duration_ms: u64, precise_ms: u64) {
        self.window.open(now_ms, duration_ms);
        self.precise_until_ms = now_ms + precise_ms.min(duration_ms);
    }

    /// The last precise millisecond counts. The outer window is exclusive.
    pub fn precise_remain_ms(self, now_ms: u64) -> Option<u32> {
        let remaining = self.precise_until_ms.checked_sub(now_ms)?;
        self.window
            .is_active(now_ms)
            .then_some(remaining.min(u64::from(u32::MAX)) as u32)
    }
}
