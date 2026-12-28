use crate::combat::api::{
    AttrKey, ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind,
    RoleBadgeKey, StanceId,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveBlock,
    MoveEntry, MoveFlags, MovePresentation, OperatorId, OperatorKit,
    PaletteExtraMove, ScopedEffectEmitter, StanceCondition, StanceSpec, StartView, TargetScope,
    TeamStaticView, TimedCounter, TimedWindow, WorldEffect, WorldView,
};

const TIMER_PRISON: u8 = 0;

const ARRAY_STRIKES: u8 = 2;
const FORM_DETONATE: FormId = FormId::DERIVED_0;
const FORM_ULT_P2: FormId = FormId::DERIVED_1;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    prison: TimedWindow,
    echo: Option<Elem>,
    array: TimedCounter,
    p2: TimedWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStrike,
    BattleDetonatePrison,
    ComboOpenPrison(Option<Elem>),
    PrisonLaser(u8),
    ComboNaturalExpire,
    UltP1OpenArray,
    UltP2Slash,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    is_wisd_stance: bool,
    wisd_battle_mult: f64,
    will_battle_mult: f64,
    combo_cd_ms: u64,
    touch_mult: f64,
    boom_mult: f64,
    laser: [f64; 2],
    extra_vuln_ms: u64,
    boom_poise: f64,
    touch_poise: f64,
    cluster_hits: u8,
    forced_corrupt_ms: u64,
    will_ult_per_point: f64,
    will_ult_cap: f64,
    wisd_sp_return: f64,
    prison_dur_ms: u64,
    vuln_base: f64,
    vuln_per_will: f64,
    vuln_will_cap: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_p1_mult: f64,
    cluster_mult: f64,
    array_dur_ms: u64,
    p2_wisd_mult: f64,
    p2_will_mult: f64,
    p2_poise: f64,
    wisd_ult_amp: f64,
    corrupt_add_ms: u64,
    corrupt_rate_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Arcane;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FORM_DETONATE,
        super::DerivedPolicyFormMeta::start("arcane_prison_detonate"),
    )];
    const DERIVED_FORMS: &'static [(FormId, &'static str)] =
        &[(FORM_DETONATE, "arcane_detonate"), (FORM_ULT_P2, "ult_p2")];
    const FORM_ALIASES: &'static [(FormId, &'static [&'static str])] =
        &[(FORM_DETONATE, &["detonate"])];
    type State = State;
    type Cue = Cue;

    fn stances() -> &'static [StanceSpec] {
        &[
            StanceSpec {
                id: StanceId::WisdDominant,
                badge: RoleBadgeKey::ArcaneWisd,
                condition: StanceCondition::WisdGteWill,
            },
            StanceSpec {
                id: StanceId::WillDominant,
                badge: RoleBadgeKey::ArcaneWill,
                condition: StanceCondition::WillGtWisd,
            },
        ]
    }

    fn compile(view: CompileView) -> Self {
        let is_wisd = view.wisd >= view.will;
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view
            .op
            .skill_bb(SkillSlotKey::Ultimate, 0, view.skill_levels[3], 0);
        let ubb2 = view.bb(SkillSlotKey::Ultimate, 1);

        let mut combo_cd_ms = view.combo_base_cd_ms();
        if is_wisd {
            combo_cd_ms = combo_cd_ms.saturating_sub(6000).max(6000);
        }

        let dur_sec = if is_wisd {
            bb_val(&cbb, "duration", 4.0)
        } else {
            bb_val(&cbb, "duration_will", 6.0)
        };
        let p3 = view.potential >= 3 && view.elite >= 1;
        let corrupt_add_sec = view.talent_val(1, "duration_add", 0.0) + if p3 { 5.0 } else { 0.0 };
        let corrupt_rate = view.talent_val(1, "corrupt_rate", 0.0) + if p3 { 0.2 } else { 0.0 };

        Self {
            attack_chain: view.standard_attack_chain(Elem::Natural),
            is_wisd_stance: is_wisd,
            wisd_battle_mult: bb_val(&bbb, "atk_scale_wisd", 5.0),
            will_battle_mult: bb_val(&bbb, "atk_scale_will", 3.0),
            combo_cd_ms,
            touch_mult: bb_val(&cbb, "atk_scale_touch", 0.8),
            boom_mult: bb_val(&cbb, "atk_scale_boom", 1.2),
            laser: [cbb["atk_scale_laser1"], cbb["atk_scale_laser2"]],
            extra_vuln_ms: (cbb["duration_wisd"] * 1000.0) as u64,
            boom_poise: cbb["poise_boom"],
            touch_poise: cbb["poise_touch"],
            cluster_hits: ubb["laser_count"] as u8,
            forced_corrupt_ms: (ubb["duration2"] * 1000.0) as u64,
            will_ult_per_point: view.talent_val(0, "spell_vul_rate_per_will", 0.0),
            will_ult_cap: view.talent_val(0, "spell_vul_rate", 0.0),
            wisd_sp_return: bb_val(&cbb, "atb_return_wisd", 30.0),
            prison_dur_ms: (dur_sec * 1000.0).round() as u64,
            vuln_base: if is_wisd {
                view.op
                    .skill_bb(SkillSlotKey::Combo, 0, view.skill_levels[2], 0)["rate_pre"]
            } else {
                cbb["rate_pre"]
            },
            vuln_per_will: bb_val(&cbb, "spell_vul_per_will", 0.00013),
            vuln_will_cap: bb_val(&cbb, "max_spell_vul_will", 0.08),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_p1_mult: bb_val(&ubb, "atk_scale", 1.8),
            cluster_mult: bb_val(
                &ubb,
                "display_atk_scale_laser",
                bb_val(&ubb, "atk_scale_laser", 0.45) * 8.0,
            ),
            array_dur_ms: (bb_val(&ubb, "duration", 20.0) * 1000.0).round() as u64,
            p2_wisd_mult: bb_val(&ubb2, "atk_scale", 14.4),
            p2_will_mult: bb_val(&ubb2, "atk_scale_will", 3.6),
            p2_poise: bb_val(&ubb2, "poise", 10.0),
            wisd_ult_amp: view.talent_val(0, "enhance_rate", 0.0)
                + if view.elite >= 2 && view.potential >= 5 {
                    0.16
                } else {
                    0.0
                },
            corrupt_add_ms: (corrupt_add_sec.max(0.0) * 1000.0).round() as u64,
            corrupt_rate_mult: 1.0 + corrupt_rate.max(0.0),
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        if self.is_wisd_stance {
            DefaultRoleClass::PrimaryCore
        } else {
            DefaultRoleClass::PureSupport
        }
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: if self.is_wisd_stance {
                &[]
            } else {
                &[AttrKey::Will]
            },
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        if self.is_wisd_stance {
            ComboTriggerKind::NaturalOrTwoArtsInflict
        } else {
            ComboTriggerKind::ArtsInflictApplied
        }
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
        state.prison.hash_bucket(now_ms, hasher);
        state.array.window.hash_bucket(now_ms, hasher);
        state.echo.hash(hasher);
        state.array.current.hash(hasher);
        state.p2.hash_bucket(now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let prison_open = self.is_wisd_stance && state.prison.is_active(view.combat_ms);
        if !prison_open {
            let battle =
                MoveEntry::battle(100_000, 300, 880, Cue::BattleStrike, view.sp_block(100_000));

            out.push(battle);
        }
        let det_block = if prison_open {
            view.sp_block(100_000)
        } else {
            Some(MoveBlock::NeedsPriorState {
                key: if !self.is_wisd_stance {
                    "arcane_wisd_stance"
                } else {
                    "arcane_prison"
                },
            })
        };
        let det = MoveEntry::battle(100_000, 280, 880, Cue::BattleDetonatePrison, det_block)
            .with_form(FORM_DETONATE);




        out.push(det);

        let combo_block = view.combo_prompt_block(self.combo_trigger(), 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            280,
            780,
            Cue::ComboOpenPrison(state.echo),
            combo_block,
        ));

        let ult_block =
            if state.array.window.is_active(view.combat_ms) || state.p2.is_active(view.combat_ms) {
                Some(MoveBlock::AlreadyInStance {
                    key: "arcane_matrix",
                })
            } else {
                view.ult_block()
            };
        let ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            780,
            [(240, Cue::UltP1OpenArray)],
            ult_block,
        );

        out.push(ult);

        let p2_block = if !state.p2.is_active(view.combat_ms) {
            if state.array.window.is_active(view.combat_ms) {
                Some(MoveBlock::NeedsFinalStrikes {
                    remaining: state.array.remaining().max(1),
                    skill: SkillSlotKey::Ultimate,
                })
            } else {
                Some(MoveBlock::NeedsPriorState {
                    key: "arcane_array",
                })
            }
        } else {
            None
        };
        let mut p2 = MoveEntry::ultimate(0, 950, 680, [(220, Cue::UltP2Slash)], p2_block)
            .with_form(FORM_ULT_P2);
        p2.mv.flags.remove(MoveFlags::SPENDS_ULT);

        out.push(p2);
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FORM_DETONATE => MovePresentation {
                variant_key: Some("arcane_detonate"),
                followup_parent_action: Some(InstructionActionKind::Combo),
                window_remain_ms: Some((state.prison.remain_ms(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("arcane_detonate"),
                ..MovePresentation::new("arcane_detonate", "battle_sub1", "detonate_prison_sp")
            },
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Natural),
                ..MovePresentation::battle("inflict_natural")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "vuln",
                ..MovePresentation::combo(if self.is_wisd_stance {
                    "open_prison_vuln"
                } else {
                    "copy_vuln"
                })
            },
            FormId::ULTIMATE => MovePresentation {
                opens_final_strike_window_meta: Some((
                    "arcane_matrix",
                    ARRAY_STRIKES,
                    self.array_dur_ms as u32,
                )),
                ..MovePresentation::ultimate("open_arcane_matrix")
            },
            FORM_ULT_P2 => MovePresentation {
                variant_key: Some("arcane_ult_p2"),
                followup_parent_form: Some("ult"),
                followup_parent_action: Some(InstructionActionKind::Ultimate),
                window_remain_ms: Some((state.p2.remain_ms(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("arcane_ult_p2"),
                ..MovePresentation::new("arcane_ult_p2", "ult_sub", "ult_p2_burst")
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
            Cue::BattleStrike | Cue::BattleDetonatePrison => {
                let detonate = self.is_wisd_stance && state.prison.is_active(view.combat_ms);
                let mult = if self.is_wisd_stance {
                    self.wisd_battle_mult
                } else {
                    self.will_battle_mult
                };
                self.emit_natural_infliction_with_corrupt_talent(true, fx);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Battle,
                    if detonate {
                        "arcane_detonate"
                    } else {
                        "battle"
                    },
                    10.0,
                )));
                if detonate {
                    let remaining = state.prison.remain_ms(view.combat_ms);
                    state.prison.clear();
                    fx.emit(WorldEffect::ClearTargetControl {
                        slow: true,
                        immobilize: false,
                    });
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.wisd_sp_return * 1000.0).round() as i64,
                    });
                    fx.finish_named_cue(TIMER_PRISON, |fx| {
                        self.explode(fx);
                        self.emit_prison_vuln(view, remaining + self.extra_vuln_ms, fx);
                        for i in 0..5 {
                            fx.schedule_cue(180 + u64::from(i) * 60, Cue::PrisonLaser(i));
                        }
                    });
                }
            }
            Cue::ComboOpenPrison(echo) => {
                state.prison.open(view.combat_ms, self.prison_dur_ms);
                fx.emit(WorldEffect::SetTargetControl {
                    slow_ms: self.prison_dur_ms,
                    immobilize_ms: 0,
                });
                self.emit_prison_vuln(view, self.prison_dur_ms, fx);
                if !self.is_wisd_stance
                    && let Some(elem) = echo
                {
                    if elem == Elem::Natural {
                        self.emit_natural_infliction_with_corrupt_talent(false, fx);
                    } else {
                        fx.emit(WorldEffect::ApplyArtsInfliction {
                            reaction_override: None,
                            elem,
                            from_battle: false,
                            scope: TargetScope::AllTargets,
                        });
                    }
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.touch_mult,
                    HitSkillKind::Combo,
                    if self.is_wisd_stance {
                        "combo"
                    } else {
                        "arcane_combo_pull"
                    },
                    self.touch_poise,
                )));
                fx.schedule_named_cue(TIMER_PRISON, self.prison_dur_ms, Cue::ComboNaturalExpire);
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboNaturalExpire => {
                state.prison.clear();
                self.explode(fx);
            }
            Cue::PrisonLaser(i) => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Natural,
                self.laser[usize::from(i == 4)],
                HitSkillKind::Combo,
                "arcane_prison_laser",
                0.0,
            ))),
            Cue::UltP1OpenArray => {
                state
                    .array
                    .arm(view.combat_ms, self.array_dur_ms, ARRAY_STRIKES);
                state.p2.clear();
                fx.preserve_cast(self.array_dur_ms);
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: state.array.window.expires_ms,
                });
                fx.emit(WorldEffect::OpenField {
                    key: "arcane_matrix",
                    visual_tag: "arcane_matrix",
                    dur_combat_ms: self.array_dur_ms,
                    consume_on_plunge: false,
                    plunge_policy_key: None,
                });
                if self.is_wisd_stance && self.wisd_ult_amp > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "arcane_wisd_ult_amp",
                        super::BuffTarget::SelfOnly,
                        super::BuffStat::Amp,
                        ElemFilter::AllSpell,
                        self.wisd_ult_amp,
                        self.array_dur_ms,
                    )));
                } else if !self.is_wisd_stance {
                    self.emit_will_ult_vuln(view, fx);
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.ult_p1_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    10.0,
                )));
                // The catalog specifies a forced duration but no per-cluster application.
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: super::ArtsAnomalyKind::Corrupt,
                    duration: Some(self.forced_corrupt_ms + self.corrupt_add_ms),
                    enh_rate: self.corrupt_rate_mult,
                    level: 1,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
            }
            Cue::UltP2Slash => {
                state.p2.clear();
                state.array.window.clear();
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: view.combat_ms,
                });
                fx.emit(WorldEffect::CloseField {
                    key: "arcane_matrix",
                });
                if !self.is_wisd_stance {
                    self.emit_will_ult_vuln(view, fx);
                    if self.potential >= 5 {
                        fx.emit(WorldEffect::ScaleSelfComboCdRemaining { keep_ratio: 0.7 });
                    }
                }
                if self.is_wisd_stance && self.wisd_ult_amp > 0.0 {
                    // Ensure amp covers a P2 cast pressed right before expiry whose impact lands after the window closes.
                    fx.emit(WorldEffect::ApplyBuff(
                        BuffRequest::new(
                            "arcane_wisd_ult_amp",
                            super::BuffTarget::SelfOnly,
                            super::BuffStat::Amp,
                            ElemFilter::AllSpell,
                            self.wisd_ult_amp,
                            1,
                        )
                        .with_stack_mode(super::BuffStackMode::Recalculate),
                    ));
                }
                let mult = if self.is_wisd_stance {
                    self.p2_wisd_mult
                } else {
                    self.p2_will_mult
                };
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Ultimate,
                    "arcane_ult_p2",
                    self.p2_poise,
                );
                hit.is_anchor_payoff = self.is_wisd_stance;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RemoveBuff {
                    key: "arcane_wisd_ult_amp",
                });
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
            CombatFact::ArtsInflictionApplied {
                elem, new_stacks, ..
            } => {
                let triggers = if self.is_wisd_stance {
                    elem == Elem::Natural || new_stacks >= 2
                } else {
                    true
                };
                if triggers {
                    state.echo = Some(elem);
                    fx.emit(WorldEffect::OpenComboOpportunity {
                        trigger: self.combo_trigger(),
                        dur_combat_ms: 4000,
                        consumed_stacks: new_stacks,
                        elem: Some(elem),
                    });
                }
            }
            CombatFact::FinisherImpact | CombatFact::FinalStrikeImpact { .. } => {
                let Some(consume) = state.array.increment(view.combat_ms) else {
                    return;
                };
                if consume {
                    state.p2.open(view.combat_ms, 15_000);
                    let until = state.p2.expires_ms.max(state.array.window.expires_ms);
                    fx.emit(WorldEffect::LockSelfEnergyGain {
                        until_combat_ms: until,
                    });
                    if self.is_wisd_stance && self.wisd_ult_amp > 0.0 {
                        fx.emit(WorldEffect::ApplyBuff(
                            BuffRequest::new(
                                "arcane_wisd_ult_amp",
                                super::BuffTarget::SelfOnly,
                                super::BuffStat::Amp,
                                ElemFilter::AllSpell,
                                self.wisd_ult_amp,
                                until - view.combat_ms,
                            )
                            .with_stack_mode(super::BuffStackMode::Recalculate),
                        ));
                    }
                }
                if !self.is_wisd_stance {
                    self.emit_will_ult_vuln(view, fx);
                }
                fx.with_preserved_cast(HitSkillKind::Ultimate, consume, |fx| {
                    let mut hit = HitOrder::new(
                        Elem::Natural,
                        self.cluster_mult,
                        HitSkillKind::Ultimate,
                        "arcane_ult_cluster",
                        0.0,
                    );
                    hit.hit_segments = self.cluster_hits;
                    fx.emit(WorldEffect::DealHit(hit));
                });
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.p2.is_active(view.combat_ms) {
            let rem = state.p2.remain_ms(view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Natural,
                badge_key: "arcane_ult_p2".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: Some(2),
                max_stacks: Some(2),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(15.0),
                value: None,
            });
        } else if state.array.window.is_active(view.combat_ms) {
            let rem = state.array.window.remain_ms(view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Natural,
                badge_key: "arcane_matrix".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: Some(state.array.current),
                max_stacks: Some(2),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.array_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        if self.is_wisd_stance {
            out.push(DerivedPolicyMeta {
                key: "arcane_prison_detonate".to_string(),
                operator_id: Self::OP.as_char_id().to_string(),
            });
        }
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Ultimate,
            form_id: "ult_p2",
            variant_key: "arcane_ult_p2",
            cue_hint_key: "ult_p2_burst",
        });
        if self.is_wisd_stance {
            out.push(PaletteExtraMove {
                action: InstructionActionKind::Battle,
                form_id: "arcane_detonate",
                variant_key: "arcane_detonate",
                cue_hint_key: "detonate_prison_sp",
            });
        }
    }
}

