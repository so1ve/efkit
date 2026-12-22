use std::sync::Arc;

use crate::combat::api::{
    DerivedPolicyMeta, Elem, GearScope, InstructionActionKind, OperatorPaletteReport,
    PaletteMoveSpecReport, ResolvedRole, RoleIntent, SlotLoadoutInput, SlotRoleReport, StanceId,
};
use crate::combat::build::domain::{SlotEquipUniverse, score_panel_damage_proxy};
use crate::combat::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel,
};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::world::{
    PreCompiledSquadTemplate, SquadSlotStatic, compile_squad_static,
};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    AllyWorldSummary, CompileView, DefaultRoleClass, MoveList, PaletteExtraMove, StartView,
    TeamStaticView, WorldView, compile_discovered_kit,
};
use crate::combat::plan::beam_search::SlotChargeEnvelope;

#[derive(Clone)]
pub struct TacticalHypothesis {
    pub roles: [ResolvedRole; 4],
    pub stances: [StanceId; 4],
    pub seed_inputs: Vec<SlotLoadoutInput>,
    pub universes: [Option<Arc<SlotEquipUniverse>>; 4],
    pub envelopes: [SlotChargeEnvelope; 4],
}

/// Enumerates up to 2 canonical `(StanceId, ResolvedRole)` squad hypotheses strictly from
/// operator metadata, user `RoleIntent` locks, and reachable lossless 18D Pareto gear universes.
/// Zero adhoc cross-element or slot-index bans: unlocked dual-stance or dual-core candidates
/// compete fairly under real simulation in `solve_combat_v2`.
pub fn enumerate_tactical_hypotheses(
    catalog: &CombatCatalogIndex,
    squad_template: &PreCompiledSquadTemplate,
    raw_inputs: &[SlotLoadoutInput],
    gear_scope: GearScope,
) -> Vec<TacticalHypothesis> {
    #[derive(Clone)]
    struct SlotStanceOption {
        stance_id: StanceId,
        base_role: ResolvedRole,
        universe: Arc<SlotEquipUniverse>,
    }

    let active_count = squad_template.slots.iter().filter(|s| s.is_some()).count() as u8;
    let team_auras = collect_team_panel_auras(catalog, raw_inputs);
    let mut slot_options: [Vec<SlotStanceOption>; 4] =
        [Vec::new(), Vec::new(), Vec::new(), Vec::new()];

    for idx in 0..4 {
        let Some(tmpl) = squad_template.slots[idx].as_ref() else {
            continue;
        };
        let Some(inp) = raw_inputs.get(idx) else {
            continue;
        };
        if inp.is_empty_slot() {
            continue;
        }
        let Some(cat_op) = catalog.resolve_operator(inp.operator_key()) else {
            continue;
        };

        let base_panel = compute_single_slot_panel(catalog, inp, &team_auras);
        let inp_weapon_kind = base_panel
            .as_ref()
            .map(|p| p.weapon_passive.kind)
            .unwrap_or(WeaponProcKind::None);

        for &(sid, ref kit) in &tmpl.kits_by_stance {
            let (probe_wisd, probe_will) = match sid {
                StanceId::WillDominant => (0, 1000),
                StanceId::Default | StanceId::WisdDominant => (1000, 0),
            };
            let tv = TeamStaticView {
                my_slot: idx as u8,
                slot_count: active_count,
                my_elem: cat_op.element,
                slot0_elem: squad_template.slot0_elem,
                weapon_kind: inp_weapon_kind,
                suit_kind: SuitProcKind::None,
                wisd: probe_wisd,
                will: probe_will,
                potential: tmpl.potential,
                elite: tmpl.elite,
                _marker: std::marker::PhantomData,
            };
            let mut def_role = match kit.default_role_class(tv) {
                DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
                DefaultRoleClass::SubCore => ResolvedRole::SubCore,
                DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
            };
            if def_role == ResolvedRole::PureSupport
                && kit.build_profile().can_flex_to_core
                && inp_weapon_kind == WeaponProcKind::Jet
            {
                def_role = ResolvedRole::SubCore;
            }

            let candidate_role = match inp.role_intent {
                RoleIntent::Auto => def_role,
                RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
                RoleIntent::SubCore => ResolvedRole::SubCore,
                RoleIntent::PureSupport => ResolvedRole::PureSupport,
            };

            if tmpl.kits_by_stance.len() > 1 && inp.role_intent != RoleIntent::Auto {
                if candidate_role == ResolvedRole::PureSupport && sid == StanceId::WisdDominant {
                    continue;
                }
                if candidate_role != ResolvedRole::PureSupport && sid == StanceId::WillDominant {
                    continue;
                }
            }

            let Some(univ) = SlotEquipUniverse::build(
                catalog,
                inp,
                candidate_role,
                gear_scope,
                &team_auras,
                Some(sid),
            ) else {
                continue;
            };

            // Verify that this stance is actually reachable under the slot's locks
            if sid != StanceId::Default && !univ.has_reachable_stance {
                continue;
            }

            slot_options[idx].push(SlotStanceOption {
                stance_id: sid,
                base_role: candidate_role,
                universe: Arc::new(univ),
            });
        }

        if slot_options[idx].is_empty()
            && let Some(univ) = SlotEquipUniverse::build(
                catalog,
                inp,
                ResolvedRole::SubCore,
                gear_scope,
                &team_auras,
                None,
            )
        {
            slot_options[idx].push(SlotStanceOption {
                stance_id: StanceId::Default,
                base_role: ResolvedRole::SubCore,
                universe: Arc::new(univ),
            });
        }
    }

    // Build Cartesian product across active slots
    let mut combos: Vec<[Option<SlotStanceOption>; 4]> = vec![[None, None, None, None]];
    for idx in 0..4 {
        if slot_options[idx].is_empty() {
            continue;
        }
        let mut next = Vec::with_capacity(combos.len() * slot_options[idx].len());
        for prev in &combos {
            for opt in &slot_options[idx] {
                let mut arr = prev.clone();
                arr[idx] = Some(opt.clone());
                next.push(arr);
            }
        }
        combos = next;
    }

    let explicit_primary_exists = (0..4).any(|i| {
        raw_inputs
            .get(i)
            .is_some_and(|inp| !inp.is_empty_slot() && inp.role_intent == RoleIntent::PrimaryCore)
    });

    let mut ranked: Vec<(i32, TacticalHypothesis)> = Vec::new();
    for combo in combos {
        let mut base_roles = [ResolvedRole::PureSupport; 4];
        let mut stances = [StanceId::Default; 4];
        let mut seed_inputs = raw_inputs.to_vec();
        let mut universes: [Option<Arc<SlotEquipUniverse>>; 4] = [None, None, None, None];
        let mut envelopes = [SlotChargeEnvelope::default(); 4];

        for idx in 0..4 {
            if let Some(ref opt) = combo[idx] {
                base_roles[idx] = opt.base_role;
                stances[idx] = opt.stance_id;
                seed_inputs[idx] = opt.universe.baseline_0charge_loadout.clone();
                envelopes[idx] = opt.universe.charge_envelope;
                universes[idx] = Some(Arc::clone(&opt.universe));
            }
        }

        if explicit_primary_exists {
            let mut roles = base_roles;
            for idx in 0..4 {
                if combo[idx].is_some()
                    && roles[idx] == ResolvedRole::PrimaryCore
                    && raw_inputs
                        .get(idx)
                        .is_some_and(|inp| inp.role_intent == RoleIntent::Auto)
                {
                    roles[idx] = ResolvedRole::SubCore;
                }
            }
            ranked.push((
                200,
                TacticalHypothesis {
                    roles,
                    stances,
                    seed_inputs,
                    universes,
                    envelopes,
                },
            ));
            continue;
        }

        // No explicit PrimaryCore lock (`Auto`):
        // If the squad already has at least one dedicated single-stance PrimaryCore in an Auto slot,
        // keep PrimaryCore among dedicated PrimaryCore slots rather than demoting a dedicated main carry
        // behind a dual-stance flex support; otherwise explore all Auto PrimaryCore / top-2 SubCore candidates!
        let dedicated_auto_primaries: Vec<usize> = (0..4)
            .filter(|&i| {
                combo[i].is_some()
                    && base_roles[i] == ResolvedRole::PrimaryCore
                    && squad_template.slots[i]
                        .as_ref()
                        .is_some_and(|t| t.kits_by_stance.len() == 1)
            })
            .collect();
        let any_dedicated_primary_in_squad = (0..4).any(|i| {
            squad_template.slots[i]
                .as_ref()
                .is_some_and(|t| t.kits_by_stance.len() == 1)
                && raw_inputs
                    .get(i)
                    .is_some_and(|inp| inp.role_intent == RoleIntent::Auto)
                && slot_options[i]
                    .iter()
                    .any(|o| o.base_role == ResolvedRole::PrimaryCore)
        });
        let auto_primaries: Vec<usize> = if !dedicated_auto_primaries.is_empty() {
            dedicated_auto_primaries
        } else {
            (0..4)
                .filter(|&i| combo[i].is_some() && base_roles[i] == ResolvedRole::PrimaryCore)
                .collect()
        };

        if any_dedicated_primary_in_squad
            && (0..4).any(|i| {
                combo[i].is_some()
                    && squad_template.slots[i]
                        .as_ref()
                        .is_some_and(|t| t.kits_by_stance.len() > 1)
                    && base_roles[i] == ResolvedRole::PrimaryCore
            })
        {
            // Skip combo where a dual-stance flex operator chose its carry stance alongside an Auto dedicated main carry
            continue;
        }

        let primary_candidates: Vec<(usize, i32)> = if !auto_primaries.is_empty() {
            auto_primaries
                .iter()
                .map(|&p_idx| {
                    let is_dedicated = squad_template.slots[p_idx]
                        .as_ref()
                        .is_some_and(|t| t.kits_by_stance.len() == 1);
                    let bonus = if is_dedicated { 120 } else { 95 } - (p_idx as i32) * 2;
                    (p_idx, bonus)
                })
                .collect()
        } else {
            let mut sub_scores: Vec<(usize, u8, f64)> = Vec::new();
            for idx in 0..4 {
                if combo[idx].is_none() {
                    continue;
                }
                if raw_inputs
                    .get(idx)
                    .is_some_and(|inp| inp.role_intent == RoleIntent::PureSupport)
                {
                    continue;
                }
                if let Some(panel) =
                    compute_single_slot_panel(catalog, &seed_inputs[idx], &team_auras)
                {
                    let tier = u8::from(base_roles[idx] == ResolvedRole::SubCore);
                    let sc = score_panel_damage_proxy(&panel, ResolvedRole::PrimaryCore);
                    sub_scores.push((idx, tier, sc));
                }
            }
            sub_scores.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.total_cmp(&a.2)));
            sub_scores
                .into_iter()
                .take(2)
                .enumerate()
                .map(|(ord, (idx, tier, _))| {
                    (idx, 80 + (tier as i32) * 15 - (ord as i32) * 10)
                })
                .collect()
        };

        if primary_candidates.is_empty() {
            ranked.push((
                10,
                TacticalHypothesis {
                    roles: base_roles,
                    stances,
                    seed_inputs,
                    universes,
                    envelopes,
                },
            ));
        } else {
            for (win_p, prio) in primary_candidates {
                let mut roles = base_roles;
                for idx in 0..4 {
                    if combo[idx].is_some() {
                        if idx == win_p {
                            roles[idx] = ResolvedRole::PrimaryCore;
                        } else if roles[idx] == ResolvedRole::PrimaryCore {
                            roles[idx] = ResolvedRole::SubCore;
                        }
                    }
                }
                // Slight preference when a dual-stance operator pairs its support stance with a dedicated carry,
                // while keeping its carry stance as Hypothesis #2 so real simulation decides!
                let support_stance_bonus = (0..4)
                    .filter(|&i| {
                        combo[i].is_some()
                            && stances[i] == StanceId::WillDominant
                            && roles[i] == ResolvedRole::PureSupport
                    })
                    .count() as i32
                    * 12;
                ranked.push((
                    prio + support_stance_bonus,
                    TacticalHypothesis {
                        roles,
                        stances,
                        seed_inputs: seed_inputs.clone(),
                        universes: universes.clone(),
                        envelopes,
                    },
                ));
            }
        }
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<TacticalHypothesis> = Vec::with_capacity(2);
    for (_, hyp) in ranked {
        if out.len() >= 2 {
            break;
        }
        if !out
            .iter()
            .any(|h| h.roles == hyp.roles && h.stances == hyp.stances)
        {
            out.push(hyp);
        }
    }
    out
}

