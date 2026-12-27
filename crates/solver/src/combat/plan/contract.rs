use std::sync::Arc;

use crate::combat::api::{
    Elem, GearScope, InstructionActionKind, OperatorPaletteReport, PaletteMoveSpecReport,
    ResolvedRole, RoleBadgeKey, RoleIntent, SlotLoadoutInput, StanceId,
};
use crate::combat::build::domain::{SlotEquipUniverse, enumerate_weapon_candidates};
use crate::combat::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel,
};
use crate::combat::build::roles::resolve_slot_role;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::world::{
    PreCompiledSquadTemplate, SquadSlotStatic, compile_squad_static,
};
use crate::combat::operators::{
    DefaultRoleClass, MoveList, MoveTacticalRole, PaletteExtraMove, StartView, TeamStaticView,
};

#[derive(Clone)]
pub struct TacticalHypothesis {
    pub roles: [ResolvedRole; 4],
    pub universe_roles: [ResolvedRole; 4],
    pub promoted_from_subcore: [bool; 4],
    pub stances: [StanceId; 4],
    pub seed_inputs: Vec<SlotLoadoutInput>,
    pub universes: [Option<Arc<SlotEquipUniverse>>; 4],
}

/// Each branch fixes a reachable stance and the role implied by its weapons.
/// Squad-level primary selection happens only after all slots are combined.
pub fn enumerate_tactical_hypotheses(
    squad_template: &PreCompiledSquadTemplate,
    raw_inputs: &[SlotLoadoutInput],
    gear_scope: GearScope,
) -> Vec<TacticalHypothesis> {
    let team_auras = collect_team_panel_auras(raw_inputs);
    let tv = TeamStaticView {
        slot0_elem: squad_template.slot0_elem,
    };
    let mut combos = vec![TacticalHypothesis {
        roles: [ResolvedRole::PureSupport; 4],
        universe_roles: [ResolvedRole::PureSupport; 4],
        promoted_from_subcore: [false; 4],
        stances: [StanceId::Default; 4],
        seed_inputs: raw_inputs.to_vec(),
        universes: [None, None, None, None],
    }];
    let mut slot_specs: [Vec<(StanceId, ResolvedRole, Vec<String>)>; 4] =
        std::array::from_fn(|_| Vec::new());
    let mut build_jobs: Vec<(usize, StanceId, ResolvedRole, Vec<String>)> = Vec::new();
    for (idx, inp) in raw_inputs.iter().take(4).enumerate() {
        if inp.is_empty_slot() {
            continue;
        }
        let Some(tmpl) = &squad_template.slots[idx] else {
            return Vec::new();
        };
        let op = &CATALOG.raw.operators[tmpl.operator_id];
        let weapons = enumerate_weapon_candidates(op, inp, gear_scope);
        let mut any_for_slot = false;
        for &(sid, ref kit) in &tmpl.kits_by_stance {
            let support_stance = kit.default_role_class(tv) == DefaultRoleClass::PureSupport;
            if tmpl.kits_by_stance.len() > 1
                && inp.role_intent != RoleIntent::Auto
                && (inp.role_intent == RoleIntent::PureSupport) != support_stance
            {
                continue;
            }
            let mut groups: Vec<(ResolvedRole, Vec<String>)> = Vec::new();
            let mut trial = inp.clone();
            for wid in &weapons {
                trial.weapon_id.clone_from(wid);
                let Some(panel) = compute_single_slot_panel(&trial, &team_auras) else {
                    continue;
                };
                let role = resolve_slot_role(kit, tv, &panel.weapon_passive, inp.role_intent);
                if let Some((_, ids)) = groups.iter_mut().find(|(r, _)| *r == role) {
                    if support_stance
                        && panel.weapon_passive.is_team_aura()
                        && ids[0] != inp.weapon_id
                    {
                        ids.insert(0, wid.clone());
                    } else {
                        ids.push(wid.clone());
                    }
                } else {
                    groups.push((role, vec![wid.clone()]));
                }
            }
            for (role, ids) in groups {
                any_for_slot = true;
                slot_specs[idx].push((sid, role, ids.clone()));
                build_jobs.push((idx, sid, role, ids));
            }
        }
        if !any_for_slot {
            return Vec::new();
        }
    }

    let built_universes: rustc_hash::FxHashMap<
        (usize, StanceId, ResolvedRole, Vec<String>),
        Arc<SlotEquipUniverse>,
    > = crate::par_map(&build_jobs, |(idx, sid, role, ids)| {
        SlotEquipUniverse::build(
            &raw_inputs[*idx],
            *role,
            gear_scope,
            &team_auras,
            *sid,
            ids.clone(),
        )
        .map(|u| ((*idx, *sid, *role, ids.clone()), Arc::new(u)))
    })
    .into_iter()
    .flatten()
    .collect();

    for (idx, inp) in raw_inputs.iter().take(4).enumerate() {
        if inp.is_empty_slot() {
            continue;
        }
        let mut next = Vec::new();
        for (sid, role, ids) in &slot_specs[idx] {
            let Some(universe) = built_universes.get(&(idx, *sid, *role, ids.clone())) else {
                continue;
            };
            for prev in &combos {
                let mut hyp = prev.clone();
                hyp.roles[idx] = *role;
                hyp.universe_roles[idx] = *role;
                hyp.stances[idx] = *sid;
                hyp.seed_inputs[idx].clone_from(&universe.baseline_0charge_loadout);
                hyp.universes[idx] = Some(Arc::clone(universe));
                next.push(hyp);
            }
        }
        if next.is_empty() {
            return Vec::new();
        }
        combos = next;
    }

    let has_core_stance: [bool; 4] = std::array::from_fn(|idx| {
        squad_template.slots[idx].as_ref().is_some_and(|tmpl| {
            tmpl.kits_by_stance.len() > 1
                && tmpl
                    .kits_by_stance
                    .iter()
                    .any(|(_, kit)| kit.default_role_class(tv) != DefaultRoleClass::PureSupport)
        })
    });
    let auto: Vec<_> = raw_inputs
        .iter()
        .take(4)
        .enumerate()
        .filter(|(_, inp)| !inp.is_empty_slot() && inp.role_intent == RoleIntent::Auto)
        .map(|(i, _)| i)
        .collect();
    let explicit_primary = raw_inputs
        .iter()
        .take(4)
        .any(|inp| !inp.is_empty_slot() && inp.role_intent == RoleIntent::PrimaryCore);

    let mut promoted_jobs: Vec<(usize, StanceId, Vec<String>)> = Vec::new();
    if !explicit_primary && !auto.is_empty() {
        for hyp in &combos {
            let orig_roles = hyp.roles;
            let mut sub_roles = hyp.roles;
            let mut primaries = Vec::new();
            for &idx in &auto {
                if sub_roles[idx] == ResolvedRole::PrimaryCore {
                    primaries.push(idx);
                    sub_roles[idx] = ResolvedRole::SubCore;
                }
            }
            if primaries.is_empty() {
                primaries.extend(
                    auto.iter()
                        .copied()
                        .filter(|&idx| sub_roles[idx] != ResolvedRole::PureSupport),
                );
            }
            if primaries.is_empty() {
                primaries.extend(auto.iter().copied().filter(|&idx| !has_core_stance[idx]));
            }
            if primaries.is_empty() {
                primaries = auto.clone();
            }
            for idx in primaries {
                if orig_roles[idx] != ResolvedRole::PrimaryCore
                    && let Some(prev_u) = hyp.universes[idx].as_deref()
                {
                    let key = (idx, hyp.stances[idx], prev_u.weapon_ids.clone());
                    if !promoted_jobs.contains(&key) {
                        promoted_jobs.push(key);
                    }
                }
            }
        }
    }
    let promoted_universes: rustc_hash::FxHashMap<
        (usize, StanceId, Vec<String>),
        Arc<SlotEquipUniverse>,
    > = crate::par_map(&promoted_jobs, |(idx, sid, wids)| {
        SlotEquipUniverse::build(
            &raw_inputs[*idx],
            ResolvedRole::PrimaryCore,
            gear_scope,
            &team_auras,
            *sid,
            wids.clone(),
        )
        .map(|u| ((*idx, *sid, wids.clone()), Arc::new(u)))
    })
    .into_iter()
    .flatten()
    .collect();

    let mut out = Vec::new();
    for mut hyp in combos {
        let orig_roles = hyp.roles;
        let mut primaries = Vec::new();
        for &idx in &auto {
            if hyp.roles[idx] == ResolvedRole::PrimaryCore {
                primaries.push(idx);
                hyp.roles[idx] = ResolvedRole::SubCore;
            }
        }
        if explicit_primary || auto.is_empty() {
            out.push(hyp);
            continue;
        }
        if primaries.is_empty() {
            primaries.extend(
                auto.iter()
                    .copied()
                    .filter(|&idx| hyp.roles[idx] != ResolvedRole::PureSupport),
            );
        }
        if primaries.is_empty() {
            primaries.extend(auto.iter().copied().filter(|&idx| !has_core_stance[idx]));
        }
        if primaries.is_empty() {
            primaries = auto.clone();
        }
        for idx in primaries {
            let mut branch = hyp.clone();
            branch.roles[idx] = ResolvedRole::PrimaryCore;
            branch.promoted_from_subcore[idx] = orig_roles[idx] == ResolvedRole::SubCore;
            if orig_roles[idx] != ResolvedRole::PrimaryCore
                && let Some(prev_u) = branch.universes[idx].as_deref()
                && let Some(rebuilt) =
                    promoted_universes.get(&(idx, branch.stances[idx], prev_u.weapon_ids.clone()))
            {
                branch.universe_roles[idx] = ResolvedRole::PrimaryCore;
                branch.seed_inputs[idx].clone_from(&rebuilt.baseline_0charge_loadout);
                branch.universes[idx] = Some(Arc::clone(rebuilt));
            }
            out.push(branch);
        }
    }
    out
}

