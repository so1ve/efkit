use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::equipment::hooks::{
    suit_runtime_arts_intensity_bonus, suit_runtime_crit_rate_bonus,
};
pub(crate) use crate::combat::operators::ActiveFieldInstance;
use crate::combat::operators::{
    BuffConsumeOn, BuffStackMode, BuffStat, BuffTarget, ComboPromptSummary, ElemFilter,
    TargetAttachment,
};

use super::state::WorldState;
use super::static_squad::SquadSlotStatic;

#[derive(Clone, Copy, Debug)]
pub struct ComboOpportunityInstance {
    pub trigger: ComboTriggerKind,
    pub expires_combat_ms: u64,
    pub consumed_stacks: u8,
    pub elem: Option<Elem>,
}

#[derive(Clone, Debug)]
pub struct DamagePoolInstance {
    pub owner_slot: u8,
    pub key: &'static str,
    pub rate: f64,
    pub accumulated: f64,
    pub opened_combat_ms: u64,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Debug)]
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
    pub expires_combat_ms: u64,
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
            .filter(|p| p.is_some_and(|c| c.expires_combat_ms > now))
            .count()
    }

    pub fn active_prompt_for_slot(&self, slot: u8) -> Option<ComboPromptSummary> {
        let now = self.clock.combat_ms;
        let p = self.combo_prompts.get(slot as usize).and_then(|x| *x)?;
        (p.expires_combat_ms > now).then_some(ComboPromptSummary {
            remain_combat_ms: p.expires_combat_ms - now,
        })
    }

    pub fn consume_one_prompt_for_slot(&mut self, slot: u8) {
        let now = self.clock.combat_ms;
        if let Some(entry) = self.combo_prompts.get_mut(slot as usize)
            && entry.is_some_and(|p| p.expires_combat_ms > now)
        {
            *entry = None;
        }
    }

    pub fn open_prompt_for_slot(
        &mut self,
        slot: u8,
        trigger: ComboTriggerKind,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    ) {
        let Some(entry) = self.combo_prompts.get_mut(slot as usize) else {
            return;
        };
        let now = self.clock.combat_ms;
        let exp = now + dur_combat_ms.max(500);
        // Refresh existing unexpired prompt from the same trigger reason on the same slot
        // (multiple simultaneous hits within one trigger only give 1 combo opportunity, NOT 2!)
        if let Some(existing) = entry
            && existing.expires_combat_ms > now
        {
            existing.trigger = trigger;
            existing.expires_combat_ms = existing.expires_combat_ms.max(exp);
            existing.consumed_stacks = existing.consumed_stacks.max(consumed_stacks);
            if elem.is_some() {
                existing.elem = elem;
            }
            return;
        }
        *entry = Some(ComboOpportunityInstance {
            trigger,
            expires_combat_ms: exp,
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
        let now = self.clock.combat_ms;
        self.active_fields
            .iter()
            .any(|f| f.consume_on_plunge && f.expires_combat_ms > now)
    }

    pub fn close_field(&mut self, key: &str) -> bool {
        let now = self.clock.combat_ms;
        let before = self.active_fields.len();
        self.active_fields
            .retain(|f| !(f.key == key && f.expires_combat_ms > now));
        self.active_fields.len() < before
    }

    pub fn consume_plunge_field(&mut self) -> Option<&'static str> {
        let now = self.clock.combat_ms;
        if let Some(pos) = self
            .active_fields
            .iter()
            .position(|f| f.consume_on_plunge && f.expires_combat_ms > now)
        {
            Some(self.active_fields.remove(pos).key)
        } else {
            None
        }
    }

    pub fn remove_target_attachment(&mut self, key: &str) -> Option<TargetAttachment> {
        if let Some(pos) = self.target.attachments.iter().position(|a| a.key == key) {
            let att = self.target.attachments.remove(pos);
            if let Some(bkey) = att.linked_buff_key {
                self.buffs.retain(|b| b.key != bkey);
            }
            Some(att)
        } else {
            None
        }
    }

    #[inline]
    pub fn has_conduct_omni(&self) -> bool {
        let now = self.clock.combat_ms;
        self.buffs
            .iter()
            .any(|b| b.expires_combat_ms > now && b.stat == BuffStat::ConductOmni)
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
        if attr_pct <= 0.0 {
            return (r.wisd_val, r.will_val);
        }
        let raw = &squad[slot_idx].panel.raw_attrs;
        let wisd = r.wisd_val + (raw[2] * attr_pct).floor() as i32;
        let will = r.will_val + (raw[3] * attr_pct).floor() as i32;
        (wisd, will)
    }

    pub fn runtime_crit_rate(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> f64 {
        let now = self.clock.combat_ms;
        let slot_u8 = slot_idx as u8;
        let mut cr = squad[slot_idx].panel.report.crit_rate;
        for b in &self.buffs {
            if b.expires_combat_ms > now
                && b.target.applies_to_slot(b.owner_slot, slot_u8)
                && b.stat == BuffStat::CritRate
            {
                cr += b.value;
            }
        }
        cr += suit_runtime_crit_rate_bonus(
            &squad[slot_idx].panel.suit_passive,
            &self.active_slots()[slot_idx].suit_rt,
            now,
        );
        cr.clamp(0.0, 1.0)
    }

    pub fn runtime_arts_intensity(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> f64 {
        let now = self.clock.combat_ms;
        let slot_u8 = slot_idx as u8;
        let mut em = squad[slot_idx].panel.arts_intensity_f64;
        for b in &self.buffs {
            if b.expires_combat_ms > now
                && b.target.applies_to_slot(b.owner_slot, slot_u8)
                && b.stat == BuffStat::ArtsIntensity
            {
                em += b.value;
            }
        }
        em += suit_runtime_arts_intensity_bonus(
            &squad[slot_idx].panel.suit_passive,
            &self.active_slots()[slot_idx].suit_rt,
            now,
        );
        em.max(0.0)
    }

    pub fn has_phys_vuln_active(&self) -> bool {
        let now = self.clock.combat_ms;
        if self.target.fracture_until_ms > now {
            return true;
        }
        self.buffs.iter().any(|b| {
            b.expires_combat_ms > now
                && b.target == BuffTarget::Enemy
                && b.stat == BuffStat::Vuln
                && b.elem_filter.matches(Elem::Physical)
                && b.value > 0.0
        })
    }
}
