use rustc_hash::FxHashSet;

use crate::api::{
    ChargeStatusCode, GearScope, ProgramInstruction, ResolvedRole, ScenarioMode, SlotLoadoutInput,
    StanceId, TargetInput,
};
use crate::build::domain::consumables::max_potion_charge_bonus;
use crate::build::domain::{
    HillClimbCtx, PreCompiledSquadTemplate, ShortlistQuery, SlotEquipUniverse, count_charge_pieces,
    fallback_weapon_for_operator, hill_climb_equips_exact, loadout_satisfies_weapon_copy_limits,
    panel_satisfies_suit_constraint, weapon_has_wisd_will_threshold,
};
use crate::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels,
};
use crate::catalog::CATALOG;
use crate::engine::damage::SlotDamageSensitivity;
use crate::engine::observers::SensitivitySink;
use crate::engine::scheduler::{
    SimStepper, SimulationResult, execute_program, execute_program_observed,
};
use crate::engine::world::{SquadSlotStatic, WorldState};
use crate::equipment::suits::CompiledSuitPassive;
use crate::operators::{MoveList, TeamPanelAura, resolve_instruction_slot};
use crate::plan::beam::{
    sanitize_candidate_via_dry_run, sanitize_candidate_with_sensitivity,
    sustained_controller_closed,
};
use crate::plan::contract::TacticalHypothesis;
use crate::report::energy::{charge_target, program_charge_intervals};

use super::consumables::{
    ConsumableBudget, consumable_tie_bonus, is_threshold_tactical_item,
    squad_has_threshold_tactical_item,
};
use super::finalize::slot_charge_risk_factor;

pub(super) type LoadoutOptOutcome = (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64);

pub(super) struct LoadoutOptRequest<'a> {
    pub incumbent_loadout: &'a [SlotLoadoutInput],
    pub squad_template: &'a PreCompiledSquadTemplate,
    pub hyp: &'a TacticalHypothesis,
    pub gear_scope: GearScope,
    pub weapon_copy_limits: Option<&'a std::collections::BTreeMap<String, u8>>,
    pub auto_consumables: bool,
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub controller_slot: u8,
    pub raw_program: &'a [ProgramInstruction],
    pub charge_cushion: f64,
}

#[derive(Clone, Copy)]
pub(super) struct ScoringPolicy {
    pub exact_program: bool,
    pub raw_complete_metric: bool,
}

impl ScoringPolicy {
    #[inline]
    pub(super) fn require_primary_ult_closure(self) -> bool {
        !self.exact_program
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SeedMode {
    Cold,
    ColdExact,
    WarmReuse,
    WarmOnly,
}

fn slot_triggered_team_aura_suit(
    world: &WorldState,
    dense_slot: u8,
    suit: &CompiledSuitPassive,
) -> bool {
    let Some(buff_key) = suit.team_aura_buff_key() else {
        return false;
    };
    world
        .buffs
        .iter()
        .any(|b| b.owner_slot == dense_slot && b.key == buff_key)
}

fn slot_support_scaling_stat(s: &SquadSlotStatic) -> i32 {
    let attrs = s.kit.build_profile().support_scaling_attrs;
    if attrs.is_empty() {
        return s.panel.report.will_val.max(s.panel.report.wisd_val);
    }
    s.panel.support_scaling_sum(attrs)
}

/// Tiny (`< 0.05` DPS) tie-breaker applied ONLY so strictly zero-DPS-difference ties prefer
/// active non-duplicate team-aura 3pc sets, valid 3pc sets, and trimming unneeded charge pieces,
/// without EVER overriding any real `>= 0.1` DPS gain!
fn squad_micro_tie_bonus(
    sq: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
    sim: &SimulationResult,
) -> f64 {
    let mut bonus = 0.0_f64;
    for (d_idx, s) in sq.iter().enumerate() {
        let sp = &s.panel.suit_passive;
        let dup_aura = sp.is_team_aura_suit()
            && sq
                .iter()
                .enumerate()
                .any(|(od, os)| od != d_idx && os.panel.suit_passive.same_suit_as(sp));

        if !dup_aura && slot_triggered_team_aura_suit(&sim.world, d_idx as u8, sp) {
            bonus += 0.015;
        }
        if sp.is_active() && !sp.is_starter_suit() && !dup_aura {
            bonus += 0.008;
        }
        let cp = inputs
            .get(s.slot as usize)
            .map(|inp| count_charge_pieces(&inp.equip_ids))
            .unwrap_or(0);
        bonus -= (cp as f64) * 0.003;
        if s.role == ResolvedRole::PureSupport {
            bonus += (slot_support_scaling_stat(s) as f64) * 1e-5;
        }
    }
    bonus
}

fn probe_program_with_virtual_charge(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: &[ProgramInstruction],
    max_effs: [f64; 4],
) -> (SimulationResult, [SlotDamageSensitivity; 4]) {
    let mut sens = [SlotDamageSensitivity::default(); 4];
    let mut observers = SensitivitySink(&mut sens);
    let mut stepper = SimStepper::new_observed(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        &mut observers,
    );
    stepper.world.virtual_max_charge_eff = Some(max_effs);
    let mut exec_mask = Vec::with_capacity(program.len());
    let mut scratch = MoveList::default();
    for (idx, inst) in program.iter().enumerate() {
        let ok = stepper.step_instruction_observed(idx, inst, &mut scratch, &mut observers);
        exec_mask.push(ok);
    }
    let sim = stepper.finish_observed(exec_mask, &mut observers);
    (sim, sens)
}

pub(super) fn scheduled_ults_for(sq: &[SquadSlotStatic], prog: &[ProgramInstruction]) -> [u32; 4] {
    let mut counts = [0u32; 4];
    for inst in prog {
        if inst.is_base_ult()
            && let Some(d_idx) = resolve_instruction_slot(
                sq,
                inst.slot,
                &inst.operator_id,
                |s| s.slot,
                |s| s.operator_id,
            )
            && d_idx < 4
        {
            counts[d_idx] += 1;
        }
    }
    counts
}

// The program is fixed within a search, so completed counts compare the
// same fraction of its instructions. Damage cannot outweigh a missing step.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(super) enum LoadoutScore {
    Incomplete {
        completed: usize,
        negative_gap: f64,
        damage_rate: f64,
        consumable_tie: f64,
    },
    Complete {
        damage_rate: f64,
        consumable_tie: f64,
        gear_tie: f64,
    },
}

impl LoadoutScore {
    pub(super) fn from_execution(
        feasible: bool,
        completed: usize,
        charges: &[crate::api::SlotChargeReport],
        damage_rate: f64,
    ) -> Self {
        if feasible {
            Self::Complete {
                damage_rate,
                consumable_tie: 0.0,
                gear_tie: 0.0,
            }
        } else {
            let negative_gap = charges
                .iter()
                .map(|cr| (cr.actual_eff - cr.required_eff).min(0.0))
                .sum();
            Self::Incomplete {
                completed,
                negative_gap,
                damage_rate,
                consumable_tie: 0.0,
            }
        }
    }
}

fn score_real_sim_with(
    req: &LoadoutOptRequest<'_>,
    scoring: ScoringPolicy,
    inputs: &[SlotLoadoutInput],
    sq: &[SquadSlotStatic],
    prog: &[ProgramInstruction],
    sim: &SimulationResult,
    sched_ults: &[u32; 4],
) -> Option<LoadoutScore> {
    let charges = program_charge_intervals(
        sq,
        &sim.world,
        prog,
        req.scenario,
        req.charge_cushion,
        scoring.require_primary_ult_closure(),
    );
    let mut complete = !sim.any_blocked;
    let mut charge_risk = 1.0_f64;
    let mut negative_gap = 0.0;
    for ((_, state, charge), &scheduled) in charges.zip(sched_ults) {
        complete &=
            charge.status != ChargeStatusCode::Deficit && state.stats.ult_casts >= scheduled;
        charge_risk *= slot_charge_risk_factor(
            charge.status,
            charge.actual_eff,
            charge.required_eff,
            req.charge_cushion,
        );
        negative_gap += (charge.actual_eff - charge.required_eff).min(0.0);
    }
    if !scoring.exact_program {
        let missing_primary = req.scenario == ScenarioMode::Sustained
            && sq.iter().zip(sim.world.active_slots()).any(|(s, state)| {
                s.role == ResolvedRole::PrimaryCore && state.stats.ult_casts == 0
            });
        let unclosed_ctrl =
            req.scenario == ScenarioMode::Sustained && !sustained_controller_closed(&sim.world);
        complete &= !missing_primary && !unclosed_ctrl;
    }
    let base_metric = req
        .scenario
        .primary_metric(sim.world.total_damage, sim.world.clock.elapsed_ms);
    let gear_score = base_metric * charge_risk + squad_micro_tie_bonus(sq, inputs, sim);
    let consumable_tie = if req.auto_consumables {
        consumable_tie_bonus(sq, inputs)
    } else {
        0.0
    };
    if complete {
        return Some(LoadoutScore::Complete {
            damage_rate: if req.auto_consumables
                || (req.scenario == ScenarioMode::Sustained && scoring.raw_complete_metric)
            {
                base_metric
            } else {
                gear_score
            },
            consumable_tie,
            gear_tie: gear_score,
        });
    }
    Some(LoadoutScore::Incomplete {
        completed: sim.executed_mask.iter().filter(|&&ok| ok).count(),
        negative_gap,
        damage_rate: if req.auto_consumables {
            base_metric
        } else {
            gear_score
        },
        consumable_tie,
    })
}

fn screen_score(
    scenario: ScenarioMode,
    score: Option<LoadoutScore>,
    sim: &SimulationResult,
) -> f64 {
    match score {
        Some(LoadoutScore::Complete { damage_rate, .. }) => damage_rate,
        _ => scenario.primary_metric(sim.world.total_damage, sim.world.clock.elapsed_ms) * 0.25,
    }
}

pub(super) struct LoadoutState<'a> {
    pub(super) req: &'a LoadoutOptRequest<'a>,
    pub(super) scoring: ScoringPolicy,
    pub(super) best_inputs: Vec<SlotLoadoutInput>,
    pub(super) incumbent_score: Option<LoadoutScore>,
    pub(super) active_prog: Vec<ProgramInstruction>,
    pub(super) req_charge_effs: [f64; 4],
    pub(super) slot_sens: [SlotDamageSensitivity; 4],
    pub(super) slot_anom: [u32; 4],
    pub(super) probe_team_dmg: f64,
    pub(super) force_stances: [Option<StanceId>; 4],
    pub(super) sched_ults: [u32; 4],
    pub(super) best_score: LoadoutScore,
    pub(super) slot_order: Vec<usize>,
    pub(super) sims_counter: &'a mut u32,
}

