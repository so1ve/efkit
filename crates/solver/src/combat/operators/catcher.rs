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
    BattleShieldBash,
    ComboFortify,
    UltSuppress,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_sp_return: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Catcher;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let shockwave_bonus = view
            .op
            .talent_bb(1, view.elite)
            .map(|t| {
                let extra_waves = t.get("talent_1").copied().unwrap_or(0.0);
                let wave_scale = t.get("atk_scale_shockwave").copied().unwrap_or(0.0);
                if wave_scale > 0.0 {
                    (extra_waves + 1.0) * wave_scale
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);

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
            battle_mult: bb_val(&bbb, "atk_scale", 4.0),
            battle_sp_return: bb_val(&bbb, "atb_return_base", 30.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 0.55) + bb_val(&cbb, "atk_scale_1", 2.25),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 2.0)
                + bb_val(&ubb, "atk_scale_1", 2.7)
                + bb_val(&ubb, "atk_scale_2", 4.0)
                + shockwave_bonus,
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
            Cue::BattleShieldBash,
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
            700,
            Cue::ComboFortify,
            Some("静止靶无敌方蓄力触发，即时压制未解锁"),
        );
        combo.cue_hint = "敌方蓄力拦截";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            860,
            [(300, Cue::UltSuppress)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "破防挂虚弱";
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
            Cue::BattleShieldBash => {
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.battle_sp_return * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "catcher_shelter",
                    label: "卡契尔庇护",
                    kind: BuffKind::SelfDmg,
                    elem_filter: ElemFilter::All,
                    value: 0.0,
                    dur_combat_ms: 5_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    20.0,
                )));
            }
            Cue::ComboFortify => {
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
            Cue::UltSuppress => {
                // Weak debuff triggers 长息!
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "catcher_weak",
                    label: "卡契尔虚弱",
                    kind: BuffKind::SelfDmg,
                    elem_filter: ElemFilter::All,
                    value: 0.0,
                    dur_combat_ms: 8_000,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                );
                hit.hit_segments = 3;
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
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
    }
}
