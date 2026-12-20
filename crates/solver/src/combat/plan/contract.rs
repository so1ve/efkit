use crate::combat::api::{
    DerivedPolicyMeta, Elem, InstructionActionKind, OperatorPaletteReport, PaletteMoveSpecReport,
    ResolvedRole, RoleIntent, SlotLoadoutInput, SlotRoleReport,
};
use crate::combat::build::domain::score_panel_damage_proxy;
use crate::combat::build::panel::CompiledSlotPanel;
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::world::{SquadSlotStatic, compile_squad_static};
use crate::combat::operators::{
    ArtsAnomalyKind, ComboTriggerRule, CompileView, ContractList, DefaultRoleClass, ElemFilter,
    PaletteExtraMove, PhysAnomalyKind, StartView, TacticalContract, TeamStaticView, WorldView,
    compile_discovered_kit,
};

#[derive(Clone, Debug)]
pub struct AnchoredContract {
    pub slot: u8,
    pub contract: TacticalContract,
}

#[derive(Clone, Debug)]
pub struct SquadContractGraph {
    pub dominant_elem: Elem,
    pub items: Vec<AnchoredContract>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
}

impl SquadContractGraph {
    pub fn build(squad: &[SquadSlotStatic], inputs: &[SlotLoadoutInput]) -> Self {
        let slot0_elem = squad
            .iter()
            .find(|s| s.slot == 0)
            .map(|s| s.panel.report.element)
            .unwrap_or(Elem::Physical);
        let slot_count = squad.len() as u8;

        let mut items = Vec::new();
        let mut derived_policies = Vec::new();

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
            let mut cl = ContractList::default();
            s.kit.declare_contracts(s.role, tv, &mut cl);
            for c in cl.items {
                items.push(AnchoredContract {
                    slot: i as u8,
                    contract: c,
                });
            }
            s.kit.derived_policies(tv, &mut derived_policies);
        }

        // Determine dominant payoff element from highest-priority PayoffAnchor
        let mut best_prio = 0u16;
        let mut dominant_elem = slot0_elem;
        for ac in &items {
            if let TacticalContract::PayoffAnchor { elem, priority, .. } = ac.contract
                && priority >= best_prio
            {
                best_prio = priority;
                dominant_elem = elem;
            }
        }

