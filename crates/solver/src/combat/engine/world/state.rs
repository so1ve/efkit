use crate::combat::api::{Elem, ScenarioMode, TargetInput};
use crate::combat::engine::clock::DualClock;
use crate::combat::equipment::{SuitLocalState, WeaponLocalState};
use crate::combat::operators::{
    ArtsAnomalyKind, EnergySourceTag, HitSkillKind, LocalStateEnum, StartView, TargetAttachment,
    TargetAuraView, WorldView,
};

use super::buffs::{
    ActiveFieldInstance, BuffEntry, ComboOpportunityInstance, DamagePoolInstance,
    OneShotSpRefundCoupon,
};
use super::static_squad::SquadSlotStatic;
use super::{COLD_START_SP_MILLI, MAX_SP_MILLI, NATURAL_SP_PER_COMBAT_MS};

#[derive(Clone, Copy, Debug, Default)]
pub struct SpendIntervalAcc {
    pub start_milli: i64,
    pub base_battle_milli: i64,
    pub base_combo_milli: i64,
    pub base_sp_convert_milli: i64,
    pub flat_milli: i64,
}

impl SpendIntervalAcc {
    #[inline]
    pub fn total_base_milli(&self) -> i64 {
        self.base_battle_milli + self.base_combo_milli + self.base_sp_convert_milli
    }
}