struct PreparedLoadout<'a> {
    state: LoadoutState<'a>,
    init_sq: Vec<SquadSlotStatic>,
    init_sim: SimulationResult,
    borrowed_charge_weapon: bool,
}

enum PrepareResult<'a> {
    EarlyDone(LoadoutOptOutcome),
    Ready(Box<PreparedLoadout<'a>>),
}

impl<'a> LoadoutState<'a> {
    fn prepare(
        req: &'a LoadoutOptRequest<'a>,
        scoring: ScoringPolicy,
        seed_mode: SeedMode,
        sims_counter: &'a mut u32,
    ) -> PrepareResult<'a> {
        let best_inputs = req.hyp.seed_inputs.clone();
        let n_slots = best_inputs.len().min(4);

        if req.gear_scope == GearScope::LockedOnly && !req.auto_consumables {
            let panels = compute_squad_panels(&best_inputs);
            let sq = req
                .squad_template
                .instantiate_with_roles(&panels, &req.hyp.roles);
            *sims_counter += 1;
            let (prog, sim) = if scoring.exact_program {
                (
                    req.raw_program.to_vec(),
                    execute_program(
                        &sq,
                        req.target,
                        req.scenario,
                        req.horizon_ms,
                        req.controller_slot,
                        req.raw_program,
                    ),
                )
            } else {
                sanitize_candidate_via_dry_run(
                    &sq,
                    req.target,
                    req.scenario,
                    req.horizon_ms,
                    req.controller_slot,
                    req.raw_program.to_vec(),
                )
            };
            let score = score_real_sim_with(
                req,
                scoring,
                &best_inputs,
                &sq,
                &prog,
                &sim,
                &scheduled_ults_for(&sq, &prog),
            );
            return PrepareResult::EarlyDone((
                best_inputs,
                prog,
                screen_score(req.scenario, score, &sim),
            ));
        }

        // Candidate zero is independent of charge seeding and gear shortlists. The
        // original request must satisfy this hypothesis's stance, suit lock, weapon group,
        // and any configured per-weapon copy limits.
        let incumbent_panels = compute_squad_panels(req.incumbent_loadout);
        let incumbent_score =
            (loadout_satisfies_weapon_copy_limits(req.incumbent_loadout, req.weapon_copy_limits)
                && incumbent_panels.iter().enumerate().take(4).all(|(i, p)| {
                    p.as_ref().is_none_or(|p| {
                        p.report.stance_id == req.hyp.stances[i]
                            && crate::build::domain::panel_satisfies_suit_lock(
                                &req.incumbent_loadout[i],
                                p,
                            )
                            && req.hyp.universes[i].as_deref().is_some_and(|u| {
                                u.weapon_ids
                                    .iter()
                                    .any(|wid| wid == &req.incumbent_loadout[i].weapon_id)
                            })
                    })
                }))
            .then(|| {
                let squad = req
                    .squad_template
                    .instantiate_with_roles(&incumbent_panels, &req.hyp.roles);
                *sims_counter += 1;
                let sim = execute_program(
                    &squad,
                    req.target,
                    req.scenario,
                    req.horizon_ms,
                    req.controller_slot,
                    req.raw_program,
                );
                score_real_sim_with(
                    req,
                    scoring,
                    req.incumbent_loadout,
                    &squad,
                    req.raw_program,
                    &sim,
                    &scheduled_ults_for(&squad, req.raw_program),
                )
            })
            .flatten();

        // Virtual-charge probe bounded by each slot's real hypothesis charge envelope
        // (plus achievable potion charge when auto_consumables is enabled) to extract
        // per-slot `required_eff` and hit sensitivity Jacobian (`SlotDamageSensitivity`).
        let base_panels = compute_squad_panels(&best_inputs);
        let base_sq = req
            .squad_template
            .instantiate_with_roles(&base_panels, &req.hyp.roles);
        let mut probe_max_effs = [1.0_f64; 4];
        for (d_idx, s) in base_sq.iter().enumerate().take(4) {
            let sidx = s.slot as usize;
            let mut cap = req.hyp.universes[sidx]
                .as_deref()
                .map_or(s.panel.report.ult_charge_eff, |u| u.charge_envelope.max_eff);
            if req.auto_consumables && !best_inputs[sidx].prebattle_potion_locked {
                let cur_pot = best_inputs[sidx]
                    .prebattle_potion_id
                    .as_deref()
                    .and_then(|id| CATALOG.prebattle_potion_by_id(id))
                    .map_or(0.0, |p| p.ult_charge_eff);
                cap += (max_potion_charge_bonus() - cur_pot).max(0.0);
            }
            probe_max_effs[d_idx] = (cap + 1e-4).max(1.0);
        }
        *sims_counter += 1;
        let (probe_sim, probe_sens) = probe_program_with_virtual_charge(
            &base_sq,
            req.target,
            req.scenario,
            req.horizon_ms,
            req.controller_slot,
            req.raw_program,
            probe_max_effs,
        );
        let probe_charge = program_charge_intervals(
            &base_sq,
            &probe_sim.world,
            req.raw_program,
            req.scenario,
            req.charge_cushion,
            scoring.require_primary_ult_closure(),
        );

        let mut req_charge_effs = [1.0_f64; 4];
        let mut slot_sens = [SlotDamageSensitivity::default(); 4];
        let mut slot_anom = [0u32; 4];
        for (d_idx, (s, state, charge)) in probe_charge.enumerate() {
            let sidx = s.slot as usize;
            if sidx < 4 {
                req_charge_effs[sidx] = charge_target(charge.required_eff, req.charge_cushion);
                slot_sens[sidx] = probe_sens[d_idx];
                slot_anom[sidx] = state.stats.anomaly_procs;
            }
        }
        let probe_team_dmg = probe_sim.world.total_damage.max(1.0);
        let force_stances: [Option<StanceId>; 4] = std::array::from_fn(|i| {
            if req.hyp.stances[i] == StanceId::Default {
                None
            } else {
                Some(req.hyp.stances[i])
            }
        });

        // Order slots: PureSupport (back -> front) -> SubCore -> PrimaryCore.
        let mut slot_order: Vec<usize> = (0..n_slots).collect();
        slot_order.sort_by_key(|&idx| {
            let r = match req.hyp.roles[idx] {
                ResolvedRole::PureSupport => 0,
                ResolvedRole::SubCore => 1,
                ResolvedRole::PrimaryCore => 2,
            };
            (r, std::cmp::Reverse(idx))
        });

