use crate::combat::api::{DummyTriggerKind, ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CompileView, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView, StatusEffectKind, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleCharge,
    ComboAid,
    UltOathShield,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    has_shelter_talent: bool,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    p5_shield_atk: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Ember;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "display_atk_scale", 3.9),
            has_shelter_talent: view.elite >= 1,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.3),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 6.5),
            p5_shield_atk: if view.potential >= 5 { 0.10 } else { 0.0 },
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveAllyHit
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            320,
            880,
            Cue::BattleCharge,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = "break_shelter";
        battle.visual_tag = "break";
        battle.elem_hint = Some(Elem::Physical);
        out.push(battle);

        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboAid,
            Some(MoveBlock::DummyUnsupportedTrigger {
                trigger: DummyTriggerKind::AllyHit,
            }),
        );
        combo.cue_hint_key = "knockdown_heal";
        combo.visual_tag = "knockdown";
        combo.elem_hint = Some(Elem::Physical);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1300,
            880,
            [(320, Cue::UltOathShield)],
            view.ult_block(),
        );
        ult.cue_hint_key = "fire_slam_shield";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleCharge => {
                if self.has_shelter_talent {
                    fx.emit(WorldEffect::ApplyStatusEffect {
                        kind: StatusEffectKind::Shelter,
                    });
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    20.0,
                )));
            }
            Cue::ComboAid => {
                if self.has_shelter_talent {
                    fx.emit(WorldEffect::ApplyStatusEffect {
                        kind: StatusEffectKind::Shelter,
                    });
                }
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: true,
                    target_controller_only: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltOathShield => {
                if self.p5_shield_atk > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_atk("ember_p5_shield_atk",
                        self.p5_shield_atk,
                        10_000,
                    )));
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    25.0,
                )));
            }
        }
    }
}