pub fn resolve_squad_roles(
    catalog: &CombatCatalogIndex,
    inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
) -> (
    Vec<(ResolvedRole, Option<String>)>,
    Vec<SlotRoleReport>,
    Vec<DerivedPolicyMeta>,
) {
    let slot0_elem = panels
        .first()
        .and_then(|p| p.as_ref())
        .map(|p| p.report.element)
        .unwrap_or(Elem::Physical);
    let active_count = panels.iter().filter(|p| p.is_some()).count() as u8;

    let mut raw_roles: Vec<(ResolvedRole, Option<String>)> = Vec::with_capacity(inputs.len());
    let mut derived_policies: Vec<DerivedPolicyMeta> = Vec::new();

    for (idx, (inp, opt_panel)) in inputs.iter().zip(panels.iter()).take(4).enumerate() {
        let Some(panel) = opt_panel.as_ref() else {
            raw_roles.push((ResolvedRole::PureSupport, None));
            continue;
        };
        let Some(cat_op) = catalog.resolve_operator(inp.operator_key()) else {
            raw_roles.push((ResolvedRole::PureSupport, None));
            continue;
        };
        let kit = compile_discovered_kit(
            panel.op_idx,
            CompileView {
                catalog,
                op: cat_op,
                slot: idx as u8,
                level: inp.level,
                elite: inp.elite,
                potential: inp.potential.min(5),
                skill_levels: inp.skill_levels,
                wisd: panel.report.wisd_val,
                will: panel.report.will_val,
                slot0_elem,
            },
        );
        let tv = TeamStaticView {
            my_slot: idx as u8,
            slot_count: active_count,
            my_elem: panel.report.element,
            slot0_elem,
            weapon_kind: panel.weapon_passive.kind,
            suit_kind: panel.suit_passive.kind,
            wisd: panel.report.wisd_val,
            will: panel.report.will_val,
            potential: inp.potential.min(5),
            elite: inp.elite,
            _marker: std::marker::PhantomData,
        };
        kit.derived_policies(tv, &mut derived_policies);

        let mut auto_role = match kit.default_role_class(tv) {
            DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
            DefaultRoleClass::SubCore => ResolvedRole::SubCore,
            DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
        };
        if auto_role == ResolvedRole::PureSupport
            && kit.build_profile().can_flex_to_core
            && panel.weapon_passive.kind == WeaponProcKind::Jet
        {
            auto_role = ResolvedRole::SubCore;
        }
        let resolved = match inp.role_intent {
            RoleIntent::Auto => auto_role,
            RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
            RoleIntent::SubCore => ResolvedRole::SubCore,
            RoleIntent::PureSupport => ResolvedRole::PureSupport,
        };

        let mut badge = panel.report.active_stance.clone();
        if badge.is_none()
            && panel.weapon_passive.kind == WeaponProcKind::Jet
            && resolved != ResolvedRole::PureSupport
        {
            badge = Some("J.E.T.副C".to_string());
        }
        raw_roles.push((resolved, badge));
    }

    let explicit_primary = inputs
        .iter()
        .zip(panels.iter())
        .take(4)
        .any(|(inp, p)| p.is_some() && inp.role_intent == RoleIntent::PrimaryCore);
    if explicit_primary {
        for idx in 0..raw_roles.len().min(4) {
            if panels.get(idx).and_then(|p| p.as_ref()).is_some()
                && raw_roles[idx].0 == ResolvedRole::PrimaryCore
                && inputs[idx].role_intent == RoleIntent::Auto
            {
                raw_roles[idx].0 = ResolvedRole::SubCore;
            }
        }
    } else {
        let auto_primaries: Vec<usize> = (0..raw_roles.len().min(4))
            .filter(|&i| {
                panels.get(i).and_then(|p| p.as_ref()).is_some()
                    && raw_roles[i].0 == ResolvedRole::PrimaryCore
            })
            .collect();
        if auto_primaries.len() > 1 {
            let keep_idx = auto_primaries
                .iter()
                .copied()
                .min_by_key(|&i| {
                    let multi_stance = u8::from(
                        panels[i]
                            .as_ref()
                            .is_some_and(|p| p.report.active_stance.is_some()),
                    );
                    (multi_stance, i)
                })
                .unwrap_or(auto_primaries[0]);
            for idx in auto_primaries {
                if idx != keep_idx {
                    raw_roles[idx].0 = ResolvedRole::SubCore;
                }
            }
        }
    }

    let has_primary = inputs
        .iter()
        .zip(panels.iter())
        .zip(raw_roles.iter())
        .any(|((_, p), (r, _))| p.is_some() && *r == ResolvedRole::PrimaryCore);

    if !has_primary {
        let mut best_slot: Option<(usize, u8, f64)> = None;
        for (idx, (inp, opt_panel)) in inputs.iter().zip(panels.iter()).take(4).enumerate() {
            if inp.role_intent == RoleIntent::PureSupport {
                continue;
            }
            if let Some(panel) = opt_panel.as_ref() {
                let role_tier = u8::from(raw_roles[idx].0 == ResolvedRole::SubCore);
                let score = score_panel_damage_proxy(panel, ResolvedRole::PrimaryCore);
                if best_slot.is_none_or(|(_, bt, bs)| (role_tier, score) > (bt, bs)) {
                    best_slot = Some((idx, role_tier, score));
                }
            }
        }
        if let Some((bidx, _, _)) = best_slot {
            raw_roles[bidx].0 = ResolvedRole::PrimaryCore;
        }
    }

    let mut role_reports = Vec::new();
    for (idx, ((inp, opt_panel), (res, badge))) in inputs
        .iter()
        .zip(panels.iter())
        .zip(raw_roles.iter())
        .take(4)
        .enumerate()
    {
        let Some(panel) = opt_panel.as_ref() else {
            continue;
        };
        let panel_rep = &panel.report;
        role_reports.push(SlotRoleReport {
            slot: idx as u8,
            operator_id: panel_rep.operator_id.clone(),
            operator_name: panel_rep.operator_name.clone(),
            intent: inp.role_intent,
            resolved: *res,
            badge: badge.clone(),
        });
    }

    (raw_roles, role_reports, derived_policies)
}

