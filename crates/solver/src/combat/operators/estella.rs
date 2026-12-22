use crate::combat::api::Elem;
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, CompileView,
    CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, MoveBlock, OperatorId, OperatorKit, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TeamStaticView, TargetScope, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleIceLance,
    ComboShatterThrust,
    UltPierce,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_base_mult: f64,
    combo_frozen_bonus_mult: f64,
    combo_vuln: f64,
    combo_vuln_dur_ms: u64,
    combo_usp: f64,
    shatter_sp_gain: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Estella;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let sp_on_shatter = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atb"))
            .copied()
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
            battle_mult: bb_val(&bbb, "atk_scale", 3.5),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_base_mult: bb_val(&cbb, "atk_scale", 3.6),
            combo_frozen_bonus_mult: bb_val(&cbb, "atk_scale2", 6.3),
            combo_vuln: bb_val(&cbb, "rate", 0.15),
            combo_vuln_dur_ms: (bb_val(&cbb, "duration", 6.0) * 1000.0).round() as u64,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            shatter_sp_gain: sp_on_shatter,
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 11.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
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
            280,
            800,
            Cue::BattleIceLance,
            view.sp_block(100_000),
        );
        battle.cue_hint = "挂寒冷附着";
        out.push(battle);

        let can_combo = view.active_combo_prompt.is_some() || view.target_frozen;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "失真尚在冷却中",
            })
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                hint: "需目标处于冻结状态触发失真",
            })
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            view.active_combo_prompt.is_some(),
            260,
            720,
            Cue::ComboShatterThrust,
            combo_block,
        );
        combo.consumes_team_reaction_for_self = true;
        combo.cue_hint = "碎冰挂物脆";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            840,
            [(300, Cue::UltPierce)],
            view.ult_block(),
        );
        ult.cue_hint = "物理挑飞强刺";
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
            Cue::BattleIceLance => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::Aoe,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboShatterThrust => {
                // Official rule: applies Physical Vulnerability & bonus SP only when hitting a Frozen target!
                let frozen_at_impact = view.target_frozen;
                if frozen_at_impact {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "estella_phys_vuln",
                        "埃特拉物理脆弱",
                        BuffKind::EnemyVuln,
                        ElemFilter::Exact(Elem::Physical),
                        self.combo_vuln,
                        self.combo_vuln_dur_ms,
                    )));
                    if self.shatter_sp_gain > 0.0 {
                        fx.emit(WorldEffect::RecoverSkillSp {
                            sp_milli: (self.shatter_sp_gain * 1000.0).round() as i64,
                        });
                    }
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mult = self.combo_base_mult
                    + if frozen_at_impact {
                        self.combo_frozen_bonus_mult
                    } else {
                        0.0
                    };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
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
            Cue::UltPierce => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                );
                hit.is_anchor_payoff = true;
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
                kind: ArtsAnomalyKind::Frozen,
                ..
            }
        ) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "敌人进入冻结",
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Cryst),
            });
        }
    }
}
