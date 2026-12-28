use crate::combat::api::{
    Elem, InstructionActionKind, MasteryHighlight, MasteryTier, OperatorMasteryPriorityReport,
    ProgramInstruction, ScenarioMode, SkillMasteryEntryReport, SkillSlotKey, SlotLoadoutInput,
    TargetInput, TierKey,
};
use crate::combat::catalog::{CATALOG, CatalogOperator};
use crate::combat::engine::scheduler::{SimulationResult, execute_program};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{
    CompileView, MoveList, ScenarioRequirements, StartView, compile_discovered_kit,
};
use crate::combat::report::energy::program_charge_reports;

fn compiled_combo_base_cd_sec(slot: &SquadSlotStatic, slot0_elem: Elem) -> Option<f64> {
    let st = slot.kit.initial_state(StartView { hot_start: false });
    let view = slot.probe_world_view(slot.slot, slot0_elem);
    let mut moves = MoveList::default();
    slot.kit.describe_moves(&st, view, &mut moves);
    moves
        .iter()
        .find(|m| m.action() == InstructionActionKind::Combo)
        .map(|m| (m.cd_ms as f64) / 1000.0)
}

const SKILL_META: [(SkillSlotKey, u8); 4] = [
    (SkillSlotKey::Attack, 0),
    (SkillSlotKey::Battle, 2),
    (SkillSlotKey::Combo, 1),
    (SkillSlotKey::Ultimate, 3),
];

fn recompile_slot_with_skills(
    base_slot: &SquadSlotStatic,
    elite: u8,
    potential: u8,
    skill_levels: [u8; 4],
) -> SquadSlotStatic {
    let Some(cat_op) = CATALOG.resolve_operator(base_slot.operator_id) else {
        return base_slot.clone();
    };
    let kit = compile_discovered_kit(
        base_slot.panel.op_idx,
        CompileView {
            op: cat_op,
            elite,
            potential: potential.min(5),
            skill_levels,
            wisd: base_slot.panel.stance_attrs.0,
            will: base_slot.panel.stance_attrs.1,
        },
    );
    let (_, _, _, _, plunge_mult, atk_is_phys) = cat_op.standard_attack_compile(skill_levels[0]);
    let plunge_elem = if atk_is_phys {
        Elem::Physical
    } else {
        cat_op.element
    };
    let mut cloned = base_slot.clone();
    cloned.kit = kit;
    cloned.finisher_mult = cat_op.finisher_mult(skill_levels[0]);
    cloned.plunge_mult = plunge_mult;
    cloned.plunge_elem = plunge_elem;
    cloned
}

struct CatalogSkillDeltaInfo {
    cd_9: f64,
    cd_12: f64,
    has_sp_gain_delta: bool,
    has_utility_or_growth: bool,
    highlights: Vec<MasteryHighlight>,
}

