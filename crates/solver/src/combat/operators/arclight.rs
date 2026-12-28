use crate::combat::api::{AttrKey, ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder,
    MoveEntry, MovePresentation, OperatorId, OperatorKit, ScopedEffectEmitter,
    StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub enh_battle_count: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleDash(bool),
    FollowUp,
    ComboArc,
    UltHit1,
    UltHit2,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    base_battle_mult: f64,
    consume_battle_mult: f64,
    consume_atb: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_hit1_mult: f64,
    ult_hit2_mult: f64,
    talent_pulse_per_wisd: f64,
    talent_pulse_dur_ms: u64,
    talent_trigger_count: u8,
    battle_poise: [f64; 2],
    ult_poise: [f64; 2],
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Arclight;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let talent_pulse_per_wisd = view.modified_talent(0, SkillSlotKey::Battle, "pulse_up");
        let talent_pulse_dur_ms = (view.talent_val(0, "duration", 15.0) * 1000.0).round() as u64;
        let talent_trigger_count = view
            .modified_talent(0, SkillSlotKey::Battle, "count")
            .round()
            .max(1.0) as u8;

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            base_battle_mult: bb_val(&bbb, "atk_scale", 1.01),
            battle_poise: [bbb["poise1"], bbb["poise2"]],
            ult_poise: [ubb["poise1"], ubb["poise2"]],
            consume_battle_mult: bb_val(&bbb, "atk_scale2", 4.05),
            consume_atb: bb_val(&bbb, "atb", 40.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 3.5),
            combo_atb: bb_val(&cbb, "atb", 10.0),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_hit1_mult: bb_val(&ubb, "atk_scale1", 3.5),
            ult_hit2_mult: bb_val(&ubb, "atk_scale2", 5.5),
            talent_pulse_per_wisd,
            talent_pulse_dur_ms,
            talent_trigger_count,
        }
    }

    fn default_role_class(&self, view: TeamStaticView) -> DefaultRoleClass {
        if view.slot0_elem == Elem::Pulse {
            DefaultRoleClass::SubCore
        } else {
            DefaultRoleClass::PureSupport
        }
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Wisd],
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ConductAppliedOrConsumed
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveEntry::battle(
            100_000,
            260,
            720,
            Cue::BattleDash(false),
            view.sp_block(100_000),
        );
        battle.cues.push((380, Cue::BattleDash(true)));
        battle.cues.push((500, Cue::FollowUp));

        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::ConductAppliedOrConsumed, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            220,
            580,
            Cue::ComboArc,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            820,
            [(220, Cue::UltHit1), (580, Cue::UltHit2)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => {
                if view.target_conduct_level > 0 {
                    MovePresentation {
                        visual_tag: "conduct",
                        elem_hint: Some(Elem::Pulse),
                        ..MovePresentation::battle("consume_conduct_sp")
                    }
                } else {
                    MovePresentation::battle("quick_thrust")
                }
            }
            FormId::COMBO => MovePresentation::combo("pulse_sp_gain"),
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "conduct",
                elem_hint: Some(Elem::Pulse),
                ..MovePresentation::ultimate("reapply_conduct")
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
            Cue::BattleDash(second) => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.base_battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    if second { self.battle_poise[0] } else { 0.0 },
                )));
            }
            Cue::FollowUp => {
                if view.target_conduct_level > 0 {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        scope: TargetScope::PrimaryOnly,
                        burning: false,
                        conduct: true,
                        frozen: false,
                        corrupt: false,
                    });
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.consume_atb * 1000.0).round() as i64,
                    });
                    if self.talent_pulse_per_wisd > 0.0 {
                        state.enh_battle_count = state.enh_battle_count.saturating_add(1);
                        if state.enh_battle_count >= self.talent_trigger_count {
                            state.enh_battle_count = 0;
                            let pulse_bonus =
                                (view.runtime_wisd.max(0) as f64) * self.talent_pulse_per_wisd;
                            if pulse_bonus > 0.0 {
                                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_dmg(
                                    "arclight_wild_pulse_dmg",
                                    ElemFilter::Exact(Elem::Pulse),
                                    pulse_bonus,
                                    self.talent_pulse_dur_ms,
                                )));
                            }
                        }
                    }
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.consume_battle_mult,
                        HitSkillKind::Battle,
                        "arclight_battle_followup",
                        self.battle_poise[1],
                    )));
                }
            }
            Cue::ComboArc => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                );
                hit.hit_segments = 3;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHit1 => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Pulse,
                    from_battle: false,
                    scope: TargetScope::PrimaryOnly,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_hit1_mult,
                    HitSkillKind::Ultimate,
                    "arclight_ult_hit1",
                    self.ult_poise[0],
                )));
            }
            Cue::UltHit2 => {
                if view.target_inflict_elem == Some(Elem::Pulse) {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Conduct,
                        duration: None,
                        enh_rate: 1.0,
                        level: 1,
                        from_battle: false,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_hit2_mult,
                    HitSkillKind::Ultimate,
                    "arclight_ult_hit2",
                    self.ult_poise[1],
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if matches!(
            fact,
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Conduct,
                ..
            } | CombatFact::ArtsAnomalyConsumed {
                kind: ArtsAnomalyKind::Conduct,
                ..
            }
        ) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::ConductAppliedOrConsumed,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Pulse),
            });
        }
    }
}
