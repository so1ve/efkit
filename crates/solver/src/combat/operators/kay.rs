use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub weapons_held: u8,
    pub weapons_on_field: u8,
    pub hot_nature: u8,
    pub food_on_field: u8,
    pub honey_cd_ready_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleRecallSmash,
    ComboThrow,
    UltHammer,
    PickupItems,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_base_mult: f64,
    battle_per_weapon_mult: f64,
    burn_dur_ms: u64,
    team_buff_per_stack: f64,
    team_buff_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_atb: f64,
    food_atb: f64,
    honey_icd_ms: u64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Kay;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, is_phys) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let base_team_up = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk_up"))
            .copied()
            .unwrap_or(0.0);
        let honey_cd_sec = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("cd"))
            .copied()
            .unwrap_or(20.0);

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                if is_phys {
                    Elem::Physical
                } else {
                    Elem::Natural
                },
            ),
            battle_base_mult: bb_val(&bbb, "atk_scale_display", 3.0),
            battle_per_weapon_mult: bb_val(&bbb, "atk_scale_per_weapon", 1.0),
            burn_dur_ms: (bb_val(&bbb, "duration_burning", 5.0) * 1000.0).round() as u64,
            team_buff_per_stack: base_team_up + if view.potential >= 1 { 0.02 } else { 0.0 },
            team_buff_dur_ms: if view.potential >= 1 { 25_000 } else { 15_000 },
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 0.7),
            combo_atb: bb_val(&cbb, "atb", 12.0),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 1.6)
                + bb_val(&ubb, "atk_scale_2", 2.0)
                + bb_val(&ubb, "atk_scale_3", 2.4),
            ult_atb: bb_val(&ubb, "atb", 30.0),
            food_atb: bb_val(&ubb, "atb_food", 10.0),
            honey_icd_ms: (honey_cd_sec * 1000.0).round() as u64,
            potential: view.potential,
        }
    }

    fn default_role_class(&self, view: TeamStaticView<'_>) -> DefaultRoleClass {
        if view.weapon_kind == WeaponProcKind::Jet {
            DefaultRoleClass::SubCore
        } else {
            DefaultRoleClass::PureSupport
        }
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State {
            weapons_held: 3,
            weapons_on_field: 0,
            hot_nature: u8::from(self.potential >= 1),
            food_on_field: 0,
            honey_cd_ready_ms: 0,
        }
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let recallable = (state.hot_nature + state.weapons_on_field).min(3);
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            340,
            920,
            Cue::BattleRecallSmash,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if recallable >= 3 {
            "收武挂燃烧"
        } else {
            "收武挂自然"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("“很快地砸”尚在冷却中")
        } else if state.weapons_held == 0 {
            Some("手中无可用武器，需战技召回或走位拾取")
        } else if view.active_combo_prompt.is_none() {
            Some("需自然附着或法术爆发触发“很快地砸”")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            240,
            660,
            Cue::ComboThrow,
            combo_block,
        );
        combo.cue_hint = "掷武器回技";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            960,
            [(340, Cue::UltHammer)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "砸锤回技力";
        out.push(ult);

        let pickup_block = if state.weapons_on_field == 0 && state.food_on_field == 0 {
            Some("场地上暂无可拾取的武器或蜜饼点心")
        } else if !view.is_controlled() && view.my_actor_busy_remain_ms > 0 {
            Some("干员动作未结束")
        } else {
            None
        };
        let mut pickup = LocalMoveSpec::battle(
            "pickup",
            "顺路拾武捡点心",
            0,
            160,
            320,
            Cue::PickupItems,
            pickup_block,
        );
        pickup.action = InstructionActionKind::Pickup;
        pickup.icon_kind = "attack";
        pickup.can_off_field = true;
        pickup.preserves_controller_chain = false;
        pickup.cue_hint = "拾取回技力";
        pickup.derived_policy_key = Some("kay_pickup");
        pickup.ergonomics_cost = 24;
        out.push(pickup);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleRecallSmash => {
                if state.weapons_on_field > 0 {
                    state.hot_nature = (state.hot_nature + state.weapons_on_field).min(3);
                    state.weapons_on_field = 0;
                }
                state.weapons_held = 3;
                let w_cnt = state.hot_nature.min(3);
                state.hot_nature = 0;

                if w_cnt > 0 && self.team_buff_per_stack > 0.0 {
                    self.emit_arsenal_buff(w_cnt, fx);
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: true,
                });
                if w_cnt >= 3 {
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Burning,
                        dur_ms: self.burn_dur_ms,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: true,
                    });
                }
                let mult = self.battle_base_mult + self.battle_per_weapon_mult * (w_cnt as f64);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboThrow => {
                state.weapons_held = state.weapons_held.saturating_sub(1);
                state.weapons_on_field = (state.weapons_on_field + 1).min(3);
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::NaturalBurst,
                    dur_ms: 10_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    5.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHammer => {
                state.food_on_field = (state.food_on_field + 2).min(4);
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Natural,
                    from_battle: false,
                });
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                );
                hit.hit_segments = 3;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.ult_atb * 1000.0).round() as i64,
                });
            }
            Cue::PickupItems => {
                if state.weapons_on_field > 0 {
                    let picked = state.weapons_on_field;
                    state.weapons_on_field = 0;
                    state.weapons_held = (state.weapons_held + picked).min(3);
                    state.hot_nature = (state.hot_nature + picked).min(3);
                    if self.team_buff_per_stack > 0.0 {
                        self.emit_arsenal_buff(state.hot_nature, fx);
                    }
                }
                if state.food_on_field > 0 {
                    let food = state.food_on_field;
                    state.food_on_field = 0;
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: ((food as f64) * self.food_atb * 1000.0).round() as i64,
                    });
                    for _ in 0..food {
                        fx.emit(WorldEffect::TriggerHealProc {
                            is_combo: false,
                            target_controller_only: true,
                        });
                    }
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
        match *fact {
            CombatFact::ArtsInflictionApplied {
                elem: Elem::Natural,
                ..
            }
            | CombatFact::SpellBurstTriggered { .. }
            | CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::NaturalBurst,
                ..
            } => {
                if state.weapons_held > 0 {
                    fx.emit(WorldEffect::OpenComboOpportunity {
                        reason: "自然附着或法术爆发触发很快地砸",
                        dur_combat_ms: 4000,
                        consumed_stacks: 1,
                        elem: Some(Elem::Natural),
                    });
                }
            }
            CombatFact::TargetStaggered { .. } => {
                if view.combat_ms >= state.honey_cd_ready_ms {
                    state.food_on_field = (state.food_on_field + 1).min(4);
                    state.honey_cd_ready_ms = view.combat_ms + self.honey_icd_ms;
                }
            }
            _ => {}
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        out.push(HudBadgeSpec {
            slot: view.my_slot,
            operator_name: Self::OP.zh_name().to_string(),
            element: Elem::Natural,
            label: "武器".to_string(),
            value_text: format!("持{}/热{}", state.weapons_held, state.hot_nature),
            icon_slot: "combo".to_string(),
            stacks: Some(state.weapons_held),
            max_stacks: Some(3),
            remain_sec: None,
            total_sec: None,
        });
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionApplied {
                elem_filter: ElemFilter::Exact(Elem::Natural),
                min_stacks: 1,
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Natural,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Combo,
            net_sp_gain_milli: (self.combo_atb * 1000.0).round() as i64,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Ultimate,
            net_sp_gain_milli: (self.ult_atb * 1000.0).round() as i64,
        });
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionApplied {
                elem_filter: ElemFilter::Exact(Elem::Natural),
                min_stacks: 1,
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Ultimate,
            elem: Elem::Natural,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Combo,
            follow_action: InstructionActionKind::Pickup,
            follow_form_id: "pickup",
            policy_key: "kay_pickup",
            ergonomics_cost: 24,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Ultimate,
            follow_action: InstructionActionKind::Pickup,
            follow_form_id: "pickup",
            policy_key: "kay_pickup",
            ergonomics_cost: 16,
        });
        if role != ResolvedRole::PureSupport || view.weapon_kind == WeaponProcKind::Jet {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Natural,
                first_hit_combat_ms: 340,
                last_hit_combat_ms: 340,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: if role == ResolvedRole::PrimaryCore {
                    900
                } else {
                    640
                },
            });
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Battle,
                form_id: "battle",
                elem: Elem::Natural,
                first_hit_combat_ms: 340,
                last_hit_combat_ms: 340,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: 720,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "kay_pickup".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 走位拾取武器与蜜饼点心", Self::OP.zh_name()),
            detail: "主控顺路拾取场地上投出的武器与失衡/大招点心，叠热切天性全队法伤并恢复技力。".to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Pickup,
            form_id: "pickup",
            label: "拾取",
        });
    }
}

impl Kit {
    fn emit_arsenal_buff(&self, stacks: u8, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        let v = self.team_buff_per_stack * (stacks.min(3) as f64);
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "kay_team_spell_dmg",
            label: "无底武器库法伤",
            kind: BuffKind::TeamDmg,
            elem_filter: ElemFilter::AllSpell,
            value: v,
            dur_combat_ms: self.team_buff_dur_ms,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
    }
}
