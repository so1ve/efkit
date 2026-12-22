use crate::combat::api::{Elem, HoldKind, ProgramInstruction};
use crate::combat::engine::observers::{ExecutedCueRecord, SimObservers};
use crate::combat::engine::world::{SquadSlotStatic, WorldState};
use crate::combat::operators::{BuffConsumeOn, BuffStat};

use super::stepper::SimStepper;

pub(super) fn snapshot_enemy_badges(world: &WorldState) -> Vec<String> {
    let now = world.clock.combat_ms;
    let primary = &world.target.primary;
    let mut out = Vec::new();
    if let Some(e) = primary.active_inflict_elem() {
        out.push(format!("{}x{}", e.zh_label(), primary.inflict_stacks));
    }
    if world.target.break_stacks > 0 {
        out.push(format!("破防x{}", world.target.break_stacks));
    }
    if primary.is_burning(now) {
        out.push("燃烧".to_string());
    }
    if primary.is_conduct(now) {
        out.push(format!("导电{}阶", world.target.conduct_level));
    }
    if primary.is_frozen(now) {
        out.push("冻结".to_string());
    }
    if primary.is_corrupt(now) {
        out.push(format!("腐蚀-{:.0}%", world.target.corrupt_shred));
    }
    if world.target.fracture_until_ms > now {
        out.push("碎甲".to_string());
    }
    for att in &world.target.attachments {
        out.push(att.label.to_string());
    }
    if world.target.stagger_until_ms > now {
        out.push("失衡".to_string());
    }
    for f in &world.active_fields {
        if f.expires_combat_ms > now {
            out.push(f.label.to_owned_string());
        }
    }
    for p in &world.target.damage_pools {
        if p.expires_combat_ms > now {
            out.push(format!("{}:{:.0}", p.label, p.accumulated));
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
                | BuffStat::Vuln
                | BuffStat::ResShred => {
                    b.target.applies_to_slot(b.owner_slot, slot_u8) && b.elem_filter.matches(elem)
                }
                BuffStat::ConductOmni => world.target.primary.is_conduct(now),
                BuffStat::ArtsIntensity
                | BuffStat::AllAttrPct
                | BuffStat::DmgReduction
                | BuffStat::CrushScale => false,
            }
        };
        if relevant && !out.iter().any(|x| x == b.label) {
            out.push(b.label.to_string());
        }
    }
    for p in &world.target.damage_pools {
        if p.expires_combat_ms > now && !out.iter().any(|x| x == p.label) {
            out.push(p.label.to_string());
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
        inst: &ProgramInstruction,
        observers: &mut SimObservers<'_>,
    ) -> bool {
        let squad = self.ctx.squad;
        let horizon_combat_ms = self.ctx.horizon_combat_ms;
        self.last_instruction_was_takeover_ult = false;
        let start_el = self.world.clock.elapsed_ms;
        let start_cb = self.world.clock.combat_ms;
        let sp_before = (self.world.sp_milli as f64) / 1000.0;
        let hk = inst.hold_kind.unwrap_or(HoldKind::CustomDuration);
        let base_pools = self.ctx.pools_settled_completed;

        let (label, max_wait) = match hk {
            HoldKind::MaxStacks => ("憋满4层状态", 12_000u64),
            HoldKind::PoolSettle => ("等待真伤池结算", 21_000u64),
            HoldKind::CustomDuration => {
                let dur = inst.hold_ms.unwrap_or(1000).clamp(100, 15_000) as u64;
                ("主控持续平A", dur)
            }
            HoldKind::EndTakeover => {
                // Explicitly exit an active forced-controller takeover window early to cycle sooner.
                self.world.forced_controller = None;
                ("提前切出", 0u64)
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
                HoldKind::PoolSettle => {
                    had_active_pool
                        && (pools_done > base_pools
                            || world
                                .target
                                .damage_pools
                                .iter()
                                .all(|p| p.expires_combat_ms <= world.clock.combat_ms))
                }
                HoldKind::CustomDuration => false,
                HoldKind::EndTakeover => true,
            }
        };

        let mut satisfied = matches!(hk, HoldKind::CustomDuration | HoldKind::EndTakeover);
        let immediate_no_pool = matches!(hk, HoldKind::PoolSettle) && !had_active_pool;
        while !immediate_no_pool && self.world.clock.combat_ms < cap_ms {
            if check_hold_done(&self.world, self.ctx.pools_settled_completed) {
                satisfied = true;
                break;
            }
            if !self
                .ctx
                .step_forward_until_next_tick(&mut self.world, cap_ms, observers)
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
                Some("当前场上没有开启中的真伤记录池".to_string())
            } else {
                Some(
                    match hk {
                        HoldKind::MaxStacks => "等待超时，目标未能叠满4层状态",
                        HoldKind::PoolSettle => "等待超时，真伤池未能在窗口内结算",
                        HoldKind::CustomDuration => "等待超时",
                        HoldKind::EndTakeover => "提前切出",
                    }
                    .to_string(),
                )
            };
            trace.cue_records.push(ExecutedCueRecord {
                press_number: None,
                resolved_slot: squad[slot_idx].slot,
                operator_id: squad[slot_idx].operator_id.to_string(),
                operator_name: squad[slot_idx].operator_name.to_string(),
                action_label: label.to_string(),
                short_label: label.to_string(),
                form_id: "hold".to_string(),
                icon_kind: "hold".to_string(),
                cue_badge: if matches!(hk, HoldKind::EndTakeover) {
                    "切出循环".to_string()
                } else if satisfied {
                    format!(
                        "{:.1}s",
                        (self.world.clock.combat_ms - start_cb) as f64 / 1000.0
                    )
                } else {
                    "等待超时".to_string()
                },
                visual_tag: String::new(),
                elem_hint: None,
                is_off_field: false,
                press_elapsed_ms: start_el,
                release_elapsed_ms: self.world.clock.elapsed_ms,
                press_combat_ms: start_cb,
                release_combat_ms: self.world.clock.combat_ms,
                cinematic_ms: 0,
                sp_before,
                sp_after,
                sp_cost: 0.0,
                sp_delta_note: format!("{:+.0}", sp_after - sp_before),
                ult_pct_after: snapshot_ult_pct(&self.world, squad),
                enemy_badges: snapshot_enemy_badges(&self.world),
                covered_buffs: Vec::new(),
                blocked_reason,
            });
        }
        satisfied
    }
}
