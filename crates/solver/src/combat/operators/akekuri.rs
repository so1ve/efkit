use crate::combat::api::{TargetStateReq, ComboTriggerKind, AttrKey, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CompileView, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleFire,
    ComboCheer,
    UltPulse(u8),
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_base_atb: f64,
    combo_usp: f64,
    wisd_per10: f64,
    wisd_cap: f64,
    ult_cd_ms: u64,
    ult_pulses: [f64; 3],
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Akekuri;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let per10 = view.talent_val(0, "sub_ratio", 0.0);
        let cap = view.talent_val(0, "max_ratio", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 3.2),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.8),
            combo_base_atb: bb_val(&cbb, "atb", 7.5),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            wisd_per10: per10,
            wisd_cap: cap,
            ult_cd_ms: view.ult_cd_ms(),
            ult_pulses: [
                bb_val(&ubb, "atb_1", 26.0),
                bb_val(&ubb, "atb_2", 27.0),
                bb_val(&ubb, "atb_3", 27.0),
            ],
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Wisd],
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetStaggered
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
            260,
            740,
            Cue::BattleFire,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = "inflict_fire";
        battle.visual_tag = "inflict";
        battle.elem_hint = Some(Elem::Fire);
        out.push(battle);

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !view.target_staggered {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::Staggered,
                min_stacks: None,
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            240,
            640,
            Cue::ComboCheer,
            combo_block,
        );
        combo.consumes_combo_prompt = false;
        combo.cue_hint_key = "combo_sp_gain";
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1150,
            900,
            [
                (160, Cue::UltPulse(0)),
                (480, Cue::UltPulse(1)),
                (800, Cue::UltPulse(2)),
            ],
            view.ult_block(),
        );
        ult.cue_hint_key = "ult_sp_gain";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleFire => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Fire,
                    from_battle: true,
                    scope: TargetScope::Aoe,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboCheer => {
                let ratio = if self.wisd_per10 > 0.0 {
                    (((view.runtime_wisd / 10) as f64) * self.wisd_per10).min(self.wisd_cap)
                } else {
                    0.0
                };
                let sp_gain = (self.combo_base_atb * (1.0 + ratio) * 10.0).round() / 10.0;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (sp_gain * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltPulse(idx) => {
                if idx == 0 && self.potential >= 3 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_atk("akekuri_ult_team_atk",
                        0.10,
                        8_000,
                    )));
                }
                let pulse = self.ult_pulses[idx as usize];
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (pulse * 1000.0).round() as i64,
                });
            }
        }
    }
}
