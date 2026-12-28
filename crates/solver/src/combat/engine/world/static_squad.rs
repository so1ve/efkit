use crate::combat::api::{Elem, ResolvedRole, RoleBadgeKey, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::CompiledSlotPanel;
use crate::combat::build::roles::resolve_slot_role_badge;
use crate::combat::catalog::CATALOG;
use crate::combat::operators::{
    ActionButton, BuffStat, BuffTarget, CombatFact, CompileView, CompiledKitEnum, DefaultRoleClass,
    EffectEmitter, EffectList, FormId, LocalCueEnum, MoveList, PhysAnomalyKind, StartView,
    TeamStaticView, WorldEffect, WorldView, compile_discovered_kit, query_operator_stances,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UltimateChargeProfile {
    pub convertible_sp_gain_milli: u32,
    pub ally_combo_cd_reset_ms: u32,
    pub seeds_reaction_or_infliction: bool,
    pub self_energy_lock_ms: u32,
    pub has_derived_ult_form: bool,
    pub short_burst_window_ms: Option<u32>,
    pub spawned_pickups: u8,
    pub plunge_field: bool,
    pub plunge_policy_key: Option<&'static str>,
}

impl UltimateChargeProfile {
    #[inline]
    pub const fn requires_sustained_followup_closure(&self) -> bool {
        self.has_derived_ult_form && self.self_energy_lock_ms > 0
    }
    #[inline]
    pub const fn can_accelerate_mid_charge(&self) -> bool {
        self.self_energy_lock_ms == 0
            && self.short_burst_window_ms.is_none()
            && (self.convertible_sp_gain_milli >= 25_000
                || self.ally_combo_cd_reset_ms > 0
                || self.seeds_reaction_or_infliction)
    }

    #[inline]
    pub const fn dual_purpose_lead_in_window_ms(&self) -> Option<u32> {
        match self.short_burst_window_ms {
            Some(w) if self.ally_combo_cd_reset_ms > 0 || self.convertible_sp_gain_milli > 0 => {
                Some(w)
            }
            _ => None,
        }
    }

    pub(crate) fn probe(
        kit: &CompiledKitEnum,
        panel: &CompiledSlotPanel,
        slot0_elem: Elem,
        is_primary_carry: bool,
        is_controlled: bool,
    ) -> Self {
        let mut profile = Self::default();
        let ctrl_slot = if is_controlled { 0 } else { 1 };
        let make_view = |inflict: Option<(Elem, u8)>| WorldView {
            my_slot: 0,
            controller_slot: ctrl_slot,
            slot0_elem,
            combat_ms: 0,
            sp_milli: 200_000,
            my_energy_milli: panel.ult_cost_milli,
            my_ult_cost_milli: panel.ult_cost_milli,
            my_combo_cd_remain_ms: 0,
            my_ult_cd_remain_ms: 0,
            my_actor_busy_remain_ms: 0,
            runtime_str: panel.report.str_val,
            runtime_agi: panel.report.agi_val,
            defense: panel.report.def,
            max_hp: panel.report.hp,
            shielded: false,
            controller_hp_ratio: 1.0,
            target_charging: false,
            target_vuln_elem_mask: 0,
            target_airborne: false,
            runtime_wisd: panel.report.wisd_val,
            runtime_will: panel.report.will_val,
            runtime_crit_rate: panel.report.crit_rate,
            runtime_arts_intensity: panel.arts_intensity_f64,
            target_count: 1,
            conditions: Default::default(),
            link_stacks: 0,
            cast_link_stacks: 0,
            target_inflict_elem: inflict.map(|(e, _)| e),
            target_inflict_stacks: inflict.map_or(0, |(_, n)| n),
            conduct_remaining_ms: 0,
            target_break_stacks: 0,
            target_staggered: false,
            target_burning: false,
            target_conduct_level: 0,
            target_frozen: false,
            target_corrupt: false,
            secondary_auras: [crate::combat::operators::TargetAuraView::default(); 3],
            target_fracture: false,
            target_slowed: false,
            target_attachments: &[],
            active_fields: &[],
            target_damage_pool_remain_ms: 0,
            active_combo_prompt: None,
        };

        let view = make_view(None);
        let mut init_state = kit.initial_state(StartView { hot_start: false });
        let mut pre_moves = MoveList::default();
        kit.describe_moves(&init_state, view, &mut pre_moves);
        profile.has_derived_ult_form = pre_moves.iter().any(|m| m.is_derived_ult());
        let Some(ult_mv) = pre_moves
            .items
            .iter()
            .find(|e| e.mv.form == FormId::ULTIMATE)
        else {
            return profile;
        };

        let pre_unblocked_zero_sp: Vec<FormId> = pre_moves
            .iter()
            .filter(|m| {
                m.block.is_none()
                    && m.sp_cost_milli == 0
                    && (m.button == ActionButton::Battle || m.form == FormId::PICKUP)
            })
            .map(|m| m.form)
            .collect();

        fn drain_cues_and_effects(
            kit: &CompiledKitEnum,
            state: &mut crate::combat::operators::LocalStateEnum,
            view: WorldView<'_>,
            initial_cues: impl IntoIterator<Item = LocalCueEnum>,
            profile: &mut UltimateChargeProfile,
            allow_seed_flag: bool,
        ) {
            let mut cue_queue: smallvec::SmallVec<[LocalCueEnum; 16]> =
                initial_cues.into_iter().collect();
            let mut steps = 0usize;
            while let Some(cue) = cue_queue.pop() {
                if steps >= 24 {
                    break;
                }
                steps += 1;
                let mut fx = EffectList::new();
                kit.resolve_cue(state, cue, view, &mut EffectEmitter::new(&mut fx));
                harvest_effects(fx, view.combat_ms, profile, &mut cue_queue, allow_seed_flag);
            }
        }

        fn harvest_effects(
            effects: impl IntoIterator<Item = WorldEffect>,
            now_ms: u64,
            profile: &mut UltimateChargeProfile,
            cue_queue: &mut smallvec::SmallVec<[LocalCueEnum; 16]>,
            allow_seed_flag: bool,
        ) {
            for fx in effects {
                match fx {
                    WorldEffect::RecoverSkillSp { sp_milli } if sp_milli > 0 => {
                        profile.convertible_sp_gain_milli = profile
                            .convertible_sp_gain_milli
                            .saturating_add(sp_milli.min(i64::from(u32::MAX)) as u32);
                    }
                    WorldEffect::ReduceSlotComboCd { amount_ms, .. }
                    | WorldEffect::ReduceSelfComboCd { amount_ms } => {
                        profile.ally_combo_cd_reset_ms = profile
                            .ally_combo_cd_reset_ms
                            .saturating_add(amount_ms.min(u64::from(u32::MAX)) as u32);
                    }
                    WorldEffect::ScaleSelfComboCdRemaining { keep_ratio } if keep_ratio < 1.0 => {
                        let est = ((1.0 - keep_ratio.clamp(0.0, 1.0)) * 10_000.0).round() as u32;
                        profile.ally_combo_cd_reset_ms =
                            profile.ally_combo_cd_reset_ms.saturating_add(est);
                    }
                    WorldEffect::ApplyArtsInfliction { .. }
                    | WorldEffect::TriggerForcedArtsAnomaly { .. }
                    | WorldEffect::ApplyPhysAnomaly { .. }
                    | WorldEffect::AddBreakStacksDirectly { .. }
                        if allow_seed_flag =>
                    {
                        profile.seeds_reaction_or_infliction = true;
                    }
                    WorldEffect::PhysicalControl { forced: true, .. } if allow_seed_flag => {
                        profile.seeds_reaction_or_infliction = true;
                    }
                    WorldEffect::LockSelfEnergyGain { until_combat_ms } => {
                        let dur = until_combat_ms
                            .saturating_sub(now_ms)
                            .min(u64::from(u32::MAX)) as u32;
                        profile.self_energy_lock_ms = profile.self_energy_lock_ms.max(dur);
                    }
                    WorldEffect::ApplyBuff(req) => {
                        let is_short_burst_buff = req.dur_combat_ms > 0
                            && req.dur_combat_ms <= 15_000
                            && ((matches!(req.stat, BuffStat::Amp)
                                && matches!(
                                    req.target,
                                    BuffTarget::AllAllies | BuffTarget::OtherAllies
                                ))
                                || (matches!(
                                    req.stat,
                                    BuffStat::Vuln | BuffStat::IgnoreRes | BuffStat::BurstTaken
                                ) && req.target == BuffTarget::Enemy));
                        if is_short_burst_buff {
                            let d = req.dur_combat_ms as u32;
                            profile.short_burst_window_ms =
                                Some(profile.short_burst_window_ms.map_or(d, |prev| prev.max(d)));
                        }
                    }
                    WorldEffect::OpenField {
                        dur_combat_ms,
                        consume_on_plunge,
                        plunge_policy_key,
                        ..
                    } if dur_combat_ms > 0 && (consume_on_plunge || dur_combat_ms <= 15_000) => {
                        profile.plunge_field |= consume_on_plunge;
                        if consume_on_plunge {
                            profile.plunge_policy_key = plunge_policy_key;
                        }
                        let d = dur_combat_ms.min(u64::from(u32::MAX)) as u32;
                        profile.short_burst_window_ms =
                            Some(profile.short_burst_window_ms.map_or(d, |prev| prev.max(d)));
                    }
                    WorldEffect::ScheduleLocalCue { cue, .. }
                    | WorldEffect::ScheduleNamedCue { cue, .. } => {
                        // Push at front so FIFO order is preserved when popped from back.
                        cue_queue.insert(0, cue);
                    }
                    WorldEffect::FinishNamedCue { effects, .. }
                    | WorldEffect::WithPreservedCast { effects, .. } => {
                        harvest_effects(effects, now_ms, profile, cue_queue, allow_seed_flag);
                    }
                    _ => {}
                }
            }
        }

        // 1. Resolve the Ultimate's own cues in chronological order.
        let mut init_cues: smallvec::SmallVec<[LocalCueEnum; 8]> =
            ult_mv.cues.iter().map(|&(_, c)| c).collect();
        init_cues.reverse();
        drain_cues_and_effects(
            kit,
            &mut init_state,
            view,
            init_cues,
            &mut profile,
            !is_primary_carry,
        );

        // 2. Probe newly-unlocked 0-SP derived Battle / Pickup actions (e.g. Camille Hunt, Kay food).
        for _ in 0..4 {
            let mut post_moves = MoveList::default();
            kit.describe_moves(&init_state, view, &mut post_moves);
            let unlocked = post_moves.items.iter().find(|entry| {
                let m = &entry.mv;
                m.block.is_none()
                    && m.sp_cost_milli == 0
                    && (m.button == ActionButton::Battle || m.form == FormId::PICKUP)
                    && m.form.explicit().is_some()
                    && !pre_unblocked_zero_sp.contains(&m.form)
            });
            let Some(derived) = unlocked else {
                break;
            };
            if derived.mv.form == FormId::PICKUP {
                profile.spawned_pickups = profile.spawned_pickups.saturating_add(1);
            }
            let mut dcues: smallvec::SmallVec<[LocalCueEnum; 8]> =
                derived.cues.iter().map(|&(_, c)| c).collect();
            dcues.reverse();
            let prev_state = init_state.clone();
            drain_cues_and_effects(
                kit,
                &mut init_state,
                view,
                dcues,
                &mut profile,
                !is_primary_carry,
            );
            if init_state == prev_state {
                break;
            }
        }

        // 3. Probe charge-triggered reactive effects armed by the Ultimate (e.g. Pogranichnik 5x Oath).
        let phys_fact = CombatFact::PhysAnomalyApplied {
            source_slot: 0,
            kind: PhysAnomalyKind::Break,
            new_break_stacks: 1,
            consumed_break_stacks: 0,
            applied_cc: false,
        };
        for _ in 0..5 {
            let prev_state = init_state.clone();
            let mut fx = EffectList::new();
            kit.on_fact(
                &mut init_state,
                &phys_fact,
                view,
                &mut EffectEmitter::new(&mut fx),
            );
            if fx.is_empty() && init_state == prev_state {
                break;
            }
            let mut q = smallvec::SmallVec::new();
            harvest_effects(fx, view.combat_ms, &mut profile, &mut q, !is_primary_carry);
            if !q.is_empty() {
                drain_cues_and_effects(
                    kit,
                    &mut init_state,
                    view,
                    q,
                    &mut profile,
                    !is_primary_carry,
                );
            }
        }

        // 4. Secondary conditional infliction check when target already holds 2 stacks of caster element
        // (e.g. Fluorite Ult stacking or early bomb detonation).
        if !is_primary_carry
            && !profile.seeds_reaction_or_infliction
            && panel.report.element.is_spell()
        {
            let stacked_view = make_view(Some((panel.report.element, 2)));
            let mut alt_state = kit.initial_state(StartView { hot_start: false });
            let mut alt_profile = Self::default();
            let mut alt_cues: smallvec::SmallVec<[LocalCueEnum; 8]> =
                ult_mv.cues.iter().map(|&(_, c)| c).collect();
            alt_cues.reverse();
            drain_cues_and_effects(
                kit,
                &mut alt_state,
                stacked_view,
                alt_cues,
                &mut alt_profile,
                true,
            );
            if alt_profile.seeds_reaction_or_infliction {
                profile.seeds_reaction_or_infliction = true;
            }
        }

        profile
    }
}

#[derive(Clone)]
pub struct SquadSlotStatic {
    pub slot: u8,
    pub level: u8,
    pub operator_id: &'static str,
    pub role: ResolvedRole,
    pub role_badge: Option<RoleBadgeKey>,
    excluded_forms: u16,
    pub panel: CompiledSlotPanel,
    pub kit: CompiledKitEnum,
    pub plunge_mult: f64,
    pub finisher_mult: Option<f64>,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
    pub ult_charge_profile: UltimateChargeProfile,
    ult_charge_profiles_by_ctrl: [UltimateChargeProfile; 2],
    is_controlled: bool,
}

impl SquadSlotStatic {
    pub fn filter_forms(&self, moves: &mut MoveList) {
        if self.excluded_forms != 0 {
            moves
                .items
                .retain(|entry| self.excluded_forms & entry.mv.form.local_bit() == 0);
        }
    }

    #[inline]
    pub const fn ult_charge_profile_for(&self, is_controlled: bool) -> UltimateChargeProfile {
        self.ult_charge_profiles_by_ctrl[is_controlled as usize]
    }

    pub fn probe_world_view(&self, my_slot: u8, slot0_elem: Elem) -> WorldView<'static> {
        WorldView {
            my_slot,
            controller_slot: my_slot,
            slot0_elem,
            combat_ms: 0,
            sp_milli: 200_000,
            my_energy_milli: self.panel.ult_cost_milli,
            my_ult_cost_milli: self.panel.ult_cost_milli,
            my_combo_cd_remain_ms: 0,
            my_ult_cd_remain_ms: 0,
            my_actor_busy_remain_ms: 0,
            runtime_str: self.panel.report.str_val,
            runtime_agi: self.panel.report.agi_val,
            defense: self.panel.report.def,
            max_hp: self.panel.report.hp,
            shielded: false,
            controller_hp_ratio: 1.0,
            target_charging: false,
            target_vuln_elem_mask: 0,
            target_airborne: false,
            runtime_wisd: self.panel.report.wisd_val,
            runtime_will: self.panel.report.will_val,
            runtime_crit_rate: self.panel.report.crit_rate,
            runtime_arts_intensity: self.panel.arts_intensity_f64,
            target_count: 1,
            conditions: Default::default(),
            link_stacks: 0,
            cast_link_stacks: 0,
            target_inflict_elem: None,
            target_inflict_stacks: 0,
            conduct_remaining_ms: 0,
            target_break_stacks: 0,
            target_staggered: false,
            target_burning: false,
            target_conduct_level: 0,
            target_frozen: false,
            target_corrupt: false,
            secondary_auras: [crate::combat::operators::TargetAuraView::default(); 3],
            target_fracture: false,
            target_slowed: false,
            target_attachments: &[],
            active_fields: &[],
            target_damage_pool_remain_ms: 0,
            active_combo_prompt: None,
        }
    }
}

pub fn compile_squad_static(
    squad_inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<RoleBadgeKey>)],
) -> Vec<SquadSlotStatic> {
    let catalog = &*CATALOG;
    let slot0_elem = panels
        .first()
        .and_then(|p| p.as_ref())
        .map(|p| p.report.element)
        .unwrap_or(Elem::Physical);
    let mut out = Vec::with_capacity(4);
    for (idx, (input, opt_panel)) in squad_inputs.iter().zip(panels.iter()).take(4).enumerate() {
        let Some(panel) = opt_panel.as_ref() else {
            continue;
        };
        let Some(cat_op) = catalog.resolve_operator(input.operator_key()) else {
            continue;
        };
        let kit = compile_discovered_kit(
            panel.op_idx,
            CompileView {
                op: cat_op,
                elite: input.elite,
                potential: input.potential.min(5),
                skill_levels: input.skill_levels,
                wisd: panel.stance_attrs.0,
                will: panel.stance_attrs.1,
            },
        );
        let (_, _, _, _, plunge_mult, atk_is_phys) =
            cat_op.standard_attack_compile(input.skill_levels[0]);
        let plunge_elem = if atk_is_phys {
            Elem::Physical
        } else {
            cat_op.element
        };
        let accepts_sp_convert = kit.accepts_team_sp_convert();
        let default_role = match kit.default_role_class(TeamStaticView { slot0_elem }) {
            DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
            DefaultRoleClass::SubCore => ResolvedRole::SubCore,
            DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
        };
        let (role, role_badge) = roles.get(idx).cloned().unwrap_or((default_role, None));
        let is_primary = role == ResolvedRole::PrimaryCore;
        let is_controlled = out.is_empty();
        let ult_charge_profiles_by_ctrl = [
            UltimateChargeProfile::probe(&kit, panel, slot0_elem, is_primary, false),
            UltimateChargeProfile::probe(&kit, panel, slot0_elem, is_primary, true),
        ];
        let ult_charge_profile = ult_charge_profiles_by_ctrl[usize::from(is_controlled)];

        out.push(SquadSlotStatic {
            slot: idx as u8,
            level: input.level.clamp(1, 90),
            operator_id: cat_op.id.as_str(),
            role,
            role_badge,
            excluded_forms: 0,
            panel: panel.clone(),
            kit,
            plunge_mult,
            finisher_mult: cat_op.finisher_mult(input.skill_levels[0]),
            plunge_elem,
            accepts_sp_convert,
            ult_charge_profile,
            ult_charge_profiles_by_ctrl,
            is_controlled,
        });
    }
    out
}