        let mut state = Self {
            req,
            scoring,
            best_inputs,
            incumbent_score,
            active_prog: Vec::new(),
            req_charge_effs,
            slot_sens,
            slot_anom,
            probe_team_dmg,
            force_stances,
            sched_ults: [0; 4],
            best_score: LoadoutScore::Incomplete {
                completed: 0,
                negative_gap: f64::NEG_INFINITY,
                damage_rate: 0.0,
                consumable_tie: 0.0,
            },
            slot_order,
            sims_counter,
        };

        let pre_seed_inputs = state.best_inputs.clone();
        if seed_mode != SeedMode::WarmOnly {
            state.seed_unlocked_slots(n_slots, seed_mode == SeedMode::WarmReuse);
        }
        let borrowed_charge_weapon = req.gear_scope == GearScope::WeaponsAndEquips
            && matches!(seed_mode, SeedMode::Cold | SeedMode::WarmReuse)
            && state.borrow_charge_weapons();

        let init_panels = compute_squad_panels(&state.best_inputs);
        let mut init_sq = req
            .squad_template
            .instantiate_with_roles(&init_panels, &req.hyp.roles);
        *state.sims_counter += 1;
        let mut init_sens = [SlotDamageSensitivity::default(); 4];
        // Keep the original un-sanitized program intact so gear/weapon/consumable
        // optimization can supply the charge needed to make every step feasible.
        // Only fall back to sanitizing steps that remain infeasible afterwards.
        let active_prog = req.raw_program.to_vec();
        let mut init_sim = execute_program_observed(
            &init_sq,
            req.target,
            req.scenario,
            req.horizon_ms,
            req.controller_slot,
            &active_prog,
            &mut SensitivitySink(&mut init_sens),
        );

        state.sched_ults = scheduled_ults_for(&init_sq, &active_prog);
        state.active_prog = active_prog;
        if let Some(score) = state.score_real_sim(
            &state.best_inputs,
            &init_sq,
            &state.active_prog,
            &init_sim,
            &state.sched_ults,
        ) {
            state.best_score = score;
        }

        // When a threshold tactical item is equipped, pre-seeding toward higher charge can
        // push energy above 50% early and lose an entire trigger. Keep the lower-charge
        // baseline seed if it outperforms the charge-adapted seed on the real simulation.
        if seed_mode != SeedMode::WarmOnly
            && squad_has_threshold_tactical_item(&pre_seed_inputs)
            && pre_seed_inputs
                .iter()
                .zip(&state.best_inputs)
                .any(|(a, b)| a.equip_ids != b.equip_ids || a.weapon_id != b.weapon_id)
        {
            let mut pre_sens = [SlotDamageSensitivity::default(); 4];
            *state.sims_counter += 1;
            let pre_sim = execute_program_observed(
                &base_sq,
                req.target,
                req.scenario,
                req.horizon_ms,
                req.controller_slot,
                &state.active_prog,
                &mut SensitivitySink(&mut pre_sens),
            );
            if let Some(pre_score) = state.score_real_sim(
                &pre_seed_inputs,
                &base_sq,
                &state.active_prog,
                &pre_sim,
                &state.sched_ults,
            ) && pre_score > state.best_score
            {
                state.best_inputs = pre_seed_inputs;
                state.best_score = pre_score;
                init_sq = base_sq;
                init_sim = pre_sim;
                init_sens = pre_sens;
            }
        }