fn inspect_catalog_mastery_delta(
    cat_op: &CatalogOperator,
    slot: SkillSlotKey,
    is_wisd_dominant: bool,
) -> CatalogSkillDeltaInfo {
    let cd_9 = cat_op.skill_cd(slot, 9);
    let cd_12 = cat_op.skill_cd(slot, 12);
    let cd_reduced = cd_9 - cd_12 >= 0.45;

    let entry = cat_op.skills.get(slot);
    let mut highlights: Vec<MasteryHighlight> = Vec::new();
    if cd_reduced {
        highlights.push(MasteryHighlight::CooldownReduced {
            from_sec: cd_9,
            to_sec: cd_12,
        });
    }

    let mut has_sp_gain_delta = false;
    let mut has_any_bb_delta = cd_reduced;
    let mut added_pool = false;
    let mut added_vuln = false;
    let mut added_amp = false;
    let mut added_sp = false;
    let mut added_crit = false;
    let mut added_react = false;

    for sub in &entry.sub_skills {
        if sub.levels.len() < 12 {
            continue;
        }
        let b9 = &sub.levels[8];
        let b12 = &sub.levels[11];
        for (k, &v12) in b12 {
            let kl = k.as_str();
            if (kl.ends_with("_wisd") && !is_wisd_dominant)
                || (kl.ends_with("_will") && is_wisd_dominant)
            {
                continue;
            }
            let v9 = b9.get(k).copied().unwrap_or(v12);
            if (v12 - v9).abs() <= 1e-6 {
                continue;
            }
            has_any_bb_delta = true;
            if kl == "ink_damage_rate" && !added_pool {
                added_pool = true;
                highlights.push(MasteryHighlight::DamagePoolRate {
                    from_pct: v9 * 100.0,
                    to_pct: v12 * 100.0,
                });
            } else if matches!(
                kl,
                "spell_vulnerable_4stack"
                    | "spell_vulnerable_rate"
                    | "rate_spellvulnerable_02"
                    | "max_spell_vul_will"
                    | "rate_vul_base"
                    | "vulnerable_scale"
                    | "vulnerable_physical"
                    | "phy_resist_down"
                    | "pulse_resist_down_rate"
            ) && !added_vuln
            {
                added_vuln = true;
                highlights.push(MasteryHighlight::VulnOrShred {
                    from_pct: v9.abs() * 100.0,
                    to_pct: v12.abs() * 100.0,
                });
            } else if matches!(
                kl,
                "enhance_final"
                    | "wisd_max"
                    | "will_max"
                    | "physical_enhance2"
                    | "atk_up_per_conduct"
                    | "atk_up"
            ) && !added_amp
            {
                added_amp = true;
                highlights.push(MasteryHighlight::BuffRate {
                    from_pct: v9 * 100.0,
                    to_pct: v12 * 100.0,
                });
            } else if matches!(
                kl,
                "atb_display" | "atb_final" | "atb_4" | "atb4" | "atb" | "atb_return_wisd"
            ) && !added_sp
            {
                added_sp = true;
                has_sp_gain_delta = true;
                highlights.push(MasteryHighlight::SpGain {
                    from_val: v9,
                    to_val: v12,
                });
            } else if matches!(kl, "crit_increase_rate" | "crit_damage_increase_rate")
                && !added_crit
            {
                added_crit = true;
                highlights.push(MasteryHighlight::CritScaling);
            } else if matches!(
                kl,
                "crush_multi"
                    | "enchence_burst_damage_rate"
                    | "persistent_naturalburst_increase"
                    | "originum_ult_break_scale"
            ) && !added_react
            {
                added_react = true;
                highlights.push(MasteryHighlight::ReactionMultiplier);
            }
        }
    }

    if highlights.is_empty() {
        highlights.push(MasteryHighlight::MultiplierScaling);
    } else if highlights.len() > 2 {
        highlights.truncate(2);
    }

    CatalogSkillDeltaInfo {
        cd_9,
        cd_12,
        has_sp_gain_delta,
        has_utility_or_growth: has_any_bb_delta,
        highlights,
    }
}

#[inline]
fn sim_elapsed_dps(sim: &SimulationResult) -> f64 {
    let sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
    sim.world.total_damage / sec
}

#[inline]
fn sim_slot_damage(sim: &SimulationResult, dense_idx: usize) -> f64 {
    sim.world
        .slot(dense_idx)
        .map(|s| s.stats.direct_damage + s.stats.reaction_damage + s.stats.true_damage)
        .unwrap_or(0.0)
}

#[inline]
fn total_ult_and_combo_casts(sim: &SimulationResult) -> (u32, u32) {
    sim.world.active_slots().iter().fold((0, 0), |(u, c), s| {
        (u + s.stats.ult_casts, c + s.stats.combo_casts)
    })
}

struct MasteryRefBaseline<'a> {
    ref_sim: &'a SimulationResult,
    ref_any_deficit: bool,
    ref_team_dps: f64,
    ref_ult_casts_total: u32,
    ref_combo_casts_total: u32,
    slot0_elem: Elem,
}

