use crate::combat::api::{
    ChargeStatusKind, Elem, InstructionActionKind, OperatorMasteryPriorityReport,
    ProgramInstruction, ScenarioMode, SkillMasteryEntryReport, SlotLoadoutInput, TargetInput,
};
use crate::combat::catalog::{CatalogOperator, CombatCatalogIndex, SkillSlotKey};
use crate::combat::engine::scheduler::{SimulationResult, execute_program};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{
    AllyWorldSummary, CompileView, MoveList, StartView, WorldView, compile_discovered_kit,
};
use crate::combat::plan::energy::compute_slot_charge_reports;

fn compiled_combo_base_cd_sec(slot: &SquadSlotStatic, slot0_elem: Elem) -> Option<f64> {
    let st = slot.kit.initial_state(StartView {
        slot: slot.slot,
        hot_start: false,
    });
    let view = WorldView {
        my_slot: slot.slot,
        controller_slot: slot.slot,
        slot0_elem,
        elapsed_ms: 0,
        combat_ms: 0,
        sp_milli: 200_000,
        my_energy_milli: slot.panel.ult_cost_milli,
        my_ult_cost_milli: slot.panel.ult_cost_milli,
        my_combo_cd_remain_ms: 0,
        my_ult_cd_remain_ms: 0,
        my_actor_busy_remain_ms: 0,
        runtime_wisd: slot.panel.report.wisd_val,
        runtime_will: slot.panel.report.will_val,
        runtime_crit_rate: slot.panel.report.crit_rate,
        runtime_arts_intensity: slot.panel.arts_intensity_f64,
        target_count: 1,
        target_inflict_elem: None,
        target_inflict_stacks: 0,
        target_last_arts_elem: None,
        target_break_stacks: 0,
        target_staggered: false,
        target_burning: false,
        target_conduct_level: 0,
        target_frozen: false,
        target_corrupt: false,
        extra_inflict_elem: None,
        extra_inflict_stacks: 0,
        extra_burning: false,
        extra_corrupt: false,
        target_fracture: false,
        target_immobilized: false,
        target_slowed: false,
        target_has_phys_vuln: false,
        target_entities_mask: 0,
        active_fields_mask: 0,
        allies: [AllyWorldSummary::default(); 4],
        target_has_damage_pool_owned_by_me: false,
        target_damage_pool_remain_ms: 0,
        active_combo_prompt: None,
        _marker: std::marker::PhantomData,
    };
    let mut moves = MoveList {
        items: Vec::with_capacity(6),
    };
    slot.kit.describe_moves(&st, view, &mut moves);
    moves
        .items
        .iter()
        .find(|m| m.action == InstructionActionKind::Combo)
        .and_then(|m| m.starts_combo_cd_ms)
        .map(|ms| (ms as f64) / 1000.0)
}

const SKILL_META: [(SkillSlotKey, &str, &str, u8); 4] = [
    (SkillSlotKey::Attack, "attack", "普攻", 0),
    (SkillSlotKey::Battle, "battle", "战技", 2),
    (SkillSlotKey::Combo, "combo", "连携", 1),
    (SkillSlotKey::Ultimate, "ultimate", "终结", 3),
];