        state.refresh_from_sim(&init_sq, &init_sim, &init_sens);
        PrepareResult::Ready(Box::new(PreparedLoadout {
            state,
            init_sq,
            init_sim,
            borrowed_charge_weapon,
        }))
    }

    pub(super) fn shortlist_query<'q>(
        &'q self,
        slot_idx: usize,
        base_slot: &'q SlotLoadoutInput,
        req_eff: f64,
        include_below_req_eff: bool,
        team_auras: &'q [(usize, TeamPanelAura)],
        per_suit_cap: usize,
    ) -> ShortlistQuery<'q> {
        ShortlistQuery {
            base_slot,
            weapon_id: &base_slot.weapon_id,
            req_eff,
            include_below_req_eff,
            role: self.req.hyp.roles[slot_idx],
            sens: &self.slot_sens[slot_idx],
            anomaly_procs: self.slot_anom[slot_idx],
            team_total_damage: self.probe_team_dmg,
            team_auras,
            force_stance: self.force_stances[slot_idx],
            per_suit_cap,
        }
    }

    pub(super) fn score_real_sim(
        &self,
        inputs: &[SlotLoadoutInput],
        sq: &[SquadSlotStatic],
        prog: &[ProgramInstruction],
        sim: &SimulationResult,
        sched_ults: &[u32; 4],
    ) -> Option<LoadoutScore> {
        score_real_sim_with(self.req, self.scoring, inputs, sq, prog, sim, sched_ults)
    }

    fn seed_unlocked_slots(&mut self, n_slots: usize, keep_valid_warm: bool) {
        let team_auras = collect_team_panel_auras(&self.best_inputs);
        for slot_idx in 0..n_slots {
            let Some(univ) = self.req.hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            if keep_valid_warm
                && let Some(cur_p) =
                    compute_single_slot_panel(&self.best_inputs[slot_idx], &team_auras)
                && cur_p.report.stance_id == self.req.hyp.stances[slot_idx]
                && panel_satisfies_suit_constraint(&self.best_inputs[slot_idx], &cur_p, true)
                && (is_threshold_tactical_item(
                    self.best_inputs[slot_idx].tactical_item_id.as_deref(),
                ) || cur_p.report.ult_charge_eff + 1e-4 >= self.req_charge_effs[slot_idx])
            {
                continue;
            }
            let base_slot = self.best_inputs[slot_idx].clone();
            let query = self.shortlist_query(
                slot_idx,
                &base_slot,
                self.req_charge_effs[slot_idx],
                false,
                &team_auras,
                1,
            );
            if let Some(equips) = univ.seed_tuple_by_sensitivity(&query) {
                let mut chosen = equips;
                // `seed_tuple_by_sensitivity` stops at the first suit bucket; if that
                // bucket fell short of `req_charge_effs`, scan all buckets so charge-
                // dependent steps are feasible before gear ascent starts.
                if self.req_charge_effs[slot_idx] > 1.0005 {
                    let mut check = base_slot.clone();
                    check.equip_ids.clone_from(&chosen);
                    if compute_single_slot_panel(&check, &team_auras).is_none_or(|p| {
                        p.report.ult_charge_eff + 1e-4 < self.req_charge_effs[slot_idx]
                    }) && let Some(full_equips) = univ.best_tuple_by_sensitivity(&query)
                    {
                        chosen = full_equips;
                    }
                }
                self.best_inputs[slot_idx].equip_ids = chosen;
            }
        }
    }

    /// Realize charge borrowed by the beam before the dry run can drop an
    /// ultimate. Keep the incumbent weapon if it already meets the requirement.
    fn borrow_charge_weapons(&mut self) -> bool {
        let mut borrowed = false;
        let auras = collect_team_panel_auras(&self.best_inputs);
        for (i, slot) in self.best_inputs.iter_mut().enumerate().take(4) {
            let Some(u) = self.req.hyp.universes[i].as_ref() else {
                continue;
            };
            if u.max_charge_loadout.weapon_id != slot.weapon_id
                && self.req_charge_effs[i] > 1.0005
                && let Some(panel) = compute_single_slot_panel(slot, &auras)
                && panel.report.ult_charge_eff + 1e-4 < self.req_charge_effs[i]
                && u.charge_envelope.max_eff > panel.report.ult_charge_eff
            {
                slot.apply_weapon_candidate(&u.max_charge_loadout.weapon_id);
                slot.equip_ids.clone_from(&u.max_charge_loadout.equip_ids);
                borrowed = true;
            }
        }
        borrowed
    }

    pub(super) fn refresh_from_sim(
        &mut self,
        sq: &[SquadSlotStatic],
        sim: &SimulationResult,
        sim_sens: &[SlotDamageSensitivity; 4],
    ) {
        let charges = program_charge_intervals(
            sq,
            &sim.world,
            &self.active_prog,
            self.req.scenario,
            self.req.charge_cushion,
            self.scoring.require_primary_ult_closure(),
        );
        self.probe_team_dmg = sim.world.total_damage.max(1.0);
        for (d_idx, (s, state, charge)) in charges.enumerate() {
            let sidx = s.slot as usize;
            if sidx < 4 {
                self.req_charge_effs[sidx] =
                    charge_target(charge.required_eff, self.req.charge_cushion);
                self.slot_sens[sidx] = sim_sens[d_idx];
                self.slot_anom[sidx] = state.stats.anomaly_procs;
            }
        }
    }

    fn run_coordinate_ascent_passes(&mut self, ascent_passes: usize, per_suit_cap: usize) {
        if ascent_passes == 0 {
            return;
        }
        let fixed_auras_ascent = collect_team_panel_auras(&self.best_inputs);
        let init_ascent_panels = compute_squad_panels(&self.best_inputs);
        let mut ascent_sq = self
            .req
            .squad_template
            .instantiate_with_roles(&init_ascent_panels, &self.req.hyp.roles);
        let mut ascent_rejected: [FxHashSet<[String; 4]>; 4] =
            std::array::from_fn(|_| FxHashSet::default());

        let slot_order = self.slot_order.clone();
        for _pass in 0..ascent_passes {
            let mut pass_improved = false;
            for &slot_idx in &slot_order {
                let Some(univ) = self.req.hyp.universes[slot_idx].as_deref() else {
                    continue;
                };
                if univ.is_fully_locked {
                    continue;
                }
                let cand_tuples =
                    univ.shortlist_feasible_tuples_by_sensitivity(&self.shortlist_query(
                        slot_idx,
                        &self.best_inputs[slot_idx],
                        self.req_charge_effs[slot_idx],
                        is_threshold_tactical_item(
                            self.best_inputs[slot_idx].tactical_item_id.as_deref(),
                        ),
                        &fixed_auras_ascent,
                        per_suit_cap,
                    ));

                let orig_eqs = self.best_inputs[slot_idx].equip_ids.clone();
                ascent_rejected[slot_idx].insert(orig_eqs.clone());
                let mut win_eqs: Option<(
                    [String; 4],
                    SimulationResult,
                    [SlotDamageSensitivity; 4],
                    CompiledSlotPanel,
                )> = None;

                for eqs in cand_tuples {
                    if eqs == orig_eqs || ascent_rejected[slot_idx].contains(&eqs) {
                        continue;
                    }
                    self.best_inputs[slot_idx].equip_ids = eqs.clone();
                    let Some(slot_panel) =
                        compute_single_slot_panel(&self.best_inputs[slot_idx], &fixed_auras_ascent)
                    else {
                        ascent_rejected[slot_idx].insert(eqs);
                        continue;
                    };
                    if let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                    {
                        self.req.squad_template.update_slot_entry_panel(
                            entry,
                            slot_idx,
                            slot_panel.clone(),
                        );
                    }
                    *self.sims_counter += 1;
                    let mut trial_sens = [SlotDamageSensitivity::default(); 4];
                    let sim = execute_program_observed(
                        &ascent_sq,
                        self.req.target,
                        self.req.scenario,
                        self.req.horizon_ms,
                        self.req.controller_slot,
                        &self.active_prog,
                        &mut SensitivitySink(&mut trial_sens),
                    );
                    if let Some(sc) = self.score_real_sim(
                        &self.best_inputs,
                        &ascent_sq,
                        &self.active_prog,
                        &sim,
                        &self.sched_ults,
                    ) && sc > self.best_score
                    {
                        self.best_score = sc;
                        win_eqs = Some((eqs, sim, trial_sens, slot_panel));
                    } else {
                        ascent_rejected[slot_idx].insert(eqs);
                    }
                }

                if let Some((w_eq, w_sim, w_sens, w_panel)) = win_eqs {
                    self.best_inputs[slot_idx].equip_ids = w_eq;
                    for (i, rej) in ascent_rejected.iter_mut().enumerate() {
                        if i != slot_idx {
                            rej.clear();
                        }
                    }
                    if let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                    {
                        self.req
                            .squad_template
                            .update_slot_entry_panel(entry, slot_idx, w_panel);
                    }
                    self.refresh_from_sim(&ascent_sq, &w_sim, &w_sens);
                    pass_improved = true;
                } else {
                    self.best_inputs[slot_idx].equip_ids = orig_eqs;
                    if let Some(orig_p) =
                        compute_single_slot_panel(&self.best_inputs[slot_idx], &fixed_auras_ascent)
                        && let Some(entry) =
                            ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                    {
                        self.req
                            .squad_template
                            .update_slot_entry_panel(entry, slot_idx, orig_p);
                    }
                }
            }
            if !pass_improved {
                break;
            }
        }
    }

    fn refresh_sensitivities(&mut self) {
        let panels = compute_squad_panels(&self.best_inputs);
        let squad = self
            .req
            .squad_template
            .instantiate_with_roles(&panels, &self.req.hyp.roles);
        *self.sims_counter += 1;
        let mut sens = [SlotDamageSensitivity::default(); 4];
        let sim = execute_program_observed(
            &squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
            &mut SensitivitySink(&mut sens),
        );
        self.refresh_from_sim(&squad, &sim, &sens);
    }

    fn run_hill_climb(&mut self) {
        let fixed_auras = collect_team_panel_auras(&self.best_inputs);
        self.refresh_sensitivities();
        let univ_refs: [Option<&SlotEquipUniverse>; 4] =
            std::array::from_fn(|i| self.req.hyp.universes[i].as_deref());
        let req = self.req;
        let scoring = self.scoring;
        let active_prog = &self.active_prog;
        let sched_ults = &self.sched_ults;
        let sims_counter = &mut *self.sims_counter;

        let allow_below_req_eff = squad_has_threshold_tactical_item(&self.best_inputs);
        hill_climb_equips_exact(
            &HillClimbCtx {
                universes: &univ_refs,
                roles: &req.hyp.roles,
                slot_sens: &self.slot_sens,
                slot_anom: &self.slot_anom,
                team_total_damage: self.probe_team_dmg,
                force_stances: &self.force_stances,
                req_charge_effs: &self.req_charge_effs,
                allow_below_req_eff,
            },
            &mut self.best_inputs,
            &mut self.best_score,
            |slot, inputs, trials| {
                let panels = compute_squad_panels(inputs);
                let squad = req
                    .squad_template
                    .instantiate_with_roles(&panels, &req.hyp.roles);
                let dense = squad.iter().position(|s| s.slot as usize == slot).unwrap();
                *sims_counter += trials.len() as u32;
                crate::par_map(trials, |eqs| {
                    let mut trial = inputs.to_vec();
                    trial[slot].equip_ids.clone_from(eqs);
                    let panel = compute_single_slot_panel(&trial[slot], &fixed_auras)?;
                    let mut sq = squad.clone();
                    req.squad_template
                        .update_slot_entry_panel(&mut sq[dense], slot, panel);
                    let sim = execute_program(
                        &sq,
                        req.target,
                        req.scenario,
                        req.horizon_ms,
                        req.controller_slot,
                        active_prog,
                    );
                    score_real_sim_with(req, scoring, &trial, &sq, active_prog, &sim, sched_ults)
                })
            },
        );
    }

    fn upgrade_weapons_pass(&mut self, recheck_only: bool) -> bool {
        let mut changed = false;

        let slot_order = self.slot_order.clone();
        for &slot_idx in &slot_order {
            if self.best_inputs[slot_idx].weapon_locked {
                continue;
            }
            let Some(univ) = self.req.hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.weapon_ids.len() <= 1 {
                continue;
            }

            let auras = collect_team_panel_auras(&self.best_inputs);
            let orig_wid = &self.best_inputs[slot_idx].weapon_id;
            let orig_eqs = &self.best_inputs[slot_idx].equip_ids;
            let trial_wids: Vec<_> = univ
                .weapon_ids
                .iter()
                .filter(|wid| *wid != orig_wid)
                .collect();

            let req = self.req;
            let scoring = self.scoring;
            let already_complete = matches!(self.best_score, LoadoutScore::Complete { .. });
            let req_eff = self.req_charge_effs[slot_idx];
            let active_prog = &self.active_prog;
            let sched_ults = &self.sched_ults;

            let evals = crate::par_map(&trial_wids, |&wid| {
                let threshold_tactical = is_threshold_tactical_item(
                    self.best_inputs[slot_idx].tactical_item_id.as_deref(),
                );
                let mut base_for_wid = self.best_inputs[slot_idx].clone();
                base_for_wid.apply_weapon_candidate(wid);
                // The final sweep compares single weapon swaps on the winning equips.
                let adapted_eqs = if recheck_only {
                    Vec::new()
                } else {
                    let query = self.shortlist_query(
                        slot_idx,
                        &base_for_wid,
                        req_eff,
                        threshold_tactical,
                        &auras,
                        1,
                    );
                    univ.shortlist_feasible_tuples_by_sensitivity(&query)
                };
                let adapted_cap = if weapon_has_wisd_will_threshold(wid) || threshold_tactical {
                    2
                } else {
                    1
                };
                let choices = std::iter::once(orig_eqs.clone()).chain(
                    adapted_eqs
                        .into_iter()
                        .filter(|eq| eq != orig_eqs)
                        .take(adapted_cap),
                );

                let mut trial_inputs = self.best_inputs.clone();
                trial_inputs[slot_idx].apply_weapon_candidate(wid);
                let mut local_sims = 0u32;
                let mut scored = Vec::with_capacity(1 + adapted_cap);
                for eqs in choices {
                    let equips_unchanged = eqs == *orig_eqs;
                    trial_inputs[slot_idx].equip_ids = eqs.clone();
                    let panels = compute_squad_panels(&trial_inputs);
                    let Some(p) = &panels[slot_idx] else {
                        continue;
                    };
                    if !panel_satisfies_suit_constraint(
                        &trial_inputs[slot_idx],
                        p,
                        equips_unchanged,
                    ) || p.report.stance_id != req.hyp.stances[slot_idx]
                        || (already_complete
                            && !threshold_tactical
                            && !scoring.exact_program
                            && p.report.ult_charge_eff + 1e-4 < req_eff - req.charge_cushion)
                    {
                        continue;
                    }
                    let sq = req
                        .squad_template
                        .instantiate_with_roles(&panels, &req.hyp.roles);
                    local_sims += 1;
                    let sim = execute_program(
                        &sq,
                        req.target,
                        req.scenario,
                        req.horizon_ms,
                        req.controller_slot,
                        active_prog,
                    );
                    if let Some(sc) = score_real_sim_with(
                        req,
                        scoring,
                        &trial_inputs,
                        &sq,
                        active_prog,
                        &sim,
                        sched_ults,
                    ) {
                        scored.push((sc, wid.clone(), eqs));
                    }
                }
                (local_sims, scored)
            });

            let mut best_wpn_choice: Option<(String, [String; 4])> = None;
            for (local_sims, scored) in evals {
                *self.sims_counter += local_sims;
                for (sc, wid, eqs) in scored {
                    if sc > self.best_score {
                        self.best_score = sc;
                        best_wpn_choice = Some((wid, eqs));
                    }
                }
            }

            if let Some((w_id, w_eq)) = best_wpn_choice {
                self.best_inputs[slot_idx].apply_weapon_candidate(&w_id);
                self.best_inputs[slot_idx].equip_ids = w_eq;
                changed = true;
            }
        }

        if self.enforce_weapon_copy_limits() {
            changed = true;
        }

        changed
    }

    /// Resolves any weapon copy-limit overuse across unlocked slots by comparing every
    /// competing holder yielding to every spare-capacity candidate weapon via real team
    /// simulation, selecting the global highest-scoring legal assignment.
    fn enforce_weapon_copy_limits(&mut self) -> bool {
        if self.req.gear_scope != GearScope::WeaponsAndEquips {
            return false;
        }
        let Some(limits) = self.req.weapon_copy_limits else {
            return false;
        };
        let mut any_changed = false;
        for _ in 0..8 {
            let mut counts: rustc_hash::FxHashMap<String, u8> = rustc_hash::FxHashMap::default();
            for slot in self.best_inputs.iter().take(4) {
                if !slot.is_empty_slot() && !slot.weapon_id.is_empty() {
                    *counts.entry(slot.weapon_id.clone()).or_insert(0) += 1;
                }
            }
            let overused = counts.iter().find_map(|(wid, &total)| {
                let &limit = limits.get(wid)?;
                if total <= limit {
                    return None;
                }
                let unlocked_holders: Vec<usize> = self
                    .best_inputs
                    .iter()
                    .take(4)
                    .enumerate()
                    .filter(|(_, s)| !s.is_empty_slot() && !s.weapon_locked && s.weapon_id == *wid)
                    .map(|(idx, _)| idx)
                    .collect();
                (!unlocked_holders.is_empty()).then(|| (wid.clone(), unlocked_holders))
            });
            let Some((overused_wid, unlocked_holders)) = overused else {
                break;
            };

            let count_refs: rustc_hash::FxHashMap<&str, u8> =
                counts.iter().map(|(k, &v)| (k.as_str(), v)).collect();
            let auras = collect_team_panel_auras(&self.best_inputs);
            let mut candidates: Vec<(usize, String)> = Vec::new();
            for &holder_slot in &unlocked_holders {
                let Some(univ) = self.req.hyp.universes[holder_slot].as_deref() else {
                    continue;
                };
                let mut alts: Vec<String> = univ
                    .weapon_ids
                    .iter()
                    .filter(|wid| {
                        **wid != overused_wid
                            && limits.get(wid.as_str()).copied().is_none_or(|lim| {
                                count_refs.get(wid.as_str()).copied().unwrap_or(0) < lim
                            })
                    })
                    .cloned()
                    .collect();
                if alts.is_empty()
                    && let Some(op) =
                        CATALOG.resolve_operator(self.best_inputs[holder_slot].operator_key())
                {
                    let fb = fallback_weapon_for_operator(op, Some(limits), &count_refs);
                    if !fb.is_empty() && fb != overused_wid {
                        alts.push(fb);
                    }
                }
                for alt_wid in alts {
                    candidates.push((holder_slot, alt_wid));
                }
            }
            if candidates.is_empty() {
                break;
            }

            let req = self.req;
            let scoring = self.scoring;
            let active_prog = &self.active_prog;
            let sched_ults = &self.sched_ults;
            let evals = crate::par_map(&candidates, |(holder_slot, alt_wid)| {
                let slot_idx = *holder_slot;
                let orig_eqs = &self.best_inputs[slot_idx].equip_ids;
                let threshold_tactical = is_threshold_tactical_item(
                    self.best_inputs[slot_idx].tactical_item_id.as_deref(),
                );
                let mut base_for_wid = self.best_inputs[slot_idx].clone();
                base_for_wid.apply_weapon_candidate(alt_wid);
                let adapted_eqs = self.req.hyp.universes[slot_idx]
                    .as_deref()
                    .map(|univ| {
                        let query = self.shortlist_query(
                            slot_idx,
                            &base_for_wid,
                            self.req_charge_effs[slot_idx],
                            true,
                            &auras,
                            1,
                        );
                        univ.shortlist_feasible_tuples_by_sensitivity(&query)
                    })
                    .unwrap_or_default();
                let adapted_cap = if weapon_has_wisd_will_threshold(alt_wid) || threshold_tactical {
                    2
                } else {
                    1
                };
                let choices = std::iter::once(orig_eqs.clone()).chain(
                    adapted_eqs
                        .into_iter()
                        .filter(|eq| eq != orig_eqs)
                        .take(adapted_cap),
                );
                let mut trial_inputs = self.best_inputs.clone();
                trial_inputs[slot_idx].apply_weapon_candidate(alt_wid);
                let mut local_sims = 0u32;
                let mut best_local: Option<(LoadoutScore, [String; 4])> = None;
                for eqs in choices {
                    let equips_unchanged = eqs == *orig_eqs;
                    trial_inputs[slot_idx].equip_ids = eqs.clone();
                    let panels = compute_squad_panels(&trial_inputs);
                    let Some(p) = &panels[slot_idx] else {
                        continue;
                    };
                    if !panel_satisfies_suit_constraint(
                        &trial_inputs[slot_idx],
                        p,
                        equips_unchanged,
                    ) || p.report.stance_id != req.hyp.stances[slot_idx]
                    {
                        continue;
                    }
                    let sq = req
                        .squad_template
                        .instantiate_with_roles(&panels, &req.hyp.roles);
                    local_sims += 1;
                    let sim = execute_program(
                        &sq,
                        req.target,
                        req.scenario,
                        req.horizon_ms,
                        req.controller_slot,
                        active_prog,
                    );
                    if let Some(sc) = score_real_sim_with(
                        req,
                        scoring,
                        &trial_inputs,
                        &sq,
                        active_prog,
                        &sim,
                        sched_ults,
                    ) && best_local.as_ref().is_none_or(|(prev, _)| sc > *prev)
                    {
                        best_local = Some((sc, eqs));
                    }
                }
                (local_sims, slot_idx, alt_wid.clone(), best_local)
            });

            let mut best_move: Option<(LoadoutScore, usize, String, [String; 4])> = None;
            for (local_sims, slot_idx, alt_wid, local_res) in evals {
                *self.sims_counter += local_sims;
                if let Some((sc, eqs)) = local_res
                    && best_move.as_ref().is_none_or(|(prev, _, _, _)| sc > *prev)
                {
                    best_move = Some((sc, slot_idx, alt_wid, eqs));
                }
            }

            if let Some((sc, slot_idx, alt_wid, eqs)) = best_move {
                self.best_inputs[slot_idx].apply_weapon_candidate(&alt_wid);
                self.best_inputs[slot_idx].equip_ids = eqs;
                self.best_score = sc;
                any_changed = true;
            } else {
                // Fallback if every candidate failed stance check: force first spare alternative
                // so copy limits are still strictly honored.
                let (slot_idx, alt_wid) = candidates[0].clone();
                self.best_inputs[slot_idx].apply_weapon_candidate(&alt_wid);
                any_changed = true;
            }
        }
        any_changed
    }

    /// Last-resort fallback after gear, weapon, and consumable optimization have
    /// tried to satisfy the full original program. Never runs if the incumbent
    /// loadout already completed the full un-sanitized program.
    fn fallback_sanitize_if_blocked(&mut self, rebalance_ascent_passes: usize) -> bool {
        if self.scoring.exact_program
            || matches!(self.best_score, LoadoutScore::Complete { .. })
            || matches!(self.incumbent_score, Some(LoadoutScore::Complete { .. }))
        {
            return false;
        }
        let panels = compute_squad_panels(&self.best_inputs);
        let squad = self
            .req
            .squad_template
            .instantiate_with_roles(&panels, &self.req.hyp.roles);
        *self.sims_counter += 1;
        let check = execute_program(
            &squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
        );
        if !check.any_blocked {
            return false;
        }
        let mut sens = [SlotDamageSensitivity::default(); 4];
        *self.sims_counter += 1;
        let (program, sim) = sanitize_candidate_with_sensitivity(
            &squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            std::mem::take(&mut self.active_prog),
            &mut sens,
        );
        self.active_prog = program;
        self.sched_ults = scheduled_ults_for(&squad, &self.active_prog);
        if let Some(sc) = self.score_real_sim(
            &self.best_inputs,
            &squad,
            &self.active_prog,
            &sim,
            &self.sched_ults,
        ) {
            self.best_score = sc;
        }
        self.refresh_from_sim(&squad, &sim, &sens);
        if rebalance_ascent_passes > 0 && self.req.gear_scope != GearScope::LockedOnly {
            self.run_coordinate_ascent_passes(rebalance_ascent_passes, 1);
        }
        true
    }

    fn finish_consumables_and_rebalance(
        &mut self,
        already_optimized: bool,
        budget: ConsumableBudget,
        rebalance_gear: bool,
    ) {
        let consumables_changed = !already_optimized && self.optimize_consumables(budget);
        if rebalance_gear && consumables_changed {
            self.refresh_sensitivities();
            self.run_coordinate_ascent_passes(1, 2);
        }
    }

    fn finalize_and_validate(mut self, trim_consumables: bool) -> LoadoutOptOutcome {
        if self.enforce_weapon_copy_limits() && self.req.gear_scope != GearScope::LockedOnly {
            self.refresh_sensitivities();
            self.run_coordinate_ascent_passes(1, 1);
        }
        if trim_consumables {
            self.trim_redundant_consumables();
        }
        let fin_panels = compute_squad_panels(&self.best_inputs);
        let fin_sq = self
            .req
            .squad_template
            .instantiate_with_roles(&fin_panels, &self.req.hyp.roles);
        *self.sims_counter += 1;
        let fin_sim = execute_program(
            &fin_sq,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
        );
        let sched_ults = scheduled_ults_for(&fin_sq, &self.active_prog);
        let score = self.score_real_sim(
            &self.best_inputs,
            &fin_sq,
            &self.active_prog,
            &fin_sim,
            &sched_ults,
        );
        if let Some(incumbent) = self.incumbent_score
            && Some(incumbent) > score
        {
            let metric = match incumbent {
                LoadoutScore::Complete { damage_rate, .. } => damage_rate,
                LoadoutScore::Incomplete { damage_rate, .. } => damage_rate * 0.25,
            };
            return (
                self.req.incumbent_loadout.to_vec(),
                self.req.raw_program.to_vec(),
                metric,
            );
        }
        if !self.scoring.exact_program && fin_sim.any_blocked {
            let (clean_p, clean_s) = sanitize_candidate_via_dry_run(
                &fin_sq,
                self.req.target,
                self.req.scenario,
                self.req.horizon_ms,
                self.req.controller_slot,
                self.active_prog,
            );
            let metric = self
                .req
                .scenario
                .primary_metric(clean_s.world.total_damage, clean_s.world.clock.elapsed_ms);
            return (self.best_inputs, clean_p, metric * 0.25);
        }
        (
            self.best_inputs,
            self.active_prog,
            screen_score(self.req.scenario, score, &fin_sim),
        )
    }
}

