use crate::combat::api::{AttrKey, ComboTriggerKind, Elem};
use crate::combat::equipment::hooks::{
    suit_runtime_arts_intensity_bonus, suit_runtime_crit_rate_bonus,
};
pub(crate) use crate::combat::operators::ActiveFieldInstance;
use crate::combat::operators::{
    BuffConsumeOn, BuffStackMode, BuffStat, BuffTarget, ComboPromptSummary, ElemFilter,
    HitSkillKind,
};

use super::state::WorldState;
use super::static_squad::SquadSlotStatic;

#[derive(Clone, Copy, Debug)]
pub struct CastContext {
    pub kind: HitSkillKind,
    pub link_stacks: u8,
    pub weapon_stacks: u8,
    pub bonus: Option<(&'static str, f64)>,
}

#[derive(Clone, Copy, Debug)]
pub struct SavedCastContext {
    pub slot: u8,
    pub cast: CastContext,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ComboOpportunityInstance {
    pub expires_combat_ms: std::num::NonZeroU32,
    pub trigger_event_seq: u16,
    pub source_program_index_plus_one: u16,
    pub source_slot_plus_one: u8,
    pub trigger: ComboTriggerKind,
    pub consumed_stacks: u8,
    pub elem: Option<Elem>,
}

impl ComboOpportunityInstance {
    #[inline]
    pub const fn expires_ms(self) -> u64 {
        self.expires_combat_ms.get() as u64
    }

    #[inline]
    pub const fn source_slot(self) -> Option<u8> {
        if self.source_slot_plus_one == 0 {
            None
        } else {
            Some(self.source_slot_plus_one - 1)
        }
    }

    #[inline]
    pub const fn source_program_index(self) -> Option<usize> {
        if self.source_program_index_plus_one == 0 {
            None
        } else {
            Some((self.source_program_index_plus_one - 1) as usize)
        }
    }

