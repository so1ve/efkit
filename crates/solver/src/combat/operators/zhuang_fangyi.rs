use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, BuffRequest, BuffStat, BuffTarget,
    CombatFact, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter,
    StanceMetadata, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
    hash_remain_bucket,
};

#[derive(Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    sword_expiries: Box<[u64; 9]>,
    first_battle_done: bool,
    heal_ready_ms: u64,
    pub ult_expires_ms: u64,
    pub free_battle_ready: bool,
}

impl Clone for State {
    fn clone(&self) -> Self {
        Self {
            sword_expiries: self.sword_expiries.clone(),
            first_battle_done: self.first_battle_done,
            heal_ready_ms: self.heal_ready_ms,
            ult_expires_ms: self.ult_expires_ms,
            free_battle_ready: self.free_battle_ready,
        }
    }

    fn clone_from(&mut self, source: &Self) {
        *self.sword_expiries = *source.sword_expiries;
        self.first_battle_done = source.first_battle_done;
        self.heal_ready_ms = source.heal_ready_ms;
        self.ult_expires_ms = source.ult_expires_ms;
        self.free_battle_ready = source.free_battle_ready;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSwords(bool),
    BattleWindup(bool),
    Lightning {
        enhanced: bool,
        level: u8,
        index: u8,
        count: u8,
    },
    ComboConvert,
    UltEnterForm,
}

#[derive(Clone)]
pub struct Kit {
    base_chain: AttackChainSpec,
    ult_chain: AttackChainSpec,
    per_hit_mult: f64,
    ult_per_hit_mult: f64,
    conduct_bonus: f64,
    ult_conduct_bonus: f64,
    final_rate: f64,
    usp_per_sword: f64,
    amp_base: f64,
    amp_per_sword: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    ult_combo_mult: f64,
    combo_base_usp: f64,
    usp_per_pulse: f64,
    ult_cd_ms: u64,
    ult_dur_ms: u64,
    potential: u8,
    sword_ms: u64,
    refund: i64,
    dodge: f64,
    dodge_per_sword: f64,
    heal: f64,
    heal_cd: u64,
    amp_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ZhuangFangyi;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let b_ult = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let c_ult = view.bb(SkillSlotKey::Combo, 1);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let mut u_stages = [AttackStageSpec {
            duration_combat_ms: 700,
            hit_offset_combat_ms: 420,
            elem: Elem::Pulse,
            mult: 2.0,
            poise: 0.0,
            sp_gain_milli: 0,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
        }; 6];
        let durs = [680u32, 740, 830];
        for i in 1..=3 {
            let sub = view.bb(SkillSlotKey::Ultimate, i);
            let is_last = i == 3;
            u_stages[i - 1] = AttackStageSpec {
                duration_combat_ms: durs[i - 1],
                hit_offset_combat_ms: (durs[i - 1] * 60) / 100,
                elem: Elem::Pulse,
                mult: bb_val(&sub, "display_atk_scale", bb_val(&sub, "atk_scale", 2.0)),
                poise: if is_last {
                    bb_val(&sub, "poise", 18.0)
                } else {
                    0.0
                },
                sp_gain_milli: if is_last {
                    (bb_val(&sub, "atb", 20.0) * 1000.0).round() as i64
                } else {
                    0
                },
                is_final_strike: is_last,
                extra_dmg_bonus: 0.0,
                hit_segments: 1,
            };
        }

        let amp_base = view.talent_val(0, "base_rate", 0.0);
        let amp_per_sword = view.talent_val(0, "enhance_rate", 0.0);

        Self {
            base_chain: view.standard_attack_chain(Elem::Pulse),
            ult_chain: AttackChainSpec {
                stages: u_stages,
                stage_count: 3,
                is_enhanced_form: true,
            },
            per_hit_mult: bb_val(&bbb, "atk_scale", 0.45),
            ult_per_hit_mult: bb_val(&b_ult, "atk_scale", 0.81),
            conduct_bonus: bb_val(&bbb, "atk_up_per_conduct", 0.09),
            ult_conduct_bonus: bb_val(&b_ult, "atk_up_per_conduct", 0.18),
            final_rate: bb_val(&bbb, "final_rate", 6.0),
            usp_per_sword: bb_val(&bbb, "usp_extra", 6.0),
            amp_base,
            amp_per_sword,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.6),
            ult_combo_mult: bb_val(&c_ult, "atk_scale", 5.4),
            combo_base_usp: bb_val(&cbb, "usp", 10.0),
            usp_per_pulse: bb_val(&cbb, "usp_extra", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dur_ms: (bb_val(&ubb, "duration", 25.0) * 1000.0).round() as u64,
            potential: view.potential,
            sword_ms: (bbb["sword_duration"] * 1000.0) as u64,
            refund: (bb_val(&bbb, "atb_return", 0.0) * 1000.0) as i64,
            dodge: view.talent_val(1, "base_rate", 0.0),
            dodge_per_sword: view.talent_val(1, "sword_rate", 0.0),
            heal: view.talent_val(1, "heal", 0.0),
            heal_cd: (view.talent_val(1, "duration", 0.0) * 1000.0) as u64,
            amp_ms: (view.talent_val(0, "duration", 0.0) * 1000.0) as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikePulseInflict
    }