pub(super) fn screen_loadout(
    req: &LoadoutOptRequest<'_>,
    sims_counter: &mut u32,
) -> (LoadoutOptOutcome, bool) {
    let PreparedLoadout {
        mut state,
        init_sq,
        init_sim,
        mut borrowed_charge_weapon,
    } = match LoadoutState::prepare(
        req,
        ScoringPolicy {
            exact_program: false,
            raw_complete_metric: false,
        },
        SeedMode::Cold,
        sims_counter,
    ) {
        PrepareResult::EarlyDone(out) => return (out, false),
        PrepareResult::Ready(prep) => *prep,
    };

    let optimized = state.recover_blocked_with_consumables(
        &init_sq,
        &init_sim,
        ConsumableBudget::Compact,
        req.gear_scope == GearScope::LockedOnly,
    );
    if req.gear_scope == GearScope::LockedOnly {
        if !optimized {
            state.optimize_consumables(ConsumableBudget::Compact);
        }
        state.fallback_sanitize_if_blocked(0);
        return (state.finalize_and_validate(false), false);
    }

    state.run_coordinate_ascent_passes(1, 1);
    if req.gear_scope == GearScope::WeaponsAndEquips
        && !matches!(state.best_score, LoadoutScore::Complete { .. })
    {
        state.refresh_sensitivities();
        if state.upgrade_weapons_pass(false) {
            borrowed_charge_weapon = true;
            state.refresh_sensitivities();
            state.run_coordinate_ascent_passes(1, 1);
        }
    }
    state.finish_consumables_and_rebalance(optimized, ConsumableBudget::Compact, false);
    if state.fallback_sanitize_if_blocked(1) && req.auto_consumables {
        state.optimize_consumables(ConsumableBudget::Compact);
    }
    (state.finalize_and_validate(false), borrowed_charge_weapon)
}