pub fn build_squad_palettes(
    catalog: &CombatCatalogIndex,
    inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<String>)],
) -> Vec<OperatorPaletteReport> {
    let squad = compile_squad_static(catalog, inputs, panels, roles);
    if squad.is_empty() {
        return Vec::new();
    }
    let any_plunge_field = squad
        .iter()
        .any(|s| s.kit.build_profile().opens_plunge_water_field);
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let slot_count = squad.len() as u8;

    let mut out = Vec::with_capacity(squad.len());
    for (i, s) in squad.iter().enumerate() {
        let inp = &inputs[s.slot as usize];
        let tv = TeamStaticView {
            my_slot: i as u8,
            slot_count,
            my_elem: s.panel.report.element,
            slot0_elem,
            weapon_kind: s.panel.weapon_passive.kind,
            suit_kind: s.panel.suit_passive.kind,
            wisd: s.panel.report.wisd_val,
            will: s.panel.report.will_val,
            potential: inp.potential.min(5),
            elite: inp.elite,
            _marker: std::marker::PhantomData,
        };

        let mut moves = vec![
            PaletteMoveSpecReport {
                action: InstructionActionKind::Battle,
                form_id: None,
                label: "战技".to_string(),
                needs_main_control: false,
            },
            PaletteMoveSpecReport {
                action: InstructionActionKind::Combo,
                form_id: None,
                label: "连携".to_string(),
                needs_main_control: false,
            },
            PaletteMoveSpecReport {
                action: InstructionActionKind::Ultimate,
                form_id: None,
                label: "终结".to_string(),
                needs_main_control: false,
            },
        ];

        let mut extra: Vec<PaletteExtraMove> = Vec::new();
        s.kit.extra_palette_moves(tv, &mut extra);
        for ex in extra {
            moves.push(PaletteMoveSpecReport {
                action: ex.action,
                form_id: if ex.form_id.is_empty() {
                    None
                } else {
                    Some(ex.form_id.to_string())
                },
                label: ex.label.to_string(),
                needs_main_control: false,
            });
        }
        if any_plunge_field {
            moves.push(PaletteMoveSpecReport {
                action: InstructionActionKind::Plunge,
                form_id: Some("plunge".to_string()),
                label: "下落".to_string(),
                needs_main_control: true,
            });
        }

        let profile = s.kit.build_profile();
        out.push(OperatorPaletteReport {
            slot: s.slot,
            operator_id: s.operator_id.clone(),
            operator_name: s.operator_name.clone(),
            moves,
            has_damage_pool: profile.opens_damage_pool,
            has_plunge_field: profile.opens_plunge_water_field,
        });
    }
    out
}