fn recompile_slot_with_skills(
    catalog: &CombatCatalogIndex,
    base_slot: &SquadSlotStatic,
    slot0_elem: Elem,
    elite: u8,
    potential: u8,
    skill_levels: [u8; 4],
) -> SquadSlotStatic {
    let Some(cat_op) = catalog.resolve_operator(&base_slot.operator_id) else {
        return base_slot.clone();
    };
    let kit = compile_discovered_kit(
        base_slot.panel.op_idx,
        CompileView {
            catalog,
            op: cat_op,
            slot: base_slot.slot,
            level: base_slot.level,
            elite,
            potential: potential.min(5),
            skill_levels,
            wisd: base_slot.panel.report.wisd_val,
            will: base_slot.panel.report.will_val,
            slot0_elem,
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
    cloned.plunge_mult = plunge_mult;
    cloned.plunge_elem = plunge_elem;
    cloned
}

struct CatalogSkillDeltaInfo {
    cd_9: f64,
    cd_12: f64,
    has_sp_gain_delta: bool,
    has_utility_or_growth: bool,
    note: String,
}

fn format_pct_clean(val: f64) -> String {
    let pct = (val * 100.0 * 10.0).round() / 10.0;
    if (pct - pct.round()).abs() < 1e-4 {
        format!("{:.0}%", pct)
    } else {
        format!("{:.1}%", pct)
    }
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
    let mut notes: Vec<String> = Vec::new();
    if cd_reduced {
        notes.push(format!("冷却 {:.0}s->{:.0}s", cd_9, cd_12));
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
                notes.push(format!(
                    "笔意记录 {}->{}",
                    format_pct_clean(v9),
                    format_pct_clean(v12)
                ));
            } else if (kl == "spell_vulnerable_4stack"
                || kl == "spell_vulnerable_rate"
                || kl == "rate_spellvulnerable_02"
                || kl == "max_spell_vul_will"
                || kl == "rate_vul_base"
                || kl == "vulnerable_scale"
                || kl == "vulnerable_physical"
                || kl == "phy_resist_down"
                || kl == "pulse_resist_down_rate")
                && !added_vuln
            {
                added_vuln = true;
                notes.push(format!(
                    "脆弱/减抗 {}->{}",
                    format_pct_clean(v9.abs()),
                    format_pct_clean(v12.abs())
                ));
            } else if (kl == "enhance_final"
                || kl == "wisd_max"
                || kl == "will_max"
                || kl == "physical_enhance2"
                || kl == "atk_up_per_conduct"
                || kl == "atk_up")
                && !added_amp
            {
                added_amp = true;
                notes.push(format!(
                    "增益 {}->{}",
                    format_pct_clean(v9),
                    format_pct_clean(v12)
                ));
            } else if (kl == "atb_display"
                || kl == "atb_final"
                || kl == "atb_4"
                || kl == "atb4"
                || kl == "atb"
                || kl == "atb_return_wisd")
                && !added_sp
            {
                added_sp = true;
                has_sp_gain_delta = true;
                notes.push(format!("回技 {:.0}->{:.0}", v9, v12));
            } else if (kl == "crit_increase_rate" || kl == "crit_damage_increase_rate")
                && !added_crit
            {
                added_crit = true;
                notes.push("双暴加成提升".to_string());
            } else if (kl == "crush_multi"
                || kl == "enchence_burst_damage_rate"
                || kl == "persistent_naturalburst_increase"
                || kl == "originum_ult_break_scale")
                && !added_react
            {
                added_react = true;
                notes.push("爆发/反应倍率提升".to_string());
            }
        }
    }

    if notes.is_empty() {
        notes.push("倍率提升".to_string());
    } else if notes.len() > 2 {
        notes.truncate(2);
    }

    CatalogSkillDeltaInfo {
        cd_9,
        cd_12,
        has_sp_gain_delta,
        has_utility_or_growth: has_any_bb_delta,
        note: notes.join(" / "),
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
        .slots
        .get(dense_idx)
        .map(|s| s.stats.direct_damage + s.stats.reaction_damage + s.stats.true_damage)
        .unwrap_or(0.0)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_squad_mastery_priorities(
    catalog: &CombatCatalogIndex,
    squad: &[SquadSlotStatic],
    chosen_inputs: &[SlotLoadoutInput],
    base_sim: &SimulationResult,
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_combat_ms: Option<u64>,
    controller_slot: u8,
    program: &[ProgramInstruction],
) -> Vec<OperatorMasteryPriorityReport> {
    if squad.is_empty() {
        return Vec::new();
    }

    let slot0_elem = squad
        .first()
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);

    let all_already_m3 = squad.iter().all(|s| {
        chosen_inputs
            .get(s.slot as usize)
            .is_some_and(|inp| inp.skill_levels == [12, 12, 12, 12])
    });

    let mut m3_squad: Vec<SquadSlotStatic> = if all_already_m3 {
        squad.to_vec()
    } else {
        squad
            .iter()
            .map(|s| {
                let inp = &chosen_inputs[s.slot as usize];
                recompile_slot_with_skills(
                    catalog,
                    s,
                    slot0_elem,
                    inp.elite.max(4),
                    inp.potential,
                    [12, 12, 12, 12],
                )
            })
            .collect()
    };

    let owned_m3_sim: Option<SimulationResult> = if all_already_m3 {
        None
    } else {
        Some(execute_program(
            &m3_squad,
            target,
            scenario,
            horizon_combat_ms,
            controller_slot,
            program,
            false,
        ))
    };
    let ref_sim: &SimulationResult = owned_m3_sim.as_ref().unwrap_or(base_sim);

    let ref_charge = compute_slot_charge_reports(&m3_squad, &ref_sim.world, program, scenario);
    let ref_any_deficit = ref_charge
        .iter()
        .any(|c| c.status == ChargeStatusKind::Deficit);
    let ref_team_dps = sim_elapsed_dps(ref_sim);
    let ref_ult_casts_total: u32 = ref_sim.world.slots.iter().map(|s| s.stats.ult_casts).sum();
    let ref_combo_casts_total: u32 = ref_sim
        .world
        .slots
        .iter()
        .map(|s| s.stats.combo_casts)
        .sum();

    let mut reports = Vec::with_capacity(squad.len());

    for dense_idx in 0..m3_squad.len() {
        let saved_slot = m3_squad[dense_idx].clone();
        let f_slot = saved_slot.slot;
        let inp = &chosen_inputs[f_slot as usize];
        let Some(cat_op) = catalog.resolve_operator(&saved_slot.operator_id) else {
            continue;
        };

        let ref_stats = &ref_sim.world.slots[dense_idx].stats;
        let has_plunge = program
            .iter()
            .any(|inst| inst.slot == f_slot && inst.action == InstructionActionKind::Plunge);
        let casts_by_sk: [u32; 4] = [
            ref_stats.attack_chains + u32::from(has_plunge),
            ref_stats.battle_casts,
            ref_stats.combo_casts,
            ref_stats.ult_casts,
        ];
        let ref_pers_dmg = sim_slot_damage(ref_sim, dense_idx);

        let is_wisd_dominant =
            saved_slot.panel.report.wisd_val >= saved_slot.panel.report.will_val;
        let all9_slot = recompile_slot_with_skills(
            catalog,
            &saved_slot,
            slot0_elem,
            inp.elite.max(4),
            inp.potential,
            [9, 9, 9, 9],
        );
        let eff_combo_9 = compiled_combo_base_cd_sec(&all9_slot, slot0_elem)
            .unwrap_or_else(|| {
                let d = inspect_catalog_mastery_delta(cat_op, SkillSlotKey::Combo, is_wisd_dominant);
                d.cd_9.max(1.5)
            })
            .max(1.5);
        let eff_combo_12 = compiled_combo_base_cd_sec(&saved_slot, slot0_elem)
            .unwrap_or_else(|| {
                let d = inspect_catalog_mastery_delta(cat_op, SkillSlotKey::Combo, is_wisd_dominant);
                d.cd_12.max(1.5)
            })
            .max(1.5);
        let combo_cd_reduced = eff_combo_9 - eff_combo_12 >= 0.45;
        let orig_cdr = saved_slot.panel.report.combo_cd_reduction;
        let aligned_cdr =
            (1.0 - (1.0 - orig_cdr) * (eff_combo_12 / eff_combo_9) + 1e-4).clamp(0.0, 0.85);

        // Evaluate all-Lv.9 on this operator for `full_m3_team_gain_pct`
        m3_squad[dense_idx] = all9_slot;
        let mut all9_sim = execute_program(
            &m3_squad,
            target,
            scenario,
            horizon_combat_ms,
            controller_slot,
            program,
            false,
        );
        let all9_ults: u32 = all9_sim.world.slots.iter().map(|s| s.stats.ult_casts).sum();
        let all9_combos: u32 = all9_sim
            .world
            .slots
            .iter()
            .map(|s| s.stats.combo_casts)
            .sum();
        let mut all9_extra_wait = 0.0_f64;
        if combo_cd_reduced
            && ((!ref_sim.any_blocked && all9_sim.any_blocked)
                || all9_ults < ref_ult_casts_total
                || all9_combos < ref_combo_casts_total)
        {
            let ref_slot_combos = ref_sim.world.slots[dense_idx].stats.combo_casts;
            let raw_slot_combos = all9_sim.world.slots[dense_idx].stats.combo_casts;
            let tight_waits = ref_slot_combos.saturating_sub(raw_slot_combos).max(1) as f64;
            all9_extra_wait =
                tight_waits * (eff_combo_9 - eff_combo_12).max(0.0) * (1.0 - orig_cdr).max(0.1);
            let mut aligned_all9 = recompile_slot_with_skills(
                catalog,
                &saved_slot,
                slot0_elem,
                inp.elite.max(4),
                inp.potential,
                [9, 9, 9, 9],
            );
            aligned_all9.panel.report.combo_cd_reduction = aligned_cdr;
            m3_squad[dense_idx] = aligned_all9;
            all9_sim = execute_program(
                &m3_squad,
                target,
                scenario,
                horizon_combat_ms,
                controller_slot,
                program,
                false,
            );
        }
        let all9_el_sec =
            (all9_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0 + all9_extra_wait;
        let all9_dps = all9_sim.world.total_damage / all9_el_sec;
        let full_m3_team_gain_pct = if all9_dps > 1e-6 {
            (((ref_team_dps - all9_dps) / all9_dps) * 100.0).max(0.0)
        } else {
            0.0
        };

        let mut raw_scores = [0.0_f64; 4];
        let mut active_utility = [false; 4];
        let mut entries: Vec<SkillMasteryEntryReport> = Vec::with_capacity(4);

        for (sk_i, &(sk_key, slot_key_str, slot_label_str, _tie_order)) in
            SKILL_META.iter().enumerate()
        {
            let sk_name = cat_op.skills.get(sk_key).name.clone();
            let casts = casts_by_sk[sk_i];
            let delta_info = inspect_catalog_mastery_delta(cat_op, sk_key, is_wisd_dominant);

            if casts == 0 {
                let unused_note = match sk_i {
                    0 => "后台不打普攻",
                    1 => "本轴不放战技",
                    2 => "本轴不放连携",
                    _ => "本轴不开终结",
                };
                entries.push(SkillMasteryEntryReport {
                    skill_index: sk_i as u8,
                    slot_key: slot_key_str.to_string(),
                    slot_label: slot_label_str.to_string(),
                    skill_name: sk_name,
                    priority_tier: 0,
                    tier_label: "可缓".to_string(),
                    casts: 0,
                    team_dps_gain_pct: 0.0,
                    personal_gain_pct: 0.0,
                    is_threshold_critical: false,
                    highlight_note: unused_note.to_string(),
                });
                continue;
            }

            let mut test_levels = [12u8, 12, 12, 12];
            test_levels[sk_i] = 9;
            m3_squad[dense_idx] = recompile_slot_with_skills(
                catalog,
                &saved_slot,
                slot0_elem,
                inp.elite.max(4),
                inp.potential,
                test_levels,
            );
            let mut drop_sim = execute_program(
                &m3_squad,
                target,
                scenario,
                horizon_combat_ms,
                controller_slot,
                program,
                false,
            );

            let cd_reduced = delta_info.cd_9 - delta_info.cd_12 >= 0.45;
            let raw_drop_ults: u32 = drop_sim.world.slots.iter().map(|s| s.stats.ult_casts).sum();
            let raw_drop_combos: u32 = drop_sim
                .world
                .slots
                .iter()
                .map(|s| s.stats.combo_casts)
                .sum();
            let had_combo_cd_prompt_miss = sk_i == 2
                && cd_reduced
                && ((!ref_sim.any_blocked && drop_sim.any_blocked)
                    || raw_drop_ults < ref_ult_casts_total
                    || raw_drop_combos < ref_combo_casts_total);

            let mut extra_cd_wait_sec = 0.0_f64;
            if had_combo_cd_prompt_miss {
                let ref_slot_combos = ref_sim.world.slots[dense_idx].stats.combo_casts;
                let raw_slot_combos = drop_sim.world.slots[dense_idx].stats.combo_casts;
                let tight_waits = ref_slot_combos.saturating_sub(raw_slot_combos).max(1) as f64;
                extra_cd_wait_sec = tight_waits
                    * (eff_combo_9 - eff_combo_12).max(0.0)
                    * (1.0 - orig_cdr).max(0.1);

                // Re-run with Lv.9 combo blackboard values & aligned prompt CD so fixed-timestamp prompts do not falsely delete Ultimates
                let mut aligned_slot = recompile_slot_with_skills(
                    catalog,
                    &saved_slot,
                    slot0_elem,
                    inp.elite.max(4),
                    inp.potential,
                    test_levels,
                );
                aligned_slot.panel.report.combo_cd_reduction = aligned_cdr;
                m3_squad[dense_idx] = aligned_slot;
                drop_sim = execute_program(
                    &m3_squad,
                    target,
                    scenario,
                    horizon_combat_ms,
                    controller_slot,
                    program,
                    false,
                );
            }

            let drop_el_sec =
                (drop_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0 + extra_cd_wait_sec;
            let drop_dps = drop_sim.world.total_damage / drop_el_sec;
            let drop_pers = sim_slot_damage(&drop_sim, dense_idx);
            let team_gain = if drop_dps > 1e-6 {
                (((ref_team_dps - drop_dps) / drop_dps) * 100.0).max(0.0)
            } else {
                0.0
            };
            let pers_gain = if drop_pers > 1e-6 {
                (((ref_pers_dmg - drop_pers) / drop_pers) * 100.0).max(0.0)
            } else {
                0.0
            };

            let drop_charge =
                compute_slot_charge_reports(&m3_squad, &drop_sim.world, program, scenario);
            let drop_any_deficit = drop_charge
                .iter()
                .any(|c| c.status == ChargeStatusKind::Deficit);
            let drop_ults: u32 = drop_sim.world.slots.iter().map(|s| s.stats.ult_casts).sum();
            let drop_combos: u32 = drop_sim
                .world
                .slots
                .iter()
                .map(|s| s.stats.combo_casts)
                .sum();

            let breaks_rotation = (!ref_sim.any_blocked && drop_sim.any_blocked)
                || (!ref_any_deficit && drop_any_deficit)
                || drop_ults < ref_ult_casts_total
                || drop_combos < ref_combo_casts_total;

            let mut score = if cd_reduced || delta_info.has_sp_gain_delta {
                team_gain.max(0.42)
            } else {
                team_gain
            };
            if breaks_rotation {
                score = score.max(4.5) + 2.5;
            }
            raw_scores[sk_i] = score;
            active_utility[sk_i] = delta_info.has_utility_or_growth;

            let highlight = if breaks_rotation {
                format!("刚需防卡轴 ({})", delta_info.note)
            } else if had_combo_cd_prompt_miss {
                format!("{} (紧凑轴省时)", delta_info.note)
            } else {
                delta_info.note
            };

            entries.push(SkillMasteryEntryReport {
                skill_index: sk_i as u8,
                slot_key: slot_key_str.to_string(),
                slot_label: slot_label_str.to_string(),
                skill_name: sk_name,
                priority_tier: 0,
                tier_label: "可缓".to_string(),
                casts,
                team_dps_gain_pct: team_gain,
                personal_gain_pct: pers_gain,
                is_threshold_critical: breaks_rotation,
                highlight_note: highlight,
            });
        }

        // Restore slot back to `[12, 12, 12, 12]` for subsequent squad slots
        m3_squad[dense_idx] = saved_slot.clone();

        // Cluster active skills into non-strict priority tiers (`1..=3`), allowing `=` ties!
        let mut active_indices: Vec<usize> = (0..4)
            .filter(|&i| entries[i].casts > 0 && raw_scores[i] >= 0.35)
            .collect();

        // Fallback for pure defensive/healer kits where active skills scale shield/healing (<0.35% DPS)
        if active_indices.is_empty() {
            active_indices = (1..4)
                .filter(|&i| entries[i].casts > 0 && active_utility[i])
                .collect();
        }

        active_indices.sort_by(|&a, &b| {
            raw_scores[b]
                .total_cmp(&raw_scores[a])
                .then_with(|| SKILL_META[b].3.cmp(&SKILL_META[a].3))
        });

        let mut tier_groups: Vec<Vec<usize>> = Vec::new();
        for sk_i in active_indices {
            let s_cur = raw_scores[sk_i];
            if let Some(last_group) = tier_groups.last_mut() {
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
            tier_groups.push(vec![sk_i]);
        }

        let mut expr_parts: Vec<String> = Vec::new();
        for (g_idx, group) in tier_groups.iter().enumerate() {
            let tier_num = (g_idx + 1).min(3) as u8;
            let badge = match tier_num {
                1 => "首专",
                2 => "次专",
                _ => "选专",
            };
            let group_str = group
                .iter()
                .map(|&sk_i| {
                    entries[sk_i].priority_tier = tier_num;
                    entries[sk_i].tier_label = badge.to_string();
                    SKILL_META[sk_i].2
                })
                .collect::<Vec<_>>()
                .join(" = ");
            expr_parts.push(group_str);
        }

        let expression = if expr_parts.is_empty() {
            "暂无需专精".to_string()
        } else {
            expr_parts.join(" > ")
        };

        let [e0, e1, e2, e3]: [SkillMasteryEntryReport; 4] = entries
            .try_into()
            .expect("always 4 skill mastery entries");

        reports.push(OperatorMasteryPriorityReport {
            slot: f_slot,
            operator_id: saved_slot.operator_id.clone(),
            operator_name: saved_slot.operator_name.clone(),
            expression,
            full_m3_team_gain_pct,
            skills: [e0, e1, e2, e3],
        });
    }

    reports
}
