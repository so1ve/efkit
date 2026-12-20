use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CompileView, CompiledSkillLabels,
    ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TacticalContract,
    TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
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
    skills: CompiledSkillLabels,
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

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let ticks = (bb_val(&ubb, "duration", 5.0) / bb_val(&ubb, "interval", 0.5).max(0.1)).round();

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 4.5),
            battle_sp_return: bb_val(&bbb, "atb_return_base", 30.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 4.5) + bb_val(&ubb, "atk_scale_loop", 0.65) * ticks,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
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
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            840,
            Cue::BattleFrostShield,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "挂冰开庇护";
        out.push(battle);

        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            240,
            680,
            Cue::ComboRescue,
            Some("静止靶无队友低血量触发，极地救援未解锁"),
        );
        combo.cue_hint = "低血量治疗";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            920,
            [(320, Cue::UltBlizzard)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "暴风雪冻结";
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
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "snowshine_shelter",
                    label: "昼雪庇护",
                    kind: BuffKind::SelfDmg,
                    elem_filter: ElemFilter::All,
                    value: 0.0,
                    dur_combat_ms: 5_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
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
                });
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                );
                hit.hit_segments = 5;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Cryst,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
    }
}
