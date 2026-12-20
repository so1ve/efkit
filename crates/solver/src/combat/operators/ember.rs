use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CompileView, CompiledSkillLabels, ContractList,
    DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder,
    LocalMoveSpec, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView, TacticalContract,
    TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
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
    skills: CompiledSkillLabels,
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

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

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
            320,
            880,
            Cue::BattleCharge,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "破防开庇护";
        out.push(battle);

        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            720,
            Cue::ComboAid,
            Some("静止靶无队友受击事件，前线援护未触发"),
        );
        combo.cue_hint = "队友受击援护";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            880,
            [(320, Cue::UltOathShield)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "灼热砸护盾";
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
                    // 陷阵之志 applies 庇护 (Shelter), which DOES trigger 长息!
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "ember_shelter",
                        label: "陷阵之志庇护",
                        kind: BuffKind::SelfDmg,
                        elem_filter: ElemFilter::All,
                        value: 0.0,
                        dur_combat_ms: 5_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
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
                    self.skills.battle,
                    20.0,
                )));
            }
            Cue::ComboAid => {
                if self.has_shelter_talent {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "ember_shelter",
                        label: "陷阵之志庇护",
                        kind: BuffKind::SelfDmg,
                        elem_filter: ElemFilter::All,
                        value: 0.0,
                        dur_combat_ms: 5_000,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: true,
                    target_controller_only: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltOathShield => {
                // Shield-only Ultimate does NOT trigger 长息!
                if self.p5_shield_atk > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "ember_p5_shield_atk",
                        label: "铁誓护盾攻刃",
                        kind: BuffKind::TeamAtk,
                        elem_filter: ElemFilter::All,
                        value: self.p5_shield_atk,
                        dur_combat_ms: 10_000,
                        triggers_changxi: false,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    25.0,
                )));
            }
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
    }
}
