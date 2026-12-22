use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, AttackStageSpec, CombatFact, CompileView, DefaultRoleClass, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub instant_heavy_armed: bool,
    pub shooter_expires_ms: u64,
    pub shooter_volleys_done: u8,
    pub shooter_stacks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleBomb,
    ComboDeviceTick(u8),
    ComboDeviceBoom,
    UltEnterShooter,
    ShooterFinisher,
}

#[derive(Clone)]
pub struct Kit {
    base_chain: AttackChainSpec,
    instant_heavy_chain: AttackChainSpec,
    shooter_volley_chain: AttackChainSpec,
    battle_no_consume_mult: f64,
    battle_consume_base_mult: f64,
    battle_per_layer_mult: f64,
    usp_base: f64,
    usp_per_layer: f64,
    sp_return: f64,
    combo_cd_ms: u64,
    combo_tick_mult: f64,
    combo_boom_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_dur_ms: u64,
    ult_shot_mult: f64,
    ult_finisher_mult: f64,
    ult_frozen_bonus_mult: f64,
    cryst_crit_dmg: f64,
    ult_p5_crit_dmg: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Yvonne;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let (atk_m, atk_p, atk_atb, _, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let instant_dmg_up = view.talent_val(0, "dmg_up", 0.0);
        let cryst_crit_dmg = view.talent_val(1, "inflict_up", 0.0)
            + if view.potential >= 3 { 0.1 } else { 0.0 };

        let dummy_stage = AttackStageSpec {
            duration_combat_ms: 950,
            hit_offset_combat_ms: 560,
            elem: Elem::Cryst,
            mult: (atk_m * 0.75).max(2.2),
            poise: atk_p,
            sp_gain_milli: (atk_atb * 1000.0).round() as i64,
            is_final_strike: true,
            extra_dmg_bonus: instant_dmg_up,
            hit_segments: 1,
        };
        let instant_stages = [dummy_stage; 6];

        let shot_m = bb_val(&ubb, "atk_scale1", 0.2);
        let volley_stage = AttackStageSpec {
            duration_combat_ms: 1550,
            hit_offset_combat_ms: 920,
            elem: Elem::Cryst,
            mult: shot_m * 8.0,
            poise: 8.0,
            sp_gain_milli: 12_000,
            is_final_strike: false,
            extra_dmg_bonus: 0.0,
            hit_segments: 8,
        };
        let shooter_stages = [volley_stage; 6];

        Self {
            base_chain: view.standard_attack_chain(Elem::Cryst),
            instant_heavy_chain: AttackChainSpec {
                stages: instant_stages,
                stage_count: 1,
                is_enhanced_form: true,
            },
            shooter_volley_chain: AttackChainSpec {
                stages: shooter_stages,
                stage_count: 1,
                is_enhanced_form: true,
            },
            battle_no_consume_mult: bb_val(&bbb, "atk_scale", 2.5),
            battle_consume_base_mult: bb_val(&bbb, "atk_scale", 2.5)
                + bb_val(&bbb, "atk_scale2", 1.5),
            battle_per_layer_mult: bb_val(&bbb, "atk_scale_layer", 2.0),
            usp_base: bb_val(&bbb, "usp_base", 10.0),
            usp_per_layer: bb_val(&bbb, "usp_layer", 30.0),
            sp_return: bb_val(&bbb, "atb_return", if view.potential >= 4 { 10.0 } else { 0.0 }),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_tick_mult: bb_val(&cbb, "atk_scale_tick", 1.0),
            combo_boom_mult: bb_val(&cbb, "atk_scale_boom", 2.0),
            combo_usp: bb_val(&cbb, "usp", 10.0) + bb_val(&cbb, "usp_extra", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dur_ms: (bb_val(&ubb, "duration", 7.0) * 1000.0).round() as u64,
            ult_shot_mult: shot_m,
            ult_finisher_mult: bb_val(&ubb, "atk_scale2", 3.0),
            ult_frozen_bonus_mult: bb_val(&ubb, "atk_scale_extra", 6.0),
            cryst_crit_dmg,
            ult_p5_crit_dmg: bb_val(&ubb, "crit_dmg_up", if view.potential >= 5 { 0.3 } else { 0.0 }),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikeFrozenTarget
    }

    fn attack_chain_spec(&self, state: &Self::State, view: WorldView<'_>) -> AttackChainSpec {
        if state.shooter_expires_ms > view.combat_ms {
            let mut spec = self.shooter_volley_chain;
            let st = state.shooter_stacks as f64;
            spec.stages[0].extra_dmg_bonus = 0.03 * st;
            spec
        } else if state.instant_heavy_armed {
            self.instant_heavy_chain
        } else {
            self.base_chain
        }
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
        state.instant_heavy_armed.hash(hasher);
        hash_remain_bucket(state.shooter_expires_ms, now_ms, hasher);
        state.shooter_volleys_done.hash(hasher);
        state.shooter_stacks.hash(hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let can_freeze = matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
            && view.target_inflict_stacks > 0;
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            320,
            880,
            Cue::BattleBomb,
            view.sp_block(100_000),
        );
        if can_freeze {
            battle.cue_hint_key = "consume_cryst_freeze_energy";
            battle.visual_tag = "frozen";
            battle.elem_hint = Some(Elem::Cryst);
        } else {
            battle.cue_hint_key = "inflict_cryst";
            battle.visual_tag = "inflict";
            battle.elem_hint = Some(Elem::Cryst);
        }
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrikeFrozenTarget, 1);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            260,
            740,
            Cue::ComboDeviceTick(1),
            combo_block,
        );
        combo.cue_hint_key = "gather_freeze_energy";
        combo.visual_tag = "frozen";
        combo.elem_hint = Some(Elem::Cryst);
        out.push(combo);

        let in_ult = state.shooter_expires_ms > view.combat_ms;
        let ult_block = if in_ult {
            Some(MoveBlock::AlreadyInStance {
                key: "yvonne_ult",
            })
        } else {
            view.ult_block()
        };
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1400,
            500,
            [(160, Cue::UltEnterShooter)],
            ult_block,
        );
        ult.can_off_field = false;
        ult.cue_hint_key = "enhanced_normal_burst";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        let cold_crit = self.extra_cryst_crit_dmg(view);
        match cue {
            Cue::BattleBomb => {
                if self.sp_return > 0.0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.sp_return * 1000.0).round() as i64,
                    });
                }
                let can_consume =
                    matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
                        && view.target_inflict_stacks > 0;
                if can_consume {
                    let layers = view.target_inflict_stacks;
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: None,
                        emit_consume_fact: true,
                        scope: TargetScope::Single,
                    });
                    if state.shooter_expires_ms <= view.combat_ms {
                        state.instant_heavy_armed = true;
                    }
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        dur_ms: 6_000,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: true,
                        scope: TargetScope::Single,
                    });
                    let mult =
                        self.battle_consume_base_mult + (layers as f64) * self.battle_per_layer_mult;
                    let mut hit = HitOrder::new(
                        Elem::Cryst,
                        mult,
                        HitSkillKind::Battle,
                        "yvonne_battle_freeze",
                        10.0,
                    );
                    hit.extra_crit_dmg = cold_crit.max(self.cryst_crit_dmg * 2.0);
                    fx.emit(WorldEffect::DealHit(hit));
                    let usp = self.usp_base + (layers as f64) * self.usp_per_layer;
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Battle,
                    });
                } else {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Cryst,
                        from_battle: true,
                        scope: TargetScope::Single,
                    });
                    let mut hit = HitOrder::new(
                        Elem::Cryst,
                        self.battle_no_consume_mult,
                        HitSkillKind::Battle,
                        "battle",
                        10.0,
                    );
                    hit.extra_crit_dmg = cold_crit;
                    fx.emit(WorldEffect::DealHit(hit));
                }
            }
            Cue::ComboDeviceTick(idx) => {
                if idx == 1 {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        dur_ms: 6_000,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: false,
                        scope: TargetScope::Aoe,
                    });
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.combo_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Combo,
                    });
                }
                let mut tick_hit = HitOrder::new(
                    Elem::Cryst,
                    self.combo_tick_mult,
                    HitSkillKind::Combo,
                    "yvonne_combo_tick",
                    2.0,
                );
                tick_hit.extra_crit_dmg = self.cryst_crit_dmg * 2.0;
                fx.emit(WorldEffect::DealHit(tick_hit));
                if idx < 4 {
                    fx.schedule_cue(750, Cue::ComboDeviceTick(idx + 1));
                } else {
                    fx.schedule_cue(650, Cue::ComboDeviceBoom);
                }
            }
            Cue::ComboDeviceBoom => {
                let mut boom = HitOrder::new(
                    Elem::Cryst,
                    self.combo_boom_mult,
                    HitSkillKind::Combo,
                    "yvonne_combo_boom",
                    10.0,
                );
                boom.extra_crit_dmg = cold_crit;
                fx.emit(WorldEffect::DealHit(boom));
            }
            Cue::UltEnterShooter => {
                let until = view.combat_ms + self.ult_dur_ms;
                state.shooter_expires_ms = until;
                state.shooter_volleys_done = 0;
                state.shooter_stacks = 5;
                state.instant_heavy_armed = false;
                fx.emit(WorldEffect::SetForcedController {
                    until_combat_ms: until,
                });
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
                // Schedule automatic finisher near end of 7s shooter window
                fx.schedule_cue(self.ult_dur_ms.saturating_sub(650), Cue::ShooterFinisher);
            }
            Cue::ShooterFinisher => {
                if state.shooter_expires_ms > 0 {
                    state.shooter_expires_ms = 0;
                    state.shooter_stacks = 10;
                    let has_frozen = view.target_frozen;
                    if has_frozen {
                        fx.emit(WorldEffect::ConsumeArtsAnomalies {
                            burning: false,
                            conduct: false,
                            frozen: true,
                            corrupt: false,
                        });
                    }
                    let mut pre_volley = HitOrder::new(
                        Elem::Cryst,
                        self.ult_shot_mult * 4.0,
                        HitSkillKind::Attack,
                        "yvonne_ult_volley",
                        0.0,
                    );
                    pre_volley.hit_segments = 4;
                    pre_volley.extra_crit_rate = 0.60;
                    pre_volley.extra_crit_dmg = 0.30 + self.ult_p5_crit_dmg + cold_crit;
                    pre_volley.extra_dmg_bonus = 0.30;
                    fx.emit(WorldEffect::DealHit(pre_volley));

                    let fin_mult = self.ult_finisher_mult
                        + if has_frozen {
                            self.ult_frozen_bonus_mult
                        } else {
                            0.0
                        };
                    let mut fin = HitOrder::new(
                        Elem::Cryst,
                        fin_mult,
                        HitSkillKind::Ultimate,
                        "yvonne_ult_finisher",
                        20.0,
                    );
                    fin.is_anchor_payoff = true;
                    fin.extra_crit_rate = 0.60;
                    fin.extra_crit_dmg = 0.30 + self.ult_p5_crit_dmg + cold_crit;
                    fx.emit(WorldEffect::DealHit(fin));
                }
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
        if let CombatFact::FinalStrikeImpact { controller_slot, .. } = *fact {
            if controller_slot == view.my_slot && state.instant_heavy_armed {
                state.instant_heavy_armed = false;
            }
            if view.target_frozen {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::FinalStrikeFrozenTarget,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Cryst),
                });
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.shooter_expires_ms > view.combat_ms {
            let rem = (state.shooter_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "yvonne_rapid".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: Some(state.shooter_stacks),
                max_stacks: Some(10),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
                value: None,
            });
        } else if state.instant_heavy_armed {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "yvonne_instant_heavy".to_string(),
                icon_slot: "attack".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}

impl Kit {
    fn extra_cryst_crit_dmg(&self, view: WorldView<'_>) -> f64 {
        if self.cryst_crit_dmg <= 0.0 {
            0.0
        } else if view.target_frozen {
            self.cryst_crit_dmg * 2.0
        } else if view.target_inflict_elem == Some(Elem::Cryst) && view.target_inflict_stacks > 0 {
            self.cryst_crit_dmg
        } else {
            0.0
        }
    }
}
