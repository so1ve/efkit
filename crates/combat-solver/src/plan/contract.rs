use std::sync::Arc;

use crate::api::{
    Elem, GearScope, InstructionActionKind, OperatorPaletteReport, PaletteMoveSpecReport,
    ResolvedRole, RoleBadgeKey, RoleIntent, SlotLoadoutInput, StanceId,
};
use crate::build::domain::{
    PreCompiledSquadTemplate, SlotEquipUniverse, UltimateChargeProfile,
    enumerate_weapon_candidates, locked_weapon_counts,
};
use crate::build::panel::{CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel};
use crate::build::roles::resolve_slot_role;
use crate::catalog::CATALOG;
use crate::engine::world::{SquadSlotStatic, compile_squad_static, find_slot_by_operator_key};
use crate::operators::{MoveFlags, MoveList, PaletteExtraMove, StartView, TeamStaticView};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TacticalWeaponFamily<'a> {
    pub stances: [StanceId; 4],
    pub weapon_groups: [Option<&'a [String]>; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TacticalBeamIdentity<'a> {
    pub stances: [StanceId; 4],
    pub roles: [ResolvedRole; 4],
    pub weapon_groups: [Option<&'a [String]>; 4],
}

#[derive(Clone)]
pub struct TacticalHypothesis {
    pub roles: [ResolvedRole; 4],
    pub stances: [StanceId; 4],
    pub seed_inputs: Vec<SlotLoadoutInput>,
    pub universes: [Option<Arc<SlotEquipUniverse>>; 4],
}

impl TacticalHypothesis {
    pub fn weapon_family(&self) -> TacticalWeaponFamily<'_> {
        TacticalWeaponFamily {
            stances: self.stances,
            weapon_groups: std::array::from_fn(|i| {
                self.universes[i]
                    .as_deref()
                    .map(|u| u.weapon_ids.as_slice())
            }),
        }
    }

    pub fn beam_identity(&self) -> TacticalBeamIdentity<'_> {
        TacticalBeamIdentity {
            stances: self.stances,
            roles: self.roles,
            weapon_groups: std::array::from_fn(|i| {
                self.universes[i]
                    .as_deref()
                    .map(|u| u.weapon_ids.as_slice())
            }),
        }
    }

    pub fn same_weapon_family(&self, other: &Self) -> bool {
        self.weapon_family() == other.weapon_family()
    }
}