pub(super) fn optimize_full_loadout(
    req: &LoadoutOptRequest<'_>,
    warm_start: bool,
    sims_counter: &mut u32,
) -> (LoadoutOptOutcome, bool) {
    let seed_mode = if warm_start {
        SeedMode::WarmReuse
    } else {
        SeedMode::Cold
    };
    let budget = if warm_start {
        ConsumableBudget::CompactIfComplete
    } else {
        ConsumableBudget::Full
    };
    let PreparedLoadout {
        mut state,
        init_sq,
        init_sim,
        mut borrowed_charge_weapon,
    } = match LoadoutState::prepare(
        req,
        ScoringPolicy {
            exact_program: false,
            raw_complete_metric: false,
        },
        seed_mode,
        sims_counter,
    ) {
        PrepareResult::EarlyDone(out) => return (out, false),
        PrepareResult::Ready(prep) => *prep,
    };

    let optimized = state.recover_blocked_with_consumables(&init_sq, &init_sim, budget, true);
    if req.gear_scope == GearScope::LockedOnly {
        if !optimized {
            state.optimize_consumables(budget);
        }
        state.fallback_sanitize_if_blocked(0);
        return (state.finalize_and_validate(true), false);
    }

    let defer_ascent = req.auto_consumables && !optimized && !warm_start;
    let ascent_passes = if warm_start || defer_ascent { 1 } else { 2 };
    state.run_coordinate_ascent_passes(ascent_passes, 2);

    if req.gear_scope == GearScope::WeaponsAndEquips
        && ((!warm_start && borrowed_charge_weapon)
            || !matches!(state.best_score, LoadoutScore::Complete { .. }))
    {
        state.refresh_sensitivities();
        if state.upgrade_weapons_pass(false) {
            borrowed_charge_weapon = true;
            state.refresh_sensitivities();
            state.run_coordinate_ascent_passes(2, 2);
            state.run_hill_climb();
        }
    }

    state.finish_consumables_and_rebalance(optimized, budget, true);
    if state.fallback_sanitize_if_blocked(1) && req.auto_consumables {
        state.optimize_consumables(budget);
    }
    (state.finalize_and_validate(true), borrowed_charge_weapon)
}

