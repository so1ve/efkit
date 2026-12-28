use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, ScopedEffectEmitter, StartView,
    TargetScope, TeamStaticView, WorldEffect, WorldView,
};

const FORM_CONSUME: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    fang_end: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleShot(u8),
    ComboGrenade,
    UltWolfRage(u8),
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    base_battle_mult: f64,
    consume_battle_mult: f64,
    consume_sp_return: f64,
    fang_fire_dmg: f64,
    fang_ms: u64,
    shot_poise: f64,
    ult_poise: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Wulfgard;
    const SELF_REACTION_FORMS: u16 = FORM_CONSUME.local_bit();
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[(FORM_CONSUME, "battle_consume")];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let fang_dmg = view.talent_val(0, "add", 0.0);
        let ret_sp = view.talent_val(1, "returnskillpower", 0.0)
            + if view.op.talent_bb(1, view.elite).is_some() {
                bb_val(&bbb, "potential_skillpower", 0.0)
            } else {
                0.0
            };

        Self {
            attack_chain: view.standard_attack_chain(Elem::Fire),
            base_battle_mult: bbb["atk_scale"],
            consume_battle_mult: bbb["atk_scale_plus"],
            shot_poise: bbb["poise_first_bullet"],
            ult_poise: ubb["poise"],
            fang_ms: (view.talent_val(0, "duration", 0.0) * 1000.0) as u64,
            consume_sp_return: ret_sp,
            fang_fire_dmg: fang_dmg,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.35),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: ubb["atk_scale"],
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArtsInflictApplied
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
        let will_consume = view.target_burning || view.target_conduct_level > 0;
        let mut battle = MoveEntry::battle(
            100_000,
            280,
            780,
            Cue::BattleShot(1),
            view.sp_block(100_000),
        );
        if will_consume {
            battle = battle.with_form(FORM_CONSUME);
        }
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::ArtsInflictApplied, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboGrenade,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            800,
            [(0, Cue::UltWolfRage(0))],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FORM_CONSUME => MovePresentation::battle("consume_anomaly_burst"),
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Fire),
                ..MovePresentation::battle("inflict_fire")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Fire),
                ..MovePresentation::combo("followup_inflict_fire")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "burning",
                elem_hint: Some(Elem::Fire),
                ..MovePresentation::ultimate("force_burning")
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
            Cue::BattleShot(n) => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.base_battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.shot_poise,
                )));
                if n < 3 {
                    fx.schedule_cue(120, Cue::BattleShot(n + 1));
                    return;
                }
                if view.target_burning || view.target_conduct_level > 0 {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        scope: TargetScope::PrimaryOnly,
                        burning: view.target_burning,
                        conduct: view.target_conduct_level > 0,
                        frozen: false,
                        corrupt: false,
                    });
                    if self.consume_sp_return > 0.0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: (self.consume_sp_return * 1000.0).round() as i64,
                        });
                    }
                    if self.potential >= 3 && state.fang_end > view.combat_ms {
                        self.refresh_fang(state, view, fx);
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::other_allies_dmg(
                            "wulfgard_team_fire",
                            ElemFilter::Exact(Elem::Fire),
                            self.fang_fire_dmg * 0.5,
                            self.fang_ms,
                        )));
                    }
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Fire,
                        self.consume_battle_mult,
                        HitSkillKind::Battle,
                        "wulfgard_battle_consume",
                        5.0,
                    )));
                } else {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        reaction_override: None,
                        elem: Elem::Fire,
                        from_battle: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
            }
            Cue::ComboGrenade => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Fire,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltWolfRage(n) => {
                if n == 0 {
                    if self.potential >= 5 {
                        fx.emit(WorldEffect::ScaleSelfComboCdRemaining { keep_ratio: 0.0 });
                    }
                    fx.schedule_cue(160, Cue::UltWolfRage(1));
                    return;
                }
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = n == 5;
                fx.emit(WorldEffect::DealHit(hit));
                if n < 5 {
                    fx.schedule_cue(140, Cue::UltWolfRage(n + 1));
                } else {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Burning,
                        duration: None,
                        enh_rate: 1.0,
                        level: 1,
                        from_battle: false,
                        scope: TargetScope::AllTargets,
                    });
                }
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
            CombatFact::ArtsInflictionApplied { elem, .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::ArtsInflictApplied,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(elem),
                });
            }
            CombatFact::ArtsAnomalyApplied {
                source_slot,
                kind: ArtsAnomalyKind::Burning,
                ..
            } if source_slot == view.my_slot && self.fang_fire_dmg > 0.0 => {
                self.refresh_fang(state, view, fx);
            }
            _ => {}
        }
    }
}

impl Kit {
    fn refresh_fang(
        &self,
        state: &mut State,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        state.fang_end = view.combat_ms + self.fang_ms;
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_dmg(
            "wulfgard_self_fire",
            ElemFilter::Exact(Elem::Fire),
            self.fang_fire_dmg,
            self.fang_ms,
        )));
    }
}
