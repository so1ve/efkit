use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub slash_stacks: u8,
    pub slash_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleUppercut,
    ComboRiver,
    UltFlurry,
    UltFinisher,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    ult_flurry_label: &'static str,
    ult_final_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    slash_atk_per_stack: f64,
    p1_bonus: f64,
    ult_cd_ms: u64,
    ult_flurry_mult: f64,
    ult_final_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ChenQianyu;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let slash_atk = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            ult_flurry_label: view.ult_sub("剑舞"),
            ult_final_label: view.ult_sub("终斩"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 3.8),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.7),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            slash_atk_per_stack: slash_atk,
            p1_bonus: if view.potential >= 1 { 0.10 } else { 0.0 },
            ult_cd_ms: view.ult_cd_ms(),
            ult_flurry_mult: bb_val(&ubb, "atk_scale1", 0.81) * 6.0,
            ult_final_mult: bb_val(&ubb, "atk_scale2", 10.23),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            260,
            760,
            Cue::BattleUppercut,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "挑飞叠破防";
        out.push(battle);

        let can_combo = view.active_combo_prompt.is_some() || view.target_break_stacks >= 1;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("见天河尚在冷却中")
        } else if !can_combo {
            Some("需目标处于破防状态触发见天河")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            view.active_combo_prompt.is_some(),
            240,
            660,
            Cue::ComboRiver,
            combo_block,
        );
        combo.cue_hint = "破防后追击";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            960,
            [(240, Cue::UltFlurry), (700, Cue::UltFinisher)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "七连斩爆发";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleUppercut => {
                self.stack_slash(state, view.combat_ms, false, fx);
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                );
                hit.extra_dmg_bonus = self.p1_bonus;
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboRiver => {
                self.stack_slash(state, view.combat_ms, false, fx);
                fx.emit(WorldEffect::TriggerComboLaunchWeaponProc);
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    8.0,
                );
                hit.extra_dmg_bonus = self.p1_bonus;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltFlurry => {
                self.stack_slash(state, view.combat_ms, true, fx);
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_flurry_mult,
                    HitSkillKind::Ultimate,
                    self.ult_flurry_label,
                    15.0,
                );
                hit.hit_segments = 6;
                hit.extra_dmg_bonus = self.p1_bonus;
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::UltFinisher => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_final_mult,
                    HitSkillKind::Ultimate,
                    self.ult_final_label,
                    20.0,
                );
                hit.is_anchor_payoff = true;
                hit.extra_dmg_bonus = self.p1_bonus;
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
        if let CombatFact::PhysAnomalyApplied {
            kind: PhysAnomalyKind::Break,
            new_break_stacks,
            ..
        } = *fact
            && new_break_stacks > 0
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "破防触发见天河",
                dur_combat_ms: 4000,
                consumed_stacks: new_break_stacks,
                elem: None,
            });
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.slash_stacks > 0 && state.slash_expires_ms > view.combat_ms {
            let rem = (state.slash_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: "斩锋".to_string(),
                value_text: format!("{}/5", state.slash_stacks),
                icon_slot: "battle".to_string(),
                stacks: Some(state.slash_stacks),
                max_stacks: Some(5),
                remain_sec: Some(rem),
                total_sec: Some(10.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnPhysBreakApplied { min_stacks: 1 },
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Combo,
            stacks_added: 1,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Physical,
                first_hit_combat_ms: 240,
                last_hit_combat_ms: 700,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: if role == ResolvedRole::PrimaryCore {
                    880
                } else {
                    740
                },
            });
        }
    }
}

impl Kit {
    fn stack_slash(
        &self,
        state: &mut State,
        now_ms: u64,
        force_max: bool,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if self.slash_atk_per_stack <= 0.0 {
            return;
        }
        state.slash_stacks = if force_max {
            5
        } else if state.slash_expires_ms > now_ms {
            (state.slash_stacks + 1).min(5)
        } else {
            1
        };
        state.slash_expires_ms = now_ms + 10_000;
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "chen_zhanfeng_atk",
            label: "斩锋攻刃",
            kind: BuffKind::SelfAtk,
            elem_filter: ElemFilter::All,
            value: self.slash_atk_per_stack * (state.slash_stacks as f64),
            dur_combat_ms: 10_000,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
    }
}
