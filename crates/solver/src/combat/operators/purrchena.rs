use crate::combat::api::{DummyTriggerKind, ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, CompileView, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, StatusEffectKind, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleGuard,
    ComboGift,
    UltPunish,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    guard_sp_return: f64,
    guard_usp: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Purrchena;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let usp_t1 = view.talent_val(0, "talent_1_usp", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            guard_sp_return: bb_val(&bbb, "atb_return_1", 20.0) + bb_val(&bbb, "atb_return_2", 20.0),
            guard_usp: usp_t1,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale_boom", 3.0)
                + bb_val(&cbb, "display_atk_scale_blackhole", 1.5),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 3.0) * 2.0 + bb_val(&ubb, "atk_scale_ult", 6.0) * 0.5,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ReactiveEnemyAttack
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
            240,
            720,
            Cue::BattleGuard,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = "open_shelter_sp";
        out.push(battle);

        // Stationary dummy supplies no incoming enemy attack to trigger Purrchena's defensive combo!
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            260,
            700,
            Cue::ComboGift,
            Some(MoveBlock::DummyUnsupportedTrigger {
                trigger: DummyTriggerKind::EnemyAttack,
            }),
        );
        combo.cue_hint_key = "counter_stack_break";
        combo.visual_tag = "break";
        combo.elem_hint = Some(Elem::Physical);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1250,
            860,
            [(300, Cue::UltPunish)],
            view.ult_block(),
        );
        ult.cue_hint_key = "gravity_strike";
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
            Cue::BattleGuard => {
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.guard_sp_return * 1000.0).round() as i64,
                });
                if self.guard_usp > 0.0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.guard_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                }
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: StatusEffectKind::Shelter,
                });
            }
            Cue::ComboGift => {
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: true,
                    target_controller_only: false,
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
            Cue::UltPunish => {
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: StatusEffectKind::Weaken,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    25.0,
                );
                hit.hit_segments = 3;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }
}
