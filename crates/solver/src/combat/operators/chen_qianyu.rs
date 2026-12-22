use crate::combat::api::{Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillLabel, SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, CompiledSkillLabels, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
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
    ult_flurry_label: SkillLabel,
    ult_final_label: SkillLabel,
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

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let slash_atk = view.talent_val(0, "atk", 0.0);

        Self {
            skills: view.skill_labels(),
            ult_flurry_label: view.ult_sub("剑舞"),
            ult_final_label: view.ult_sub("终斩"),
            attack_chain: view.standard_attack_chain(Elem::Physical),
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

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        let live_stacks = if state.slash_expires_ms > now_ms {
            state.slash_stacks
        } else {
            0
        };
        live_stacks.hash(hasher);
        hash_remain_bucket(state.slash_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveDescriptor::battle(
            "battle",
            self.skills.battle,
            100_000,
            260,
            760,
            Cue::BattleUppercut,
            view.sp_block(100_000),
        );
        battle.cue_hint = "挑飞叠破防";
        battle.visual_tag = "airborne";
        battle.elem_hint = Some(Elem::Physical);
        out.push(battle);

        let can_combo = view.active_combo_prompt.is_some() || view.target_break_stacks >= 1;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "见天河尚在冷却中",
            })
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                hint: "需目标处于破防状态触发见天河",
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboRiver,
            combo_block,
        );
        combo.consumes_combo_prompt = view.active_combo_prompt.is_some();
        combo.cue_hint = "追击叠破防";
        combo.visual_tag = "break";
        combo.elem_hint = Some(Elem::Physical);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            960,
            [(240, Cue::UltFlurry), (700, Cue::UltFinisher)],
            view.ult_block(),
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
                self.stack_slash(state, view.combat_ms, view.target_count, false, fx);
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
                self.stack_slash(state, view.combat_ms, view.target_count, false, fx);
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
                self.stack_slash(state, view.combat_ms, view.target_count, true, fx);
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
                reason: "敌人进入破防",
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
}

impl Kit {
    fn stack_slash(
        &self,
        state: &mut State,
        now_ms: u64,
        hit_targets: u8,
        force_max: bool,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if self.slash_atk_per_stack <= 0.0 {
            return;
        }
        let add = hit_targets.max(1);
        state.slash_stacks = if force_max {
            5
        } else if state.slash_expires_ms > now_ms {
            state.slash_stacks.saturating_add(add).min(5)
        } else {
            add.min(5)
        };
        state.slash_expires_ms = now_ms + 10_000;
        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk("chen_qianyu_slashing_edge_atk", "斩锋攻刃",
            self.slash_atk_per_stack * (state.slash_stacks as f64),
            10_000,
        )));
    }
}