pub fn set_squad_controller_slot(squad: &mut [SquadSlotStatic], ctrl_dense_slot: u8) {
    for (dense_idx, slot) in squad.iter_mut().enumerate() {
        let is_ctrl = dense_idx == usize::from(ctrl_dense_slot);
        slot.is_controlled = is_ctrl;
        slot.ult_charge_profile = slot.ult_charge_profiles_by_ctrl[usize::from(is_ctrl)];
    }
}

fn probe_profile_matrix(
    kit: &CompiledKitEnum,
    panel: &CompiledSlotPanel,
    slot0_elem: Elem,
) -> [[UltimateChargeProfile; 2]; 2] {
    [
        [
            UltimateChargeProfile::probe(kit, panel, slot0_elem, false, false),
            UltimateChargeProfile::probe(kit, panel, slot0_elem, false, true),
        ],
        [
            UltimateChargeProfile::probe(kit, panel, slot0_elem, true, false),
            UltimateChargeProfile::probe(kit, panel, slot0_elem, true, true),
        ],
    ]
}

#[derive(Clone)]
pub struct PreCompiledSlotTemplate {
    pub slot: u8,
    pub level: u8,
    pub operator_id: &'static str,
    pub kits_by_stance: Vec<(StanceId, CompiledKitEnum)>,
    pub profiles_by_stance: Vec<(StanceId, [[UltimateChargeProfile; 2]; 2])>,
    pub plunge_mult: f64,
    pub finisher_mult: Option<f64>,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
}

