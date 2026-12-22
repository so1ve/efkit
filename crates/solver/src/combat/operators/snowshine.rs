use crate::combat::api::{DummyTriggerKind, ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, CompileView, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, StatusEffectKind, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleFrostShield,
    ComboRescue,
    UltBlizzard,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_sp_return: f64,
    combo_cd_ms: u64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Snowshine;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let ticks = (bb_val(&ubb, "duration", 5.0) / bb_val(&ubb, "interval", 0.5).max(0.1)).round();

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 4.5),
            battle_sp_return: bb_val(&bbb, "atb_return_base", 30.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 4.5) + bb_val(&ubb, "atk_scale_loop", 0.65) * ticks,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveAllyLowHp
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
            300,
            840,
            Cue::BattleFrostShield,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = "inflict_cryst_shelter";
        battle.visual_tag = "inflict";
        battle.elem_hint = Some(Elem::Cryst);
        out.push(battle);

        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            240,
            680,
            Cue::ComboRescue,
            Some(MoveBlock::DummyUnsupportedTrigger {
                trigger: DummyTriggerKind::AllyLowHp,
            }),
        );
        combo.cue_hint_key = "emergency_heal";
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1300,
            920,
            [(320, Cue::UltBlizzard)],
            view.ult_block(),
        );
        ult.cue_hint_key = "blizzard_freeze";
        ult.visual_tag = "frozen";
        ult.elem_hint = Some(Elem::Cryst);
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
            Cue::BattleFrostShield => {
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.battle_sp_return * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: StatusEffectKind::Shelter,
                });
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::Single,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    20.0,
                )));
            }
            Cue::ComboRescue => {
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: true,
                    target_controller_only: false,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltBlizzard => {
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Frozen,
                    dur_ms: 6_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                    scope: TargetScope::Aoe,
                });
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.hit_segments = 5;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }
}