pub fn select_controller_candidates(
    squad: &[SquadSlotStatic],
    pinned_main_control: Option<&str>,
) -> Vec<u8> {
    if squad.is_empty() {
        return vec![0];
    }

    if let Some(pin_raw) = pinned_main_control
        && !pin_raw.trim().is_empty()
        && let Some(pos) = squad.iter().position(|s| {
            s.operator_id == pin_raw.trim()
                || s.operator_name == pin_raw.trim()
                || crate::combat::operators::OperatorId::from_id_or_alias(pin_raw.trim())
                    .is_some_and(|op| op.as_char_id() == s.operator_id)
        })
    {
        return vec![pos as u8];
    }

    let slot0_elem = squad
        .iter()
        .find(|x| x.slot == 0)
        .map(|x| x.panel.report.element)
        .unwrap_or(Elem::Physical);

    let mut scored: Vec<(u8, bool, f64)> = Vec::with_capacity(squad.len());
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };

    for (i, s) in squad.iter().enumerate() {
        let st = s.kit.initial_state(StartView {
            hot_start: false,
            slot: i as u8,
        });
        let dummy_view = WorldView {
            my_slot: i as u8,
            controller_slot: i as u8,
            slot0_elem,
            elapsed_ms: 0,
            combat_ms: 0,
            sp_milli: 200_000,
            my_energy_milli: s.panel.ult_cost_milli,
            my_ult_cost_milli: s.panel.ult_cost_milli,
            my_combo_cd_remain_ms: 0,
            my_ult_cd_remain_ms: 0,
            my_actor_busy_remain_ms: 0,
            runtime_wisd: s.panel.report.wisd_val,
            runtime_will: s.panel.report.will_val,
            runtime_crit_rate: s.panel.report.crit_rate,
            runtime_arts_intensity: s.panel.arts_intensity_f64,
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
        let chain = s.kit.attack_chain_spec(&st, dummy_view);
        let cnt = chain.stage_count.clamp(1, 6) as usize;
        let mut dur_ms = 0u32;
        let mut sp_milli = 0i64;
        let mut mult_sum = 0.0;
        for stg in chain.stages.iter().take(cnt) {
            dur_ms += stg.duration_combat_ms;
            sp_milli += stg.sp_gain_milli;
            mult_sum += stg.mult;
        }
        let dur_sec = (dur_ms.max(1000) as f64) / 1000.0;
        let sp_per_sec = (sp_milli as f64 / 1000.0) / dur_sec;
        let atk_dps_proxy = (s.panel.report.panel_atk * mult_sum) / dur_sec;

        move_scratch.items.clear();
        s.kit.describe_moves(&st, dummy_view, &mut move_scratch);
        let requires_onfield_ult = s.role == ResolvedRole::PrimaryCore
            && move_scratch
                .items
                .iter()
                .any(|m| m.action == InstructionActionKind::Ultimate && !m.can_off_field);

        let mut score = sp_per_sec * 40.0 + atk_dps_proxy * 0.04;
        if i == 0 {
            // Respect the player's Slot 0 squad-leader placement as a top-2 main-control candidate
            score += 32.0;
        }
        match s.role {
            ResolvedRole::PrimaryCore => score += 95.0,
            ResolvedRole::SubCore => score += 45.0,
            ResolvedRole::PureSupport => {}
        }
        if requires_onfield_ult {
            score += 110.0;
        }
        scored.push((i as u8, requires_onfield_ult, score));
    }

    scored.sort_by(|a, b| b.2.total_cmp(&a.2));
    if scored.len() >= 2 {
        let (idx0, takeover0, sc0) = scored[0];
        let (idx1, _, sc1) = scored[1];
        let keep_second =
            !takeover0 || squad[idx1 as usize].role == ResolvedRole::PrimaryCore || sc1 + 85.0 >= sc0;
        if !keep_second {
            return vec![idx0];
        }
    }
    scored.into_iter().take(2).map(|(idx, _, _)| idx).collect()
}
