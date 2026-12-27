use super::StepRequest;
use crate::combat::api::{Elem, EnemyBadgeEntry, HoldKind, MoveBlockReason};
use crate::combat::engine::observers::{ExecutedCueRecord, SimObservers};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::operators::{BuffConsumeOn, BuffStat};

use super::stepper::SimStepper;

pub(super) fn snapshot_enemy_badges(world: &WorldState) -> Vec<EnemyBadgeEntry> {
    let now = world.clock.combat_ms;
    let primary = &world.target.primary;
    let mut out = Vec::new();
    if let Some(elem) = primary.active_inflict_elem() {
        out.push(EnemyBadgeEntry::Inflict {
            elem,
            stacks: primary.inflict_stacks,
        });
    }
    if world.target.break_stacks > 0 {
        out.push(EnemyBadgeEntry::ArmorBreak {
            stacks: world.target.break_stacks,
        });
    }
    if primary.is_burning(now) {
        out.push(EnemyBadgeEntry::Burning);
    }
    if primary.is_conduct(now) {
        out.push(EnemyBadgeEntry::Conduct {
            level: world.target.primary.conduct_level,
        });
    }
    if primary.is_frozen(now) {
        out.push(EnemyBadgeEntry::Frozen);
    }
    if primary.is_corrupt(now) {
        out.push(EnemyBadgeEntry::Corrupt {
            shred: world.target.corrupt_shred(now),
        });
    }
    if world.target.fracture_until_ms > now {
        out.push(EnemyBadgeEntry::Fracture);
    }
    for att in &world.target.attachments {
        out.push(EnemyBadgeEntry::Attachment {
            key: att.key.to_string(),
        });
    }
    if world.target.stagger_until_ms > now {
        out.push(EnemyBadgeEntry::Stagger);
    }
    for f in &world.active_fields {
        if f.expires_combat_ms > now {
            out.push(EnemyBadgeEntry::Field {
                key: f.key.to_string(),
            });
        }
    }
    for p in &world.target.damage_pools {
        if p.expires_combat_ms > now {
            out.push(EnemyBadgeEntry::DamagePool {
                key: p.key.to_string(),
                amount: p.accumulated,
            });
        }
    }
    out
}

pub(super) fn snapshot_covered_buffs(world: &WorldState, slot_u8: u8, elem: Elem) -> Vec<String> {
    let now = world.clock.combat_ms;
    let mut out = Vec::new();
    for b in &world.buffs {
        if b.expires_combat_ms <= now {
            continue;
        }
        let relevant = if b.consume_on != BuffConsumeOn::Never {
            false
        } else {
            match b.stat {
                BuffStat::AtkPct
                | BuffStat::DmgBonus(_)
                | BuffStat::Amp
                | BuffStat::CritRate
                | BuffStat::CritDmg
                | BuffStat::IgnoreRes
                | BuffStat::FinalStrike { .. }
                | BuffStat::BurstTaken
                | BuffStat::Vuln => {
                    b.target.applies_to_slot(b.owner_slot, slot_u8) && b.elem_filter.matches(elem)
                }
                BuffStat::ConductOmni => world.target.primary.is_conduct(now),
                BuffStat::ArtsIntensity
                | BuffStat::AllAttrPct
                | BuffStat::HealOutput
                | BuffStat::DefensePct
                | BuffStat::Shelter
                | BuffStat::DmgReduction
                | BuffStat::CrushScale => false,
            }
        };
        if relevant && !out.iter().any(|x| x == b.key) {
            out.push(b.key.to_string());
        }
    }
    for p in &world.target.damage_pools {
        if p.expires_combat_ms > now && !out.iter().any(|x| x == p.key) {
            out.push(p.key.to_string());
        }
    }
    out
}

pub(super) fn snapshot_ult_pct(world: &WorldState, squad: &[SquadSlotStatic]) -> [f64; 4] {
    let mut out = [0.0; 4];
    for (i, sw) in world.active_slots().iter().enumerate() {
        let fslot = squad.get(i).map(|s| s.slot as usize).unwrap_or(i).min(3);
        if sw.ult_cost_milli > 0 {
            out[fslot] =
                ((sw.energy_milli as f64) / (sw.ult_cost_milli as f64) * 100.0).clamp(0.0, 100.0);
        }
    }
    out
}

