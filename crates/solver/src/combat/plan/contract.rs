use crate::combat::api::{
    DerivedPolicyMeta, Elem, GearScope, InstructionActionKind, OperatorPaletteReport,
    PaletteMoveSpecReport, ResolvedRole, RoleIntent, SlotLoadoutInput, SlotRoleReport, StanceId,
};
use crate::combat::build::domain::{SlotGearCandidate, score_panel_damage_proxy};
use crate::combat::build::panel::CompiledSlotPanel;
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::world::{PreCompiledSquadTemplate, SquadSlotStatic, compile_squad_static};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    AllyWorldSummary, CompileView, DefaultRoleClass, MoveList, PaletteExtraMove, StartView,
    TeamStaticView, WorldView, compile_discovered_kit,
};

#[derive(Clone, Debug)]
pub struct TacticalHypothesis {
    pub roles: [ResolvedRole; 4],
    pub stances: [StanceId; 4],
    pub require_jet_mask: u8,
    pub seed_inputs: Vec<SlotLoadoutInput>,
}

/// Enumerates canonical `(StanceId, ResolvedRole)` squad hypotheses strictly from operator metadata,
/// explicit `RoleIntent` pins, and reachable gear domains — 100% invariant to unlocked seed gear!
pub fn enumerate_tactical_hypotheses(
    squad_template: &PreCompiledSquadTemplate,
    raw_inputs: &[SlotLoadoutInput],
    gear_scope: GearScope,
    domains: &[Vec<SlotGearCandidate>],
) -> Vec<TacticalHypothesis> {
    #[derive(Clone, Copy, Debug)]
    struct SlotOption {
        stance_id: StanceId,
        base_role: ResolvedRole,
        require_jet: bool,
        seed_cand_idx: usize,
    }

    let active_count = squad_template.slots.iter().filter(|s| s.is_some()).count() as u8;
    let mut slot_options: [Vec<SlotOption>; 4] =
        [Vec::new(), Vec::new(), Vec::new(), Vec::new()];

    for idx in 0..4 {
        let Some(tmpl) = squad_template.slots[idx].as_ref() else {
            continue;
        };
        let Some(dom) = domains.get(idx) else {
            continue;
        };
        if dom.is_empty() {
            continue;
        }
        let inp = &raw_inputs[idx];

        let mut reachable_stances: Vec<StanceId> = Vec::with_capacity(2);
        for &(sid, _) in &tmpl.kits_by_stance {
            if dom.iter().any(|c| c.panel.report.stance_id == sid)
                && !reachable_stances.contains(&sid)
            {
                reachable_stances.push(sid);
            }
        }
        if reachable_stances.is_empty() {
            reachable_stances.push(dom[0].panel.report.stance_id);
        }

        let pick_canonical_seed =
            |sid: StanceId, role: ResolvedRole, want_jet: bool| -> Option<usize> {
                dom.iter()
                    .enumerate()
                    .filter(|(_, c)| {
                        c.panel.report.stance_id == sid
                            && (!want_jet || c.panel.weapon_passive.kind == WeaponProcKind::Jet)
                    })
                    .max_by(|(_, a), (_, b)| {
                        let a_low_chg = a.charge_pieces <= 1;
                        let b_low_chg = b.charge_pieces <= 1;
                        let a_no_cdr = a.panel.report.combo_cd_reduction < 0.01;
                        let b_no_cdr = b.panel.report.combo_cd_reduction < 0.01;
                        let a_aura = role == ResolvedRole::PureSupport
                            && a.panel.suit_passive.is_damage_team_aura();
                        let b_aura = role == ResolvedRole::PureSupport
                            && b.panel.suit_passive.is_damage_team_aura();
                        a_low_chg
                            .cmp(&b_low_chg)
                            .then_with(|| a_no_cdr.cmp(&b_no_cdr))
                            .then_with(|| a_aura.cmp(&b_aura))
                            .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
                    })
                    .map(|(i, _)| i)
            };

        for &sid in &reachable_stances {
            let kit = tmpl.kit_for_stance(sid);
            let (probe_wisd, probe_will) = match sid {
                StanceId::WillDominant => (0, 1000),
                StanceId::Default | StanceId::WisdDominant => (1000, 0),
            };
            let tv = TeamStaticView {
                my_slot: idx as u8,
                slot_count: active_count,
                my_elem: dom[0].panel.report.element,
                slot0_elem: squad_template.slot0_elem,
                weapon_kind: WeaponProcKind::None,
                suit_kind: SuitProcKind::None,
                wisd: probe_wisd,
                will: probe_will,
                potential: tmpl.potential,
                elite: tmpl.elite,
                _marker: std::marker::PhantomData,
            };
            let def_role = match kit.default_role_class(tv) {
                DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
                DefaultRoleClass::SubCore => ResolvedRole::SubCore,
                DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
            };

            match inp.role_intent {
                RoleIntent::Auto => {
                    let my_elem = dom[0].panel.report.element;
                    let has_earlier_dedicated_primary = (0..idx).any(|oi| {
                        raw_inputs
                            .get(oi)
                            .is_some_and(|oinp| oinp.role_intent == RoleIntent::PrimaryCore)
                            || squad_template.slots[oi].as_ref().is_some_and(|ot| {
                                ot.kits_by_stance.len() == 1
                                    && domains.get(oi).is_some_and(|od| !od.is_empty())
                                    && {
                                        let (_, ref okit) = ot.kits_by_stance[0];
                                        let otv = TeamStaticView {
                                            my_slot: oi as u8,
                                            slot_count: active_count,
                                            my_elem: domains[oi][0].panel.report.element,
                                            slot0_elem: squad_template.slot0_elem,
                                            weapon_kind: WeaponProcKind::None,
                                            suit_kind: SuitProcKind::None,
                                            wisd: 1000,
                                            will: 0,
                                            potential: ot.potential,
                                            elite: ot.elite,
                                            _marker: std::marker::PhantomData,
                                        };
                                        okit.default_role_class(otv)
                                            == DefaultRoleClass::PrimaryCore
                                    }
                            })
                    });
                    let has_other_diff_elem_core = (0..4).any(|oi| {
                        oi != idx
                            && domains
                                .get(oi)
                                .is_some_and(|od| !od.is_empty() && od[0].panel.report.element != my_elem)
                            && (raw_inputs.get(oi).is_some_and(|oinp| {
                                matches!(oinp.role_intent, RoleIntent::PrimaryCore | RoleIntent::SubCore)
                            }) || squad_template.slots[oi].as_ref().is_some_and(|ot| {
                                ot.kits_by_stance.iter().any(|&(osid, ref okit)| {
                                    let otv = TeamStaticView {
                                        my_slot: oi as u8,
                                        slot_count: active_count,
                                        my_elem: domains[oi][0].panel.report.element,
                                        slot0_elem: squad_template.slot0_elem,
                                        weapon_kind: WeaponProcKind::None,
                                        suit_kind: SuitProcKind::None,
                                        wisd: if osid == StanceId::WillDominant { 0 } else { 1000 },
                                        will: if osid == StanceId::WillDominant { 1000 } else { 0 },
                                        potential: ot.potential,
                                        elite: ot.elite,
                                        _marker: std::marker::PhantomData,
                                    };
                                    okit.default_role_class(otv) != DefaultRoleClass::PureSupport
                                })
                            }))
                    });
                    if reachable_stances.len() > 1
                        && def_role == ResolvedRole::PrimaryCore
                        && idx > 0
                        && (has_earlier_dedicated_primary
                            || (my_elem != squad_template.slot0_elem && has_other_diff_elem_core))
                    {
                        continue;
                    }
                    if let Some(seed_i) = pick_canonical_seed(sid, def_role, false) {
                        slot_options[idx].push(SlotOption {
                            stance_id: sid,
                            base_role: def_role,
                            require_jet: false,
                            seed_cand_idx: seed_i,
                        });
                    }
                    // Flex-to-core branch (e.g. Kay + J.E.T.) when J.E.T. is reachable in the slot's domain
                    let jet_reachable = (gear_scope == GearScope::WeaponsAndEquips
                        || dom[0].panel.weapon_passive.kind == WeaponProcKind::Jet)
                        && dom.iter().any(|c| {
                            c.panel.report.stance_id == sid
                                && c.panel.weapon_passive.kind == WeaponProcKind::Jet
                        });
                    if kit.build_profile().can_flex_to_core
                        && def_role == ResolvedRole::PureSupport
                        && jet_reachable
                        && let Some(jet_i) = pick_canonical_seed(sid, ResolvedRole::SubCore, true)
                    {
                        slot_options[idx].push(SlotOption {
                            stance_id: sid,
                            base_role: ResolvedRole::SubCore,
                            require_jet: true,
                            seed_cand_idx: jet_i,
                        });
                    }
                }
                forced_intent => {
                    let forced_role = match forced_intent {
                        RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
                        RoleIntent::SubCore => ResolvedRole::SubCore,
                        RoleIntent::PureSupport => ResolvedRole::PureSupport,
                        RoleIntent::Auto => unreachable!(),
                    };
                    if reachable_stances.len() > 1 {
                        if forced_role == ResolvedRole::PureSupport
                            && sid != StanceId::WillDominant
                            && reachable_stances.contains(&StanceId::WillDominant)
                        {
                            continue;
                        }
                        if forced_role != ResolvedRole::PureSupport
                            && sid == StanceId::WillDominant
                            && reachable_stances.contains(&StanceId::WisdDominant)
                        {
                            continue;
                        }
                    }
                    let want_jet = forced_role != ResolvedRole::PureSupport
                        && kit.build_profile().can_flex_to_core
                        && dom.iter().any(|c| {
                            c.panel.report.stance_id == sid
                                && c.panel.weapon_passive.kind == WeaponProcKind::Jet
                        });
                    if let Some(seed_i) = pick_canonical_seed(sid, forced_role, want_jet)
                        .or_else(|| pick_canonical_seed(sid, forced_role, false))
                    {
                        slot_options[idx].push(SlotOption {
                            stance_id: sid,
                            base_role: forced_role,
                            require_jet: want_jet,
                            seed_cand_idx: seed_i,
                        });
                    }
                }
            }
        }

        if slot_options[idx].is_empty() {
            slot_options[idx].push(SlotOption {
                stance_id: dom[0].panel.report.stance_id,
                base_role: ResolvedRole::SubCore,
                require_jet: false,
                seed_cand_idx: 0,
            });
        }
    }

    // Build Cartesian product across active slots
    let mut combos: Vec<[Option<SlotOption>; 4]> = vec![[None, None, None, None]];
    for idx in 0..4 {
        if slot_options[idx].is_empty() {
            continue;
        }
        let mut next = Vec::with_capacity(combos.len() * slot_options[idx].len());
        for prev in &combos {
            for &opt in &slot_options[idx] {
                let mut arr = *prev;
                arr[idx] = Some(opt);
                next.push(arr);
            }
        }
        combos = next;
    }

    let mut ranked: Vec<(i32, TacticalHypothesis)> = Vec::with_capacity(combos.len());
    for combo in combos {
        let mut roles = [ResolvedRole::PureSupport; 4];
        let mut stances = [StanceId::Default; 4];
        let mut require_jet_mask = 0u8;
        let mut seed_inputs = raw_inputs.to_vec();

        for idx in 0..4 {
            if let Some(opt) = combo[idx] {
                roles[idx] = opt.base_role;
                stances[idx] = opt.stance_id;
                if opt.require_jet {
                    require_jet_mask |= 1u8 << idx;
                }
                if let Some(cand) = domains.get(idx).and_then(|d| d.get(opt.seed_cand_idx)) {
                    seed_inputs[idx] = cand.loadout.clone();
                }
            }
        }

        // Normalize PrimaryCore multiplicity:
        // - Keep all explicit `RoleIntent::PrimaryCore` pins (supports intentional dual-carry setups).
        // - Among `RoleIntent::Auto` slots, allow at most ONE PrimaryCore (demoting extra Auto PrimaryCores
        //   to SubCore, preferring dedicated single-stance PrimaryCores over dual-stance flex kits, then earlier slot).
        let explicit_primary_exists = (0..4).any(|i| {
            combo[i].is_some()
                && raw_inputs
                    .get(i)
                    .is_some_and(|inp| inp.role_intent == RoleIntent::PrimaryCore)
        });
        if explicit_primary_exists {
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
        } else {
            let auto_primaries: Vec<usize> = (0..4)
                .filter(|&i| combo[i].is_some() && roles[i] == ResolvedRole::PrimaryCore)
                .collect();
            if auto_primaries.len() > 1 {
                let keep_idx = auto_primaries
                    .iter()
                    .copied()
                    .min_by_key(|&i| {
                        let multi_stance = u8::from(
                            squad_template.slots[i]
                                .as_ref()
                                .is_some_and(|t| t.kits_by_stance.len() > 1),
                        );
                        (multi_stance, i)
                    })
                    .unwrap_or(auto_primaries[0]);
                for idx in auto_primaries {
                    if idx != keep_idx {
                        roles[idx] = ResolvedRole::SubCore;
                    }
                }
            }
        }

        // Guarantee at least 1 PrimaryCore using canonical seed panel proxies (never raw unlocked gear!)
        let mut primary_cnt = (0..4)
            .filter(|&i| combo[i].is_some() && roles[i] == ResolvedRole::PrimaryCore)
            .count();
        if primary_cnt == 0 {
            let mut best_slot: Option<(usize, u8, f64)> = None;
            for idx in 0..4 {
                let Some(opt) = combo[idx] else {
                    continue;
                };
                if raw_inputs
                    .get(idx)
                    .is_some_and(|inp| inp.role_intent == RoleIntent::PureSupport)
                {
                    continue;
                }
                if let Some(cand) = domains.get(idx).and_then(|d| d.get(opt.seed_cand_idx)) {
                    let role_tier = u8::from(roles[idx] == ResolvedRole::SubCore);
                    let score = score_panel_damage_proxy(&cand.panel, ResolvedRole::PrimaryCore);
                    if best_slot.is_none_or(|(_, bt, bs)| (role_tier, score) > (bt, bs)) {
                        best_slot = Some((idx, role_tier, score));
                    }
                }
            }
            if let Some((bidx, _, _)) = best_slot {
                roles[bidx] = ResolvedRole::PrimaryCore;
                primary_cnt = 1;
            }
        }

        // Prefer standard 1-PrimaryCore compositions first, while keeping up to 2 top hypotheses
        let mut prio = 0i32;
        if primary_cnt == 1 {
            prio += 100;
        } else if primary_cnt > 1 {
            prio -= (primary_cnt as i32 - 1) * 30;
        }
        if require_jet_mask != 0 {
            prio += 10;
        }

        ranked.push((
            prio,
            TacticalHypothesis {
                roles,
                stances,
                require_jet_mask,
                seed_inputs,
            },
        ));
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<TacticalHypothesis> = Vec::with_capacity(2);
    for (_, hyp) in ranked {
        if out.len() >= 2 {
            break;
        }
        if !out.iter().any(|h| {
            h.roles == hyp.roles
                && h.stances == hyp.stances
                && h.require_jet_mask == hyp.require_jet_mask
        }) {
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

    // Normalize Auto PrimaryCore multiplicity in direct panel/replay resolution as well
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
            target_inflict_elem: None,
            target_inflict_stacks: 0,
            target_last_arts_elem: None,
            target_break_stacks: 0,
            target_staggered: false,
            target_burning: false,
            target_conduct_level: 0,
            target_frozen: false,
            target_corrupt: false,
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

        let mut score = sp_per_sec * 120.0 + atk_dps_proxy * 0.04;
        if s.role == ResolvedRole::PrimaryCore {
            score += 95.0;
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
