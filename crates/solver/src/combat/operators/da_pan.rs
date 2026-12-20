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
    pub prep_charges: u8,
    pub prep_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleWokToss,
    ComboHeavySlam,
    UltStirFry,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_crush_multi: f64,
    combo_usp: f64,
    crush_dmg_per_stack: f64,
    prep_max_charges: u8,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::DaPan;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let crush_step = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("dmg_up"))
            .copied()
            .unwrap_or(0.0);
        let prep_stacks = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("talent_1_stack"))
            .copied()
            .unwrap_or(0.0)
            .round() as u8;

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
            battle_mult: bb_val(&bbb, "display_atk_scale", 3.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 6.5),
            combo_crush_multi: bb_val(&cbb, "crush_multi", 1.2),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            crush_dmg_per_stack: crush_step,
            prep_max_charges: prep_stacks,
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale_loop", 0.5) * 6.0 + bb_val(&ubb, "atk_scale_end", 4.0),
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
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            860,
            Cue::BattleWokToss,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "挑飞叠破防";
        out.push(battle);

        let eff_cd = if state.prep_charges > 0 && state.prep_expires_ms > view.combat_ms {
            ((self.combo_cd_ms as f64) * 0.6).round() as u64
        } else {
            self.combo_cd_ms
        };
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("加料！尚在冷却中")
        } else if view.target_break_stacks < 4 {
            Some("目标破防未满4层，加料！未解锁")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            eff_cd,
            false,
            300,
            820,
            Cue::ComboHeavySlam,
            combo_block,
        );
        combo.consumes_team_reaction_for_self = true;
        combo.cue_hint = "满4破猛击";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            1020,
            [(380, Cue::UltStirFry)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "叠2层破防";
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
            Cue::BattleWokToss => {
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboHeavySlam => {
                if state.prep_charges > 0 && state.prep_expires_ms > view.combat_ms {
                    state.prep_charges -= 1;
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: false,
                    crush_mult_scale: self.combo_crush_multi,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    15.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltStirFry => {
                if self.prep_max_charges > 0 {
                    state.prep_charges = self.prep_max_charges;
                    state.prep_expires_ms = view.combat_ms + 20_000;
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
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
                hit.hit_segments = 7;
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
        if let CombatFact::PhysAnomalyApplied {
            source_slot,
            consumed_break_stacks,
            ..
        } = *fact
            && source_slot == view.my_slot
            && consumed_break_stacks > 0
            && self.crush_dmg_per_stack > 0.0
        {
            fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                key: "dapan_crush_phys",
                label: "勾芡物理增伤",
                kind: BuffKind::SelfDmg,
                elem_filter: ElemFilter::Exact(Elem::Physical),
                value: self.crush_dmg_per_stack * (consumed_break_stacks.min(4) as f64),
                dur_combat_ms: 10_000,
                triggers_changxi: false,
                triggers_spell_vuln_wpn: false,
                triggers_phys_vuln_wpn_from_battle: None,
            }));
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.prep_charges > 0 && state.prep_expires_ms > view.combat_ms {
            let rem = (state.prep_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: "备菜".to_string(),
                value_text: format!("{}次", state.prep_charges),
                icon_slot: "ult".to_string(),
                stacks: Some(state.prep_charges),
                max_stacks: Some(self.prep_max_charges.max(1)),
                remain_sec: Some(rem),
                total_sec: Some(20.0),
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
            rule: ComboTriggerRule::OnPhysBreakApplied { min_stacks: 4 },
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Ultimate,
            stacks_added: 2,
        });
        if role == ResolvedRole::PrimaryCore {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Combo,
                form_id: "combo",
                elem: Elem::Physical,
                first_hit_combat_ms: 300,
                last_hit_combat_ms: 300,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 4,
                prefers_damage_pool: false,
                priority: 920,
            });
        }
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Physical,
                first_hit_combat_ms: 380,
                last_hit_combat_ms: 380,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: if role == ResolvedRole::PrimaryCore {
                    910
                } else {
                    850
                },
            });
        }
    }
}