    #[inline]
    pub const fn trigger_seq(self) -> u32 {
        self.trigger_event_seq as u32
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DamagePoolInstance {
    pub expiry_hit_key: &'static str,
    pub expiry_poise: f64,
    pub owner_slot: u8,
    pub key: &'static str,
    pub rate: f64,
    pub accumulated: f64,
    pub opened_combat_ms: u64,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct BuffEntry {
    pub key: &'static str,
    pub owner_slot: u8,
    pub target: BuffTarget,
    pub stat: BuffStat,
    pub elem_filter: ElemFilter,
    pub value: f64,
    pub stacks: u8,
    pub stack_mode: BuffStackMode,
    pub consume_on: BuffConsumeOn,
    pub duration_combat_ms: u32,
    pub expires_combat_ms: u64,
}

impl BuffEntry {
    fn vuln_mask(&self) -> u8 {
        if self.target != BuffTarget::Enemy || self.value <= 0.0 {
            return 0;
        }
        // Spell triggers require a dedicated elemental debuff. Physical
        // triggers also count vulnerability covering all damage types.
        match self.elem_filter {
            ElemFilter::Exact(elem) => 1 << elem.idx(),
            filter if filter.matches(Elem::Physical) => 1 << Elem::Physical.idx(),
            _ => 0,
        }
    }
}

#[derive(Default)]
pub(super) struct ViewStats {
    pub attr_pct: f64,
    pub defense_pct: f64,
    pub crit_rate: f64,
    pub arts_intensity: f64,
    pub vuln_mask: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct OneShotSpRefundCoupon {
    pub owner_slot: u8,
    pub elem_mask: u8,
    pub min_cost_milli: i64,
    pub refund_milli: i64,
    pub expires_combat_ms: u64,
}

impl WorldState {
    #[inline]
    pub fn active_prompt_count(&self) -> usize {
        let now = self.clock.combat_ms;
        self.combo_prompts
            .iter()
            .filter(|p| p.is_some_and(|c| c.expires_ms() > now))
            .count()
    }

    pub fn active_prompt_for_slot(&self, slot: u8) -> Option<ComboPromptSummary> {
        let now = self.clock.combat_ms;
        let p = self.combo_prompts.get(slot as usize).and_then(|x| *x)?;
        (p.expires_ms() > now).then_some(ComboPromptSummary {
            consumed_stacks: p.consumed_stacks,
            remain_combat_ms: p.expires_ms() - now,
        })
    }

    pub fn consume_one_prompt_instance_for_slot(
        &mut self,
        slot: u8,
    ) -> Option<ComboOpportunityInstance> {
        self.combo_prompts[slot as usize]
            .take()
            .filter(|p| p.expires_ms() > self.clock.combat_ms)
    }

    #[cfg(test)]
    pub fn open_prompt_for_slot(
        &mut self,
        slot: u8,
        source_slot: Option<u8>,
        trigger: ComboTriggerKind,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    ) {
        self.open_prompt_for_slot_with_prog(
            slot,
            source_slot,
            None,
            trigger,
            dur_combat_ms,
            consumed_stacks,
            elem,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_prompt_for_slot_with_prog(
        &mut self,
        slot: u8,
        source_slot: Option<u8>,
        source_program_index: Option<usize>,
        trigger: ComboTriggerKind,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    ) {
        let Some(entry) = self.combo_prompts.get_mut(slot as usize) else {
            return;
        };
        let now = self.clock.combat_ms;
        let exp_u32 = (now + dur_combat_ms).clamp(1, u64::from(u32::MAX)) as u32;
        let exp = std::num::NonZeroU32::new(exp_u32).unwrap();
        let src_plus_one = source_slot.map_or(0, |s| s.saturating_add(1));
        let prog_plus_one = source_program_index
            .and_then(|idx| u16::try_from(idx.saturating_add(1)).ok())
            .unwrap_or(0);
        let seq = self.next_combo_trigger_seq.max(1);
        // Refresh existing unexpired prompt from the same trigger reason on the same slot
        // (multiple simultaneous hits within one trigger only give 1 combo opportunity, NOT 2!)
        if let Some(existing) = entry
            && existing.expires_ms() > now
        {
            existing.source_slot_plus_one = src_plus_one;
            existing.trigger = trigger;
            if exp > existing.expires_combat_ms {
                existing.expires_combat_ms = exp;
            }
            existing.consumed_stacks = existing.consumed_stacks.max(consumed_stacks);
            if prog_plus_one != 0 {
                existing.source_program_index_plus_one = prog_plus_one;
            }
            existing.trigger_event_seq = seq;
            if elem.is_some() {
                existing.elem = elem;
            }
            return;
        }
        *entry = Some(ComboOpportunityInstance {
            expires_combat_ms: exp,
            trigger_event_seq: seq,
            source_program_index_plus_one: prog_plus_one,
            source_slot_plus_one: src_plus_one,
            trigger,
            consumed_stacks,
            elem,
        });
    }

    #[inline]
    pub fn has_any_active_field(&self) -> bool {
        let now = self.clock.combat_ms;
        self.active_fields.iter().any(|f| f.expires_combat_ms > now)
    }

    #[inline]
    pub fn has_plunge_field(&self) -> bool {
        self.plunge_field().is_some()
    }

    pub fn close_field(&mut self, key: &str) -> bool {
        let now = self.clock.combat_ms;
        let before = self.active_fields.len();
        self.active_fields
            .retain(|f| !(f.key == key && f.expires_combat_ms > now));
        self.active_fields.len() < before
    }

    pub fn plunge_field(&self) -> Option<&'static str> {
        self.active_fields
            .iter()
            .find(|f| f.consume_on_plunge && f.expires_combat_ms > self.clock.combat_ms)
            .map(|f| f.key)
    }

    pub fn plunge_policy_key(&self) -> Option<&'static str> {
        self.active_fields
            .iter()
            .find(|f| f.consume_on_plunge && f.expires_combat_ms > self.clock.combat_ms)
            .and_then(|f| f.plunge_policy_key)
    }

    pub fn consume_target_attachment(
        &mut self,
        key: &str,
        consumer_slot: u8,
    ) -> Option<crate::combat::operators::CombatFact> {
        let pos = self.target.attachments.iter().position(|a| a.key == key)?;
        let att = self.target.attachments.remove(pos);
        Some(crate::combat::operators::CombatFact::AttachmentConsumed {
            key: att.key,
            owner_slot: att.owner_slot,
            consumer_slot,
        })
    }

    #[inline]
    pub fn has_conduct_omni(&self) -> bool {
        let now = self.clock.combat_ms;
        self.buffs
            .iter()
            .any(|b| b.expires_combat_ms > now && b.stat == BuffStat::ConductOmni)
    }

    /// A shared aura retains each owner's lifetime. Only the strongest live
    /// source applying to this recipient contributes, with ties by squad slot.
    pub fn effective_buffs(&self, slot: u8) -> impl Iterator<Item = &BuffEntry> {
        self.buffs
            .iter()
            .filter(move |b| self.buff_applies(b, slot))
    }

    fn buff_applies(&self, b: &BuffEntry, slot: u8) -> bool {
        let now = self.clock.combat_ms;
        b.expires_combat_ms > now
            && b.target.applies_to_slot(b.owner_slot, slot)
            && (b.stack_mode != BuffStackMode::SharedAura
                || !self.buffs.iter().any(|other| {
                    other.owner_slot != b.owner_slot
                        && other.expires_combat_ms > now
                        && other.key == b.key
                        && other.elem_filter == b.elem_filter
                        && other.target.applies_to_slot(other.owner_slot, slot)
                        && (other.value > b.value
                            || (other.value == b.value && other.owner_slot < b.owner_slot))
                }))
    }

    pub fn stat_bonus(&self, slot: usize, stat: BuffStat) -> f64 {
        self.buffs
            .iter()
            .filter(|b| b.stat == stat && self.buff_applies(b, slot as u8))
            .map(|b| b.value)
            .sum()
    }

    pub fn runtime_all_attr_pct(&self, slot_idx: usize) -> f64 {
        let now = self.clock.combat_ms;
        let slot_u8 = slot_idx as u8;
        let mut add = 0.0;
        for b in &self.buffs {
            if b.expires_combat_ms > now
                && b.target.applies_to_slot(b.owner_slot, slot_u8)
                && b.stat == BuffStat::AllAttrPct
            {
                add += b.value;
            }
        }
        add
    }

    pub fn runtime_wisd_will(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> (i32, i32) {
        let r = &squad[slot_idx].panel.report;
        let attr_pct = self.runtime_all_attr_pct(slot_idx);
        if attr_pct == 0.0 {
            return (r.wisd_val, r.will_val);
        }
        let panel = &squad[slot_idx].panel;
        (
            panel.runtime_attr(AttrKey::Wisd, attr_pct),
            panel.runtime_attr(AttrKey::Will, attr_pct),
        )
    }

    // Fact listeners need these stats together. Visit the active buffs once
    // per view, keeping the same stacking rules as the individual queries.
    pub(super) fn view_stats(&self, slot: usize, squad: &[SquadSlotStatic]) -> ViewStats {
        let now = self.clock.combat_ms;
        let panel = &squad[slot].panel;
        let mut stats = ViewStats {
            crit_rate: panel.report.crit_rate,
            ..ViewStats::default()
        };
        for b in &self.buffs {
            if b.expires_combat_ms <= now {
                continue;
            }
            match b.stat {
                BuffStat::Vuln => stats.vuln_mask |= b.vuln_mask(),
                BuffStat::AllAttrPct if b.target.applies_to_slot(b.owner_slot, slot as u8) => {
                    stats.attr_pct += b.value
                }
                BuffStat::CritRate if b.target.applies_to_slot(b.owner_slot, slot as u8) => {
                    stats.crit_rate += b.value
                }
                BuffStat::DefensePct if self.buff_applies(b, slot as u8) => {
                    stats.defense_pct += b.value
                }
                BuffStat::ArtsIntensity if self.buff_applies(b, slot as u8) => {
                    stats.arts_intensity += b.value
                }
                _ => {}
            }
        }
        stats.crit_rate += suit_runtime_crit_rate_bonus(
            &panel.suit_passive,
            &self.active_slots()[slot].suit_rt,
            now,
        );
        stats.crit_rate = stats.crit_rate.clamp(0.0, 1.0);
        stats.arts_intensity = self.arts_intensity_with_bonus(slot, squad, stats.arts_intensity);
        stats
    }

    pub fn runtime_arts_intensity(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> f64 {
        self.arts_intensity_with_bonus(
            slot_idx,
            squad,
            self.stat_bonus(slot_idx, BuffStat::ArtsIntensity),
        )
    }

    fn arts_intensity_with_bonus(
        &self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
        bonus: f64,
    ) -> f64 {
        let now = self.clock.combat_ms;
        let mut em = squad[slot_idx].panel.arts_intensity_f64 + bonus;
        em += suit_runtime_arts_intensity_bonus(
            &squad[slot_idx].panel.suit_passive,
            &self.active_slots()[slot_idx].suit_rt,
            now,
        );
        em.max(0.0)
    }

    pub fn target_vuln_elem_mask(&self) -> u8 {
        self.buffs
            .iter()
            .filter(|b| b.stat == BuffStat::Vuln && b.expires_combat_ms > self.clock.combat_ms)
            .fold(0, |mask, b| mask | b.vuln_mask())
    }
}