impl PreCompiledSlotTemplate {
    #[inline]
    pub fn kit_for_stance(&self, stance_id: StanceId) -> &CompiledKitEnum {
        self.kits_by_stance
            .iter()
            .find(|(sid, _)| *sid == stance_id)
            .map(|(_, k)| k)
            .unwrap_or(&self.kits_by_stance[0].1)
    }

    #[inline]
    pub fn profiles_for_stance_and_role(
        &self,
        stance_id: StanceId,
        is_primary_carry: bool,
    ) -> [UltimateChargeProfile; 2] {
        let mat = self
            .profiles_by_stance
            .iter()
            .find(|(sid, _)| *sid == stance_id)
            .map(|(_, p)| p)
            .unwrap_or(&self.profiles_by_stance[0].1);
        mat[usize::from(is_primary_carry)]
    }
}

#[derive(Clone)]
pub struct PreCompiledSquadTemplate {
    pub slot0_elem: Elem,
    pub slots: [Option<PreCompiledSlotTemplate>; 4],
    support_exclusions: [u16; 4],
}

impl PreCompiledSquadTemplate {
    pub fn build(
        squad_inputs: &[SlotLoadoutInput],
        base_panels: &[Option<CompiledSlotPanel>],
    ) -> Self {
        let catalog = &*CATALOG;
        let slot0_elem = base_panels
            .first()
            .and_then(|p| p.as_ref())
            .map(|p| p.report.element)
            .unwrap_or(Elem::Physical);

        let mut slots: [Option<PreCompiledSlotTemplate>; 4] = [None, None, None, None];
        for (idx, (input, opt_panel)) in squad_inputs
            .iter()
            .zip(base_panels.iter())
            .take(4)
            .enumerate()
        {
            let Some(panel) = opt_panel.as_ref() else {
                continue;
            };
            let Some(cat_op) = catalog.resolve_operator(input.operator_key()) else {
                continue;
            };
            let stances = query_operator_stances(panel.op_idx);
            let mut kits_by_stance = Vec::with_capacity(stances.len().max(1));
            let mut profiles_by_stance = Vec::with_capacity(stances.len().max(1));
            if stances.is_empty() {
                let kit = compile_discovered_kit(
                    panel.op_idx,
                    CompileView {
                        op: cat_op,
                        elite: input.elite,
                        potential: input.potential.min(5),
                        skill_levels: input.skill_levels,
                        wisd: 0,
                        will: 0,
                    },
                );
                let prof = probe_profile_matrix(&kit, panel, slot0_elem);
                kits_by_stance.push((StanceId::Default, kit));
                profiles_by_stance.push((StanceId::Default, prof));
            } else {
                for st in stances {
                    let (probe_wisd, probe_will) = st.condition.probe_wisd_will();
                    let kit = compile_discovered_kit(
                        panel.op_idx,
                        CompileView {
                            op: cat_op,
                            elite: input.elite,
                            potential: input.potential.min(5),
                            skill_levels: input.skill_levels,
                            wisd: probe_wisd,
                            will: probe_will,
                        },
                    );
                    let prof = probe_profile_matrix(&kit, panel, slot0_elem);
                    kits_by_stance.push((st.id, kit));
                    profiles_by_stance.push((st.id, prof));
                }
            }

            let (_, _, _, _, plunge_mult, atk_is_phys) =
                cat_op.standard_attack_compile(input.skill_levels[0]);
            let plunge_elem = if atk_is_phys {
                Elem::Physical
            } else {
                cat_op.element
            };
            let accepts_sp_convert = kits_by_stance[0].1.accepts_team_sp_convert();
            slots[idx] = Some(PreCompiledSlotTemplate {
                slot: idx as u8,
                level: input.level.clamp(1, 90),
                operator_id: cat_op.id.as_str(),
                kits_by_stance,
                profiles_by_stance,
                plunge_mult,
                finisher_mult: cat_op.finisher_mult(input.skill_levels[0]),
                plunge_elem,
                accepts_sp_convert,
            });
        }

        let support_exclusions = slots.each_ref().map(|slot| {
            slot.as_ref()
                .map_or(0, |s| s.kits_by_stance[0].1.self_reaction_forms())
        });
        Self {
            slot0_elem,
            slots,
            support_exclusions,
        }
    }

