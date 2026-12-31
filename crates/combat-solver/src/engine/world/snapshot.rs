use crate::api::{SecondaryTargetSummary, SlotHealthShieldSnap};
use crate::engine::observers::{SimEvent, SimSink, StepSnapshot};

use super::state::WorldState;
use super::static_squad::SquadSlotStatic;

impl WorldState {
    pub fn emit_combo_prompt_opened<S: SimSink>(
        &self,
        squad: &[SquadSlotStatic],
        slot_idx: usize,
        sink: &mut S,
    ) {
        if !S::ENABLED {
            return;
        }
        if let Some(p) = self.combo_prompts.get(slot_idx).and_then(|x| *x)
            && p.expires_ms() > self.clock.combat_ms
            && let Some(member) = squad.get(slot_idx)
        {
            sink.emit(SimEvent::ComboPromptOpened {
                slot: member.slot,
                trigger: p.trigger,
                controller_slot: self.formation_slot(self.current_controller_slot()),
                clock: self.clock,
                ready_combat_ms: self.clock.combat_ms + self.combo_cd_remain_ms(slot_idx),
                expires_combat_ms: p.expires_ms(),
            });
        }
    }

    pub fn emit_combo_prompt_ready_update<S: SimSink>(
        &self,
        squad: &[SquadSlotStatic],
        slot_idx: usize,
        sink: &mut S,
    ) {
        if !S::ENABLED {
            return;
        }
        if let Some(p) = self.combo_prompts.get(slot_idx).and_then(|x| *x)
            && p.expires_ms() > self.clock.combat_ms
            && let Some(member) = squad.get(slot_idx)
        {
            sink.emit(SimEvent::ComboPromptReadyUpdated {
                slot: member.slot,
                ready_combat_ms: self.clock.combat_ms + self.combo_cd_remain_ms(slot_idx),
            });
        }
    }

    pub fn emit_step_snapshot(
        &self,
        squad: &[SquadSlotStatic],
        sink: &mut impl SimSink,
        program_index: usize,
    ) {
        if !sink.wants_step_details() {
            return;
        }
        let now = self.clock.combat_ms;
        let mut badges = Vec::new();
        for (i, s) in squad.iter().enumerate() {
            let sw = &self.active_slots()[i];
            let before = badges.len();
            let view = self.make_world_view(i, squad);
            s.kit.hud_badges(&sw.local_state, view, &mut badges);
            for badge in &mut badges[before..] {
                badge.slot = s.slot;
            }
        }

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
                max_hp: member.panel.report.hp,
            };
        }
        let squad_health_shields = health
            .iter()
            .any(|h| h.missing_hp > 0.0 || h.shield > 0.0)
            .then_some(health);
        sink.emit(SimEvent::StepStateSnapshot(Box::new(StepSnapshot {
            program_index,
            badges,
            secondary_summary,
            squad_health_shields,
        })));
    }
}