/// Each branch fixes a reachable stance and the role implied by its weapons.
/// Squad-level primary selection happens only after all slots are combined.
pub fn enumerate_tactical_hypotheses(
    squad_template: &PreCompiledSquadTemplate,
    raw_inputs: &[SlotLoadoutInput],
    gear_scope: GearScope,
    weapon_copy_limits: Option<&std::collections::BTreeMap<String, u8>>,
) -> Vec<TacticalHypothesis> {
    let team_auras = collect_team_panel_auras(raw_inputs);
    let locked_counts = locked_weapon_counts(raw_inputs);
    let tv = TeamStaticView {
        slot0_elem: squad_template.slot0_elem,
    };
    let mut combos = vec![TacticalHypothesis {
        roles: [ResolvedRole::PureSupport; 4],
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
        let weapons =
            enumerate_weapon_candidates(op, inp, gear_scope, weapon_copy_limits, &locked_counts);
        let mut any_for_slot = false;
        for &(sid, ref kit) in &tmpl.kits_by_stance {
            let support_stance = kit.default_role_class(tv) == ResolvedRole::PureSupport;
            if tmpl.kits_by_stance.len() > 1
                && inp.role_intent != RoleIntent::Auto
                && (inp.role_intent == RoleIntent::PureSupport) != support_stance
            {
                continue;
            }
            let mut groups: Vec<(ResolvedRole, Vec<String>)> = Vec::new();
            let mut trial = inp.clone();
            for wid in &weapons {
                trial.apply_weapon_candidate(wid);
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

    let mut built_universes: rustc_hash::FxHashMap<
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
                    .any(|(_, kit)| kit.default_role_class(tv) != ResolvedRole::PureSupport)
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

    let mut pending: Vec<(TacticalHypothesis, [ResolvedRole; 4])> = Vec::new();
    for mut hyp in combos {
        let orig_roles = hyp.roles;
        if explicit_primary || auto.is_empty() {
            for &idx in &auto {
                if hyp.roles[idx] == ResolvedRole::PrimaryCore {
                    hyp.roles[idx] = ResolvedRole::SubCore;
                }
            }
            pending.push((hyp, orig_roles));
            continue;
        }
        for idx in select_auto_primaries(&mut hyp.roles, &auto, &has_core_stance) {
            let mut branch = hyp.clone();
            branch.roles[idx] = ResolvedRole::PrimaryCore;
            pending.push((branch, orig_roles));
        }
    }

    let mut role_change_jobs: Vec<(usize, StanceId, ResolvedRole, Vec<String>)> = Vec::new();
    for (branch, orig_roles) in &pending {
        for idx in 0..4 {
            if branch.roles[idx] == orig_roles[idx] {
                continue;
            }
            let Some(prev_u) = branch.universes[idx].as_deref() else {
                continue;
            };
            let key = (
                idx,
                branch.stances[idx],
                branch.roles[idx],
                prev_u.weapon_ids.clone(),
            );
            if !built_universes.contains_key(&key) && !role_change_jobs.contains(&key) {
                role_change_jobs.push(key);
            }
        }
    }

    if !role_change_jobs.is_empty() {
        let rebuilt = crate::par_map(&role_change_jobs, |(idx, sid, role, wids)| {
            SlotEquipUniverse::build(
                &raw_inputs[*idx],
                *role,
                gear_scope,
                &team_auras,
                *sid,
                wids.clone(),
            )
            .map(|u| ((*idx, *sid, *role, wids.clone()), Arc::new(u)))
        });
        built_universes.extend(rebuilt.into_iter().flatten());
    }

    let mut out = Vec::with_capacity(pending.len());
    for (mut branch, orig_roles) in pending {
        for idx in 0..4 {
            if branch.roles[idx] == orig_roles[idx] {
                continue;
            }
            let Some(prev_u) = branch.universes[idx].as_deref() else {
                continue;
            };
            let key = (
                idx,
                branch.stances[idx],
                branch.roles[idx],
                prev_u.weapon_ids.clone(),
            );
            if let Some(rebuilt) = built_universes.get(&key) {
                branch.seed_inputs[idx].clone_from(&rebuilt.baseline_0charge_loadout);
                branch.universes[idx] = Some(Arc::clone(rebuilt));
            }
        }
        out.push(branch);
    }
    out
}

fn select_auto_primaries(
    roles: &mut [ResolvedRole; 4],
    auto: &[usize],
    has_core_stance: &[bool; 4],
) -> Vec<usize> {
    let mut primaries = Vec::new();
    for &idx in auto {
        if roles[idx] == ResolvedRole::PrimaryCore {
            primaries.push(idx);
            roles[idx] = ResolvedRole::SubCore;
        }
    }
    if primaries.is_empty() {
        primaries.extend(
            auto.iter()
                .copied()
                .filter(|&idx| roles[idx] != ResolvedRole::PureSupport),
        );
    }
    if primaries.is_empty() {
        primaries.extend(auto.iter().copied().filter(|&idx| !has_core_stance[idx]));
    }
    if primaries.is_empty() {
        primaries = auto.to_vec();
    }
    primaries
}

pub fn build_squad_palettes(
    inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<RoleBadgeKey>)],
) -> Vec<OperatorPaletteReport> {
    let plain_roles: Vec<ResolvedRole> = roles.iter().map(|&(r, _)| r).collect();
    let squad = compile_squad_static(inputs, panels, &plain_roles);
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
    let mut probe_moves = MoveList::default();
    for (i, s) in squad.iter().enumerate().take(4) {
        let st = s.kit.initial_state(StartView { hot_start: false });
        let view = s.probe_world_view(i as u8, slot0_elem);

        s.kit.describe_moves(&st, view, &mut probe_moves);
        slot_has_plunge[i] = UltimateChargeProfile::probe_slot(s, slot0_elem, i == 0).plunge_field;
        slot_has_pool[i] = probe_moves
            .iter()
            .any(|m| m.flags.contains(MoveFlags::OPENS_DAMAGE_POOL));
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
        && let Some(pos) = find_slot_by_operator_key(squad, pin_raw)
    {
        return vec![pos as u8];
    }

    (0..squad.len() as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::panel::compute_squad_panels;

    fn make_slot(op_key: &str, role_intent: RoleIntent) -> SlotLoadoutInput {
        let op = CATALOG.resolve_operator(op_key).unwrap();
        SlotLoadoutInput {
            operator_id: op.id.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: op.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [9, 9, 4],
            weapon_pool: None,
            equip_ids: [String::new(), String::new(), String::new(), String::new()],
            equip_forge: 3,
            role_intent,
            weapon_locked: false,
            equip_locked: [false; 4],
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }
    }

    #[test]
    fn demoted_primary_rebuilds_universe_for_subcore_in_auto_and_explicit_paths() {
        // Two default PrimaryCore operators in Auto: each branch demotes the other to SubCore.
        let inputs = vec![
            make_slot("rossi", RoleIntent::Auto),
            make_slot("endministrator", RoleIntent::Auto),
        ];
        let panels = compute_squad_panels(&inputs);
        let tmpl = PreCompiledSquadTemplate::build(&inputs, &panels);
        let hyps = enumerate_tactical_hypotheses(&tmpl, &inputs, GearScope::KeepWeapons, None);
        assert_eq!(hyps.len(), 2);

        let team_auras = collect_team_panel_auras(&inputs);
        for hyp in &hyps {
            for idx in 0..2 {
                let u = hyp.universes[idx].as_deref().unwrap();
                let direct = SlotEquipUniverse::build(
                    &inputs[idx],
                    hyp.roles[idx],
                    GearScope::KeepWeapons,
                    &team_auras,
                    hyp.stances[idx],
                    u.weapon_ids.clone(),
                )
                .unwrap();
                assert_eq!(
                    hyp.seed_inputs[idx].weapon_id,
                    u.baseline_0charge_loadout.weapon_id
                );
                assert_eq!(
                    hyp.seed_inputs[idx].equip_ids,
                    u.baseline_0charge_loadout.equip_ids
                );
                assert_eq!(u.charge_envelope, direct.charge_envelope);
                assert_eq!(
                    u.baseline_0charge_loadout.equip_ids,
                    direct.baseline_0charge_loadout.equip_ids
                );
                assert_eq!(
                    u.max_charge_loadout.equip_ids,
                    direct.max_charge_loadout.equip_ids
                );
                match hyp.roles[idx] {
                    ResolvedRole::PrimaryCore => {
                        assert_eq!(u.charge_envelope.mild_slope, 0.28);
                        assert_eq!(u.charge_envelope.steep_slope, 0.85);
                    }
                    ResolvedRole::SubCore => {
                        assert_eq!(
                            u.charge_envelope.mild_slope, 0.12,
                            "demoted slot {idx} must use SubCore mild_slope"
                        );
                        assert_eq!(
                            u.charge_envelope.steep_slope, 0.38,
                            "demoted slot {idx} must use SubCore steep_slope"
                        );
                    }
                    ResolvedRole::PureSupport => panic!("unexpected PureSupport"),
                }
            }
        }
        assert_ne!(hyps[0].beam_identity(), hyps[1].beam_identity());
        assert!(hyps[0].same_weapon_family(&hyps[1]));

        // Explicit PrimaryCore on slot 1 forces Auto default PrimaryCore on slot 0 to demote.
        let explicit_inputs = vec![
            make_slot("rossi", RoleIntent::Auto),
            make_slot("perlica", RoleIntent::PrimaryCore),
        ];
        let exp_panels = compute_squad_panels(&explicit_inputs);
        let exp_tmpl = PreCompiledSquadTemplate::build(&explicit_inputs, &exp_panels);
        let exp_hyps = enumerate_tactical_hypotheses(
            &exp_tmpl,
            &explicit_inputs,
            GearScope::KeepWeapons,
            None,
        );
        assert_eq!(exp_hyps.len(), 1);
        assert_eq!(exp_hyps[0].roles[0], ResolvedRole::SubCore);
        assert_eq!(exp_hyps[0].roles[1], ResolvedRole::PrimaryCore);
        let u0 = exp_hyps[0].universes[0].as_deref().unwrap();
        let exp_auras = collect_team_panel_auras(&explicit_inputs);
        let direct_u0 = SlotEquipUniverse::build(
            &explicit_inputs[0],
            ResolvedRole::SubCore,
            GearScope::KeepWeapons,
            &exp_auras,
            exp_hyps[0].stances[0],
            u0.weapon_ids.clone(),
        )
        .unwrap();
        assert_eq!(u0.charge_envelope, direct_u0.charge_envelope);
        assert_eq!(u0.charge_envelope.mild_slope, 0.12);
        assert_eq!(u0.charge_envelope.steep_slope, 0.38);
        assert_eq!(
            exp_hyps[0].seed_inputs[0].weapon_id,
            u0.baseline_0charge_loadout.weapon_id
        );
        assert_eq!(
            exp_hyps[0].seed_inputs[0].equip_ids,
            u0.baseline_0charge_loadout.equip_ids
        );
        assert_eq!(
            u0.baseline_0charge_loadout.equip_ids,
            direct_u0.baseline_0charge_loadout.equip_ids
        );
    }

    #[test]
    fn beam_identity_and_weapon_family_distinguish_weapon_induced_roles_with_same_stances() {
        let inputs = vec![
            make_slot("typhoeus", RoleIntent::Auto),
            make_slot("kay", RoleIntent::Auto),
        ];
        let panels = compute_squad_panels(&inputs);
        let tmpl = PreCompiledSquadTemplate::build(&inputs, &panels);
        let hyps = enumerate_tactical_hypotheses(&tmpl, &inputs, GearScope::WeaponsAndEquips, None);
        let support_hyp = hyps
            .iter()
            .find(|h| h.roles[1] == ResolvedRole::PureSupport)
            .expect("expected PureSupport weapon branch");
        let subcore_hyp = hyps
            .iter()
            .find(|h| h.roles[1] == ResolvedRole::SubCore)
            .expect("expected SubCore weapon branch");

        assert_eq!(support_hyp.stances, subcore_hyp.stances);
        assert_ne!(support_hyp.beam_identity(), subcore_hyp.beam_identity());
        assert!(!support_hyp.same_weapon_family(subcore_hyp));
    }
}