    /// Fixed programs can deliberately spend a shared reaction on a support.
    pub fn for_manual_program(&self) -> Self {
        Self {
            support_exclusions: [0; 4],
            ..self.clone()
        }
    }

    pub fn instantiate_with_roles(
        &self,
        panels: &[Option<CompiledSlotPanel>],
        explicit_roles: &[ResolvedRole; 4],
    ) -> Vec<SquadSlotStatic> {
        let mut out = Vec::with_capacity(4);
        for idx in 0..4 {
            let Some(tmpl) = self.slots[idx].as_ref() else {
                continue;
            };
            let Some(panel) = panels.get(idx).and_then(|p| p.as_ref()) else {
                continue;
            };
            let role = explicit_roles[idx];
            let badge = resolve_slot_role_badge(panel, role);
            let kit = tmpl.kit_for_stance(panel.report.stance_id).clone();
            let is_primary = role == ResolvedRole::PrimaryCore;
            let is_controlled = out.is_empty();
            let ult_charge_profiles_by_ctrl =
                tmpl.profiles_for_stance_and_role(panel.report.stance_id, is_primary);
            let ult_charge_profile = ult_charge_profiles_by_ctrl[usize::from(is_controlled)];
            out.push(SquadSlotStatic {
                slot: tmpl.slot,
                level: tmpl.level,
                operator_id: tmpl.operator_id,
                role,
                role_badge: badge,
                excluded_forms: if role == ResolvedRole::PureSupport {
                    self.support_exclusions[idx]
                } else {
                    0
                },
                panel: panel.clone(),
                kit,
                plunge_mult: tmpl.plunge_mult,
                finisher_mult: tmpl.finisher_mult,
                plunge_elem: tmpl.plunge_elem,
                accepts_sp_convert: tmpl.accepts_sp_convert,
                ult_charge_profile,
                ult_charge_profiles_by_ctrl,
                is_controlled,
            });
        }
        out
    }

    #[inline]
    pub fn update_slot_entry_panel(
        &self,
        entry: &mut SquadSlotStatic,
        slot_idx: usize,
        panel: CompiledSlotPanel,
    ) {
        if entry.panel.report.stance_id != panel.report.stance_id
            && let Some(tmpl) = self.slots.get(slot_idx).and_then(|s| s.as_ref())
        {
            entry.kit = tmpl.kit_for_stance(panel.report.stance_id).clone();
            entry.ult_charge_profiles_by_ctrl = tmpl.profiles_for_stance_and_role(
                panel.report.stance_id,
                entry.role == ResolvedRole::PrimaryCore,
            );
            entry.ult_charge_profile =
                entry.ult_charge_profiles_by_ctrl[usize::from(entry.is_controlled)];
        }
        entry.panel = panel;
    }
}
