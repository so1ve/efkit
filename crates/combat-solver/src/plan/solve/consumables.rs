use crate::api::{GearScope, InstructionActionKind, ResolvedRole, SlotLoadoutInput};
use crate::build::domain::consumables::{
    best_cdr_potion, best_single_tactical_item, best_team_tactical_item,
    enumerate_prebattle_potion_candidates, enumerate_tactical_item_candidates, is_stat_potion,
    max_charge_potion,
};
use crate::build::domain::{
    panel_satisfies_suit_constraint, rank_stat_potions, weapon_has_wisd_will_threshold,
};
use crate::build::panel::{
    collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels,
};
use crate::catalog::CATALOG;
use crate::engine::damage::SlotDamageSensitivity;
use crate::engine::observers::SensitivitySink;
use crate::engine::scheduler::{SimulationResult, execute_program, execute_program_observed};
use crate::engine::world::SquadSlotStatic;
use crate::operators::{TeamPanelAura, resolve_instruction_slot};
use crate::report::energy::{charge_target, program_charge_intervals};

use super::loadout_opt::{LoadoutScore, LoadoutState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConsumableBudget {
    Compact,
    CompactIfComplete,
    Full,
}

impl ConsumableBudget {
    fn is_compact(self, score: LoadoutScore) -> bool {
        match self {
            Self::Compact => true,
            Self::CompactIfComplete => matches!(score, LoadoutScore::Complete { .. }),
            Self::Full => false,
        }
    }
}

#[inline]
pub(super) fn is_threshold_tactical_item(id: Option<&str>) -> bool {
    id.and_then(|id| CATALOG.tactical_item_by_id(id))
        .is_some_and(|item| item.is_threshold_triggered())
}

#[inline]
pub(super) fn squad_has_threshold_tactical_item(inputs: &[SlotLoadoutInput]) -> bool {
    inputs
        .iter()
        .any(|s| is_threshold_tactical_item(s.tactical_item_id.as_deref()))
}

#[inline]
fn is_charge_potion(id: Option<&str>) -> bool {
    id.and_then(|id| CATALOG.prebattle_potion_by_id(id))
        .is_some_and(|p| p.ult_charge_eff > 0.0)
}

pub(super) fn consumable_tie_bonus(squad: &[SquadSlotStatic], inputs: &[SlotLoadoutInput]) -> f64 {
    squad
        .iter()
        .map(|member| {
            let slot = &inputs[member.slot as usize];
            -0.0005 * f64::from(slot.tactical_item_id.is_some())
                - 0.0001 * f64::from(slot.prebattle_potion_id.is_some())
        })
        .sum()
}

struct ConsumableTrial {
    inputs: Vec<SlotLoadoutInput>,
    squad: Vec<SquadSlotStatic>,
    sim: SimulationResult,
    score: LoadoutScore,
}

fn keep_better_consumable_trial(
    best: &mut Option<ConsumableTrial>,
    trial: Option<ConsumableTrial>,
) {
    if let Some(trial) = trial
        && best.as_ref().is_none_or(|best| trial.score > best.score)
    {
        *best = Some(trial);
    }
}

impl LoadoutState<'_> {
    fn evaluate_consumable_trial(
        &self,
        inputs: Vec<SlotLoadoutInput>,
        base_squad: &[SquadSlotStatic],
        auras: &[(usize, TeamPanelAura)],
        sims: &mut u32,
    ) -> Option<ConsumableTrial> {
        let mut squad = base_squad.to_vec();
        for member in &mut squad {
            let slot = member.slot as usize;
            let input = &inputs[slot];
            let base = &self.best_inputs[slot];
            let changed = input.tactical_item_id != base.tactical_item_id
                || input.prebattle_potion_id != base.prebattle_potion_id
                || input.equip_ids != base.equip_ids;
            let updated = if changed {
                Some(compute_single_slot_panel(input, auras)?)
            } else {
                None
            };
            let panel = updated.as_ref().unwrap_or(&member.panel);
            let equips_unchanged =
                input.equip_ids == base.equip_ids || self.req.gear_scope == GearScope::LockedOnly;
            if panel.report.stance_id != self.req.hyp.stances[slot]
                || !panel_satisfies_suit_constraint(input, panel, equips_unchanged)
            {
                return None;
            }
            if let Some(panel) = updated {
                self.req
                    .squad_template
                    .update_slot_entry_panel(member, slot, panel);
            }
        }
        *sims += 1;
        let sim = execute_program(
            &squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
        );
        let score =
            self.score_real_sim(&inputs, &squad, &self.active_prog, &sim, &self.sched_ults)?;
        Some(ConsumableTrial {
            inputs,
            squad,
            sim,
            score,
        })
    }

    fn accept_consumable_trial(
        &mut self,
        trial: Option<ConsumableTrial>,
    ) -> Option<Vec<SquadSlotStatic>> {
        let trial = trial.filter(|t| t.score > self.best_score)?;
        let mut sensitivity = [SlotDamageSensitivity::default(); 4];
        *self.sims_counter += 1;
        let sim = execute_program_observed(
            &trial.squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
            &mut SensitivitySink(&mut sensitivity),
        );
        self.refresh_from_sim(&trial.squad, &sim, &sensitivity);
        self.best_inputs = trial.inputs;
        self.best_score = trial.score;
        Some(trial.squad)
    }

    fn accept_consumable_trials(
        &mut self,
        trials: Vec<(u32, Option<ConsumableTrial>)>,
    ) -> Option<Vec<SquadSlotStatic>> {
        let mut best = None;
        for (sims, trial) in trials {
            *self.sims_counter += sims;
            keep_better_consumable_trial(&mut best, trial);
        }
        self.accept_consumable_trial(best)
    }

    fn adapt_consumable_equips(
        &self,
        inputs: &mut [SlotLoadoutInput],
        slot: usize,
        req_eff: f64,
        auras: &[(usize, TeamPanelAura)],
    ) -> bool {
        let Some(univ) = self.req.hyp.universes[slot]
            .as_deref()
            .filter(|u| !u.is_fully_locked)
        else {
            return false;
        };
        let query = self.shortlist_query(slot, &inputs[slot], req_eff, false, auras, 1);
        let Some(equips) = univ
            .best_tuple_by_sensitivity(&query)
            .filter(|eq| *eq != inputs[slot].equip_ids)
        else {
            return false;
        };
        inputs[slot].equip_ids = equips;
        true
    }

    fn adapt_lowest_charge_equips(
        &self,
        inputs: &mut [SlotLoadoutInput],
        slot: usize,
        auras: &[(usize, TeamPanelAura)],
    ) -> bool {
        let Some(univ) = self.req.hyp.universes[slot]
            .as_deref()
            .filter(|u| !u.is_fully_locked)
        else {
            return false;
        };
        let query = self.shortlist_query(slot, &inputs[slot], 1.0, false, auras, 1);
        let Some(equips) = univ
            .lowest_charge_tuple_by_sensitivity(&query)
            .filter(|eq| *eq != inputs[slot].equip_ids)
        else {
            return false;
        };
        inputs[slot].equip_ids = equips;
        true
    }

    pub(super) fn recover_blocked_with_consumables(
        &mut self,
        init_sq: &[SquadSlotStatic],
        init_sim: &SimulationResult,
        budget: ConsumableBudget,
        optimize_immediately: bool,
    ) -> bool {
        if !self.req.auto_consumables || !init_sim.any_blocked {
            return false;
        }
        self.seed_blocked_program(init_sq, init_sim);
        if optimize_immediately {
            self.optimize_consumables(budget);
            return true;
        }
        false
    }

    fn seed_blocked_program(&mut self, squad: &[SquadSlotStatic], sim: &SimulationResult) {
        let charges: smallvec::SmallVec<[_; 4]> = program_charge_intervals(
            squad,
            &sim.world,
            &self.active_prog,
            self.req.scenario,
            self.req.charge_cushion,
            self.scoring.require_primary_ult_closure(),
        )
        .collect();
        let needs_energy =
            charges
                .iter()
                .zip(self.sched_ults)
                .any(|((_, state, charge), scheduled)| {
                    scheduled > state.stats.ult_casts.min(255)
                        || charge.status == crate::api::ChargeStatusCode::Deficit
                });
        let tactical = needs_energy.then(best_single_tactical_item).flatten();
        let team_tactical = needs_energy.then(best_team_tactical_item).flatten();
        let max_charge = max_charge_potion();
        let cdr = best_cdr_potion();
        let mut inputs = self.best_inputs.clone();
        let mut team_inputs = self.best_inputs.clone();
        let mut low_charge_inputs = self.best_inputs.clone();
        let auras = collect_team_panel_auras(&inputs);
        let mut changed = false;
        let mut team_changed = false;
        let mut low_charge_changed = false;
        let mut shortfall_slots = smallvec::SmallVec::<[usize; 4]>::new();
        for (d_idx, (member, _, charge)) in charges.into_iter().enumerate() {
            let slot = member.slot as usize;
            let input = &mut inputs[slot];
            if !input.tactical_item_locked
                && input.tactical_item_id.is_none()
                && member.accepts_sp_convert
            {
                if let Some(id) = tactical {
                    input.tactical_item_id = Some(id.to_owned());
                    changed = true;
                    low_charge_inputs[slot].tactical_item_id = Some(id.to_owned());
                    low_charge_changed = true;
                }
                if let Some(tid) = team_tactical {
                    team_inputs[slot].tactical_item_id = Some(tid.to_owned());
                    team_changed = true;
                }
            }
            if is_threshold_tactical_item(low_charge_inputs[slot].tactical_item_id.as_deref()) {
                if !low_charge_inputs[slot].prebattle_potion_locked
                    && is_charge_potion(low_charge_inputs[slot].prebattle_potion_id.as_deref())
                {
                    low_charge_inputs[slot].prebattle_potion_id = None;
                    low_charge_changed = true;
                }
                if self.req.gear_scope != GearScope::LockedOnly {
                    low_charge_changed |=
                        self.adapt_lowest_charge_equips(&mut low_charge_inputs, slot, &auras);
                }
            }
            if input.prebattle_potion_locked {
                continue;
            }
            let blocked_combo =
                self.active_prog
                    .iter()
                    .zip(&sim.executed_mask)
                    .any(|(inst, &ok)| {
                        !ok && inst.action == InstructionActionKind::Combo
                            && resolve_instruction_slot(
                                squad,
                                inst.slot,
                                &inst.operator_id,
                                |s| s.slot,
                                |s| s.operator_id,
                            ) == Some(d_idx)
                    });
            if charge.status.is_shortfall() {
                shortfall_slots.push(slot);
            }
            let potion = if blocked_combo && cdr.is_some() {
                cdr
            } else if charge.status.is_shortfall() {
                max_charge.map(|p| p.id.as_str())
            } else {
                None
            };
            if let Some(id) = potion
                && input.prebattle_potion_id.as_deref() != Some(id)
            {
                input.prebattle_potion_id = Some(id.to_owned());
                self.adapt_consumable_equips(&mut inputs, slot, self.req_charge_effs[slot], &auras);
                changed = true;
                team_inputs[slot].prebattle_potion_id = Some(id.to_owned());
                self.adapt_consumable_equips(
                    &mut team_inputs,
                    slot,
                    self.req_charge_effs[slot],
                    &auras,
                );
                team_changed = true;
                if blocked_combo && cdr == Some(id) {
                    low_charge_inputs[slot].prebattle_potion_id = Some(id.to_owned());
                    low_charge_changed = true;
                }
            }
        }
        let mut sims = 0;
        let mut best = None;
        if changed {
            keep_better_consumable_trial(
                &mut best,
                self.evaluate_consumable_trial(inputs, squad, &auras, &mut sims),
            );
        }
        if team_changed {
            keep_better_consumable_trial(
                &mut best,
                self.evaluate_consumable_trial(team_inputs, squad, &auras, &mut sims),
            );
        }
        if low_charge_changed {
            keep_better_consumable_trial(
                &mut best,
                self.evaluate_consumable_trial(low_charge_inputs.clone(), squad, &auras, &mut sims),
            );
        }
        // Threshold tactical items (<50% energy) are non-monotonic in charge efficiency:
        // 0% charge can leave a slot short while max charge can cross 50% early and lose
        // a trigger. Try intermediate charge-potion tiers alongside lowest-charge gear.
        if !shortfall_slots.is_empty() && squad_has_threshold_tactical_item(&low_charge_inputs) {
            let max_eff = max_charge.map_or(f64::INFINITY, |p| p.ult_charge_eff);
            let mut mid_potions: smallvec::SmallVec<[&str; 4]> = CATALOG
                .raw
                .prebattle_potions
                .iter()
                .filter(|p| p.ult_charge_eff > 0.0 && p.ult_charge_eff + 1e-6 < max_eff)
                .map(|p| p.id.as_str())
                .collect();
            mid_potions.sort_unstable();
            mid_potions.dedup();
            for pid in mid_potions {
                let mut mid_inputs = low_charge_inputs.clone();
                let mut any_set = false;
                for &slot in &shortfall_slots {
                    if !mid_inputs[slot].prebattle_potion_locked
                        && mid_inputs[slot].prebattle_potion_id.as_deref() != Some(pid)
                    {
                        mid_inputs[slot].prebattle_potion_id = Some(pid.to_owned());
                        any_set = true;
                    }
                }
                if any_set {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(mid_inputs, squad, &auras, &mut sims),
                    );
                }
            }
        }
        *self.sims_counter += sims;
        self.accept_consumable_trial(best);
    }

    pub(super) fn optimize_consumables(&mut self, budget: ConsumableBudget) -> bool {
        if !self.req.auto_consumables {
            return false;
        }
        let is_screen = budget.is_compact(self.best_score);
        let screen_single_tactical = best_single_tactical_item();
        let screen_team_tactical = best_team_tactical_item();
        let screen_max_charge = max_charge_potion().map(|p| p.id.as_str());
        let screen_best_cdr = best_cdr_potion();
        let mut changed = false;
        let auras = collect_team_panel_auras(&self.best_inputs);
        let mut squad = self.req.squad_template.instantiate_with_roles(
            &compute_squad_panels(&self.best_inputs),
            &self.req.hyp.roles,
        );
        let slot_order = self.slot_order.clone();
        let any_slot_needs_energy = self.req_charge_effs.iter().any(|&e| e > 1.0005)
            || !matches!(self.best_score, LoadoutScore::Complete { .. });
        let mut screen_team_tactical_trials = 0usize;
        for &slot in &slot_order {
            let Some(template) = &self.req.squad_template.slots[slot] else {
                continue;
            };
            if self.best_inputs[slot].tactical_item_locked || !template.accepts_sp_convert {
                continue;
            }
            let slot_casts_ult = self
                .active_prog
                .iter()
                .any(|p| p.slot as usize == slot && p.is_base_ult())
                || (self.scoring.require_primary_ult_closure()
                    && self.req.hyp.roles[slot] == ResolvedRole::PrimaryCore);
            let ids = if is_screen {
                let slot_needs_self_energy = slot_casts_ult
                    && (self.req_charge_effs[slot] > 1.0005
                        || !matches!(self.best_score, LoadoutScore::Complete { .. }));
                let mut reps = Vec::with_capacity(3);
                if self.best_inputs[slot].tactical_item_id.is_some() {
                    reps.push(None);
                }
                if slot_needs_self_energy && let Some(id) = screen_single_tactical {
                    reps.push(Some(id));
                }
                if (any_slot_needs_energy || screen_team_tactical_trials < 1)
                    && let Some(id) = screen_team_tactical
                    && !reps.contains(&Some(id))
                {
                    reps.push(Some(id));
                    screen_team_tactical_trials += 1;
                }
                reps
            } else {
                enumerate_tactical_item_candidates(template.accepts_sp_convert)
                    .into_iter()
                    .filter(|&id| {
                        slot_casts_ult
                            || id
                                .and_then(|tid| CATALOG.tactical_item_by_id(tid))
                                .is_none_or(|item| item.is_team)
                    })
                    .collect()
            };
            let trials = crate::par_map(&ids, |&id| {
                if id == self.best_inputs[slot].tactical_item_id.as_deref() {
                    return (0, None);
                }
                let mut sims = 0;
                let mut inputs = self.best_inputs.clone();
                inputs[slot].tactical_item_id = id.map(str::to_owned);
                let mut best =
                    self.evaluate_consumable_trial(inputs.clone(), &squad, &auras, &mut sims);
                let mut adapted = false;
                let mut target_inputs = inputs.clone();
                if self.req.gear_scope != GearScope::LockedOnly
                    && let Some(trial) = &best
                {
                    let charges = program_charge_intervals(
                        &trial.squad,
                        &trial.sim.world,
                        &self.active_prog,
                        self.req.scenario,
                        self.req.charge_cushion,
                        self.scoring.require_primary_ult_closure(),
                    );
                    for (member, _, charge) in charges {
                        let m_slot = member.slot as usize;
                        let target = charge_target(charge.required_eff, self.req.charge_cushion);
                        if target + 1e-4 < self.req_charge_effs[m_slot] {
                            adapted |= self.adapt_consumable_equips(
                                &mut target_inputs,
                                m_slot,
                                target,
                                &auras,
                            );
                        }
                    }
                }
                if adapted {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(target_inputs, &squad, &auras, &mut sims),
                    );
                }
                // Threshold tactical items (<50% energy) can fail to trigger when charge
                // gear or a charge potion pushes energy above 50% too early. Test dropping
                // charge alongside the tactical item across both screen and full passes.
                if is_threshold_tactical_item(id) {
                    let is_team = id
                        .and_then(|tid| CATALOG.tactical_item_by_id(tid))
                        .is_some_and(|item| item.is_team);
                    let mut low_inputs = inputs;
                    let mut low_changed = false;
                    if !low_inputs[slot].prebattle_potion_locked
                        && is_charge_potion(low_inputs[slot].prebattle_potion_id.as_deref())
                    {
                        low_inputs[slot].prebattle_potion_id = None;
                        low_changed = true;
                    }
                    if self.req.gear_scope != GearScope::LockedOnly {
                        for m_slot in 0..low_inputs.len().min(4) {
                            if m_slot == slot || is_team {
                                low_changed |= self.adapt_lowest_charge_equips(
                                    &mut low_inputs,
                                    m_slot,
                                    &auras,
                                );
                            }
                        }
                    }
                    if low_changed {
                        keep_better_consumable_trial(
                            &mut best,
                            self.evaluate_consumable_trial(low_inputs, &squad, &auras, &mut sims),
                        );
                    }
                }
                (sims, best)
            });
            if let Some(winner) = self.accept_consumable_trials(trials) {
                squad = winner;
                changed = true;
            }
        }
        for &slot in &slot_order {
            let Some(template) = &self.req.squad_template.slots[slot] else {
                continue;
            };
            if self.best_inputs[slot].prebattle_potion_locked {
                continue;
            }
            let elem = CATALOG.raw.operators[template.operator_id].element;
            let ids = enumerate_prebattle_potion_candidates(elem, self.req.hyp.roles[slot]);
            let input = &self.best_inputs[slot];
            let mut potion_query =
                self.shortlist_query(slot, input, self.req_charge_effs[slot], false, &auras, 1);
            potion_query.force_stance = Some(self.req.hyp.stances[slot]);
            let stat_potions = rank_stat_potions(&potion_query, &ids);
            let stat_cap = if is_screen { 1 } else { 2 };
            let threshold_active = squad_has_threshold_tactical_item(&self.best_inputs);
            let slot_needs_charge = self.req_charge_effs[slot] > 1.0005
                || !matches!(self.best_score, LoadoutScore::Complete { .. })
                || (threshold_active && is_charge_potion(input.prebattle_potion_id.as_deref()));
            let slot_casts_combo = self
                .active_prog
                .iter()
                .any(|p| p.slot as usize == slot && p.action == InstructionActionKind::Combo);
            let slot_has_threshold_stance = self.req.gear_scope != GearScope::LockedOnly
                && (self.force_stances[slot].is_some()
                    || weapon_has_wisd_will_threshold(&input.weapon_id));
            let top_all_attrs_id = is_screen
                .then(|| {
                    ids.iter()
                        .flatten()
                        .filter_map(|&id| CATALOG.prebattle_potion_by_id(id))
                        .filter(|p| p.all_attrs > 0.0)
                        .max_by(|a, b| a.all_attrs.total_cmp(&b.all_attrs))
                        .map(|p| p.id.as_str())
                })
                .flatten();
            let ids: Vec<_> = ids
                .into_iter()
                .filter(|&id| {
                    let Some(pid) = id else {
                        return !is_screen || input.prebattle_potion_id.is_some();
                    };
                    let Some(p) = CATALOG.prebattle_potion_by_id(pid) else {
                        return true;
                    };
                    if is_screen {
                        stat_potions.iter().take(stat_cap).any(|&sid| sid == p.id)
                            || (slot_needs_charge
                                && if threshold_active {
                                    // Preserve lower and higher charge-potion tiers across
                                    // low-energy tactical item thresholds.
                                    p.ult_charge_eff > 0.0
                                } else {
                                    screen_max_charge == Some(p.id.as_str())
                                })
                            || (slot_casts_combo && screen_best_cdr == Some(p.id.as_str()))
                            || (slot_has_threshold_stance
                                && top_all_attrs_id == Some(p.id.as_str()))
                            || (p.def_pct != 0.0 && self.req.target.conditions.enemy_attacks)
                    } else {
                        !is_stat_potion(p)
                            || stat_potions.iter().take(stat_cap).any(|&sid| sid == p.id)
                            || (p.def_pct != 0.0 && self.req.target.conditions.enemy_attacks)
                            || (p.all_attrs != 0.0 && self.req.gear_scope != GearScope::LockedOnly)
                    }
                })
                .collect();
            let trials = crate::par_map(&ids, |&id| {
                if id == self.best_inputs[slot].prebattle_potion_id.as_deref() {
                    return (0, None);
                }
                let mut sims = 0;
                let mut inputs = self.best_inputs.clone();
                inputs[slot].prebattle_potion_id = id.map(str::to_owned);
                let mut best =
                    self.evaluate_consumable_trial(inputs.clone(), &squad, &auras, &mut sims);
                let mut adapted_inputs = inputs.clone();
                let is_charge_or_attr = id
                    .and_then(|id| CATALOG.prebattle_potion_by_id(id))
                    .is_some_and(|p| p.ult_charge_eff > 0.0 || p.all_attrs > 0.0);
                let adapted = self.req.gear_scope != GearScope::LockedOnly
                    && is_charge_or_attr
                    && self.adapt_consumable_equips(
                        &mut adapted_inputs,
                        slot,
                        self.req_charge_effs[slot],
                        &auras,
                    );
                if adapted {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(adapted_inputs, &squad, &auras, &mut sims),
                    );
                }
                if self.req.gear_scope != GearScope::LockedOnly
                    && squad_has_threshold_tactical_item(&inputs)
                    && (!is_screen
                        || is_charge_or_attr
                        || !matches!(self.best_score, LoadoutScore::Complete { .. }))
                    && self.adapt_lowest_charge_equips(&mut inputs, slot, &auras)
                {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(inputs, &squad, &auras, &mut sims),
                    );
                }
                (sims, best)
            });
            if let Some(winner) = self.accept_consumable_trials(trials) {
                squad = winner;
                changed = true;
            }
        }
        changed
    }

    pub(super) fn trim_redundant_consumables(&mut self) {
        if !self.req.auto_consumables {
            return;
        }
        let auras = collect_team_panel_auras(&self.best_inputs);
        let mut squad = self.req.squad_template.instantiate_with_roles(
            &compute_squad_panels(&self.best_inputs),
            &self.req.hyp.roles,
        );
        let mut sims = 0;
        for slot in self.slot_order.clone() {
            let input = &self.best_inputs[slot];
            if !input.tactical_item_locked && input.tactical_item_id.is_some() {
                let mut trial = self.best_inputs.clone();
                trial[slot].tactical_item_id = None;
                let trial = self.evaluate_consumable_trial(trial, &squad, &auras, &mut sims);
                if let Some(winner) = self.accept_consumable_trial(trial) {
                    squad = winner;
                }
            }
            let input = &self.best_inputs[slot];
            if !input.prebattle_potion_locked && input.prebattle_potion_id.is_some() {
                let mut trial = self.best_inputs.clone();
                trial[slot].prebattle_potion_id = None;
                let trial = self.evaluate_consumable_trial(trial, &squad, &auras, &mut sims);
                if let Some(winner) = self.accept_consumable_trial(trial) {
                    squad = winner;
                }
            }
        }
        *self.sims_counter += sims;
    }
}
