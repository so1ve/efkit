use crate::combat::api::{
    HudEnemyMarker, HudEnemySnap, HudFieldOverlay, HudPromptSpec, HudSkillReadySpec,
    HudUltWindowSpec, SecondaryTargetSummary, SlotHealthShieldSnap,
};
use crate::combat::engine::observers::{SimEvent, SimSink, StateSnapshot};
use crate::combat::operators::{ActionButton, FormId, MoveBlock, MoveList};

use super::state::WorldState;
use super::static_squad::SquadSlotStatic;

impl WorldState {
    fn build_hud_enemy_snap(&self, now: u64) -> HudEnemySnap {
        let pool = self
            .target
            .damage_pools
            .iter()
            .filter(|p| p.expires_combat_ms > now)
            .max_by(|a, b| a.accumulated.total_cmp(&b.accumulated));

        let primary = &self.target.primary;
        let conduct_active = primary.is_conduct(now);
        let corrupt_active = primary.is_corrupt(now);
        let fracture_active = self.target.fracture_until_ms > now;
        HudEnemySnap {
            inflict_elem: primary.active_inflict_elem(),
            inflict_stacks: primary.inflict_stacks,
            armor_break_stacks: self.target.break_stacks,
            poise_ratio: if self.target.poise_max > 0.0 {
                (self.target.poise_current / self.target.poise_max).clamp(0.0, 1.0)
            } else {
                0.0
            },
            stagger_remain_sec: (self.target.stagger_until_ms.saturating_sub(now) as f64) / 1000.0,
            burning_remain_sec: (primary.burning_until_ms.saturating_sub(now) as f64) / 1000.0,
            conduct_remain_sec: (primary.conduct_until_ms.saturating_sub(now) as f64) / 1000.0,
            conduct_level: if conduct_active {
                self.target.primary.conduct_level
            } else {
                0
            },
            conduct_is_omni: conduct_active && self.has_conduct_omni(),
            frozen_remain_sec: (primary.frozen_until_ms.saturating_sub(now) as f64) / 1000.0,
            corrupt_remain_sec: (primary.corrupt_until_ms.saturating_sub(now) as f64) / 1000.0,
            corrupt_shred: if corrupt_active {
                self.target.corrupt_shred(now)
            } else {
                0.0
            },
            fracture_remain_sec: (self.target.fracture_until_ms.saturating_sub(now) as f64)
                / 1000.0,
            fracture_vuln: if fracture_active {
                self.target.fracture_vuln
            } else {
                0.0
            },
            damage_pool_amount: pool.map(|p| p.accumulated).unwrap_or(0.0),
            damage_pool_remain_sec: pool
                .map(|p| (p.expires_combat_ms.saturating_sub(now) as f64) / 1000.0)
                .unwrap_or(0.0),
            attachments: self
                .target
                .attachments
                .iter()
                .map(|a| HudEnemyMarker {
                    key: a.key.to_string(),
                    visual_tag: a.visual_tag.to_string(),
                    owner_slot: self.formation_slot(a.owner_slot),
                })
                .collect(),
            fields: self
                .active_fields
                .iter()
                .filter(|f| f.expires_combat_ms > now)
                .map(|f| HudFieldOverlay {
                    key: f.key.to_string(),
                    visual_tag: f.visual_tag.to_string(),
                    owner_slot: self.formation_slot(f.owner_slot),
                    remain_sec: ((f.expires_combat_ms - now) as f64) / 1000.0,
                })
                .collect(),
        }
    }