impl<'a> SimStepper<'a> {
    pub(super) fn step_hold_instruction(
        &mut self,
        slot_idx: usize,
        inst: &StepRequest<'_>,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        let start_el = self.world.clock.elapsed_ms;
        let start_cb = self.world.clock.combat_ms;
        let sp_before = (self.world.sp_milli as f64) / 1000.0;
        let hk = inst.hold_kind.unwrap_or(HoldKind::CustomDuration);
        let base_pools = self.ctx.pools_settled_completed;

        let (action_key, max_wait) = match hk {
            HoldKind::MaxStacks => ("hold_max_stacks", 12_000u64),
            HoldKind::PoolSettle => ("hold_pool_settle", 21_000u64),
            HoldKind::CustomDuration => {
                let dur = inst.hold_ms.unwrap_or(1000).clamp(100, 20_000) as u64;
                ("hold_custom_duration", dur)
            }
        };
        let cap_ms = horizon_combat_ms
            .map(|h| h.min(start_cb + max_wait))
            .unwrap_or(start_cb + max_wait);

        let had_active_pool = self
            .world
            .target
            .damage_pools
            .iter()
            .any(|p| p.expires_combat_ms > start_cb);

        let check_hold_done = |world: &WorldState, pools_done: u32| -> bool {
            match hk {
                HoldKind::MaxStacks => {
                    world.target.primary.inflict_stacks >= 4 || world.target.break_stacks >= 4
                }
                HoldKind::PoolSettle => pools_done > base_pools,
                HoldKind::CustomDuration => false,
            }
        };

        let mut satisfied = matches!(hk, HoldKind::CustomDuration);
        let immediate_no_pool =
            matches!(hk, HoldKind::PoolSettle) && !had_active_pool && !self.ctx.has_pending_pool();
        while !immediate_no_pool && self.world.clock.combat_ms < cap_ms {
            if check_hold_done(&self.world, self.ctx.pools_settled_completed) {
                satisfied = true;
                break;
            }
            if !self
                .ctx
                .step_forward_until_next_event(&mut self.world, cap_ms, observers)
            {
                break;
            }
        }
        if !satisfied
            && !immediate_no_pool
            && check_hold_done(&self.world, self.ctx.pools_settled_completed)
        {
            satisfied = true;
        }
        if !satisfied {
            self.any_blocked = true;
        }

        if let Some(trace) = observers.trace_mut() {
            let sp_after = (self.world.sp_milli as f64) / 1000.0;
            let blocked_reason = if satisfied {
                None
            } else if immediate_no_pool {
                Some(MoveBlockReason::NeedsDamagePool)
            } else {
                Some(MoveBlockReason::HoldTimeout { hold_kind: hk })
            };
            let (cue_hint_key, cue_hint_sec) = if satisfied {
                (
                    "hold_duration",
                    Some((self.world.clock.combat_ms - start_cb) as f64 / 1000.0),
                )
            } else {
                ("hold_timeout", None)
            };
            let ctrl_fslot = self
                .world
                .formation_slot(self.world.current_controller_slot());
            let active_stance_owner = (0..squad.len()).find_map(|i| {
                self.world
                    .slot_active_enhanced_stance(i, squad)
                    .map(|_| squad[i].slot)
            });
            trace.cue_records.push(ExecutedCueRecord {
                press_number: None,
                resolved_slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                action: crate::combat::api::InstructionActionKind::Hold,
                action_key: action_key.to_string(),
                variant_key: Some(action_key.to_string()),
                form_id: "hold".to_string(),
                icon_kind: "hold".to_string(),
                cue_hint_key: cue_hint_key.to_string(),
                cue_hint_sec,
                visual_tag: String::new(),
                elem_hint: None,
                is_off_field: false,
                combo_source_slot: None,
                wait_started_elapsed_ms: start_el,
                wait_started_combat_ms: start_cb,
                wait_controller_slot: ctrl_fslot,
                wait_reason: Some(crate::combat::api::CueWaitKind::ExplicitHold { hold_kind: hk }),
                linkage: None,
                pending_player_op: None,
                consumed_link_stacks: 0,
                controller_slot_at_press: ctrl_fslot,
                controller_slot_after: ctrl_fslot,
                active_stance_owner_slot: active_stance_owner,
                press_elapsed_ms: start_el,
                release_elapsed_ms: self.world.clock.elapsed_ms,
                press_combat_ms: start_cb,
                release_combat_ms: self.world.clock.combat_ms,
                cinematic_ms: 0,
                sp_before,
                sp_after,
                sp_cost: 0.0,
                sp_delta: sp_after - sp_before,
                ult_pct_after: snapshot_ult_pct(&self.world, squad),
                enemy_badges: snapshot_enemy_badges(&self.world),
                covered_buffs: Vec::new(),
                blocked_reason,
            });
        }
        satisfied
    }
}
