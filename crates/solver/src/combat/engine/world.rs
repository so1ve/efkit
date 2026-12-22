use crate::combat::api::{
    ActorActionSpan, BuffCoverageSpan, ChainStageSpan, CinematicSpan, DamageBreakdownReport, Elem,
    HitTickReport, HudBadgeSpec, HudEnemySnap, HudKeyframe, HudPromptSpec, HudSkillReadySpec,
    HudUltWindowSpec, InstructionActionKind, ResolvedRole, ScenarioMode, SlotLoadoutInput,
    StanceId, TargetInput,
};
use crate::combat::build::panel::CompiledSlotPanel;
use crate::combat::catalog::{CombatCatalogIndex, SkillSlotKey};
use crate::combat::engine::clock::DualClock;
use crate::combat::equipment::suits::StackTimersMs;
use crate::combat::operators::{
    AllyWorldSummary, BuffKind, ComboPromptSummary, CompileView, CompiledKitEnum, ElemFilter,
    EnergySourceTag, FieldKind, HitSkillKind, LocalStateEnum, MoveBlock, MoveList, StartView,
    TargetEntityKind, WorldView, compile_discovered_kit, query_operator_stances,
};

pub const MAX_SP_MILLI: i64 = 300_000;
pub const COLD_START_SP_MILLI: i64 = 200_000;
pub const NATURAL_SP_PER_COMBAT_MS: i64 = 8; // 8.0 SP/s

#[derive(Clone)]
pub struct SquadSlotStatic {
    pub slot: u8,
    pub level: u8,
    pub operator_name: String,
    pub operator_id: String,
    pub role: ResolvedRole,
    pub role_badge: Option<String>,
    pub panel: CompiledSlotPanel,
    pub kit: CompiledKitEnum,
    pub plunge_mult: f64,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
}

pub fn compile_squad_static(
    catalog: &CombatCatalogIndex,
    squad_inputs: &[crate::combat::api::SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<String>)],
) -> Vec<SquadSlotStatic> {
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
                catalog,
                op: cat_op,
                slot: idx as u8,
                level: input.level,
                elite: input.elite,
                potential: input.potential.min(5),
                skill_levels: input.skill_levels,
                wisd: panel.report.wisd_val,
                will: panel.report.will_val,
                slot0_elem,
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
        let (role, role_badge) = roles
            .get(idx)
            .cloned()
            .unwrap_or((ResolvedRole::SubCore, None));
        let _ = SkillSlotKey::Attack;

        out.push(SquadSlotStatic {
            slot: idx as u8,
            level: input.level.max(1).min(90),
            operator_name: cat_op.name.clone(),
            operator_id: cat_op.id.clone(),
            role,
            role_badge,
            panel: panel.clone(),
            kit,
            plunge_mult,
            plunge_elem,
            accepts_sp_convert,
        });
    }
    out
}

pub struct PreCompiledSlotTemplate {
    pub slot: u8,
    pub level: u8,
    pub elite: u8,
    pub potential: u8,
    pub operator_name: String,
    pub operator_id: String,
    pub kits_by_stance: Vec<(StanceId, CompiledKitEnum)>,
    pub plunge_mult: f64,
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
}

pub struct PreCompiledSquadTemplate {
    pub slot0_elem: Elem,
    pub slots: [Option<PreCompiledSlotTemplate>; 4],
}

impl PreCompiledSquadTemplate {
    pub fn build(
        catalog: &CombatCatalogIndex,
        squad_inputs: &[SlotLoadoutInput],
        base_panels: &[Option<CompiledSlotPanel>],
    ) -> Self {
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
            if stances.is_empty() {
                let kit = compile_discovered_kit(
                    panel.op_idx,
                    CompileView {
                        catalog,
                        op: cat_op,
                        slot: idx as u8,
                        level: input.level,
                        elite: input.elite,
                        potential: input.potential.min(5),
                        skill_levels: input.skill_levels,
                        wisd: 0,
                        will: 0,
                        slot0_elem,
                    },
                );
                kits_by_stance.push((StanceId::Default, kit));
            } else {
                for st in stances {
                    let (probe_wisd, probe_will) = st.condition.probe_wisd_will();
                    let kit = compile_discovered_kit(
                        panel.op_idx,
                        CompileView {
                            catalog,
                            op: cat_op,
                            slot: idx as u8,
                            level: input.level,
                            elite: input.elite,
                            potential: input.potential.min(5),
                            skill_levels: input.skill_levels,
                            wisd: probe_wisd,
                            will: probe_will,
                            slot0_elem,
                        },
                    );
                    kits_by_stance.push((st.id, kit));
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
                elite: input.elite,
                potential: input.potential.min(5),
                operator_name: cat_op.name.clone(),
                operator_id: cat_op.id.clone(),
                kits_by_stance,
                plunge_mult,
                plunge_elem,
                accepts_sp_convert,
            });
        }

        Self { slot0_elem, slots }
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
            let mut badge = panel.report.active_stance.clone();
            if badge.is_none()
                && panel.weapon_passive.kind
                    == crate::combat::equipment::weapons::WeaponProcKind::Jet
                && role != ResolvedRole::PureSupport
            {
                badge = Some("J.E.T.副C".to_string());
            }
            let kit = tmpl.kit_for_stance(panel.report.stance_id).clone();
            out.push(SquadSlotStatic {
                slot: tmpl.slot,
                level: tmpl.level,
                operator_name: tmpl.operator_name.clone(),
                operator_id: tmpl.operator_id.clone(),
                role,
                role_badge: badge,
                panel: panel.clone(),
                kit,
                plunge_mult: tmpl.plunge_mult,
                plunge_elem: tmpl.plunge_elem,
                accepts_sp_convert: tmpl.accepts_sp_convert,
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
        }
        entry.panel = panel;
    }

