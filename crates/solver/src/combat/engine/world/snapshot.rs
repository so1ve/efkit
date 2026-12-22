use crate::combat::api::{
    HudEnemyMarker, HudEnemySnap, HudFieldOverlay, HudKeyframe, HudPromptSpec, HudSkillReadySpec,
    HudUltWindowSpec, InstructionActionKind,
};
use crate::combat::operators::{MoveBlock, MoveList};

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

        let conduct_active = self.target.conduct_until_ms > now;
        let corrupt_active = self.target.corrupt_until_ms > now;
        let fracture_active = self.target.fracture_until_ms > now;
        HudEnemySnap {
            inflict_elem: if self.target.inflict_stacks > 0 {
                self.target.inflict_elem
            } else {
                None
            },
            inflict_stacks: self.target.inflict_stacks,
            armor_break_stacks: self.target.break_stacks,
            poise_ratio: if self.target.poise_max > 0.0 {
                (self.target.poise_current / self.target.poise_max).clamp(0.0, 1.0)
            } else {
                0.0
            },
            stagger_remain_sec: (self.target.stagger_until_ms.saturating_sub(now) as f64) / 1000.0,
            burning_remain_sec: (self.target.burning_until_ms.saturating_sub(now) as f64) / 1000.0,
            conduct_remain_sec: (self.target.conduct_until_ms.saturating_sub(now) as f64) / 1000.0,
            conduct_level: if conduct_active {
                self.target.conduct_level
            } else {
                0
            },
            conduct_is_omni: conduct_active && self.has_conduct_omni(),
            frozen_remain_sec: (self.target.frozen_until_ms.saturating_sub(now) as f64) / 1000.0,
            corrupt_remain_sec: (self.target.corrupt_until_ms.saturating_sub(now) as f64) / 1000.0,
            corrupt_shred: if corrupt_active {
                self.target.corrupt_shred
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
                    label: a.label.to_string(),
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
                    label: f.label.to_owned_string(),
                    visual_tag: f.visual_tag.to_string(),
                    owner_slot: self.formation_slot(f.owner_slot),
                    remain_sec: ((f.expires_combat_ms - now) as f64) / 1000.0,
                })
                .collect(),
        }
    }

    pub fn record_hud_keyframe(&mut self, squad: &[SquadSlotStatic]) {
        if !self.trace.enabled {
            return;
        }
        let now = self.clock.combat_ms;
        let elapsed = self.clock.elapsed_ms;
        if let Some(last) = self.trace.hud_keyframes.last()
            && last.elapsed_ms == elapsed
            && last.combat_ms == now
        {
            self.trace.hud_keyframes.pop();
        }

        let mut ult_energy = [0.0; 4];
        let mut ult_max = [100.0; 4];
        let mut combo_cd_remain_sec = [0.0; 4];
        let mut prompts = Vec::new();
        let mut medallions = Vec::new();
        let mut ult_windows = Vec::new();
        let mut skill_states = Vec::with_capacity(squad.len());
        let mut move_scratch = MoveList {
            items: Vec::with_capacity(8),
        };

        for (i, s) in squad.iter().enumerate() {
            let sw = &self.slots[i];
            let fslot = (s.slot as usize).min(3);
            ult_energy[fslot] = (sw.energy_milli as f64) / 1000.0;
            ult_max[fslot] = (sw.ult_cost_milli as f64) / 1000.0;
            combo_cd_remain_sec[fslot] = (self.combo_cd_remain_ms(i) as f64) / 1000.0;

            if self.combo_cd_remain_ms(i) == 0
                && let Some(p) = self
                    .combo_prompts
                    .iter()
                    .find(|p| p.owner_slot == i as u8 && p.expires_combat_ms > now)
            {
                prompts.push(HudPromptSpec {
                    slot: s.slot,
                    operator_name: s.operator_name.to_string(),
                    remain_sec: ((p.expires_combat_ms - now) as f64) / 1000.0,
                    reason: p.reason.to_string(),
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
                    slot_ult_timer = Some((rem, tot, med.label.clone()));
                }
            }
            if let Some((rem, tot, ref lbl)) = slot_ult_timer {
                ult_windows.push(HudUltWindowSpec {
                    slot: s.slot,
                    operator_id: s.operator_id.to_string(),
                    operator_name: s.operator_name.to_string(),
                    label: lbl.clone(),
                    remain_sec: rem,
                    total_sec: tot,
                });
            }

            move_scratch.items.clear();
            s.kit
                .describe_moves(&sw.local_state, view, &mut move_scratch);
            let battle_mv = move_scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::Battle && m.block.is_none())
                .or_else(|| {
                    move_scratch
                        .items
                        .iter()
                        .find(|m| m.action == InstructionActionKind::Battle)
                });
            let (battle_form_id, battle_label, battle_sp_cost, battle_ready) = match battle_mv {
                Some(bm) => (
                    bm.form_id.to_string(),
                    bm.label.to_owned_string(),
                    (bm.sp_cost_milli.max(0) as f64) / 1000.0,
                    bm.block.is_none(),
                ),
                None => (String::new(), String::new(), 100.0, false),
            };

            let mut p2_active = false;
            let mut p2_ready = false;
            let mut p2_progress_hits = 0u8;
            let mut p2_remain_sec = 0.0;
            let mut p2_total_sec = 0.0;
            let mut ult_p2_label = String::new();
            if let Some(p2_mv) = move_scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::UltimateP2)
            {
                ult_p2_label = p2_mv.label.to_owned_string();
                match p2_mv.block {
                    None => {
                        p2_active = true;
                        p2_ready = true;
                        p2_progress_hits = 2;
                        if let Some((rem, tot, _)) = slot_ult_timer {
                            p2_remain_sec = rem;
                            p2_total_sec = tot;
                        }
                    }
                    Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) => {
                        p2_active = true;
                        p2_ready = false;
                        p2_progress_hits = 2u8.saturating_sub(remaining);
                        if let Some((rem, tot, _)) = slot_ult_timer {
                            p2_remain_sec = rem;
                            p2_total_sec = tot;
                        }
                    }
                    _ => {}
                }
            }

            skill_states.push(HudSkillReadySpec {
                slot: s.slot,
                battle_form_id,
                battle_label,
                battle_sp_cost,
                battle_ready,
                p2_active,
                p2_ready,
                p2_progress_hits,
                p2_remain_sec,
                p2_total_sec,
                ult_p2_label,
            });
        }

        let enemy = self.build_hud_enemy_snap(now);

        self.trace.hud_keyframes.push(HudKeyframe {
            elapsed_ms: elapsed,
            combat_ms: now,
            controller_slot: self.formation_slot(self.current_controller_slot()),
            sp: (self.sp_milli as f64) / 1000.0,
            ult_energy,
            ult_max,
            combo_cd_remain_sec,
            prompts,
            medallions,
            ult_windows,
            skill_states,
            enemy,
        });
    }
}