pub fn build_squad_palettes(
    inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<RoleBadgeKey>)],
) -> Vec<OperatorPaletteReport> {
    let squad = compile_squad_static(inputs, panels, roles);
    if squad.is_empty() {
        return Vec::new();
    }
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let mut slot_has_plunge = [false; 4];
    let mut slot_has_pool = [false; 4];
    let mut probe_moves = MoveList {
        items: Vec::with_capacity(8),
    };
    for (i, s) in squad.iter().enumerate().take(4) {
        let st = s.kit.initial_state(StartView { hot_start: false });
        let view = s.probe_world_view(i as u8, slot0_elem);
        probe_moves.items.clear();
        s.kit.describe_moves(&st, view, &mut probe_moves);
        slot_has_plunge[i] = probe_moves
            .items
            .iter()
            .any(|m| m.tactical_role == MoveTacticalRole::PlungeEnabler);
        slot_has_pool[i] = probe_moves
            .items
            .iter()
            .any(|m| m.waits_for_inflight_damage);
    }
    let any_plunge_field = slot_has_plunge.iter().any(|&v| v);

    let mut out = Vec::with_capacity(squad.len());
    for (i, s) in squad.iter().enumerate() {
        let tv = TeamStaticView { slot0_elem };

        let mut moves = vec![
            PaletteMoveSpecReport {
                action: InstructionActionKind::Battle,
                form_id: None,
                variant_key: None,
                cue_hint_key: "spend_1_sp".to_string(),
                needs_main_control: false,
            },
            PaletteMoveSpecReport {
                action: InstructionActionKind::Combo,
                form_id: None,
                variant_key: None,
                cue_hint_key: "combo_ready".to_string(),
                needs_main_control: false,
            },
            PaletteMoveSpecReport {
                action: InstructionActionKind::Ultimate,
                form_id: None,
                variant_key: None,
                cue_hint_key: "ult_ready".to_string(),
                needs_main_control: false,
            },
            PaletteMoveSpecReport {
                action: InstructionActionKind::SwitchController,
                form_id: None,
                variant_key: None,
                cue_hint_key: "switch_controller".to_string(),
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
                variant_key: if ex.variant_key.is_empty() {
                    None
                } else {
                    Some(ex.variant_key.to_string())
                },
                cue_hint_key: ex.cue_hint_key.to_string(),
                needs_main_control: false,
            });
        }
        if any_plunge_field {
            moves.push(PaletteMoveSpecReport {
                action: InstructionActionKind::Plunge,
                form_id: Some("plunge".to_string()),
                variant_key: Some("plunge".to_string()),
                cue_hint_key: "plunge_in_field".to_string(),
                needs_main_control: true,
            });
        }

        out.push(OperatorPaletteReport {
            slot: s.slot,
            operator_id: s.operator_id.to_string(),
            moves,
            has_damage_pool: slot_has_pool.get(i).copied().unwrap_or(false),
            has_plunge_field: slot_has_plunge.get(i).copied().unwrap_or(false),
        });
    }
    out
}

pub fn select_controller_candidates(
    squad: &[SquadSlotStatic],
    pinned_main_control: Option<&str>,
) -> Vec<u8> {
    if let Some(pin_raw) = pinned_main_control
        && !pin_raw.trim().is_empty()
        && let Some(pos) = squad.iter().position(|s| {
            s.operator_id == pin_raw.trim()
                || crate::combat::operators::OperatorId::from_id_or_alias(pin_raw.trim())
                    .is_some_and(|op| op.as_char_id() == s.operator_id)
        })
    {
        return vec![pos as u8];
    }

    (0..squad.len() as u8).collect()
}