    pub fn instantiate(
        &self,
        inputs: &[SlotLoadoutInput],
        panels: &[Option<CompiledSlotPanel>],
    ) -> Vec<SquadSlotStatic> {
        use crate::combat::api::RoleIntent;
        use crate::combat::build::domain::score_panel_damage_proxy;
        use crate::combat::operators::{DefaultRoleClass, TeamStaticView};

        let active_count = panels.iter().take(4).filter(|p| p.is_some()).count() as u8;
        let mut raw_roles: [ResolvedRole; 4] = [ResolvedRole::PureSupport; 4];

        for idx in 0..4 {
            let Some(tmpl) = self.slots[idx].as_ref() else {
                continue;
            };
            let Some(panel) = panels.get(idx).and_then(|p| p.as_ref()) else {
                continue;
            };
            let inp = &inputs[idx];
            let kit = tmpl.kit_for_stance(panel.report.stance_id);
            let tv = TeamStaticView {
                my_slot: idx as u8,
                slot_count: active_count,
                my_elem: panel.report.element,
                slot0_elem: self.slot0_elem,
                weapon_kind: panel.weapon_passive.kind,
                suit_kind: panel.suit_passive.kind,
                wisd: panel.report.wisd_val,
                will: panel.report.will_val,
                potential: tmpl.potential,
                elite: tmpl.elite,
                _marker: std::marker::PhantomData,
            };
            let mut auto_role = match kit.default_role_class(tv) {
                DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
                DefaultRoleClass::SubCore => ResolvedRole::SubCore,
                DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
            };
            if auto_role == ResolvedRole::PureSupport
                && kit.build_profile().can_flex_to_core
                && panel.weapon_passive.kind
                    == crate::combat::equipment::weapons::WeaponProcKind::Jet
            {
                auto_role = ResolvedRole::SubCore;
            }
            raw_roles[idx] = match inp.role_intent {
                RoleIntent::Auto => auto_role,
                RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
                RoleIntent::SubCore => ResolvedRole::SubCore,
                RoleIntent::PureSupport => ResolvedRole::PureSupport,
            };
        }

        let has_primary = (0..4).any(|idx| {
            panels.get(idx).and_then(|p| p.as_ref()).is_some()
                && raw_roles[idx] == ResolvedRole::PrimaryCore
        });
        if !has_primary {
            let mut best_slot: Option<(usize, u8, f64)> = None;
            for idx in 0..4 {
                let Some(inp) = inputs.get(idx) else {
                    continue;
                };
                if inp.role_intent == RoleIntent::PureSupport {
                    continue;
                }
                if let Some(panel) = panels.get(idx).and_then(|p| p.as_ref()) {
                    let role_tier = u8::from(raw_roles[idx] == ResolvedRole::SubCore);
                    let score = score_panel_damage_proxy(panel, ResolvedRole::PrimaryCore);
                    if best_slot.is_none_or(|(_, bt, bs)| (role_tier, score) > (bt, bs)) {
                        best_slot = Some((idx, role_tier, score));
                    }
                }
            }
            if let Some((bidx, _, _)) = best_slot {
                raw_roles[bidx] = ResolvedRole::PrimaryCore;
            }
        }

        self.instantiate_with_roles(panels, &raw_roles)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SpendIntervalAcc {
    pub start_milli: i64,
    pub base_battle_milli: i64,
    pub base_combo_milli: i64,
    pub base_sp_convert_milli: i64,
    pub flat_milli: i64,
}

impl SpendIntervalAcc {
    #[inline]
    pub fn total_base_milli(&self) -> i64 {
        self.base_battle_milli + self.base_combo_milli + self.base_sp_convert_milli
    }
}

#[derive(Clone, Debug)]
pub struct CompletedSpendInterval {
    pub cast_number: u8,
    pub acc: SpendIntervalAcc,
    pub ult_cost_milli: i64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WeaponRuntimeState {
    pub stacks: StackTimersMs,
    pub yaoye_stacks: StackTimersMs,
    pub yaoye_step_val: f64,
    pub hongyuan_bonus: f64,
    pub hongyuan_until_ms: u64,
    pub hongyuan_armed_at_ms: u64,
    pub yuzhong_next_combo: f64,
    pub yuzhong_until_ms: u64,
    pub wolfblood_stacks: u8,
    pub wolfblood_crit_milli: u32,
    pub wolfblood_fury_until_ms: u64,
    pub tonglei_cd_until_ms: u64,
    pub active_cast_kind: Option<HitSkillKind>,
    pub active_cast_combo_bonus: f64,
    pub active_cast_hongyuan_bonus: f64,
    pub cast_triggered_lianjiedian: bool,
    pub cast_triggered_spell_vuln_wpn: bool,
    pub cast_triggered_phys_vuln_wpn: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SuitRuntimeState {
    pub stacks: StackTimersMs,
    pub zhongzhuang_cd_until_ms: u64,
    pub cast_triggered_changxi: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotDamageSensitivity {
    pub d_flat_atk: f64,
    pub d_atk_pct: f64,
    pub d_ability_scalar: f64,
    pub d_elem_dmg: [f64; 5],
    pub d_spell_dmg: f64,
    pub d_normal_dmg: f64,
    pub d_battle_dmg: f64,
    pub d_combo_dmg: f64,
    pub d_ult_dmg: f64,
    pub d_broken_dmg: f64,
    pub d_crit_rate: f64,
    pub d_crit_dmg: f64,
    pub d_arts_intensity: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotAccumStats {
    pub direct_damage: f64,
    pub reaction_damage: f64,
    pub true_damage: f64,
    pub attack_chains: u32,
    pub battle_casts: u32,
    pub combo_casts: u32,
    pub ult_casts: u32,
    pub anomaly_procs: u32,
    pub sensitivity: SlotDamageSensitivity,
}

#[derive(Clone, Debug)]
pub struct SlotWorldState {
    pub local_state: LocalStateEnum,
    pub energy_milli: i64,
    pub ult_cost_milli: i64,
    pub energy_lock_until_ms: u64,
    pub combo_cd_work_remain_x100: u64,
    pub combo_cd_rate_x100: u32,
    pub combo_cd_rate_until_ms: u64,
    pub ult_cd_until_ms: u64,
    pub actor_busy_until_ms: u64,
    pub spend_acc: SpendIntervalAcc,
    pub completed_intervals: Vec<CompletedSpendInterval>,
    pub blocked_ult_intervals: Vec<CompletedSpendInterval>,
    pub weapon_rt: WeaponRuntimeState,
    pub suit_rt: SuitRuntimeState,
    pub stats: SlotAccumStats,
}

#[derive(Clone, Copy, Debug)]
pub struct ComboOpportunityInstance {
    pub id: u32,
    pub owner_slot: u8,
    pub reason: &'static str,
    pub opened_combat_ms: u64,
    pub expires_combat_ms: u64,
    pub consumed_stacks: u8,
    pub elem: Option<Elem>,
}

#[derive(Clone, Debug)]
pub struct DamagePoolInstance {
    pub owner_slot: u8,
    pub label: &'static str,
    pub rate: f64,
    pub accumulated: f64,
    pub opened_combat_ms: u64,
    pub opened_elapsed_ms: u64,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Debug)]
pub struct BuffEntry {
    pub key: &'static str,
    pub label: &'static str,
    pub owner_slot: u8,
    pub kind: BuffKind,
    pub elem_filter: ElemFilter,
    pub value: f64,
    pub stacks: u8,
    pub start_combat_ms: u64,
    pub expires_combat_ms: u64,
    pub start_elapsed_ms: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct OneShotSpRefundCoupon {
    pub owner_slot: u8,
    pub elem_mask: u8,
    pub min_cost_milli: i64,
    pub refund_milli: i64,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ActiveFieldInstance {
    pub owner_slot: u8,
    pub kind: FieldKind,
    pub label: &'static str,
    pub opened_combat_ms: u64,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Debug)]
pub struct TargetWorldState {
    pub target_count: u8,
    pub level: u8,
    pub def: f64,
    pub base_res: [f64; 5],
    pub poise_current: f64,
    pub poise_max: f64,
    pub stagger_until_ms: u64,
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub last_arts_elem: Option<Elem>,
    pub break_stacks: u8,
    pub burning_until_ms: u64,
    pub burning_vuln: f64,
    pub conduct_until_ms: u64,
    pub conduct_level: u8,
    pub conduct_vuln: f64,
    pub frozen_until_ms: u64,
    pub corrupt_until_ms: u64,
    pub corrupt_level: u8,
    pub corrupt_shred: f64,
    pub fracture_until_ms: u64,
    pub fracture_vuln: f64,
    pub immobilized_until_ms: u64,
    pub slowed_until_ms: u64,
    pub entities_mask: u8,
    pub damage_pools: Vec<DamagePoolInstance>,
    pub extra_inflict_elem: Option<Elem>,
    pub extra_inflict_stacks: u8,
    pub extra_burning_until_ms: u64,
    pub extra_conduct_until_ms: u64,
    pub extra_frozen_until_ms: u64,
    pub extra_corrupt_until_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct StepDamageBucket {
    pub direct: f64,
    pub reaction: f64,
    pub follow_up: f64,
    pub follow_up_operator: Option<String>,
    pub primary_breakdown: Option<DamageBreakdownReport>,
    pub primary_max_hit: f64,
    pub reaction_breakdown: Option<DamageBreakdownReport>,
    pub reaction_max_hit: f64,
}

#[derive(Clone, Debug, Default)]
pub struct TraceRecorder {
    pub enabled: bool,
    pub active_program_index: Option<usize>,
    pub active_press_slot: Option<u8>,
    pub step_buckets: Vec<StepDamageBucket>,
    pub controller_chains: Vec<ChainStageSpan>,
    pub actor_spans: Vec<ActorActionSpan>,
    pub cinematic_spans: Vec<CinematicSpan>,
    pub hits: Vec<HitTickReport>,
    pub buff_spans: Vec<BuffCoverageSpan>,
    pub hud_keyframes: Vec<HudKeyframe>,
}

#[derive(Clone, Debug)]
pub struct WorldState {
    pub clock: DualClock,
    pub sp_milli: i64,
    pub sp_consumed_total_milli: i64,
    pub sp_recovered_total_milli: i64,
    pub sp_overflow_total_milli: i64,
    pub base_controller_slot: u8,
    pub forced_controller: Option<(u8, u64)>,
    pub slot_formation: [u8; 4],
    pub slot0_elem: Elem,
    pub slots: Vec<SlotWorldState>,
    pub combo_prompts: Vec<ComboOpportunityInstance>,
    pub next_prompt_id: u32,
    pub buffs: Vec<BuffEntry>,
    pub active_fields: Vec<ActiveFieldInstance>,
    pub sp_coupons: Vec<OneShotSpRefundCoupon>,
    pub target: TargetWorldState,
    pub total_damage: f64,
    pub burst_damage: f64,
    pub in_burst_section: bool,
    pub virtual_max_charge_eff: Option<[f64; 4]>,
    pub trace: TraceRecorder,
}

impl WorldState {
    pub fn new(
        squad: &[SquadSlotStatic],
        target_in: &TargetInput,
        scenario: ScenarioMode,
        base_controller_slot: u8,
        enable_trace: bool,
        program_len: usize,
    ) -> Self {
        let hot_start = scenario == ScenarioMode::HotBurst;
        let sp_milli = if hot_start {
            MAX_SP_MILLI
        } else {
            COLD_START_SP_MILLI
        };
        let slot0_elem = squad
            .iter()
            .find(|s| s.slot == 0)
            .map(|s| s.panel.report.element)
            .unwrap_or(Elem::Physical);

        let mut slot_formation = [0u8, 1, 2, 3];
        let mut slots = Vec::with_capacity(squad.len());
        for (i, s) in squad.iter().enumerate() {
            if i < 4 {
                slot_formation[i] = s.slot;
            }
            let start_energy = if hot_start { s.panel.ult_cost_milli } else { 0 };
            let local_state = s.kit.initial_state(StartView {
                hot_start,
                slot: s.slot,
            });
            slots.push(SlotWorldState {
                local_state,
                energy_milli: start_energy,
                ult_cost_milli: s.panel.ult_cost_milli,
                energy_lock_until_ms: 0,
                combo_cd_work_remain_x100: 0,
                combo_cd_rate_x100: 100,
                combo_cd_rate_until_ms: 0,
                ult_cd_until_ms: 0,
                actor_busy_until_ms: 0,
                spend_acc: SpendIntervalAcc {
                    start_milli: start_energy,
                    ..SpendIntervalAcc::default()
                },
                completed_intervals: Vec::new(),
                blocked_ult_intervals: Vec::new(),
                weapon_rt: WeaponRuntimeState::default(),
                suit_rt: SuitRuntimeState::default(),
                stats: SlotAccumStats::default(),
            });
        }

        let poise_max = if target_in.poise > 0.0 {
            target_in.poise
        } else {
            100.0
        };

        let mut trace = TraceRecorder {
            enabled: enable_trace,
            ..TraceRecorder::default()
        };
        if enable_trace {
            trace
                .step_buckets
                .resize_with(program_len, StepDamageBucket::default);
        }

        Self {
            clock: DualClock::default(),
            sp_milli,
            sp_consumed_total_milli: 0,
            sp_recovered_total_milli: 0,
            sp_overflow_total_milli: 0,
            base_controller_slot,
            forced_controller: None,
            slot_formation,
            slot0_elem,
            slots,
            combo_prompts: Vec::new(),
            next_prompt_id: 1,
            buffs: Vec::new(),
            active_fields: Vec::new(),
            sp_coupons: Vec::new(),
            target: TargetWorldState {
                target_count: target_in.target_count.clamp(1, 4),
                level: target_in.level.max(1),
                def: target_in.def.max(0.0),
                base_res: target_in.res.to_array(),
                poise_current: 0.0,
                poise_max,
                stagger_until_ms: 0,
                inflict_elem: None,
                inflict_stacks: 0,
                last_arts_elem: None,
                break_stacks: 0,
                burning_until_ms: 0,
                burning_vuln: 0.0,
                conduct_until_ms: 0,
                conduct_level: 0,
                conduct_vuln: 0.0,
                frozen_until_ms: 0,
                corrupt_until_ms: 0,
                corrupt_level: 0,
                corrupt_shred: 0.0,
                fracture_until_ms: 0,
                fracture_vuln: 0.0,
                immobilized_until_ms: 0,
                slowed_until_ms: 0,
                entities_mask: 0,
                damage_pools: Vec::new(),
                extra_inflict_elem: None,
                extra_inflict_stacks: 0,
                extra_burning_until_ms: 0,
                extra_conduct_until_ms: 0,
                extra_frozen_until_ms: 0,
                extra_corrupt_until_ms: 0,
            },
            total_damage: 0.0,
            burst_damage: 0.0,
            in_burst_section: hot_start,
            virtual_max_charge_eff: None,
            trace,
        }
    }

    #[inline]
    pub fn formation_slot(&self, dense_slot: u8) -> u8 {
        self.slot_formation
            .get(dense_slot as usize)
            .copied()
            .unwrap_or(dense_slot)
    }

    #[inline]
    pub fn current_controller_slot(&self) -> u8 {
        if let Some((fc, until)) = self.forced_controller
            && self.clock.combat_ms < until
        {
            return fc;
        }
        self.base_controller_slot
    }

    pub fn advance_combat_time(&mut self, delta_ms: u64) {
        if delta_ms == 0 {
            return;
        }
        let prev_ms = self.clock.combat_ms;
        self.clock.advance_combat(delta_ms);
        let now_ms = self.clock.combat_ms;

        // Natural SP regeneration (8 milli-SP / ms)
        let nat_gain = (delta_ms as i64) * NATURAL_SP_PER_COMBAT_MS;
        let next_sp = self.sp_milli + nat_gain;
        if next_sp > MAX_SP_MILLI {
            self.sp_overflow_total_milli += next_sp - MAX_SP_MILLI;
            self.sp_milli = MAX_SP_MILLI;
        } else {
            self.sp_milli = next_sp;
        }
        self.sp_recovered_total_milli += nat_gain;

        // Combo cooldown work integration (supports dynamic rate_x100 windows like 洁尔佩塔 P5 / 弧光)
        for sw in &mut self.slots {
            if sw.combo_cd_work_remain_x100 == 0 {
                continue;
            }
            if sw.combo_cd_rate_x100 != 100 && sw.combo_cd_rate_until_ms > prev_ms {
                let boosted_ms = sw.combo_cd_rate_until_ms.min(now_ms) - prev_ms;
                let normal_ms = delta_ms.saturating_sub(boosted_ms);
                let work = boosted_ms * (sw.combo_cd_rate_x100 as u64) + normal_ms * 100;
                sw.combo_cd_work_remain_x100 = sw.combo_cd_work_remain_x100.saturating_sub(work);
            } else {
                sw.combo_cd_work_remain_x100 =
                    sw.combo_cd_work_remain_x100.saturating_sub(delta_ms * 100);
            }
            if now_ms >= sw.combo_cd_rate_until_ms {
                sw.combo_cd_rate_x100 = 100;
            }
        }

        // Expire old combo prompts, fields & stagger recovery
        self.combo_prompts.retain(|p| p.expires_combat_ms > now_ms);
        self.active_fields.retain(|f| f.expires_combat_ms > now_ms);
        self.sp_coupons.retain(|c| c.expires_combat_ms > now_ms);
        if self.target.stagger_until_ms > 0 && now_ms >= self.target.stagger_until_ms {
            self.target.stagger_until_ms = 0;
            self.target.poise_current = 0.0;
        }
        if let Some((_, until)) = self.forced_controller
            && now_ms >= until
        {
            self.forced_controller = None;
        }
    }

    pub fn combo_cd_remain_ms(&self, slot_idx: usize) -> u64 {
        let Some(sw) = self.slots.get(slot_idx) else {
            return 0;
        };
        if sw.combo_cd_work_remain_x100 == 0 {
            return 0;
        }
        let rate = if self.clock.combat_ms < sw.combo_cd_rate_until_ms {
            sw.combo_cd_rate_x100.max(10) as u64
        } else {
            100
        };
        sw.combo_cd_work_remain_x100.div_ceil(rate)
    }

    pub fn active_prompt_for_slot(&self, slot: u8) -> Option<ComboPromptSummary> {
        let now = self.clock.combat_ms;
        self.combo_prompts
            .iter()
            .find(|p| p.owner_slot == slot && p.expires_combat_ms > now)
            .map(|p| ComboPromptSummary {
                consumed_stacks: p.consumed_stacks,
                elem: p.elem,
                remain_combat_ms: p.expires_combat_ms - now,
            })
    }

    pub fn consume_one_prompt_for_slot(&mut self, slot: u8) -> Option<ComboOpportunityInstance> {
        let now = self.clock.combat_ms;
        if let Some(pos) = self
            .combo_prompts
            .iter()
            .position(|p| p.owner_slot == slot && p.expires_combat_ms > now)
        {
            Some(self.combo_prompts.remove(pos))
        } else {
            None
        }
    }

    pub fn open_prompt_for_slot(
        &mut self,
        slot: u8,
        reason: &'static str,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    ) {
        let now = self.clock.combat_ms;
        let exp = now + dur_combat_ms.max(500);
        // Refresh existing unexpired prompt from the same trigger reason on the same slot
        // (multiple simultaneous hits within one trigger only give 1 combo opportunity, NOT 2!)
        if let Some(existing) = self
            .combo_prompts
            .iter_mut()
            .find(|p| p.owner_slot == slot && p.expires_combat_ms > now)
        {
            existing.reason = reason;
            existing.expires_combat_ms = existing.expires_combat_ms.max(exp);
            existing.consumed_stacks = existing.consumed_stacks.max(consumed_stacks);
            if elem.is_some() {
                existing.elem = elem;
            }
            return;
        }
        let id = self.next_prompt_id;
        self.next_prompt_id = self.next_prompt_id.wrapping_add(1).max(1);
        self.combo_prompts.push(ComboOpportunityInstance {
            id,
            owner_slot: slot,
            reason,
            opened_combat_ms: now,
            expires_combat_ms: exp,
            consumed_stacks,
            elem,
        });
    }

    pub fn grant_energy(
        &mut self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
        amount_milli: i64,
        flat: bool,
        source: EnergySourceTag,
    ) {
        if amount_milli <= 0 {
            return;
        }
        let Some(sw) = self.slots.get_mut(slot_idx) else {
            return;
        };
        if self.clock.combat_ms < sw.energy_lock_until_ms {
            return;
        }
        let eff = if flat {
            1.0
        } else {
            squad[slot_idx].panel.report.ult_charge_eff
        };
        let actual_gain = ((amount_milli as f64) * eff).round() as i64;
        sw.energy_milli = (sw.energy_milli + actual_gain).min(sw.ult_cost_milli);

        if flat {
            sw.spend_acc.flat_milli += amount_milli;
        } else {
            match source {
                EnergySourceTag::Battle => sw.spend_acc.base_battle_milli += amount_milli,
                EnergySourceTag::Combo => sw.spend_acc.base_combo_milli += amount_milli,
                EnergySourceTag::SpConvert => sw.spend_acc.base_sp_convert_milli += amount_milli,
                EnergySourceTag::TalentFlat => sw.spend_acc.flat_milli += amount_milli,
            }
        }
    }

    pub fn spend_ult_energy(&mut self, slot_idx: usize) {
        let Some(sw) = self.slots.get_mut(slot_idx) else {
            return;
        };
        let cast_num = (sw.completed_intervals.len() as u8).saturating_add(1);
        sw.completed_intervals.push(CompletedSpendInterval {
            cast_number: cast_num,
            acc: sw.spend_acc,
            ult_cost_milli: sw.ult_cost_milli,
        });
        sw.energy_milli = 0;
        sw.spend_acc = SpendIntervalAcc {
            start_milli: 0,
            ..SpendIntervalAcc::default()
        };
    }

    #[inline]
    pub fn effective_energy_milli(&self, slot_idx: usize) -> i64 {
        let Some(sw) = self.slots.get(slot_idx) else {
            return 0;
        };
        let Some(max_effs) = self.virtual_max_charge_eff else {
            return sw.energy_milli;
        };
        let cap_eff = max_effs.get(slot_idx).copied().unwrap_or(1.0).max(1.0);
        let virt = sw.spend_acc.start_milli
            + sw.spend_acc.flat_milli
            + ((sw.spend_acc.total_base_milli() as f64) * cap_eff).round() as i64;
        sw.energy_milli.max(virt).min(sw.ult_cost_milli)
    }

    #[inline]
    pub fn slot_peak_required_eff(&self, slot_idx: usize) -> f64 {
        let Some(sw) = self.slots.get(slot_idx) else {
            return 1.0;
        };
        let mut peak = 1.0_f64;
        for iv in sw
            .completed_intervals
            .iter()
            .chain(sw.blocked_ult_intervals.iter())
        {
            let needed = (iv.ult_cost_milli - iv.acc.start_milli - iv.acc.flat_milli).max(0);
            let base = iv.acc.total_base_milli();
            let req = if needed == 0 {
                1.0
            } else if base > 0 {
                ((needed as f64) / (base as f64)).max(1.0)
            } else {
                9.99
            };
            if req > peak {
                peak = req;
            }
        }
        peak
    }

    pub fn record_blocked_ult_attempt(&mut self, slot_idx: usize) {
        let Some(sw) = self.slots.get_mut(slot_idx) else {
            return;
        };
        let cast_num = ((sw.completed_intervals.len() + sw.blocked_ult_intervals.len()) as u8)
            .saturating_add(1);
        sw.blocked_ult_intervals.push(CompletedSpendInterval {
            cast_number: cast_num,
            acc: sw.spend_acc,
            ult_cost_milli: sw.ult_cost_milli,
        });
    }

    #[inline]
    pub fn active_fields_mask(&self) -> u8 {
        let now = self.clock.combat_ms;
        let mut mask = 0u8;
        for f in &self.active_fields {
            if f.expires_combat_ms > now {
                mask |= f.kind.bit();
            }
        }
        mask
    }

    #[inline]
    pub fn has_field(&self, kind: FieldKind) -> bool {
        (self.active_fields_mask() & kind.bit()) != 0
    }

    pub fn close_field(&mut self, kind: FieldKind) -> bool {
        let now = self.clock.combat_ms;
        let before = self.active_fields.len();
        self.active_fields
            .retain(|f| !(f.kind == kind && f.expires_combat_ms > now));
        self.active_fields.len() < before
    }

    #[inline]
    pub fn has_conduct_omni(&self) -> bool {
        let now = self.clock.combat_ms;
        self.buffs
            .iter()
            .any(|b| b.expires_combat_ms > now && b.kind == BuffKind::TargetConductOmni)
    }
    pub fn runtime_all_attr_pct(&self, slot_idx: usize) -> f64 {
        let now = self.clock.combat_ms;
        let mut add = 0.0;
        for b in &self.buffs {
            if b.expires_combat_ms > now
                && b.owner_slot as usize == slot_idx
                && b.kind == BuffKind::SelfAllAttrPct
            {
                add += b.value;
            }
        }
        add
    }

    pub fn runtime_wisd_will(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> (i32, i32) {
        let r = &squad[slot_idx].panel.report;
        let attr_pct = self.runtime_all_attr_pct(slot_idx);
        if attr_pct <= 0.0 {
            return (r.wisd_val, r.will_val);
        }
        let raw = &squad[slot_idx].panel.raw_attrs;
        let wisd = r.wisd_val + (raw[2] * attr_pct).floor() as i32;
        let will = r.will_val + (raw[3] * attr_pct).floor() as i32;
        (wisd, will)
    }

    pub fn runtime_crit_rate(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> f64 {
        let now = self.clock.combat_ms;
        let mut cr = squad[slot_idx].panel.report.crit_rate;
        for b in &self.buffs {
            if b.expires_combat_ms > now
                && b.owner_slot as usize == slot_idx
                && b.kind == BuffKind::SelfCrit
            {
                cr += b.value;
            }
        }
        // M.I.警用 (suit_criti01) 5th-stack crit bonus (unified with deal_hit_damage)
        if squad[slot_idx].panel.suit_passive.kind
            == crate::combat::equipment::suits::SuitProcKind::MiPolice
        {
            let w = self.slots[slot_idx].suit_rt.stacks.weighted_stacks(now, 5);
            if w > 4.0 {
                cr += squad[slot_idx].panel.suit_passive.val2 * (w - 4.0).clamp(0.0, 1.0);
            }
        }
        cr.clamp(0.0, 1.0)
    }

    pub fn runtime_arts_intensity(&self, slot_idx: usize, squad: &[SquadSlotStatic]) -> f64 {
        let now = self.clock.combat_ms;
        let mut em = squad[slot_idx].panel.arts_intensity_f64;
        for b in &self.buffs {
            if b.expires_combat_ms > now
                && b.owner_slot as usize == slot_idx
                && b.kind == BuffKind::SelfArts
            {
                em += b.value;
            }
        }
        // 险关 (suit_spellburst) stackable arts intensity
        if squad[slot_idx].panel.suit_passive.kind
            == crate::combat::equipment::suits::SuitProcKind::Xianguan
        {
            let stacks = self.slots[slot_idx].suit_rt.stacks.count(now) as f64;
            em += stacks * squad[slot_idx].panel.suit_passive.val1;
        }
        em.max(0.0)
    }

    pub fn has_phys_vuln_active(&self) -> bool {
        let now = self.clock.combat_ms;
        let has_crystal =
            (self.target.entities_mask & TargetEntityKind::OriginiumCrystal.bit()) != 0;
        if self.target.fracture_until_ms > now || has_crystal {
            return true;
        }
        self.buffs.iter().any(|b| {
            b.expires_combat_ms > now
                && b.kind == BuffKind::EnemyVuln
                && b.elem_filter.matches(Elem::Physical)
                && b.value > 0.0
        })
    }

    pub fn make_world_view<'a>(
        &'a self,
        slot_idx: usize,
        squad: &[SquadSlotStatic],
    ) -> WorldView<'a> {
        let now = self.clock.combat_ms;
        let sw = &self.slots[slot_idx];
        let (wisd, will) = self.runtime_wisd_will(slot_idx, squad);
        let slot_id = squad[slot_idx].slot;
        let my_pool = self
            .target
            .damage_pools
            .iter()
            .find(|p| p.owner_slot == slot_id && p.expires_combat_ms > now);
        let mut allies = [AllyWorldSummary::default(); 4];
        for (i, ally_s) in squad.iter().take(4).enumerate() {
            let asw = &self.slots[i];
            allies[i] = AllyWorldSummary {
                active: true,
                slot: ally_s.slot,
                elem: ally_s.panel.report.element,
                energy_milli: self.effective_energy_milli(i),
                ult_cost_milli: asw.ult_cost_milli,
                combo_cd_remain_ms: self.combo_cd_remain_ms(i),
                ult_cd_remain_ms: asw.ult_cd_until_ms.saturating_sub(now),
            };
        }

        WorldView {
            my_slot: slot_idx as u8,
            controller_slot: self.current_controller_slot(),
            slot0_elem: self.slot0_elem,
            elapsed_ms: self.clock.elapsed_ms,
            combat_ms: now,
            sp_milli: self.sp_milli,
            my_energy_milli: self.effective_energy_milli(slot_idx),
            my_ult_cost_milli: sw.ult_cost_milli,
            my_combo_cd_remain_ms: self.combo_cd_remain_ms(slot_idx),
            my_ult_cd_remain_ms: sw.ult_cd_until_ms.saturating_sub(now),
            my_actor_busy_remain_ms: sw.actor_busy_until_ms.saturating_sub(now),
            runtime_wisd: wisd,
            runtime_will: will,
            runtime_crit_rate: self.runtime_crit_rate(slot_idx, squad),
            runtime_arts_intensity: self.runtime_arts_intensity(slot_idx, squad),
            target_count: self.target.target_count,
            target_inflict_elem: if self.target.inflict_stacks > 0 {
                self.target.inflict_elem
            } else {
                None
            },
            target_inflict_stacks: self.target.inflict_stacks,
            target_last_arts_elem: self.target.last_arts_elem,
            target_break_stacks: self.target.break_stacks,
            target_staggered: self.target.stagger_until_ms > now,
            target_burning: self.target.burning_until_ms > now,
            target_conduct_level: if self.target.conduct_until_ms > now {
                self.target.conduct_level
            } else {
                0
            },
            target_frozen: self.target.frozen_until_ms > now,
            target_corrupt: self.target.corrupt_until_ms > now,
            extra_inflict_elem: if self.target.target_count > 1 && self.target.extra_inflict_stacks > 0 {
                self.target.extra_inflict_elem
            } else {
                None
            },
            extra_inflict_stacks: if self.target.target_count > 1 {
                self.target.extra_inflict_stacks
            } else {
                0
            },
            extra_burning: self.target.target_count > 1 && self.target.extra_burning_until_ms > now,
            extra_corrupt: self.target.target_count > 1 && self.target.extra_corrupt_until_ms > now,
            target_fracture: self.target.fracture_until_ms > now,
            target_immobilized: self.target.immobilized_until_ms > now,
            target_slowed: self.target.slowed_until_ms > now,
            target_has_phys_vuln: self.has_phys_vuln_active(),
            target_entities_mask: self.target.entities_mask,
            active_fields_mask: self.active_fields_mask(),
            allies,
            target_has_damage_pool_owned_by_me: my_pool.is_some(),
            target_damage_pool_remain_ms: my_pool
                .map(|p| p.expires_combat_ms.saturating_sub(now))
                .unwrap_or(0),
            active_combo_prompt: self.active_prompt_for_slot(slot_idx as u8),
            _marker: std::marker::PhantomData,
        }
    }

    pub fn record_hud_keyframe(&mut self, squad: &[SquadSlotStatic]) {
        if !self.trace.enabled {
            return;
        }
        let now = self.clock.combat_ms;
        let elapsed = self.clock.elapsed_ms;
        if let Some(last) = self.trace.hud_keyframes.last()
            && last.elapsed_ms == elapsed
            && last.combat_ms == now
        {
            self.trace.hud_keyframes.pop();
        }

        let mut ult_energy = [0.0; 4];
        let mut ult_max = [100.0; 4];
        let mut combo_cd_remain_sec = [0.0; 4];
        let mut prompts = Vec::new();
        let mut medallions = Vec::new();
        let mut ult_windows = Vec::new();
        let mut skill_states = Vec::with_capacity(squad.len());
        let mut move_scratch = MoveList {
            items: Vec::with_capacity(8),
        };

        for (i, s) in squad.iter().enumerate() {
            let sw = &self.slots[i];
            let fslot = (s.slot as usize).min(3);
            ult_energy[fslot] = (sw.energy_milli as f64) / 1000.0;
            ult_max[fslot] = (sw.ult_cost_milli as f64) / 1000.0;
            combo_cd_remain_sec[fslot] = (self.combo_cd_remain_ms(i) as f64) / 1000.0;

            if self.combo_cd_remain_ms(i) == 0
                && let Some(p) = self
                    .combo_prompts
                    .iter()
                    .find(|p| p.owner_slot == i as u8 && p.expires_combat_ms > now)
            {
                prompts.push(HudPromptSpec {
                    slot: s.slot,
                    operator_name: s.operator_name.clone(),
                    remain_sec: ((p.expires_combat_ms - now) as f64) / 1000.0,
                    reason: p.reason.to_string(),
                });
            }

            let before_med = medallions.len();
            let view = self.make_world_view(i, squad);
            s.kit.hud_badges(&sw.local_state, view, &mut medallions);
            let mut slot_ult_timer: Option<(f64, f64, String)> = None;
            for med in &mut medallions[before_med..] {
                med.slot = s.slot;
                if slot_ult_timer.is_none()
                    && med.icon_slot == "ultimate"
                    && let (Some(rem), Some(tot)) = (med.remain_sec, med.total_sec)
                    && rem > 0.0
                    && tot > 0.0
                {
                    slot_ult_timer = Some((rem, tot, med.label.clone()));
                }
            }
            if let Some((rem, tot, ref lbl)) = slot_ult_timer {
                ult_windows.push(HudUltWindowSpec {
                    slot: s.slot,
                    operator_id: s.operator_id.clone(),
                    operator_name: s.operator_name.clone(),
                    label: lbl.clone(),
                    remain_sec: rem,
                    total_sec: tot,
                });
            }

            move_scratch.items.clear();
            s.kit
                .describe_moves(&sw.local_state, view, &mut move_scratch);
            let battle_mv = move_scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::Battle && m.block.is_none())
                .or_else(|| {
                    move_scratch
                        .items
                        .iter()
                        .find(|m| m.action == InstructionActionKind::Battle)
                });
            let (battle_form_id, battle_label, battle_sp_cost, battle_ready) = match battle_mv {
                Some(bm) => (
                    bm.form_id.to_string(),
                    bm.label.to_string(),
                    (bm.sp_cost_milli.max(0) as f64) / 1000.0,
                    bm.block.is_none(),
                ),
                None => (String::new(), String::new(), 100.0, false),
            };

            let mut p2_active = false;
            let mut p2_ready = false;
            let mut p2_progress_hits = 0u8;
            let mut p2_remain_sec = 0.0;
            let mut p2_total_sec = 0.0;
            if let Some(p2_mv) = move_scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::UltimateP2)
            {
                match p2_mv.block {
                    None => {
                        p2_active = true;
                        p2_ready = true;
                        p2_progress_hits = 2;
                        if let Some((rem, tot, _)) = slot_ult_timer {
                            p2_remain_sec = rem;
                            p2_total_sec = tot;
                        }
                    }
                    Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) => {
                        p2_active = true;
                        p2_ready = false;
                        p2_progress_hits = 2u8.saturating_sub(remaining);
                        if let Some((rem, tot, _)) = slot_ult_timer {
                            p2_remain_sec = rem;
                            p2_total_sec = tot;
                        }
                    }
                    _ => {}
                }
            }

            skill_states.push(HudSkillReadySpec {
                slot: s.slot,
                battle_form_id,
                battle_label,
                battle_sp_cost,
                battle_ready,
                p2_active,
                p2_ready,
                p2_progress_hits,
                p2_remain_sec,
                p2_total_sec,
            });
        }

        let pool = self
            .target
            .damage_pools
            .iter()
            .filter(|p| p.expires_combat_ms > now)
            .max_by(|a, b| a.accumulated.total_cmp(&b.accumulated));

        let conduct_active = self.target.conduct_until_ms > now;
        let corrupt_active = self.target.corrupt_until_ms > now;
        let fracture_active = self.target.fracture_until_ms > now;
        let enemy = HudEnemySnap {
            inflict_elem: if self.target.inflict_stacks > 0 {
                self.target.inflict_elem
            } else {
                None
            },
            inflict_stacks: self.target.inflict_stacks,
            armor_break_stacks: self.target.break_stacks,
            poise_ratio: if self.target.poise_max > 0.0 {
                (self.target.poise_current / self.target.poise_max).clamp(0.0, 1.0)
            } else {
                0.0
            },
            stagger_remain_sec: (self.target.stagger_until_ms.saturating_sub(now) as f64) / 1000.0,
            burning_remain_sec: (self.target.burning_until_ms.saturating_sub(now) as f64) / 1000.0,
            conduct_remain_sec: (self.target.conduct_until_ms.saturating_sub(now) as f64) / 1000.0,
            conduct_level: if conduct_active {
                self.target.conduct_level
            } else {
                0
            },
            conduct_is_omni: conduct_active && self.has_conduct_omni(),
            frozen_remain_sec: (self.target.frozen_until_ms.saturating_sub(now) as f64) / 1000.0,
            corrupt_remain_sec: (self.target.corrupt_until_ms.saturating_sub(now) as f64) / 1000.0,
            corrupt_shred: if corrupt_active {
                self.target.corrupt_shred
            } else {
                0.0
            },
            fracture_remain_sec: (self.target.fracture_until_ms.saturating_sub(now) as f64)
                / 1000.0,
            fracture_vuln: if fracture_active {
                self.target.fracture_vuln
            } else {
                0.0
            },
            damage_pool_amount: pool.map(|p| p.accumulated).unwrap_or(0.0),
            damage_pool_remain_sec: pool
                .map(|p| (p.expires_combat_ms.saturating_sub(now) as f64) / 1000.0)
                .unwrap_or(0.0),
            has_originium_crystal: (self.target.entities_mask
                & TargetEntityKind::OriginiumCrystal.bit())
                != 0,
            has_water_field: self.has_field(FieldKind::PlungeWaterGraphic),
            has_arcane_matrix: self.has_field(FieldKind::ArcaneMatrix),
        };

        let _ = HudBadgeSpec {
            slot: 0,
            operator_name: String::new(),
            element: Elem::Physical,
            label: String::new(),
            value_text: String::new(),
            icon_slot: String::new(),
            stacks: None,
            max_stacks: None,
            remain_sec: None,
            total_sec: None,
        };

        self.trace.hud_keyframes.push(HudKeyframe {
            elapsed_ms: elapsed,
            combat_ms: now,
            controller_slot: self.formation_slot(self.current_controller_slot()),
            sp: (self.sp_milli as f64) / 1000.0,
            ult_energy,
            ult_max,
            combo_cd_remain_sec,
            prompts,
            medallions,
            ult_windows,
            skill_states,
            enemy,
        });
    }
}
