use crate::combat::api::{Elem, EnemyBadgeEntry, HoldKind, InstructionActionKind, MoveBlockReason};
use crate::combat::engine::observers::{SimEvent, SimSink, StepEnd, StepStart};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::operators::{BuffConsumeOn, BuffStat, WaitTarget};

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
    pub(super) fn step_hold_instruction<S: SimSink>(
        &mut self,
        prog_idx: usize,
        slot_idx: usize,
        target: WaitTarget,
        sink: &mut S,
    ) -> bool {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        let start_cb = self.world.clock.combat_ms;
        let sp_before = (self.world.sp_milli as f64) / 1000.0;
        let base_pools = self.ctx.pools_settled_completed;

        let (hk, max_wait) = match target {
            WaitTarget::MaxStacks => (HoldKind::MaxStacks, 12_000),
            WaitTarget::PoolSettle => (HoldKind::PoolSettle, 21_000),
            WaitTarget::DurationMs(ms) => {
                (HoldKind::CustomDuration, u64::from(ms.clamp(100, 20_000)))
            }
        };
        if S::ENABLED {
            let slot = squad[slot_idx].slot;
            let controller_slot = self
                .world
                .formation_slot(self.world.current_controller_slot());
            sink.emit(SimEvent::StepStarted(Box::new(StepStart {
                program_index: prog_idx,
                press_number: None,
                slot,
                action: InstructionActionKind::Hold,
                form_id: Some("hold"),
                presentation: Default::default(),
                wait_start: self.world.clock,
                wait_controller_slot: controller_slot,
                wait_reason: Some(crate::combat::api::CueWaitKind::ExplicitHold { hold_kind: hk }),
                press: self.world.clock,
                sp_before,
                sp_cost: 0.0,
                is_off_field: false,
                controller_slot,
                consumed_link_stacks: 0,
                occupy_slot: slot,
                footwork_ms: None,
            })));
        }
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
                .step_forward_until_next_event(&mut self.world, cap_ms, sink)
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

        if S::ENABLED {
            let sp_after = (self.world.sp_milli as f64) / 1000.0;
            let blocked_reason = if satisfied {
                None
            } else if immediate_no_pool {
                Some(MoveBlockReason::NeedsDamagePool)
            } else {
                Some(MoveBlockReason::HoldTimeout { hold_kind: hk })
            };
            let ctrl_fslot = self
                .world
                .formation_slot(self.world.current_controller_slot());
            let active_stance_owner = (0..squad.len()).find_map(|i| {
                self.world
                    .active_stance_until_ms(i, squad)
                    .map(|_| squad[i].slot)
            });
            sink.emit(SimEvent::StepFinished(Box::new(StepEnd {
                program_index: prog_idx,
                release: self.world.clock,
                cinematic_ms: 0,
                sp_after,
                ult_pct_after: snapshot_ult_pct(&self.world, squad),
                controller_slot: ctrl_fslot,
                active_stance_owner_slot: active_stance_owner,
                blocked_reason,
                covered_buffs: Vec::new(),
                enemy_badges: if sink.wants_hud_snapshots() {
                    snapshot_enemy_badges(&self.world)
                } else {
                    Vec::new()
                },
            })));
            self.world.emit_snapshot(squad, sink, Some(prog_idx));
        }
        satisfied
    }
}
