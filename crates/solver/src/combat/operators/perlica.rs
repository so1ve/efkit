use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry, MovePresentation,
    OperatorId, OperatorKit, PanelAccum, ScopedEffectEmitter, SelfPanelView, StartView,
    TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattlePulse,
    ComboFlash,
    UltStrike,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    conduct_dur_ms: u64,
    conduct_enh: f64,
    bounce: bool,
    potential: u8,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_extra_crit: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Perlica;
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: SelfPanelView<'_>, accum: &mut PanelAccum) {
        if let Some(talent) = view.catalog_op.talent_bb(0, view.elite) {
            accum.broken_dmg_bonus += talent["dmg"];
        }
    }

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Pulse),
            battle_mult: bb_val(&bbb, "atk_scale", 4.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.8),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            conduct_dur_ms: (bb_val(&cbb, "duration", 5.0) * 1000.0).round() as u64,
            conduct_enh: bb_val(&cbb, "extra_scaling", 1.0),
            bounce: view.op.talent_bb(1, view.elite).is_some(),
            potential: view.potential,
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 10.0),
            ult_extra_crit: bb_val(&ubb, "crit", 0.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrike
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            280,
            800,
            Cue::BattlePulse,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrike, 1);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            680,
            Cue::ComboFlash,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1250,
            840,
            [(320, Cue::UltStrike)],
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
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Pulse),
                ..MovePresentation::battle("inflict_pulse")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "conduct",
                elem_hint: Some(Elem::Pulse),
                ..MovePresentation::combo("force_conduct")
            },
            FormId::ULTIMATE => MovePresentation::ultimate("pulse_burst_lightning"),
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattlePulse => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Pulse,
                    from_battle: true,
                    scope: TargetScope::AllTargets,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboFlash => {
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    duration: Some(self.conduct_dur_ms),
                    enh_rate: self.conduct_enh,
                    level: 1,
                    from_battle: false,
                    scope: if self.bounce && view.target_break_stacks > 0 {
                        TargetScope::AllTargets
                    } else {
                        TargetScope::PrimaryOnly
                    },
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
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
            Cue::UltStrike => {
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                hit.extra_crit_rate = self.ult_extra_crit;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::ArtsAnomalyApplied {
            source_slot,
            kind: ArtsAnomalyKind::Conduct,
            ..
        } = *fact
            && source_slot == view.my_slot
            && self.potential >= 3
        {
            fx.emit(WorldEffect::ApplyBuff(
                BuffRequest::self_atk("perlica_p3_atk", 0.2, 5000)
                    .with_stack_mode(super::BuffStackMode::OwnerStack { max_stacks: 2 }),
            ));
        }
        if matches!(fact, CombatFact::FinalStrikeImpact { .. }) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FinalStrike,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Pulse),
            });
        }
    }
}