#[derive(Clone, Debug)]
pub struct CompletedSpendInterval {
    pub cast_number: u8,
    pub acc: SpendIntervalAcc,
    pub ult_cost_milli: i64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotAccumStats {
    pub direct_damage: f64,
    pub reaction_damage: f64,
    pub true_damage: f64,
    pub attack_chains: u32,
    pub battle_casts: u32,
    pub combo_casts: u32,
    pub ult_casts: u32,
    pub anomaly_procs: u32,
}

#[derive(Clone, Debug)]
pub struct SlotWorldState {
    pub local_state: LocalStateEnum,
    pub energy_milli: i64,
    pub ult_cost_milli: i64,
    pub energy_lock_until_ms: u64,
    pub combo_cd_work_remain_x100: u64,
    pub combo_cd_rate_x100: u32,
    pub combo_cd_rate_until_ms: u64,
    pub ult_cd_until_ms: u64,
    pub actor_busy_until_ms: u64,
    pub spend_acc: SpendIntervalAcc,
    pub completed_intervals: Vec<CompletedSpendInterval>,
    pub blocked_ult_intervals: Vec<CompletedSpendInterval>,
    pub active_cast_kind: Option<HitSkillKind>,
    pub weapon_rt: WeaponLocalState,
    pub suit_rt: SuitLocalState,
    pub stats: SlotAccumStats,
}

impl SlotWorldState {
    fn empty() -> Self {
        Self {
            local_state: LocalStateEnum::Endministrator(Default::default()),
            energy_milli: 0,
            ult_cost_milli: 0,
            energy_lock_until_ms: 0,
            combo_cd_work_remain_x100: 0,
            combo_cd_rate_x100: 100,
            combo_cd_rate_until_ms: 0,
            ult_cd_until_ms: 0,
            actor_busy_until_ms: 0,
            spend_acc: SpendIntervalAcc::default(),
            completed_intervals: Vec::new(),
            blocked_ult_intervals: Vec::new(),
            active_cast_kind: None,
            weapon_rt: WeaponLocalState::None,
            suit_rt: SuitLocalState::None,
            stats: SlotAccumStats::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflictOutcome {
    AppliedFirst,
    Stacked {
        new_stacks: u8,
    },
    CrossElement {
        prev_elem: Elem,
        consumed_stacks: u8,
        anomaly_kind: ArtsAnomalyKind,
        dur_ms: u64,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TargetAuraState {
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub burning_until_ms: u64,
    pub conduct_until_ms: u64,
    pub frozen_until_ms: u64,
    pub corrupt_until_ms: u64,
}

impl TargetAuraState {
    #[inline]
    pub const fn active_inflict_elem(&self) -> Option<Elem> {
        if self.inflict_stacks > 0 {
            self.inflict_elem
        } else {
            None
        }
    }

    #[inline]
    pub const fn is_burning(&self, now: u64) -> bool {
        self.burning_until_ms > now
    }

    #[inline]
    pub const fn is_conduct(&self, now: u64) -> bool {
        self.conduct_until_ms > now
    }

    #[inline]
    pub const fn is_frozen(&self, now: u64) -> bool {
        self.frozen_until_ms > now
    }

    #[inline]
    pub const fn is_corrupt(&self, now: u64) -> bool {
        self.corrupt_until_ms > now
    }

    #[inline]
    pub const fn active_anomaly_count(&self, now: u64) -> u8 {
        (self.is_conduct(now) as u8)
            + (self.is_corrupt(now) as u8)
            + (self.is_burning(now) as u8)
            + (self.is_frozen(now) as u8)
    }

    #[inline]
    pub fn clear_inflict(&mut self) {
        self.inflict_elem = None;
        self.inflict_stacks = 0;
    }

    #[inline]
    pub fn apply_anomaly_timer(&mut self, kind: ArtsAnomalyKind, now: u64, dur_ms: u64) {
        match kind {
            ArtsAnomalyKind::Burning => {
                self.burning_until_ms = self.burning_until_ms.max(now + dur_ms);
            }
            ArtsAnomalyKind::Conduct => {
                self.conduct_until_ms = self.conduct_until_ms.max(now + dur_ms);
            }
            ArtsAnomalyKind::Frozen => {
                self.frozen_until_ms = self.frozen_until_ms.max(now + dur_ms.max(6_000));
            }
            ArtsAnomalyKind::Corrupt => {
                self.corrupt_until_ms = self.corrupt_until_ms.max(now + dur_ms);
            }
            ArtsAnomalyKind::NaturalBurst => {}
        }
    }

    #[inline]
    pub fn apply_inflict(&mut self, elem: Elem) -> InflictOutcome {
        if self.inflict_stacks == 0 || self.inflict_elem.is_none() {
            self.inflict_elem = Some(elem);
            self.inflict_stacks = 1;
            return InflictOutcome::AppliedFirst;
        }
        if self.inflict_elem == Some(elem) {
            let new_stacks = (self.inflict_stacks + 1).min(4);
            self.inflict_stacks = new_stacks;
            return InflictOutcome::Stacked { new_stacks };
        }
        let prev_elem = self.inflict_elem.unwrap_or(elem);
        let consumed_stacks = self.inflict_stacks;
        self.clear_inflict();
        let (anomaly_kind, dur_ms) = match elem {
            Elem::Fire => (ArtsAnomalyKind::Burning, 10_000),
            Elem::Pulse => (ArtsAnomalyKind::Conduct, 10_000),
            Elem::Cryst => (ArtsAnomalyKind::Frozen, 6_000),
            _ => (ArtsAnomalyKind::Corrupt, 12_000),
        };
        InflictOutcome::CrossElement {
            prev_elem,
            consumed_stacks,
            anomaly_kind,
            dur_ms,
        }
    }

    #[inline]
    pub fn consume_inflict(&mut self, filter: Option<Elem>, max_stacks: u8) -> Option<(Elem, u8)> {
        if self.inflict_stacks == 0 {
            return None;
        }
        let cur_elem = self.inflict_elem?;
        if !filter.is_none_or(|f| f == cur_elem) {
            return None;
        }
        let consumed = if max_stacks == 0 || max_stacks >= self.inflict_stacks {
            let c = self.inflict_stacks;
            self.clear_inflict();
            c
        } else {
            self.inflict_stacks -= max_stacks;
            max_stacks
        };
        Some((cur_elem, consumed))
    }

    #[inline]
    pub const fn to_view(self, now: u64) -> TargetAuraView {
        TargetAuraView {
            inflict_elem: self.active_inflict_elem(),
            inflict_stacks: self.inflict_stacks,
            burning: self.is_burning(now),
            corrupt: self.is_corrupt(now),
        }
    }
}

#[derive(Clone, Debug)]
pub struct TargetWorldState {
    pub target_count: u8,
    pub def: f64,
    pub base_res: [f64; 5],
    pub poise_current: f64,
    pub poise_max: f64,
    pub stagger_until_ms: u64,
    pub primary: TargetAuraState,
    pub secondary: Option<TargetAuraState>,
    pub last_arts_elem: Option<Elem>,
    pub break_stacks: u8,
    pub burning_vuln: f64,
    pub conduct_level: u8,
    pub conduct_vuln: f64,
    pub corrupt_level: u8,
    pub corrupt_shred: f64,
    pub fracture_until_ms: u64,
    pub fracture_vuln: f64,
    pub immobilized_until_ms: u64,
    pub slowed_until_ms: u64,
    pub attachments: Vec<TargetAttachment>,
    pub damage_pools: Vec<DamagePoolInstance>,
}

#[derive(Clone, Debug)]
pub struct WorldState {
    pub clock: DualClock,
    pub sp_milli: i64,
    pub sp_consumed_total_milli: i64,
    pub sp_recovered_total_milli: i64,
    pub sp_overflow_total_milli: i64,
    pub base_controller_slot: u8,
    pub forced_controller: Option<(u8, u64)>,
    pub slot_formation: [u8; 4],
    pub slot0_elem: Elem,
    slots: [SlotWorldState; 4],
    slot_count: u8,
    pub combo_prompts: [Option<ComboOpportunityInstance>; 4],
    pub buffs: Vec<BuffEntry>,
    pub active_fields: Vec<ActiveFieldInstance>,
    pub sp_coupons: Vec<OneShotSpRefundCoupon>,
    pub target: TargetWorldState,
    pub total_damage: f64,
    pub burst_damage: f64,
    pub in_burst_section: bool,
    pub virtual_max_charge_eff: Option<[f64; 4]>,
}

impl WorldState {
    pub fn new(
        squad: &[SquadSlotStatic],
        target_in: &TargetInput,
        scenario: ScenarioMode,
        base_controller_slot: u8,
    ) -> Self {
        let hot_start = scenario == ScenarioMode::HotBurst;
        let sp_milli = if hot_start {
            MAX_SP_MILLI
        } else {
            COLD_START_SP_MILLI
        };
        let slot0_elem = squad
            .iter()
            .find(|s| s.slot == 0)
            .map(|s| s.panel.report.element)
            .unwrap_or(Elem::Physical);

        let slot_count = squad.len().min(4) as u8;
        let mut slot_formation = [0u8, 1, 2, 3];
        for (i, s) in squad.iter().take(4).enumerate() {
            slot_formation[i] = s.slot;
        }
        let slots: [SlotWorldState; 4] = std::array::from_fn(|i| {
            let Some(s) = squad.get(i) else {
                return SlotWorldState::empty();
            };
            let start_energy = if hot_start { s.panel.ult_cost_milli } else { 0 };
            let local_state = s.kit.initial_state(StartView { hot_start });
            SlotWorldState {
                local_state,
                energy_milli: start_energy,
                ult_cost_milli: s.panel.ult_cost_milli,
                energy_lock_until_ms: 0,
                combo_cd_work_remain_x100: 0,
                combo_cd_rate_x100: 100,
                combo_cd_rate_until_ms: 0,
                ult_cd_until_ms: 0,
                actor_busy_until_ms: 0,
                spend_acc: SpendIntervalAcc {
                    start_milli: start_energy,
                    ..SpendIntervalAcc::default()
                },
                completed_intervals: Vec::new(),
                blocked_ult_intervals: Vec::new(),
                active_cast_kind: None,
                weapon_rt: WeaponLocalState::for_passive(&s.panel.weapon_passive),
                suit_rt: SuitLocalState::for_passive(&s.panel.suit_passive),
                stats: SlotAccumStats::default(),
            }
        });

        let poise_max = if target_in.poise > 0.0 {
            target_in.poise
        } else {
            100.0
        };
        let target_count = target_in.target_count.clamp(1, 4);

        Self {
            clock: DualClock::default(),
            sp_milli,
            sp_consumed_total_milli: 0,
            sp_recovered_total_milli: 0,
            sp_overflow_total_milli: 0,
            base_controller_slot,
            forced_controller: None,
            slot_formation,
            slot0_elem,
            slots,
            slot_count,
            combo_prompts: [None; 4],
            buffs: Vec::new(),
            active_fields: Vec::new(),
            sp_coupons: Vec::new(),
            target: TargetWorldState {
                target_count,
                def: target_in.def.max(0.0),
                base_res: target_in.res.to_array(),
                poise_current: 0.0,
                poise_max,
                stagger_until_ms: 0,
                primary: TargetAuraState::default(),
                secondary: (target_count > 1).then(TargetAuraState::default),
                last_arts_elem: None,
                break_stacks: 0,
                burning_vuln: 0.0,
                conduct_level: 0,
                conduct_vuln: 0.0,
                corrupt_level: 0,
                corrupt_shred: 0.0,
                fracture_until_ms: 0,
                fracture_vuln: 0.0,
                immobilized_until_ms: 0,
                slowed_until_ms: 0,
                attachments: Vec::new(),
                damage_pools: Vec::new(),
            },
            total_damage: 0.0,
            burst_damage: 0.0,
            in_burst_section: hot_start,
            virtual_max_charge_eff: None,
        }
    }

    #[inline]
    pub(crate) fn active_slots(&self) -> &[SlotWorldState] {
        &self.slots[..self.slot_count as usize]
    }

    #[inline]
    pub(crate) fn active_slots_mut(&mut self) -> &mut [SlotWorldState] {
        &mut self.slots[..self.slot_count as usize]
    }

    #[inline]
    pub(crate) fn slot(&self, idx: usize) -> Option<&SlotWorldState> {
        self.active_slots().get(idx)
    }

    #[inline]
    pub(crate) fn slot_mut(&mut self, idx: usize) -> Option<&mut SlotWorldState> {
        self.active_slots_mut().get_mut(idx)
    }

    #[inline]
    pub fn formation_slot(&self, dense_slot: u8) -> u8 {
        self.slot_formation
            .get(dense_slot as usize)
            .copied()
            .unwrap_or(dense_slot)
    }

    #[inline]
    pub fn current_controller_slot(&self) -> u8 {
        if let Some((fc, until)) = self.forced_controller
            && self.clock.combat_ms < until
        {
            return fc;
        }
        self.base_controller_slot
    }

    pub fn advance_combat_time(&mut self, delta_ms: u64) {
        if delta_ms == 0 {
            return;
        }
        let prev_ms = self.clock.combat_ms;
        self.clock.advance_combat(delta_ms);
        let now_ms = self.clock.combat_ms;

        // Natural SP regeneration (8 milli-SP / ms)
        let nat_gain = (delta_ms as i64) * NATURAL_SP_PER_COMBAT_MS;
        let next_sp = self.sp_milli + nat_gain;
        if next_sp > MAX_SP_MILLI {
            self.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
            self.sp_milli = MAX_SP_MILLI;
        } else {
            self.sp_milli = next_sp;
        }
        self.sp_recovered_total_milli += nat_gain;

        // Combo cooldown work integration (supports dynamic rate_x100 windows like 洁尔佩塔 P5 / 弧光)
        for sw in self.active_slots_mut() {
            if sw.combo_cd_work_remain_x100 == 0 {
                continue;
            }
            if sw.combo_cd_rate_x100 != 100 && sw.combo_cd_rate_until_ms > prev_ms {
                let boosted_ms = sw.combo_cd_rate_until_ms.min(now_ms) - prev_ms;
                let normal_ms = delta_ms.saturating_sub(boosted_ms);
                let work = boosted_ms * (sw.combo_cd_rate_x100 as u64) + normal_ms * 100;
                sw.combo_cd_work_remain_x100 = sw.combo_cd_work_remain_x100.saturating_sub(work);
            } else {
                sw.combo_cd_work_remain_x100 =
                    sw.combo_cd_work_remain_x100.saturating_sub(delta_ms * 100);
            }
            if now_ms >= sw.combo_cd_rate_until_ms {
                sw.combo_cd_rate_x100 = 100;
            }
        }

        // Expire old combo prompts, fields & stagger recovery
        for prompt in &mut self.combo_prompts {
            if let Some(p) = prompt
                && p.expires_combat_ms <= now_ms
            {
                *prompt = None;
            }
        }
        self.active_fields.retain(|f| f.expires_combat_ms > now_ms);
        self.sp_coupons.retain(|c| c.expires_combat_ms > now_ms);
        if self.target.stagger_until_ms > 0 && now_ms >= self.target.stagger_until_ms {
            self.target.stagger_until_ms = 0;
            self.target.poise_current = 0.0;
        }
        if let Some((_, until)) = self.forced_controller
            && now_ms >= until
        {
            self.forced_controller = None;
        }
    }

    pub fn combo_cd_remain_ms(&self, slot_idx: usize) -> u64 {
        let Some(sw) = self.slot(slot_idx) else {
            return 0;
        };
        if sw.combo_cd_work_remain_x100 == 0 {
            return 0;
        }
        let rate = if self.clock.combat_ms < sw.combo_cd_rate_until_ms {
            sw.combo_cd_rate_x100.max(10) as u64
        } else {
            100
        };
        sw.combo_cd_work_remain_x100.div_ceil(rate)
    }

    pub fn grant_energy(
        &mut self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
        amount_milli: i64,
        flat: bool,
        source: EnergySourceTag,
    ) {
        if amount_milli <= 0 {
            return;
        }
        let now = self.clock.combat_ms;
        let Some(sw) = self.slot_mut(slot_idx) else {
            return;
        };
        if now < sw.energy_lock_until_ms {
            return;
        }
        let eff = if flat {
            1.0
        } else {
            squad[slot_idx].panel.report.ult_charge_eff
        };
        let actual_gain = ((amount_milli as f64) * eff).round() as i64;
        sw.energy_milli = (sw.energy_milli + actual_gain).min(sw.ult_cost_milli);

        if flat {
            sw.spend_acc.flat_milli += amount_milli;
        } else {
            match source {
                EnergySourceTag::Battle => sw.spend_acc.base_battle_milli += amount_milli,
                EnergySourceTag::Combo => sw.spend_acc.base_combo_milli += amount_milli,
                EnergySourceTag::SpConvert => sw.spend_acc.base_sp_convert_milli += amount_milli,
                EnergySourceTag::TalentFlat => sw.spend_acc.flat_milli += amount_milli,
            }
        }
    }

    pub fn spend_ult_energy(&mut self, slot_idx: usize) {
        let Some(sw) = self.slot_mut(slot_idx) else {
            return;
        };
        let cast_num = (sw.completed_intervals.len() as u8).saturating_add(1);
        sw.completed_intervals.push(CompletedSpendInterval {
            cast_number: cast_num,
            acc: sw.spend_acc,
            ult_cost_milli: sw.ult_cost_milli,
        });
        sw.energy_milli = 0;
        sw.spend_acc = SpendIntervalAcc {
            start_milli: 0,
            ..SpendIntervalAcc::default()
        };
    }

    #[inline]
    pub fn effective_energy_milli(&self, slot_idx: usize) -> i64 {
        let Some(sw) = self.slot(slot_idx) else {
            return 0;
        };
        let Some(max_effs) = self.virtual_max_charge_eff else {
            return sw.energy_milli;
        };
        let cap_eff = max_effs.get(slot_idx).copied().unwrap_or(1.0).max(1.0);
        let virt = sw.spend_acc.start_milli
            + sw.spend_acc.flat_milli
            + ((sw.spend_acc.total_base_milli() as f64) * cap_eff).round() as i64;
        virt.clamp(sw.energy_milli, sw.ult_cost_milli)
    }

    #[inline]
    pub fn slot_peak_required_eff(&self, slot_idx: usize) -> f64 {
        let Some(sw) = self.slot(slot_idx) else {
            return 1.0;
        };
        let mut peak = 1.0_f64;
        for iv in sw
            .completed_intervals
            .iter()
            .chain(sw.blocked_ult_intervals.iter())
        {
            let needed = (iv.ult_cost_milli - iv.acc.start_milli - iv.acc.flat_milli).max(0);
            let base = iv.acc.total_base_milli();
            let req = if needed == 0 {
                1.0
            } else if base > 0 {
                ((needed as f64) / (base as f64)).max(1.0)
            } else {
                9.99
            };
            if req > peak {
                peak = req;
            }
        }
        peak
    }

    pub fn record_blocked_ult_attempt(&mut self, slot_idx: usize) {
        let Some(sw) = self.slot_mut(slot_idx) else {
            return;
        };
        let cast_num = ((sw.completed_intervals.len() + sw.blocked_ult_intervals.len()) as u8)
            .saturating_add(1);
        sw.blocked_ult_intervals.push(CompletedSpendInterval {
            cast_number: cast_num,
            acc: sw.spend_acc,
            ult_cost_milli: sw.ult_cost_milli,
        });
    }

    pub fn make_world_view<'a>(
        &'a self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
    ) -> WorldView<'a> {
        let now = self.clock.combat_ms;
        let sw = &self.active_slots()[slot_idx];
        let (wisd, will) = self.runtime_wisd_will(slot_idx, squad);
        let slot_id = squad[slot_idx].slot;
        let my_pool = self
            .target
            .damage_pools
            .iter()
            .find(|p| p.owner_slot == slot_id && p.expires_combat_ms > now);
        WorldView {
            my_slot: slot_idx as u8,
            controller_slot: self.current_controller_slot(),
            slot0_elem: self.slot0_elem,
            combat_ms: now,
            sp_milli: self.sp_milli,
            my_energy_milli: self.effective_energy_milli(slot_idx),
            my_ult_cost_milli: sw.ult_cost_milli,
            my_combo_cd_remain_ms: self.combo_cd_remain_ms(slot_idx),
            my_ult_cd_remain_ms: sw.ult_cd_until_ms.saturating_sub(now),
            my_actor_busy_remain_ms: sw.actor_busy_until_ms.saturating_sub(now),
            runtime_wisd: wisd,
            runtime_will: will,
            runtime_crit_rate: self.runtime_crit_rate(slot_idx, squad),
            runtime_arts_intensity: self.runtime_arts_intensity(slot_idx, squad),
            target_count: self.target.target_count,
            target_inflict_elem: self.target.primary.active_inflict_elem(),
            target_inflict_stacks: self.target.primary.inflict_stacks,
            target_last_arts_elem: self.target.last_arts_elem,
            target_break_stacks: self.target.break_stacks,
            target_staggered: self.target.stagger_until_ms > now,
            target_burning: self.target.primary.is_burning(now),
            target_conduct_level: if self.target.primary.is_conduct(now) {
                self.target.conduct_level
            } else {
                0
            },
            target_frozen: self.target.primary.is_frozen(now),
            target_corrupt: self.target.primary.is_corrupt(now),
            secondary_aura: self.target.secondary.map(|a| a.to_view(now)),
            target_fracture: self.target.fracture_until_ms > now,
            target_immobilized: self.target.immobilized_until_ms > now,
            target_slowed: self.target.slowed_until_ms > now,
            target_has_phys_vuln: self.has_phys_vuln_active(),
            target_attachments: &self.target.attachments,
            active_fields: &self.active_fields,
            target_has_damage_pool_owned_by_me: my_pool.is_some(),
            target_damage_pool_remain_ms: my_pool
                .map(|p| p.expires_combat_ms.saturating_sub(now))
                .unwrap_or(0),
            active_combo_prompt: self.active_prompt_for_slot(slot_idx as u8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_aura_state_transitions() {
        let mut aura = TargetAuraState::default();
        assert_eq!(aura.apply_inflict(Elem::Fire), InflictOutcome::AppliedFirst);
        assert_eq!(aura.active_inflict_elem(), Some(Elem::Fire));
        assert_eq!(aura.inflict_stacks, 1);

        assert_eq!(
            aura.apply_inflict(Elem::Fire),
            InflictOutcome::Stacked { new_stacks: 2 }
        );
        assert_eq!(
            aura.apply_inflict(Elem::Cryst),
            InflictOutcome::CrossElement {
                prev_elem: Elem::Fire,
                consumed_stacks: 2,
                anomaly_kind: ArtsAnomalyKind::Frozen,
                dur_ms: 6_000,
            }
        );
        assert_eq!(aura.inflict_stacks, 0);
        assert_eq!(aura.active_inflict_elem(), None);

        aura.apply_anomaly_timer(ArtsAnomalyKind::Frozen, 1_000, 3_000);
        assert!(aura.is_frozen(6_999));
        assert!(!aura.is_frozen(7_000));
        assert_eq!(aura.active_anomaly_count(2_000), 1);

        aura.apply_inflict(Elem::Pulse);
        aura.apply_inflict(Elem::Pulse);
        assert_eq!(aura.consume_inflict(Some(Elem::Fire), 0), None);
        assert_eq!(
            aura.consume_inflict(Some(Elem::Pulse), 1),
            Some((Elem::Pulse, 1))
        );
        assert_eq!(aura.inflict_stacks, 1);
        assert_eq!(aura.consume_inflict(None, 0), Some((Elem::Pulse, 1)));
        assert_eq!(aura.active_inflict_elem(), None);
    }

    #[test]
    fn world_and_slot_state_sizes_stay_compact() {
        assert_eq!(
            std::mem::size_of::<Option<TargetAuraState>>(),
            std::mem::size_of::<TargetAuraState>(),
            "Option<TargetAuraState> should niche-optimize with TargetAuraState"
        );
        assert_eq!(
            std::mem::size_of::<Option<ComboOpportunityInstance>>(),
            std::mem::size_of::<ComboOpportunityInstance>(),
            "Option<ComboOpportunityInstance> should niche-optimize"
        );
        assert!(
            std::mem::size_of::<SlotWorldState>() <= 384,
            "SlotWorldState unexpectedly bloated: {} bytes",
            std::mem::size_of::<SlotWorldState>()
        );
        assert!(
            std::mem::size_of::<WorldState>() <= 2112,
            "WorldState unexpectedly bloated: {} bytes",
            std::mem::size_of::<WorldState>()
        );
    }
}