        Self {
            dominant_elem,
            items,
            derived_policies,
        }
    }

    pub fn has_ult_role(&self, slot: u8) -> bool {
        self.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::PayoffAnchor {
                        action: InstructionActionKind::Ultimate,
                        ..
                    } | TacticalContract::ProvidesTimedBuff {
                        action: InstructionActionKind::Ultimate,
                        ..
                    } | TacticalContract::PlungeInteractiveField { .. }
                        | TacticalContract::TwoStageUltimate { .. }
                        | TacticalContract::ReducesSlot0ComboCd {
                            action: InstructionActionKind::Ultimate,
                            ..
                        }
                        | TacticalContract::SpBattery {
                            action: InstructionActionKind::Ultimate,
                            ..
                        }
                        | TacticalContract::ProducesInfliction {
                            action: InstructionActionKind::Ultimate,
                            ..
                        }
                        | TacticalContract::ProducesPhysBreak {
                            action: InstructionActionKind::Ultimate,
                            ..
                        }
                        | TacticalContract::PreUltSetup { .. }
                )
        })
    }

    pub fn slot_consumes_infliction_on_combo(&self, slot: u8) -> Option<(Elem, u8, u8)> {
        for ac in &self.items {
            if ac.slot == slot
                && let TacticalContract::ConsumesInflictionForVuln {
                    action: InstructionActionKind::Combo,
                    elem,
                    min_stacks,
                    ideal_stacks,
                    ..
                } = ac.contract
            {
                return Some((elem, min_stacks, ideal_stacks));
            }
        }
        None
    }

    pub fn slot_needs_final_strike_after_battle(&self, slot: u8) -> bool {
        self.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::ProducesInfliction {
                        action: InstructionActionKind::Battle,
                        needs_final_strike_followup: true,
                        ..
                    }
                )
        })
    }

    pub fn combo_trigger_for_slot(&self, slot: u8) -> Option<ComboTriggerRule> {
        for ac in &self.items {
            if ac.slot == slot
                && let TacticalContract::ComboTrigger { rule } = ac.contract
            {
                return Some(rule);
            }
        }
        None
    }

    pub fn slot_consumes_infliction_for_anomaly(
        &self,
        slot: u8,
    ) -> Option<(InstructionActionKind, Elem, ArtsAnomalyKind)> {
        for ac in &self.items {
            if ac.slot == slot
                && let TacticalContract::ConsumesInflictionForAnomaly {
                    action,
                    elem,
                    anomaly,
                } = ac.contract
            {
                return Some((action, elem, anomaly));
            }
        }
        None
    }

    pub fn slot_consumes_phys_break(
        &self,
        slot: u8,
    ) -> Option<(InstructionActionKind, &'static str, u8, PhysAnomalyKind)> {
        for ac in &self.items {
            if ac.slot == slot
                && let TacticalContract::ConsumesPhysBreak {
                    action: InstructionActionKind::Battle,
                    form_id,
                    min_stacks,
                    kind,
                } = ac.contract
            {
                return Some((InstructionActionKind::Battle, form_id, min_stacks, kind));
            }
        }
        None
    }

    pub fn slot_produces_phys_break_on_battle(&self, slot: u8) -> bool {
        self.items.iter().any(|ac| {
            ac.slot == slot
                && matches!(
                    ac.contract,
                    TacticalContract::ProducesPhysBreak {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                )
        })
    }

    pub fn slot_produces_infliction_on_battle(&self, slot: u8) -> Option<(Elem, bool)> {
        for ac in &self.items {
            if ac.slot == slot
                && let TacticalContract::ProducesInfliction {
                    action: InstructionActionKind::Battle,
                    elem,
                    copies_existing_arts,
                    ..
                } = ac.contract
            {
                return Some((elem, copies_existing_arts));
            }
        }
        None
    }

    pub fn wants_cross_corrupt(&self) -> bool {
        self.dominant_elem == Elem::Natural
            && self.items.iter().any(|ac| {
                matches!(
                    ac.contract,
                    TacticalContract::PayoffAnchor {
                        requires_anomaly_on_target: Some(ArtsAnomalyKind::Corrupt),
                        ..
                    }
                )
            })
    }

    pub fn has_hybrid_break_combo(&self) -> bool {
        self.items.iter().any(|ac| {
            matches!(
                ac.contract,
                TacticalContract::ComboTrigger {
                    rule: ComboTriggerRule::OnPhysBreakAndInfliction
                        | ComboTriggerRule::OnTargetControlledAfterBattleArm
                }
            )
        })
    }

    pub fn wants_any_spell_for_hybrid_combo(&self) -> bool {
        let any_dom_inflict_battle = self.items.iter().any(|ac| {
            matches!(
                ac.contract,
                TacticalContract::ProducesInfliction {
                    action: InstructionActionKind::Battle,
                    elem,
                    ..
                } if elem == self.dominant_elem
            )
        });
        !any_dom_inflict_battle
            && self.items.iter().any(|ac| {
                matches!(
                    ac.contract,
                    TacticalContract::ComboTrigger {
                        rule: ComboTriggerRule::OnPhysBreakAndInfliction
                    }
                )
            })
    }

    /// PureSupport 100-SP battle skills that either have no Battle tactical role in their current stance
    /// (e.g. `阵诀 意` `诀`, who copies inflictions via 0-SP Combo) or apply off-element spell inflictions
    /// without cross-element Corrupt synergy waste 100 SP and interfere with dominant-element stacks.
    pub fn slot_is_unproductive_pure_support_battle(
        &self,
        squad: &[SquadSlotStatic],
        slot: u8,
    ) -> bool {
        if squad.len() <= 1 {
            return false;
        }
        if squad.len() == 2 {
            let is_arts_copier = self.items.iter().any(|ac| {
                ac.slot == slot
                    && matches!(
                        ac.contract,
                        TacticalContract::ProducesInfliction {
                            copies_existing_arts: true,
                            ..
                        }
                    )
            });
            if !is_arts_copier {
                return false;
            }
        }
        let Some(member) = squad.get(slot as usize) else {
            return false;
        };
        if member.role != ResolvedRole::PureSupport {
            return false;
        }
        let has_helpful_battle = self.items.iter().any(|ac| {
            ac.slot == slot
                && match ac.contract {
                    TacticalContract::SpBattery {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                    | TacticalContract::ProvidesTimedBuff {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                    | TacticalContract::PayoffAnchor {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                    | TacticalContract::ConsumesPhysBreak {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                    | TacticalContract::ConsumesInflictionForAnomaly {
                        action: InstructionActionKind::Battle,
                        ..
                    }
                    | TacticalContract::StanceOpenerAndToggle { .. }
                    | TacticalContract::DamagePoolManualClose { .. } => true,
                    TacticalContract::ProducesPhysBreak {
                        action: InstructionActionKind::Battle,
                        ..
                    } => self.dominant_elem == Elem::Physical || self.has_hybrid_break_combo(),
                    _ => false,
                }
        });
        if has_helpful_battle {
            return false;
        }
        match self.slot_produces_infliction_on_battle(slot) {
            None => true,
            Some((elem, copies)) => {
                !copies
                    && elem != self.dominant_elem
                    && !(self.wants_cross_corrupt() && elem.is_spell())
                    && !(self.wants_any_spell_for_hybrid_combo() && elem.is_spell())
            }
        }
    }

    pub fn buffs_matching_elem(
        &self,
        elem: Elem,
    ) -> Vec<(u8, InstructionActionKind, &'static str, u64, bool, u16)> {
        let mut out = Vec::new();
        for ac in &self.items {
            if let TacticalContract::ProvidesTimedBuff {
                action,
                form_id,
                elem_filter: filter,
                dur_combat_ms,
                is_damage_pool,
                value_weight,
            } = ac.contract
                && (filter.matches(elem) || matches!(filter, ElemFilter::All))
            {
                out.push((
                    ac.slot,
                    action,
                    form_id,
                    dur_combat_ms,
                    is_damage_pool,
                    value_weight,
                ));
            }
        }
        out
    }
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

        let def_cls = kit.default_role_class(tv);
        let auto_role = match def_cls {
            DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
            DefaultRoleClass::SubCore => ResolvedRole::SubCore,
            DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
        };
        let resolved = match inp.role_intent {
            RoleIntent::Auto => auto_role,
            RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
            RoleIntent::SubCore => ResolvedRole::SubCore,
            RoleIntent::PureSupport => ResolvedRole::PureSupport,
        };

        let mut badge = panel.report.active_stance.clone();
        if badge.is_none()
            && panel.weapon_passive.kind == crate::combat::equipment::weapons::WeaponProcKind::Jet
            && resolved != ResolvedRole::PureSupport
        {
            badge = Some("J.E.T.副C".to_string());
        }
        raw_roles.push((resolved, badge));
    }

    // Guarantee at least 1 PrimaryCore if all active operators defaulted to SubCore/PureSupport under Auto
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
        if opt_panel.is_none() {
            continue;
        }
        let panel_rep = &opt_panel.as_ref().unwrap().report;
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
    let graph = SquadContractGraph::build(&squad, inputs);
    let any_plunge_field = graph
        .items
        .iter()
        .any(|ac| matches!(ac.contract, TacticalContract::PlungeInteractiveField { .. }));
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

        let has_damage_pool = graph.items.iter().any(|ac| {
            ac.slot == i as u8
                && matches!(
                    ac.contract,
                    TacticalContract::ProvidesTimedBuff {
                        is_damage_pool: true,
                        ..
                    }
                )
        });
        let has_plunge_field = graph.items.iter().any(|ac| {
            ac.slot == i as u8
                && matches!(ac.contract, TacticalContract::PlungeInteractiveField { .. })
        });

        out.push(OperatorPaletteReport {
            slot: s.slot,
            operator_id: s.operator_id.clone(),
            operator_name: s.operator_name.clone(),
            moves,
            has_damage_pool,
            has_plunge_field,
        });
    }
    out
}

pub fn select_controller_candidates(
    catalog: &CombatCatalogIndex,
    inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<String>)],
    pinned_main_control: Option<&str>,
) -> Vec<u8> {
    let squad = compile_squad_static(catalog, inputs, panels, roles);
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

    let graph = SquadContractGraph::build(&squad, inputs);

    // Score each slot as on-field main controller:
    // 1. SP generation per combat second from normal attack Final Strike
    // 2. Normal attack DPS contribution
    // 3. Bonus if PrimaryCore or has self-controlled Final Strike / Takeover synergy
    let mut scored: Vec<(u8, f64)> = Vec::with_capacity(squad.len());
    let dummy_has = |_: &str| false;

    for (i, s) in squad.iter().enumerate() {
        let st = s.kit.initial_state(StartView {
            hot_start: false,
            slot: i as u8,
        });
        let dummy_view = WorldView {
            my_slot: i as u8,
            controller_slot: i as u8,
            slot0_elem: squad
                .iter()
                .find(|x| x.slot == 0)
                .map(|x| x.panel.report.element)
                .unwrap_or(Elem::Physical),
            elapsed_ms: 0,
            combat_ms: 0,
            sp_milli: 200_000,
            my_energy_milli: 0,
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
            target_has_originium_crystal: false,
            target_has_damage_pool_owned_by_me: false,
            target_damage_pool_remain_ms: 0,
            active_combo_prompt: None,
            has_buff_key: &dummy_has,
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

        let has_long_takeover = s.role == ResolvedRole::PrimaryCore
            && graph.items.iter().any(|ac| {
                ac.slot == i as u8
                    && matches!(
                        ac.contract,
                        TacticalContract::PayoffAnchor {
                            action: InstructionActionKind::Ultimate,
                            is_takeover_window_ms: Some(w),
                            ..
                        } if w >= 15_000
                    )
            });

        let mut score = sp_per_sec * 120.0 + atk_dps_proxy * 0.04;
        if s.role == ResolvedRole::PrimaryCore {
            score += 95.0;
        }
        if has_long_takeover {
            score += 75.0;
        }
        if graph.slot_needs_final_strike_after_battle(i as u8) {
            score += 130.0;
        }
        scored.push((i as u8, score));
    }

    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    if scored.len() >= 2 {
        let (idx0, sc0) = scored[0];
        let (idx1, sc1) = scored[1];
        let top_is_long_takeover = squad[idx0 as usize].role == ResolvedRole::PrimaryCore
            && graph.items.iter().any(|ac| {
                ac.slot == idx0
                    && matches!(
                        ac.contract,
                        TacticalContract::PayoffAnchor {
                            action: InstructionActionKind::Ultimate,
                            is_takeover_window_ms: Some(w),
                            ..
                        } if w >= 15_000
                    )
            });
        let keep_second = !top_is_long_takeover
            || squad[idx1 as usize].role == ResolvedRole::PrimaryCore
            || graph.slot_needs_final_strike_after_battle(idx1)
            || sc1 + 75.0 >= sc0;
        if !keep_second {
            return vec![idx0];
        }
    }
    scored.into_iter().take(2).map(|(idx, _)| idx).collect()
}