pub(super) fn polish_equips(
    req: &LoadoutOptRequest<'_>,
    sims_counter: &mut u32,
) -> LoadoutOptOutcome {
    let PreparedLoadout {
        mut state,
        init_sq,
        init_sim,
        ..
    } = match LoadoutState::prepare(
        req,
        ScoringPolicy {
            exact_program: false,
            raw_complete_metric: true,
        },
        SeedMode::WarmOnly,
        sims_counter,
    ) {
        PrepareResult::EarlyDone(out) => return out,
        PrepareResult::Ready(prep) => *prep,
    };

    let optimized =
        state.recover_blocked_with_consumables(&init_sq, &init_sim, ConsumableBudget::Full, true);
    if req.gear_scope == GearScope::LockedOnly {
        if !optimized {
            state.optimize_consumables(ConsumableBudget::Full);
        }
        return state.finalize_and_validate(false);
    }

    state.run_hill_climb();
    state.finalize_and_validate(false)
}

pub(super) fn upgrade_weapons(
    req: &LoadoutOptRequest<'_>,
    recheck_only: bool,
    sims_counter: &mut u32,
) -> LoadoutOptOutcome {
    let PreparedLoadout {
        mut state,
        init_sq,
        init_sim,
        ..
    } = match LoadoutState::prepare(
        req,
        ScoringPolicy {
            exact_program: false,
            raw_complete_metric: false,
        },
        SeedMode::WarmOnly,
        sims_counter,
    ) {
        PrepareResult::EarlyDone(out) => return out,
        PrepareResult::Ready(prep) => *prep,
    };

    let budget = ConsumableBudget::CompactIfComplete;
    let optimized = state.recover_blocked_with_consumables(&init_sq, &init_sim, budget, true);
    if req.gear_scope == GearScope::LockedOnly {
        if !optimized {
            state.optimize_consumables(budget);
        }
        return state.finalize_and_validate(true);
    }

    let mut weapons_upgraded = false;
    if req.gear_scope == GearScope::WeaponsAndEquips && state.upgrade_weapons_pass(recheck_only) {
        weapons_upgraded = true;
        state.refresh_sensitivities();
        let post_wpn_ascent = if req.auto_consumables && !recheck_only {
            1
        } else {
            2
        };
        state.run_coordinate_ascent_passes(post_wpn_ascent, 2);
        if !req.auto_consumables || recheck_only {
            state.run_hill_climb();
        }
        if recheck_only {
            state.refresh_sensitivities();
            state.upgrade_weapons_pass(true);
        }
    }
    if !weapons_upgraded
        && loadout_satisfies_weapon_copy_limits(&state.best_inputs, req.weapon_copy_limits)
        && state.incumbent_score <= Some(state.best_score)
    {
        return (
            state.best_inputs,
            state.active_prog,
            screen_score(req.scenario, Some(state.best_score), &init_sim),
        );
    }

    state.finish_consumables_and_rebalance(optimized, budget, true);
    state.finalize_and_validate(true)
}