#[derive(Clone, Copy)]
struct ComboCdAlignment {
    eff_combo_9: f64,
    eff_combo_12: f64,
    cd_reduced: bool,
    orig_cdr: f64,
    aligned_cdr: f64,
}

impl ComboCdAlignment {
    fn compute(
        saved_slot: &SquadSlotStatic,
        all9_slot: &SquadSlotStatic,
        cat_op: &CatalogOperator,
        slot0_elem: Elem,
        is_wisd_dominant: bool,
    ) -> Self {
        let eff_combo_9 = compiled_combo_base_cd_sec(all9_slot, slot0_elem)
            .unwrap_or_else(|| {
                inspect_catalog_mastery_delta(cat_op, SkillSlotKey::Combo, is_wisd_dominant)
                    .cd_9
                    .max(1.5)
            })
            .max(1.5);
        let eff_combo_12 = compiled_combo_base_cd_sec(saved_slot, slot0_elem)
            .unwrap_or_else(|| {
                inspect_catalog_mastery_delta(cat_op, SkillSlotKey::Combo, is_wisd_dominant)
                    .cd_12
                    .max(1.5)
            })
            .max(1.5);
        let orig_cdr = saved_slot.panel.report.combo_cd_reduction;
        Self {
            eff_combo_9,
            eff_combo_12,
            cd_reduced: eff_combo_9 - eff_combo_12 >= 0.45,
            orig_cdr,
            aligned_cdr: (1.0 - (1.0 - orig_cdr) * (eff_combo_12 / eff_combo_9) + 1e-4)
                .clamp(0.0, 0.85),
        }
    }
}

struct OperatorMasteryEval<'a> {
    ctx: &'a MasteryPriorityCtx<'a>,
    base: &'a MasteryRefBaseline<'a>,
    saved_slot: &'a SquadSlotStatic,
    inp: &'a SlotLoadoutInput,
    dense_idx: usize,
    cd_align: ComboCdAlignment,
}

impl OperatorMasteryEval<'_> {
    fn eval_downgraded(
        &self,
        m3_squad: &mut [SquadSlotStatic],
        skill_levels: [u8; 4],
        allow_cd_alignment: bool,
    ) -> (SimulationResult, f64, bool) {
        m3_squad[self.dense_idx] = recompile_slot_with_skills(
            self.saved_slot,
            self.inp.elite.max(4),
            self.inp.potential,
            skill_levels,
        );
        let mut sim = execute_program(
            m3_squad,
            self.ctx.target,
            self.ctx.scenario,
            self.ctx.horizon_combat_ms,
            self.ctx.controller_slot,
            self.ctx.program,
        );
        let (raw_ults, raw_combos) = total_ult_and_combo_casts(&sim);
        let prompt_miss = allow_cd_alignment
            && ((!self.base.ref_sim.any_blocked && sim.any_blocked)
                || raw_ults < self.base.ref_ult_casts_total
                || raw_combos < self.base.ref_combo_casts_total);

        let mut extra_wait_sec = 0.0_f64;
        if prompt_miss {
            let ref_slot_combos = self.base.ref_sim.world.active_slots()[self.dense_idx]
                .stats
                .combo_casts;
            let raw_slot_combos = sim.world.active_slots()[self.dense_idx].stats.combo_casts;
            let tight_waits = ref_slot_combos.saturating_sub(raw_slot_combos).max(1) as f64;
            extra_wait_sec = tight_waits
                * (self.cd_align.eff_combo_9 - self.cd_align.eff_combo_12).max(0.0)
                * (1.0 - self.cd_align.orig_cdr).max(0.1);
            let mut aligned = recompile_slot_with_skills(
                self.saved_slot,
                self.inp.elite.max(4),
                self.inp.potential,
                skill_levels,
            );
            aligned.panel.report.combo_cd_reduction = self.cd_align.aligned_cdr;
            m3_squad[self.dense_idx] = aligned;
            sim = execute_program(
                m3_squad,
                self.ctx.target,
                self.ctx.scenario,
                self.ctx.horizon_combat_ms,
                self.ctx.controller_slot,
                self.ctx.program,
            );
        }
        (sim, extra_wait_sec, prompt_miss)
    }
}