impl Kit {
    fn explode(&self, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        fx.emit(WorldEffect::DealHit(HitOrder::new(
            Elem::Natural,
            self.boom_mult,
            HitSkillKind::Combo,
            "arcane_combo_collapse",
            self.boom_poise,
        )));
    }

    fn emit_natural_infliction_with_corrupt_talent(
        &self,
        from_battle: bool,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        fx.emit(WorldEffect::ApplyArtsInfliction {
            elem: Elem::Natural,
            scope: TargetScope::AllTargets,
            from_battle,
            reaction_override: Some(super::ReactionOverride {
                duration_ms: 15_000 + self.corrupt_add_ms,
                enh_rate: self.corrupt_rate_mult,
            }),
        });
    }

    fn emit_prison_vuln(
        &self,
        view: WorldView<'_>,
        duration: u64,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let vul = if !self.is_wisd_stance {
            self.vuln_base
                + ((view.runtime_will as f64) * self.vuln_per_will).min(self.vuln_will_cap)
        } else {
            self.vuln_base
        };
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
            "arcane_prison_cryst_vuln",
            ElemFilter::Exact(Elem::Cryst),
            vul,
            duration,
        )));
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
            "arcane_prison_nat_vuln",
            ElemFilter::Exact(Elem::Natural),
            vul,
            duration,
        )));
    }

    fn emit_will_ult_vuln(&self, view: WorldView<'_>, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        if self.will_ult_cap == 0.0 {
            return;
        }
        let vul = ((view.runtime_will as f64) * self.will_ult_per_point).min(self.will_ult_cap)
            + if self.potential >= 5 { 0.07 } else { 0.0 };
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
            "arcane_ult_cryst_vuln",
            ElemFilter::Exact(Elem::Cryst),
            vul,
            10_000,
        )));
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
            "arcane_ult_nat_vuln",
            ElemFilter::Exact(Elem::Natural),
            vul,
            10_000,
        )));
    }
}