    fn attack_chain_spec(&self, state: &Self::State, now_ms: u64) -> AttackChainSpec {
        if state.ult_expires_ms > now_ms {
            self.ult_chain
        } else {
            self.base_chain
        }
    }

    fn active_enhanced_stance(
        &self,
        state: &Self::State,
        now_ms: u64,
    ) -> Option<(&'static str, u64, bool)> {
        (state.ult_expires_ms > now_ms).then_some((
            "zhuang_fangyi_ult",
            state.ult_expires_ms,
            false,
        ))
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
        for &end in state.sword_expiries.iter() {
            if end > now_ms {
                hash_remain_bucket(end, now_ms, hasher);
            }
        }
        hash_remain_bucket(state.heal_ready_ms, now_ms, hasher);
        state.first_battle_done.hash(hasher);
        hash_remain_bucket(state.ult_expires_ms, now_ms, hasher);
        state.free_battle_ready.hash(hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let in_ult = state.ult_expires_ms > view.combat_ms;
        let is_free = in_ult && state.free_battle_ready;
        let cost = if is_free { 0 } else { 100_000 };
        let mut battle = MoveDescriptor::battle(
            if is_free { "battle_free" } else { "battle" },
            if is_free {
                "zhuang_fangyi_battle_free"
            } else if in_ult {
                "zhuang_fangyi_battle_ult"
            } else {
                "battle"
            },
            cost,
            0,
            920,
            Cue::BattleSwords(is_free),
            view.sp_block(cost),
        );
        if in_ult {
            battle.icon_kind = "battle_sub1";
        }
        if is_free {
            battle.cue_hint_key = "free_forge_3_swords";
            battle.followup_parent_action = Some(crate::combat::api::InstructionActionKind::Ultimate);
            battle.followup_window = Some((
                "zhuang_fangyi_ult",
                Some((state.ult_expires_ms - view.combat_ms).min(u32::MAX as u64) as u32),
            ));
        } else if view.target_conduct_level > 0 {
            battle.cue_hint_key = "consume_conduct_forge";
            battle.visual_tag = "conduct";
            battle.elem_hint = Some(Elem::Pulse);
        } else {
            battle.cue_hint_key = "summon_sword_lightning";
        }
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrikePulseInflict, 1);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboConvert,
            combo_block,
        );
        combo.cue_hint_key = "lightning_energy";
        out.push(combo);