fn cluster_skill_tiers(
    raw_scores: &[f64; 4],
    active_utility: &[bool; 4],
    saved_slot: &SquadSlotStatic,
    entries: &mut [SkillMasteryEntryReport],
) -> Vec<Vec<SkillSlotKey>> {
    let mut active_indices: Vec<usize> = (0..4).filter(|&i| raw_scores[i] >= 0.35).collect();
    if active_indices.is_empty()
        && saved_slot
            .kit
            .scenario_requirements()
            .contains(ScenarioRequirements::DEFENSIVE_OR_HEALER)
    {
        active_indices = (1..4).filter(|&i| active_utility[i]).collect();
    }
    active_indices.sort_by(|&a, &b| {
        raw_scores[b]
            .total_cmp(&raw_scores[a])
            .then_with(|| SKILL_META[b].1.cmp(&SKILL_META[a].1))
    });

    let mut tier_groups_idx: Vec<Vec<usize>> = Vec::new();
    for sk_i in active_indices {
        let s_cur = raw_scores[sk_i];
        if let Some(last_group) = tier_groups_idx.last_mut() {
            let s_lead = raw_scores[last_group[0]];
            let s_prev = raw_scores[*last_group.last().unwrap()];
            let rel_to_lead = if s_lead > 1e-6 { s_cur / s_lead } else { 1.0 };
            let rel_to_prev = if s_prev > 1e-6 { s_cur / s_prev } else { 1.0 };
            let abs_gap = s_lead - s_cur;
            let is_tied = (s_lead <= 1e-6 && s_cur <= 1e-6)
                || (rel_to_lead >= 0.75 && rel_to_prev >= 0.75)
                || (abs_gap <= 0.35 && rel_to_lead >= 0.62);
            if is_tied {
                last_group.push(sk_i);
                continue;
            }
        }
        tier_groups_idx.push(vec![sk_i]);
    }

    let mut tier_groups: Vec<Vec<SkillSlotKey>> = Vec::with_capacity(tier_groups_idx.len());
    for (g_idx, group) in tier_groups_idx.iter().enumerate() {
        let rank = (g_idx + 1).min(3) as u8;
        let tier = match rank {
            1 => MasteryTier::Primary,
            2 => MasteryTier::Secondary,
            _ => MasteryTier::Optional,
        };
        let slots: Vec<SkillSlotKey> = group
            .iter()
            .map(|&sk_i| {
                entries[sk_i].rank = rank;
                entries[sk_i].tier = tier;
                SKILL_META[sk_i].0
            })
            .collect();
        tier_groups.push(slots);
    }
    tier_groups
}