pub(super) fn optimize_exact_program(
    req: &LoadoutOptRequest<'_>,
    sims_counter: &mut u32,
) -> LoadoutOptOutcome {
    let PreparedLoadout {
        mut state,
        init_sq,
        init_sim,
        ..
    } = match LoadoutState::prepare(
        req,
        ScoringPolicy {
            exact_program: true,
            raw_complete_metric: false,
        },
        SeedMode::ColdExact,
        sims_counter,
    ) {
        PrepareResult::EarlyDone(out) => return out,
        PrepareResult::Ready(prep) => *prep,
    };

    let budget = ConsumableBudget::Full;
    let optimized = state.recover_blocked_with_consumables(&init_sq, &init_sim, budget, true);
    if req.gear_scope == GearScope::LockedOnly {
        if !optimized {
            state.optimize_consumables(budget);
        }
        return state.finalize_and_validate(true);
    }

    let defer_hill_climb = req.auto_consumables && !optimized;
    state.run_coordinate_ascent_passes(if defer_hill_climb { 1 } else { 2 }, 2);
    if !defer_hill_climb {
        state.run_hill_climb();
    }

    if req.gear_scope == GearScope::WeaponsAndEquips {
        state.refresh_sensitivities();
        if state.upgrade_weapons_pass(false) {
            state.refresh_sensitivities();
            state.run_coordinate_ascent_passes(2, 2);
            state.run_hill_climb();
        }
    }

    state.finish_consumables_and_rebalance(optimized, budget, true);
    if defer_hill_climb {
        state.run_hill_climb();
    }
    state.finalize_and_validate(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{
        CombatSolveRequest, CueConditionKind, InstructionActionKind, RoleIntent, SectionKind,
        TargetInput,
    };
    use crate::plan::solve::context::SolveContext;

    fn test_slot(
        op_name: &str,
        weapon_id: Option<&str>,
        role_intent: RoleIntent,
    ) -> SlotLoadoutInput {
        let cat = &*CATALOG;
        let op = cat
            .raw
            .operators
            .values()
            .find(|o| o.id == op_name || o.slug == op_name)
            .expect("operator exists");
        let wid = weapon_id.map(str::to_owned).unwrap_or_else(|| {
            cat.raw
                .weapons
                .values()
                .find(|w| w.weapon_type == op.weapon_type)
                .expect("weapon exists")
                .id
                .clone()
        });
        let eq0 = &cat.raw.t4_equips[cat.equips_by_part[0][0]].id;
        let eq1 = &cat.raw.t4_equips[cat.equips_by_part[1][0]].id;
        let eq2 = &cat.raw.t4_equips[cat.equips_by_part[2][0]].id;
        SlotLoadoutInput {
            operator_id: op.id.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: wid,
            weapon_level: 90,
            weapon_ranks: [9, 9, 9],
            weapon_pool: None,
            equip_ids: [eq0.clone(), eq1.clone(), eq2.clone(), eq2.clone()],
            equip_forge: 3,
            role_intent,
            weapon_locked: false,
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            equip_locked: [false; 4],
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }
    }

    #[test]
    fn m16_incumbent_weapon_outside_hypothesis_is_not_returned() {
        let cat = &*CATALOG;
        let kay_op = cat
            .raw
            .operators
            .values()
            .find(|o| o.id == "kay" || o.slug == "kay")
            .expect("kay exists");
        let non_jet_lance = cat
            .raw
            .weapons
            .values()
            .find(|w| w.weapon_type == kay_op.weapon_type && w.id != "wpn_lance_0011")
            .expect("non-JET lance exists")
            .id
            .clone();
        let squad = vec![
            test_slot("typhoeus", None, RoleIntent::Auto),
            test_slot("kay", Some(&non_jet_lance), RoleIntent::Auto),
        ];
        let req = CombatSolveRequest {
            squad,
            target: TargetInput::default(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 10.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        let ctx = SolveContext::build(&req).unwrap();
        let jet_hyp = ctx
            .hypotheses
            .iter()
            .find(|h| {
                h.universes[1]
                    .as_deref()
                    .is_some_and(|u| !u.weapon_ids.iter().any(|w| w == &non_jet_lance))
            })
            .expect("flex-to-core hypothesis excludes non-JET weapon");
        let allowed = &jet_hyp.universes[1].as_deref().unwrap().weapon_ids;
        let prog = vec![ProgramInstruction {
            slot: 0,
            operator_id: req.squad[0].operator_id.clone(),
            action: InstructionActionKind::Battle,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            form_id: None,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        }];
        let mut sims = 0;
        let ((chosen_inputs, _, _), _) = screen_loadout(
            &LoadoutOptRequest {
                incumbent_loadout: &req.squad,
                squad_template: &ctx.squad_template,
                hyp: jet_hyp,
                gear_scope: req.gear_scope,
                weapon_copy_limits: None,
                auto_consumables: false,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: ctx.horizon_ms,
                controller_slot: 0,
                raw_program: &prog,
                charge_cushion: 0.0,
            },
            &mut sims,
        );
        assert!(
            allowed.iter().any(|w| w == &chosen_inputs[1].weapon_id),
            "loadout_opt returned weapon {} outside hypothesis weapon_ids {:?}",
            chosen_inputs[1].weapon_id,
            allowed
        );
    }

    #[test]
    fn h9_gear_opt_rescues_energy_blocked_program_without_sanitizing_ult() {
        let squad = vec![test_slot("endministrator", None, RoleIntent::PrimaryCore)];
        let op_id = squad[0].operator_id.clone();
        let req = CombatSolveRequest {
            squad,
            target: TargetInput::default(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        let ctx = SolveContext::build(&req).unwrap();
        let hyp = &ctx.hypotheses[0];
        let base_panels = compute_squad_panels(&hyp.seed_inputs);
        let base_sq = ctx
            .squad_template
            .instantiate_with_roles(&base_panels, &hyp.roles);
        let max_eff = hyp.universes[0].as_deref().unwrap().charge_envelope.max_eff;
        let base_eff = base_sq[0].panel.report.ult_charge_eff;
        assert!(max_eff > base_eff + 0.10, "expected charge gear headroom");

        // Find a battle-cast count whose Ultimate is blocked at 0-charge baseline
        // yet feasible with real charge gear in this hypothesis.
        let mut target_prog = None;
        for battles in 4..=14 {
            let mut prog: Vec<ProgramInstruction> = (0..battles)
                .map(|r| ProgramInstruction {
                    slot: 0,
                    operator_id: op_id.clone(),
                    action: InstructionActionKind::Battle,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    form_id: None,
                    hold_kind: None,
                    hold_ms: None,
                    section: SectionKind::ChargeLoop,
                    loop_round: (r as u8) + 1,
                })
                .collect();
            prog.push(ProgramInstruction {
                slot: 0,
                operator_id: op_id.clone(),
                action: InstructionActionKind::Ultimate,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                form_id: None,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            });
            let sim_base = execute_program(
                &base_sq,
                &req.target,
                req.scenario,
                ctx.horizon_ms,
                0,
                &prog,
            );
            if !sim_base.any_blocked {
                continue;
            }
            let (sim_max, _) = probe_program_with_virtual_charge(
                &base_sq,
                &req.target,
                req.scenario,
                ctx.horizon_ms,
                0,
                &prog,
                [max_eff, 1.0, 1.0, 1.0],
            );
            if !sim_max.any_blocked {
                target_prog = Some(prog);
                break;
            }
        }
        let raw_prog = target_prog.expect("found charge-gear-gated program");
        let mut sims = 0;
        let ((chosen_inputs, out_prog, _), _) = optimize_full_loadout(
            &LoadoutOptRequest {
                incumbent_loadout: &req.squad,
                squad_template: &ctx.squad_template,
                hyp,
                gear_scope: req.gear_scope,
                weapon_copy_limits: None,
                auto_consumables: false,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: ctx.horizon_ms,
                controller_slot: 0,
                raw_program: &raw_prog,
                charge_cushion: 0.0,
            },
            false,
            &mut sims,
        );
        assert_eq!(
            out_prog.len(),
            raw_prog.len(),
            "H9: gear optimization must rescue the full original program instead of sanitizing away the Ultimate"
        );
        let panels = compute_squad_panels(&chosen_inputs);
        let sq = ctx
            .squad_template
            .instantiate_with_roles(&panels, &hyp.roles);
        let fin = execute_program(&sq, &req.target, req.scenario, ctx.horizon_ms, 0, &out_prog);
        assert!(
            !fin.any_blocked && sq[0].panel.report.ult_charge_eff > base_eff,
            "H9: rescued loadout must execute full program cleanly with supplied charge gear"
        );
    }

    #[test]
    fn weapon_pool_restricts_candidates_and_uses_per_weapon_progression() {
        let cat = &*CATALOG;
        let op = cat.resolve_operator("endministrator").unwrap();
        let mut same_type: Vec<&str> = cat
            .raw
            .weapons
            .values()
            .filter(|w| w.weapon_type == op.weapon_type)
            .map(|w| w.id.as_str())
            .collect();
        same_type.sort_unstable();
        assert!(same_type.len() >= 3);
        let unowned_start = same_type[0].to_owned();
        let low_owned = same_type[1].to_owned();
        let maxed_owned = same_type[2].to_owned();

        let mut slot = test_slot(
            "endministrator",
            Some(&unowned_start),
            RoleIntent::PrimaryCore,
        );
        slot.weapon_pool = Some(vec![
            crate::api::WeaponCandidateInput {
                weapon_id: low_owned.clone(),
                weapon_level: 1,
                weapon_ranks: [1, 1, 1],
            },
            crate::api::WeaponCandidateInput {
                weapon_id: maxed_owned.clone(),
                weapon_level: 90,
                weapon_ranks: [9, 9, 9],
            },
        ]);

        let resp = crate::solve(&CombatSolveRequest {
            squad: vec![slot],
            target: TargetInput::default(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 12.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            pinned_program: None,
            auto_consumables: false,
        });
        assert!(resp.ok && !resp.tiers.is_empty());
        let std_tier = resp
            .tiers
            .iter()
            .find(|t| t.tier == crate::api::TierKey::Standard)
            .unwrap();
        assert_eq!(
            std_tier.squad_loadout[0].weapon_id, maxed_owned,
            "solver must pick the maxed owned weapon from weapon_pool over unowned or Lv.1 owned weapons"
        );
    }

    #[test]
    fn weapon_pool_empty_falls_back_cleanly() {
        let mut slot = test_slot("endministrator", None, RoleIntent::PrimaryCore);
        slot.weapon_pool = Some(Vec::new());
        let resp = crate::solve(&CombatSolveRequest {
            squad: vec![slot],
            target: TargetInput::default(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 10.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            pinned_program: None,
            auto_consumables: false,
        });
        assert!(resp.ok && !resp.tiers.is_empty());
        assert!(!resp.tiers[0].squad_loadout[0].weapon_id.is_empty());
    }

    #[test]
    fn weapon_copy_limits_enforces_strict_global_mutex_across_same_type_slots() {
        let cat = &*CATALOG;
        let op0 = cat.resolve_operator("endministrator").unwrap();
        let op1 = cat.resolve_operator("chen_qianyu").unwrap();
        assert_eq!(op0.weapon_type, op1.weapon_type);
        let mut same_type: Vec<String> = cat
            .raw
            .weapons
            .values()
            .filter(|w| w.weapon_type == op0.weapon_type)
            .map(|w| w.id.clone())
            .collect();
        same_type.sort();
        // Pick two distinct 6-star / high-tier weapons of this weapon type.
        let top_wpn = op0
            .recommended_weapons
            .first()
            .cloned()
            .unwrap_or_else(|| same_type[0].clone());
        let alt_wpn = same_type.iter().find(|w| **w != top_wpn).cloned().unwrap();

        let pool = vec![
            crate::api::WeaponCandidateInput {
                weapon_id: top_wpn.clone(),
                weapon_level: 90,
                weapon_ranks: [9, 9, 9],
            },
            crate::api::WeaponCandidateInput {
                weapon_id: alt_wpn.clone(),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
            },
        ];

        // Start BOTH slots on the same 1-copy weapon so incumbent itself violates the limit.
        let mut s0 = test_slot("endministrator", Some(&top_wpn), RoleIntent::PrimaryCore);
        s0.weapon_pool = Some(pool.clone());
        let mut s1 = test_slot("chen_qianyu", Some(&top_wpn), RoleIntent::SubCore);
        s1.weapon_pool = Some(pool);

        let mut limits = std::collections::BTreeMap::new();
        limits.insert(top_wpn.clone(), 1);
        limits.insert(alt_wpn.clone(), 2);

        let resp = crate::solve(&CombatSolveRequest {
            squad: vec![s0, s1],
            target: TargetInput::default(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 12.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: Some(limits),
            derived_policies: Vec::new(),
            pinned_program: None,
            auto_consumables: false,
        });
        assert!(resp.ok && !resp.tiers.is_empty());
        for tier in &resp.tiers {
            let top_count = tier
                .squad_loadout
                .iter()
                .filter(|g| g.weapon_id == top_wpn)
                .count();
            assert!(
                top_count <= 1,
                "tier {:?} exceeded copy limit 1 for {top_wpn}: {:?}",
                tier.tier,
                tier.squad_loadout
                    .iter()
                    .map(|g| g.weapon_id.as_str())
                    .collect::<Vec<_>>()
            );
            for g in &tier.squad_loadout {
                assert!(
                    g.weapon_id == top_wpn || g.weapon_id == alt_wpn,
                    "tier {:?} picked weapon {} outside pool",
                    tier.tier,
                    g.weapon_id
                );
            }
        }
    }
}