        let ult_block = if in_ult {
            Some(MoveBlock::AlreadyInStance {
                key: "zhuang_fangyi_ult",
            })
        } else {
            view.ult_block()
        };
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1450,
            550,
            [(180, Cue::UltEnterForm)],
            ult_block,
        );
        ult.cue_hint_key = "zhuang_enhanced_stance";
        ult.opens_enhanced_stance = Some(StanceMetadata {
            stance_key: "zhuang_fangyi_ult",
            duration_combat_ms: self.ult_dur_ms as u32,
            takes_forced_control: false,
            has_auto_finisher: false,
        });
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
            Cue::BattleSwords(was_free) => {
                if was_free {
                    state.free_battle_ready = false;
                }
                self.amplify(0, 0, fx);
                fx.schedule_cue(240, Cue::BattleWindup(was_free));
            }
            Cue::BattleWindup(was_free) => {
                let in_ult = state.ult_expires_ms > view.combat_ms;
                let level = if was_free {
                    0
                } else {
                    view.target_conduct_level
                };
                let active = usize::from(state.count(view.combat_ms));
                let extra = usize::from(!state.first_battle_done && self.potential >= 1);
                state.first_battle_done = true;
                let generated = if was_free {
                    3
                } else if level > 0 {
                    usize::from((level + 1).min(3))
                } else {
                    usize::from(active < 3)
                };
                if level > 0 {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        scope: TargetScope::PrimaryOnly,
                        burning: false,
                        conduct: true,
                        frozen: false,
                        corrupt: false,
                    });
                    if self.refund > 0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: self.refund,
                        });
                    }
                }
                for end in state
                    .sword_expiries
                    .iter_mut()
                    .filter(|end| **end <= view.combat_ms)
                    .take(generated + extra)
                {
                    *end = view.combat_ms + self.sword_ms;
                }
                // Oldest swords strike first. A sword may expire during the windup.
                state.sword_expiries.sort_unstable();
                let count = state.sword_expiries.iter().fold(0u8, |index, &end| {
                    index + u8::from(end > view.combat_ms + lightning_windup_delay(index))
                });
                for index in 0..count {
                    fx.schedule_cue(
                        lightning_windup_delay(index),
                        Cue::Lightning {
                            enhanced: in_ult,
                            level,
                            index,
                            count,
                        },
                    );
                }
            }
            Cue::Lightning {
                enhanced,
                level,
                index,
                count,
            } => {
                let last = index + 1 == count;
                let (base, bonus) = if enhanced {
                    (self.ult_per_hit_mult, self.ult_conduct_bonus)
                } else {
                    (self.per_hit_mult, self.conduct_bonus)
                };
                let mult =
                    (base + bonus * f64::from(level)) * if last { self.final_rate } else { 1.0 };
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    mult,
                    HitSkillKind::Battle,
                    "zhuang_fangyi_battle_sword",
                    if last { 15.0 } else { 0.0 },
                );
                hit.is_anchor_payoff = enhanced && last;
                fx.emit(WorldEffect::DealHit(hit));
                self.amplify(index + 1, lightning_delay(index), fx);
                if !enhanced {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.usp_per_sword * 1000.0) as i64,
                        source: EnergySourceTag::Battle,
                    });
                } else if last {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        reaction_override: None,
                        elem: Elem::Pulse,
                        from_battle: true,
                        scope: TargetScope::AllTargets,
                    });
                }
            }
            Cue::ComboConvert => {
                let in_ult = state.ult_expires_ms > view.combat_ms;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    if in_ult {
                        self.ult_combo_mult
                    } else {
                        self.combo_mult
                    },
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                let mut usp = self.combo_base_usp;
                if view.target_inflict_elem == Some(Elem::Pulse) {
                    usp += f64::from(view.target_inflict_stacks) * self.usp_per_pulse;
                    let scope = if in_ult {
                        TargetScope::AllTargets
                    } else {
                        TargetScope::PrimaryOnly
                    };
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                        scope,
                    });
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Conduct,
                        duration: None,
                        enh_rate: 1.0,
                        level: 1 + u8::from(view.target_conduct_level > 0),
                        from_battle: false,
                        scope,
                    });
                }
                if !in_ult {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (usp * 1000.0) as i64,
                        source: EnergySourceTag::Combo,
                    });
                }
            }
            Cue::UltEnterForm => {
                let until = view.combat_ms + self.ult_dur_ms;
                state.ult_expires_ms = until;
                state.free_battle_ready = true;
                if self.potential >= 5 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "zhuang_fangyi_ignore",
                        BuffTarget::SelfOnly,
                        BuffStat::IgnoreRes,
                        ElemFilter::Exact(Elem::Pulse),
                        15.0,
                        self.ult_dur_ms,
                    )));
                }
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
                // Official 4x combo CD recovery rate integrated across the 25s form!
                fx.emit(WorldEffect::SetSelfComboCdRate {
                    rate_x100: 400,
                    until_combat_ms: until,
                });
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        let hit_pulse = match *fact {
            CombatFact::FinalStrikeImpact { infliction, .. } => infliction == Some(Elem::Pulse),
            CombatFact::FinisherImpact => view.target_inflict_elem == Some(Elem::Pulse),
            _ => false,
        };
        if hit_pulse {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FinalStrikePulseInflict,
                dur_combat_ms: 4000,
                consumed_stacks: view.target_inflict_stacks,
                elem: Some(Elem::Pulse),
            });
        }
        if let CombatFact::AttackEvaded { slot } = *fact
            && slot == view.my_slot
            && self.heal > 0.0
            && view.combat_ms >= state.heal_ready_ms
        {
            state.heal_ready_ms = view.combat_ms + self.heal_cd;
            fx.emit(WorldEffect::Heal {
                target: super::HealTarget::Slot(slot),
                amount: f64::from(view.max_hp) * self.heal,
                extra_ratio: 0.0,
                source: super::HitSkillKind::Other,
            });
        }
    }

    fn incoming_modifiers(
        &self,
        state: &State,
        now: u64,
        recipient: bool,
        m: &mut super::IncomingModifiers,
    ) {
        if recipient {
            m.immunity += self.dodge + self.dodge_per_sword * f64::from(state.count(now));
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        let swords = state.count(view.combat_ms);
        if swords > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Pulse,
                badge_key: "zhuang_fangyi_swords".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(swords),
                max_stacks: Some(9),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
        if state.ult_expires_ms > view.combat_ms {
            let rem = (state.ult_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Pulse,
                badge_key: "zhuang_fangyi_ult".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: None,
                max_stacks: None,
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }
}

impl State {
    fn count(&self, now: u64) -> u8 {
        self.sword_expiries.iter().filter(|&&end| end > now).count() as u8
    }
}

fn lightning_delay(index: u8) -> u64 {
    320 + 60 * u64::from(index)
}

fn lightning_windup_delay(index: u8) -> u64 {
    80 + 60 * u64::from(index)
}

impl Kit {
    fn amplify(&self, hits: u8, elapsed: u64, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        if self.amp_base > 0.0 {
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                "zhuang_fangyi_self_pulse_amp",
                BuffTarget::SelfOnly,
                BuffStat::Amp,
                ElemFilter::Exact(Elem::Pulse),
                self.amp_base + self.amp_per_sword * f64::from(hits),
                self.amp_ms - elapsed,
            )));
        }
    }
}