    pub fn emit_snapshot(
        &self,
        squad: &[SquadSlotStatic],
        sink: &mut impl SimSink,
        program_index: Option<usize>,
    ) {
        if !sink.wants_hud_snapshots() {
            return;
        }
        let now = self.clock.combat_ms;

        let mut ult_energy = [0.0; 4];
        let mut ult_max = [100.0; 4];
        let mut combo_cd_remain_sec = [0.0; 4];
        let mut prompts = Vec::new();
        let mut medallions = Vec::new();
        let mut ult_windows = Vec::new();
        let mut skill_states = Vec::with_capacity(squad.len());
        let mut move_scratch = MoveList::default();

        for (i, s) in squad.iter().enumerate() {
            let sw = &self.active_slots()[i];
            let fslot = (s.slot as usize).min(3);
            ult_energy[fslot] = (sw.energy_milli as f64) / 1000.0;
            ult_max[fslot] = (sw.ult_cost_milli as f64) / 1000.0;
            combo_cd_remain_sec[fslot] = (self.combo_cd_remain_ms(i) as f64) / 1000.0;

            if self.combo_cd_remain_ms(i) == 0
                && let Some(p) = self.combo_prompts.get(i).and_then(|x| *x)
                && p.expires_ms() > now
            {
                prompts.push(HudPromptSpec {
                    slot: s.slot,
                    operator_id: s.operator_id.to_string(),
                    remain_sec: ((p.expires_ms() - now) as f64) / 1000.0,
                    trigger: p.trigger,
                });
            }

            let before_med = medallions.len();
            let view = self.make_world_view(i, squad);
            s.kit.hud_badges(&sw.local_state, view, &mut medallions);
            let mut slot_ult_timer: Option<(f64, f64, String)> = None;
            for med in &mut medallions[before_med..] {
                med.slot = s.slot;
                if slot_ult_timer.is_none()
                    && med.icon_slot == "ultimate"
                    && let (Some(rem), Some(tot)) = (med.remain_sec, med.total_sec)
                    && rem > 0.0
                    && tot > 0.0
                {
                    slot_ult_timer = Some((rem, tot, med.badge_key.clone()));
                }
            }
            if let Some((rem, tot, ref lbl)) = slot_ult_timer {
                ult_windows.push(HudUltWindowSpec {
                    slot: s.slot,
                    operator_id: s.operator_id.to_string(),
                    badge_key: lbl.clone(),
                    remain_sec: rem,
                    total_sec: tot,
                });
            }

            s.kit
                .describe_moves(&sw.local_state, view, &mut move_scratch);
            let battle_mv = move_scratch
                .iter()
                .find(|m| m.button == ActionButton::Battle && m.block.is_none())
                .or_else(|| {
                    move_scratch
                        .iter()
                        .find(|m| m.button == ActionButton::Battle)
                });
            let (battle_form_id, battle_action_key, battle_sp_cost, battle_ready) = match battle_mv
            {
                Some(bm) => (
                    s.kit.form_key(bm.form).to_string(),
                    s.kit
                        .describe_move_presentation(&sw.local_state, view, bm.form)
                        .action_key
                        .to_string(),
                    (bm.sp_cost_milli.max(0) as f64) / 1000.0,
                    bm.block.is_none(),
                ),
                None => (String::new(), String::new(), 100.0, false),
            };

            let derived = move_scratch.iter().find(|m| m.is_derived_ult());
            let ult_p2_key = derived.map(|mv| {
                s.kit
                    .describe_move_presentation(&sw.local_state, view, mv.form)
                    .action_key
                    .to_string()
            });
            let p2_ready = derived.is_some_and(|m| m.block.is_none());
            let remaining = match derived.and_then(|m| m.block) {
                Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) => Some(remaining),
                _ => None,
            };
            let p2_active = p2_ready || remaining.is_some();
            let mut p2_progress_hits = 0;
            let mut p2_remain_sec = 0.0;
            let mut p2_total_sec = 0.0;
            if p2_active {
                let base =
                    s.kit
                        .describe_move_presentation(&sw.local_state, view, FormId::ULTIMATE);
                if let Some((_, required, _)) = base.opens_final_strike_window_meta {
                    p2_progress_hits = required.saturating_sub(remaining.unwrap_or(0));
                }
                if let Some((rem, tot, _)) = slot_ult_timer {
                    p2_remain_sec = rem;
                    p2_total_sec = tot;
                }
            }

            skill_states.push(HudSkillReadySpec {
                slot: s.slot,
                battle_form_id,
                battle_action_key,
                battle_sp_cost,
                battle_ready,
                p2_active,
                p2_ready,
                p2_progress_hits,
                p2_remain_sec,
                p2_total_sec,
                ult_p2_key,
            });
        }

        let enemy = self.build_hud_enemy_snap(now);

        let secondary = self.target.secondaries();
        let secondary_summary = (!secondary.is_empty()).then(|| SecondaryTargetSummary {
            count: secondary.len() as u8,
            inflictions: secondary
                .iter()
                .filter_map(|a| a.active_inflict_elem())
                .collect(),
            burning: secondary.iter().filter(|a| a.is_burning(now)).count() as u8,
            frozen: secondary.iter().filter(|a| a.is_frozen(now)).count() as u8,
            conduct: secondary.iter().filter(|a| a.is_conduct(now)).count() as u8,
            corrupt: secondary.iter().filter(|a| a.is_corrupt(now)).count() as u8,
        });
        let mut health = [SlotHealthShieldSnap::default(); 4];
        for (i, member) in squad.iter().enumerate() {
            let h = self.health(i);
            health[member.slot as usize] = SlotHealthShieldSnap {
                missing_hp: h.missing_hp,
                shield: if h.shield_until_ms > now {
                    h.shield
                } else {
                    0.0
                },
            };
        }
        let squad_health_shields = health
            .iter()
            .any(|h| h.missing_hp > 0.0 || h.shield > 0.0)
            .then_some(health);
        sink.emit(SimEvent::StepStateSnapshot(Box::new(StateSnapshot {
            program_index,
            clock: self.clock,
            secondary_summary,
            squad_health_shields,
            controller_slot: self.formation_slot(self.current_controller_slot()),
            sp: (self.sp_milli as f64) / 1000.0,
            ult_energy,
            ult_max,
            combo_cd_remain_sec,
            prompts,
            badges: medallions,
            ult_windows,
            skill_states,
            enemy_primary: enemy,
        })));
    }
}
