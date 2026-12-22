use crate::combat::api::{Elem, ProgramInstruction};

use super::OperatorId;
use super::types::{AttackChainSpec, AttackStageSpec};

#[inline]
pub(crate) fn instruction_matches_operator(
    inst: &ProgramInstruction,
    op_id: &str,
    op_name: &str,
) -> bool {
    let id = inst.operator_id.trim();
    if !id.is_empty() {
        if id == op_id {
            return true;
        }
        if let Some(resolved) = OperatorId::from_id_or_alias(id) {
            return resolved.as_char_id() == op_id;
        }
        return false;
    }
    let nm = inst.operator_name.trim();
    if !nm.is_empty() {
        if nm == op_name || nm == op_id {
            return true;
        }
        if let Some(resolved) = OperatorId::from_id_or_alias(nm) {
            return resolved.as_char_id() == op_id;
        }
    }
    false
}

pub fn standard_attack_chain(
    weapon_type: u8,
    segments: u8,
    total_mult: f64,
    final_poise: f64,
    final_atb: f64,
    elem: Elem,
) -> AttackChainSpec {
    let n = segments.clamp(3, 5);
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
    // Weight final heavy stage slightly longer and heavier (~38% of chain damage & ~34% of time)
    let light_cnt = (n - 1) as u32;
    let final_dur = (total_ms * 34) / 100;
    let rem_dur = total_ms.saturating_sub(final_dur);
    let per_light_dur = rem_dur / light_cnt.max(1);
    let final_mult = total_mult * 0.38;
    let per_light_mult = (total_mult - final_mult) / (light_cnt.max(1) as f64);

    let mut used_dur = 0u32;
    for (i, stage) in stages.iter_mut().enumerate().take(n as usize) {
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
        *stage = AttackStageSpec {
            duration_combat_ms: dur,
            hit_offset_combat_ms: hit_off.min(dur.saturating_sub(20)),
            elem,
            mult: if is_last { final_mult } else { per_light_mult },
            poise: if is_last { final_poise } else { 0.0 },
            sp_gain_milli: if is_last {
                (final_atb * 1000.0).round() as i64
            } else {
                0
            },
            is_final_strike: is_last,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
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
