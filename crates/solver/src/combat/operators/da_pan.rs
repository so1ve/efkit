use crate::combat::api::{Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub prep_charges: u8,
    pub prep_expires_ms: u64,
    pub p5_single_break_cd_until_ms: u64,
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
    potential: u8,
    crush_dmg_per_stack: f64,
    prep_max_charges: u8,
    prep_dur_ms: u64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::DaPan;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let crush_step = view.talent_val(0, "dmg_up", 0.0);
        let base_prep_stacks = view.talent_val(1, "talent_1_stack", 0.0)
            .round() as u8;
        let prep_stacks = if base_prep_stacks > 0 && view.potential >= 2 {
            base_prep_stacks + 1
        } else {
            base_prep_stacks
        };
        let prep_dur_ms = if view.potential >= 2 { 30_000 } else { 20_000 };

        Self {
            skills: view.skill_labels(),
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "display_atk_scale", 3.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 6.5),
            combo_crush_multi: bb_val(&cbb, "crush_multi", 1.2),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            potential: view.potential,
            crush_dmg_per_stack: crush_step,
            prep_max_charges: prep_stacks,
            prep_dur_ms,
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

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        let live_prep = if state.prep_expires_ms > now_ms {
            state.prep_charges
        } else {
            0
        };
        live_prep.hash(hasher);
        hash_remain_bucket(state.prep_expires_ms, now_ms, hasher);
        hash_remain_bucket(state.p5_single_break_cd_until_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveDescriptor::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            860,
            Cue::BattleWokToss,
            view.sp_block(100_000),
        );
        battle.cue_hint = "挑飞叠破防";
        battle.visual_tag = "airborne";
        battle.elem_hint = Some(Elem::Physical);
        out.push(battle);

        let eff_cd = if state.prep_charges > 0 && state.prep_expires_ms > view.combat_ms {
            ((self.combo_cd_ms as f64) * 0.6).round() as u64
        } else {
            self.combo_cd_ms
        };
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "加料！尚在冷却中",
            })
        } else if view.target_break_stacks < 4 {
            Some(MoveBlock::NeedsTargetState {
                hint: "目标破防未满4层，加料！未解锁",
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            eff_cd,
            300,
            820,
            Cue::ComboHeavySlam,
            combo_block,
        );
        combo.consumes_combo_prompt = false;
        combo.consumes_team_reaction_for_self = true;
        combo.cue_hint = "猛击清破防";
        combo.visual_tag = "crush";
        combo.elem_hint = Some(Elem::Physical);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            1020,
            [(380, Cue::UltStirFry)],
            view.ult_block(),
        );
        ult.cue_hint = "叠2层破防";
        ult.visual_tag = "break";
        ult.elem_hint = Some(Elem::Physical);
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
                // Potential 5 (猛火收汁): hitting ONLY a single enemy grants +1 extra Break (45s CD).
                if self.potential >= 5
                    && view.target_count == 1
                    && view.combat_ms >= state.p5_single_break_cd_until_ms
                {
                    state.p5_single_break_cd_until_ms = view.combat_ms + 45_000;
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: true,
                        crush_mult_scale: 1.0,
                    });
                }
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
                    // Talent (尝尝咸淡): Ult final hit grants 1 stack of 备料 per enemy hit (capped at max).
                    let gained = view.target_count.max(1);
                    let cur = if state.prep_expires_ms > view.combat_ms {
                        state.prep_charges
                    } else {
                        0
                    };
                    state.prep_charges = cur.saturating_add(gained).min(self.prep_max_charges);
                    state.prep_expires_ms = view.combat_ms + self.prep_dur_ms;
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
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_dmg("da_pan_crush_phys", "勾芡物理增伤",
                ElemFilter::Exact(Elem::Physical),
                self.crush_dmg_per_stack * (consumed_break_stacks.min(4) as f64),
                10_000,
            )));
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
                icon_slot: "ultimate".to_string(),
                stacks: Some(state.prep_charges),
                max_stacks: Some(self.prep_max_charges.max(1)),
                remain_sec: Some(rem),
                total_sec: Some(self.prep_dur_ms as f64 / 1000.0),
            });
        }
    }
}