fn evaluate_operator_mastery(
    ctx: &MasteryPriorityCtx<'_>,
    base: &MasteryRefBaseline<'_>,
    m3_squad: &mut [SquadSlotStatic],
    dense_idx: usize,
) -> Option<OperatorMasteryPriorityReport> {
    let saved_slot = m3_squad[dense_idx].clone();
    let f_slot = saved_slot.slot;
    let inp = &ctx.chosen_inputs[f_slot as usize];
    let cat_op = CATALOG.resolve_operator(saved_slot.operator_id)?;

    let ref_stats = &base.ref_sim.world.active_slots()[dense_idx].stats;
    let casts_by_sk: [u32; 4] = [
        ref_stats.attack_chains + ref_stats.plunge_casts,
        ref_stats.battle_casts,
        ref_stats.combo_casts,
        ref_stats.ult_casts,
    ];
    let ref_pers_dmg = sim_slot_damage(base.ref_sim, dense_idx);
    let is_wisd_dominant = saved_slot.panel.stance_attrs.0 >= saved_slot.panel.stance_attrs.1;
    let all9_slot =
        recompile_slot_with_skills(&saved_slot, inp.elite.max(4), inp.potential, [9, 9, 9, 9]);
    let cd_align = ComboCdAlignment::compute(
        &saved_slot,
        &all9_slot,
        cat_op,
        base.slot0_elem,
        is_wisd_dominant,
    );
    let eval = OperatorMasteryEval {
        ctx,
        base,
        saved_slot: &saved_slot,
        inp,
        dense_idx,
        cd_align,
    };

    // Evaluate all-Lv.9 on this operator for `full_m3_team_gain_pct`.
    let (all9_sim, all9_extra_wait, _) =
        eval.eval_downgraded(m3_squad, [9, 9, 9, 9], cd_align.cd_reduced);
    let all9_el_sec = (all9_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0 + all9_extra_wait;
    let all9_dps = all9_sim.world.total_damage / all9_el_sec;
    let full_m3_team_gain_pct = if all9_dps > 1e-6 {
        (((base.ref_team_dps - all9_dps) / all9_dps) * 100.0).max(0.0)
    } else {
        0.0
    };

    let mut raw_scores = [0.0_f64; 4];
    let mut active_utility = [false; 4];
    let mut entries: Vec<SkillMasteryEntryReport> = Vec::with_capacity(4);

    for (sk_i, &(sk_key, _)) in SKILL_META.iter().enumerate() {
        let casts = casts_by_sk[sk_i];
        let delta_info = inspect_catalog_mastery_delta(cat_op, sk_key, is_wisd_dominant);
        let cd_reduced = delta_info.cd_9 - delta_info.cd_12 >= 0.45;
        let mut test_levels = [12u8, 12, 12, 12];
        test_levels[sk_i] = 9;

        // Partial chains and passive effects can scale without a completed
        // chain or button press. Measure the downgrade before deciding use.
        let (drop_sim, extra_cd_wait_sec, had_combo_cd_prompt_miss) =
            eval.eval_downgraded(m3_squad, test_levels, sk_i == 2 && cd_reduced);
        let drop_el_sec =
            (drop_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0 + extra_cd_wait_sec;
        let drop_dps = drop_sim.world.total_damage / drop_el_sec;
        let drop_pers = sim_slot_damage(&drop_sim, dense_idx);
        let team_gain = if drop_dps > 1e-6 {
            (((base.ref_team_dps - drop_dps) / drop_dps) * 100.0).max(0.0)
        } else {
            0.0
        };
        let pers_gain = if drop_pers > 1e-6 {
            (((ref_pers_dmg - drop_pers) / drop_pers) * 100.0).max(0.0)
        } else {
            0.0
        };

        let drop_charge = program_charge_reports(
            m3_squad,
            &drop_sim.world,
            ctx.program,
            ctx.scenario,
            TierKey::Standard.charge_cushion(),
            ctx.require_primary_ult_closure,
        );
        let drop_any_deficit = drop_charge.iter().any(|c| c.status.is_shortfall());
        let (drop_ults, drop_combos) = total_ult_and_combo_casts(&drop_sim);
        let breaks_rotation = (!base.ref_sim.any_blocked && drop_sim.any_blocked)
            || (!base.ref_any_deficit && drop_any_deficit)
            || drop_ults < base.ref_ult_casts_total
            || drop_combos < base.ref_combo_casts_total;

        let used = casts > 0 || team_gain > 0.0 || pers_gain > 0.0 || breaks_rotation;
        let mut score = if used && (cd_reduced || delta_info.has_sp_gain_delta) {
            team_gain.max(0.42)
        } else {
            team_gain
        };
        if breaks_rotation {
            score = score.max(4.5) + 2.5;
        }
        raw_scores[sk_i] = score;
        active_utility[sk_i] = used && delta_info.has_utility_or_growth;

        entries.push(SkillMasteryEntryReport {
            skill_slot: sk_key,
            tier: MasteryTier::Defer,
            rank: 0,
            casts,
            team_dps_gain_pct: team_gain,
            personal_gain_pct: pers_gain,
            is_threshold_critical: breaks_rotation,
            tight_cd_savings: had_combo_cd_prompt_miss && !breaks_rotation,
            highlights: if used {
                delta_info.highlights
            } else {
                vec![MasteryHighlight::Unused { slot: sk_key }]
            },
        });
    }

    // Restore slot back to `[12, 12, 12, 12]` for subsequent squad slots.
    m3_squad[dense_idx] = saved_slot.clone();

    let tier_groups = cluster_skill_tiers(&raw_scores, &active_utility, &saved_slot, &mut entries);
    let [e0, e1, e2, e3]: [SkillMasteryEntryReport; 4] =
        entries.try_into().expect("always 4 skill mastery entries");

    Some(OperatorMasteryPriorityReport {
        slot: f_slot,
        operator_id: saved_slot.operator_id.to_string(),
        tier_groups,
        full_m3_team_gain_pct,
        skills: [e0, e1, e2, e3],
    })
}

pub struct MasteryPriorityCtx<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub chosen_inputs: &'a [SlotLoadoutInput],
    pub base_sim: &'a SimulationResult,
    pub require_primary_ult_closure: bool,
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_combat_ms: Option<u64>,
    pub controller_slot: u8,
    pub program: &'a [ProgramInstruction],
}

pub fn compute_squad_mastery_priorities(
    ctx: &MasteryPriorityCtx<'_>,
) -> Vec<OperatorMasteryPriorityReport> {
    if ctx.squad.is_empty() {
        return Vec::new();
    }

    let slot0_elem = ctx
        .squad
        .first()
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let all_already_m3 = ctx.squad.iter().all(|s| {
        ctx.chosen_inputs
            .get(s.slot as usize)
            .is_some_and(|inp| inp.skill_levels == [12, 12, 12, 12])
    });

    let mut m3_squad: Vec<SquadSlotStatic> = if all_already_m3 {
        ctx.squad.to_vec()
    } else {
        ctx.squad
            .iter()
            .map(|s| {
                let inp = &ctx.chosen_inputs[s.slot as usize];
                recompile_slot_with_skills(s, inp.elite.max(4), inp.potential, [12, 12, 12, 12])
            })
            .collect()
    };

    let owned_m3_sim = (!all_already_m3).then(|| {
        execute_program(
            &m3_squad,
            ctx.target,
            ctx.scenario,
            ctx.horizon_combat_ms,
            ctx.controller_slot,
            ctx.program,
        )
    });
    let ref_sim = owned_m3_sim.as_ref().unwrap_or(ctx.base_sim);

    let ref_charge = program_charge_reports(
        &m3_squad,
        &ref_sim.world,
        ctx.program,
        ctx.scenario,
        TierKey::Standard.charge_cushion(),
        ctx.require_primary_ult_closure,
    );
    let (ref_ult_casts_total, ref_combo_casts_total) = total_ult_and_combo_casts(ref_sim);
    let baseline = MasteryRefBaseline {
        ref_sim,
        ref_any_deficit: ref_charge.iter().any(|c| c.status.is_shortfall()),
        ref_team_dps: sim_elapsed_dps(ref_sim),
        ref_ult_casts_total,
        ref_combo_casts_total,
        slot0_elem,
    };

    let mut reports = Vec::with_capacity(ctx.squad.len());
    for dense_idx in 0..m3_squad.len() {
        if let Some(report) = evaluate_operator_mastery(ctx, &baseline, &mut m3_squad, dense_idx) {
            reports.push(report);
        }
    }
    reports
}
