use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffConsumeOn, BuffRequest, BuffStat, BuffTarget, CombatFact,
    CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind,
    LocalMoveBuilder, MoveEntry, MovePresentation, OperatorId, OperatorKit, PhysAnomalyKind,
    ScenarioRequirements, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect,
    WorldView, hash_remain_bucket,
};

const FORM_BENTING: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub enhanced_expires_ms: u64,
    secondary_stacks: u8,
    secondary_until: u64,
    pub sunderization_stacks: u8,
    pub sunderization_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleNormal,
    BattleEnhanced,
    ComboSlash,
    ComboStarShift,
    UltDash(u8),
    UltBlade,
    UltPulseCrush,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    enhanced_mult: f64,
    conduct_dur_ms: u64,
    sunderization_mult: f64,
    sunderization_crush_scale: f64,
    arts_sunderization_rate: f64,
    team_arts: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_dash_mult: f64,
    ult_crush_mult: f64,
    splash: f64,
    pulse_per_stack: f64,
    pulse_ms: u64,
    pulse_cap: u8,
    combo_slash: f64,
    ult_blade: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ArgentFlow;
    const DERIVED_FORMS: &'static [(FormId, &'static str)] =
        &[(FORM_BENTING, "argent_flow_benting")];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let dur_add = view.talent_val(0, "duration_add", 0.0);
        let sunderization_m = view.talent_val(0, "atk_scale", 0.0);
        let crush_dmg_up = view.talent_val(0, "crush_damage", 0.0);
        let team_arts = view.talent_val(1, "yuanshi_add", 0.0)
            + if view.potential >= 5 && view.elite >= 2 {
                15.0
            } else {
                0.0
            };
        let arts_rate =
            view.talent_val(1, "damage_up", 0.0) * if view.potential >= 5 { 1.2 } else { 1.0 };

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&b1, "display_atk_scale", 3.5),
            enhanced_mult: bb_val(&b2, "display_atk_scale", 7.0),
            conduct_dur_ms: ((10.0 + dur_add) * 1000.0).round() as u64,
            sunderization_mult: sunderization_m,
            sunderization_crush_scale: 1.0
                + crush_dmg_up * if view.potential >= 1 { 2.0 } else { 1.0 },
            arts_sunderization_rate: arts_rate,
            team_arts,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: cbb["atk_scale2"],
            combo_slash: cbb["atk_scale1"],
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dash_mult: ubb["display_atk_scale"] / 7.0,
            ult_blade: ubb["atk_scale2"],
            ult_crush_mult: bb_val(&ubb, "atk_scale3", 7.5),
            splash: if view.potential >= 1 {
                0.50
            } else {
                view.talent_val(0, "other_damage_percent", 0.0)
            },
            pulse_per_stack: bb_val(&b2, "potential_adddamage", 0.0),
            pulse_ms: (bb_val(&b2, "potential_duration", 0.0) * 1000.0) as u64,
            pulse_cap: bb_val(&b2, "potential_maxstack", 0.0) as u8,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::MULTI_TARGET
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetArmorBreak
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        hash_remain_bucket(state.enhanced_expires_ms, now_ms, hasher);
        let live_sunder = if state.sunderization_expires_ms > now_ms {
            state.sunderization_stacks
        } else {
            0
        };
        live_sunder.hash(hasher);
        state.secondary_stacks.hash(hasher);
        hash_remain_bucket(state.secondary_until, now_ms, hasher);
        hash_remain_bucket(state.sunderization_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        if state.enhanced_expires_ms > view.combat_ms {
            let enh = MoveEntry::battle(
                100_000,
                320,
                880,
                Cue::BattleEnhanced,
                view.sp_block(100_000),
            )
            .with_form(FORM_BENTING);

            out.push(enh);
        } else {
            out.push(MoveEntry::battle(
                100_000,
                300,
                840,
                Cue::BattleNormal,
                view.sp_block(100_000),
            ));
        }

        let combo_block = view.combo_prompt_block(self.combo_trigger(), 0);
        let mut combo =
            MoveEntry::combo(self.combo_cd_ms, 280, 740, Cue::ComboStarShift, combo_block);
        combo.cues = [
            (160, Cue::ComboSlash),
            (280, Cue::ComboSlash),
            (400, Cue::ComboStarShift),
        ]
        .into_iter()
        .collect();
        out.push(combo);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            960,
            [
                (120, Cue::UltDash(0)),
                (520, Cue::UltBlade),
                (760, Cue::UltPulseCrush),
            ],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FORM_BENTING => MovePresentation {
                variant_key: Some("argent_flow_benting"),
                visual_tag: "conduct",
                elem_hint: Some(Elem::Pulse),
                followup_parent_action: Some(crate::combat::api::InstructionActionKind::Combo),
                window_remain_ms: Some((state.enhanced_expires_ms.saturating_sub(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("argent_flow_yinlei"),
                ..MovePresentation::new(
                    "argent_flow_benting",
                    "battle_sub1",
                    "consume_pulse_omni_conduct",
                )
            },
            FormId::BATTLE => MovePresentation {
                visual_tag: "airborne",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle("launch_break")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Pulse),
                ..MovePresentation::combo("followup_pulse")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "crush",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::ultimate("inflict_pulse_crush")
            },
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleNormal => {
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                    forced: false,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::BattleEnhanced => {
                state.enhanced_expires_ms = 0;
                if self.team_arts > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_arts(
                        "argent_flow_team_arts",
                        self.team_arts,
                        20_000,
                    )));
                }
                let consumed_pulse = if view.target_inflict_elem == Some(Elem::Pulse) {
                    view.target_inflict_stacks
                } else {
                    0
                };
                let total = view.total_inflict_stacks_matching(Elem::Pulse);
                if total > 0 {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                        scope: TargetScope::AllTargets,
                    });
                    for _ in 0..total.min(self.pulse_cap) {
                        fx.emit(WorldEffect::ApplyBuff(
                            BuffRequest::self_dmg(
                                "argent_flow_p3_pulse",
                                ElemFilter::Exact(Elem::Pulse),
                                self.pulse_per_stack,
                                self.pulse_ms,
                            )
                            .with_stack_mode(
                                super::BuffStackMode::Independent {
                                    max_stacks: self.pulse_cap,
                                },
                            ),
                        ));
                    }
                }
                let secondaries = view.secondaries();
                if !secondaries.is_empty() {
                    let level = secondaries
                        .iter()
                        .map(|sec| {
                            if sec.inflict_elem == Some(Elem::Pulse) {
                                (1 + sec.inflict_stacks).min(4)
                            } else {
                                1
                            }
                        })
                        .max()
                        .unwrap_or(1);
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Conduct,
                        scope: TargetScope::SecondaryOnly,
                        level,
                        duration: Some(self.conduct_dur_ms),
                        enh_rate: 1.0,
                        from_battle: true,
                    });
                    if self.sunderization_mult > 0.0 {
                        let prev = if state.secondary_until > view.combat_ms {
                            state.secondary_stacks
                        } else {
                            0
                        };
                        state.secondary_stacks = (prev + level).min(12);
                        state.secondary_until = view.combat_ms + 60_000;
                    }
                }
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    duration: Some(self.conduct_dur_ms),
                    enh_rate: 1.0,
                    level: 1 + consumed_pulse,
                    from_battle: true,
                    scope: TargetScope::PrimaryOnly,
                });
                if consumed_pulse > 0 {
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: true,
                        crush_mult_scale: 1.0,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.enhanced_mult,
                    HitSkillKind::Battle,
                    "argent_flow_benting",
                    10.0,
                )));
            }
            Cue::ComboSlash => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Pulse,
                self.combo_slash,
                HitSkillKind::Combo,
                "combo",
                0.0,
            ))),
            Cue::ComboStarShift => {
                state.enhanced_expires_ms = view.combat_ms + 20_000;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Pulse,
                    from_battle: false,
                    scope: TargetScope::PrimaryOnly,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltDash(i) => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_dash_mult,
                    HitSkillKind::Ultimate,
                    "argent_flow_ult_dash",
                    0.0,
                )));
                if i < 6 {
                    fx.schedule_cue(50, Cue::UltDash(i + 1));
                }
            }
            Cue::UltBlade => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Pulse,
                    from_battle: false,
                    scope: TargetScope::PrimaryOnly,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_blade,
                    HitSkillKind::Ultimate,
                    "argent_flow_ult_dash",
                    0.0,
                )));
            }
            Cue::UltPulseCrush => {
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_crush_mult,
                    HitSkillKind::Ultimate,
                    "argent_flow_ult_crush",
                    10.0,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match *fact {
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Break,
                new_break_stacks,
                ..
            } if new_break_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::TargetArmorBreak,
                    dur_combat_ms: 4000,
                    consumed_stacks: new_break_stacks,
                    elem: None,
                });
            }
            CombatFact::ArtsAnomalyApplied {
                source_slot,
                kind: ArtsAnomalyKind::Conduct,
                primary: true,
                levels,
            } if source_slot == view.my_slot && self.sunderization_mult > 0.0 => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "argent_flow_conduct_omni",
                    BuffTarget::Enemy,
                    BuffStat::ConductOmni,
                    ElemFilter::All,
                    1.0,
                    view.conduct_remaining_ms,
                )));
                let prev = if state.sunderization_expires_ms > view.combat_ms {
                    state.sunderization_stacks
                } else {
                    0
                };
                state.sunderization_stacks = (prev + levels).min(12);
                state.sunderization_expires_ms = view.combat_ms + 60_000;
                fx.emit(WorldEffect::ApplyBuff(
                    BuffRequest::new(
                        "argent_flow_sunderization_crush",
                        BuffTarget::Enemy,
                        BuffStat::CrushScale,
                        ElemFilter::Exact(Elem::Physical),
                        self.sunderization_crush_scale,
                        60_000,
                    )
                    .with_consume_on(BuffConsumeOn::NextCrush),
                ));
            }
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Crush,
                consumed_break_stacks,
                ..
            } if consumed_break_stacks > 0
                && state.sunderization_stacks > 0
                && state.sunderization_expires_ms > view.combat_ms =>
            {
                let cnt = state.sunderization_stacks;
                let splash = if state.secondary_until > view.combat_ms {
                    f64::from(state.secondary_stacks)
                        * f64::from(view.extra_target_count())
                        * self.splash
                } else {
                    0.0
                };
                state.secondary_until = 0;
                state.secondary_stacks = 0;
                state.sunderization_stacks = 0;
                state.sunderization_expires_ms = 0;
                let mult = (f64::from(cnt) + splash)
                    * self.sunderization_mult
                    * (1.0 + view.runtime_arts_intensity * self.arts_sunderization_rate);
                if mult > 0.0 {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        mult,
                        HitSkillKind::Other,
                        "argent_flow_yinlei_crush",
                        0.0,
                    )));
                }
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.sunderization_stacks > 0 && state.sunderization_expires_ms > view.combat_ms {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Pulse,
                badge_key: "argent_flow_yinlei".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(state.sunderization_stacks),
                max_stacks: Some(12),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}
