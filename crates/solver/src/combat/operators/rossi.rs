use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub combo2_expires_ms: u64,
    pub claw_expires_ms: u64,
    pub active_claw_id: u16,
    pub next_claw_id: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSlash,
    ComboStage1,
    ComboStage2,
    ClawBleedTick(u16, u8),
    UltCrimson,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_wolf_label: &'static str,
    combo_p2_label: &'static str,
    attack_chain: AttackChainSpec,
    base_mult: f64,
    break_bonus_mult: f64,
    base_usp: f64,
    break_usp: f64,
    sp_return: f64,
    claw_dot_mult: f64,
    claw_dur_ms: u64,
    claw_vuln: f64,
    boil_mult: f64,
    combo_cd_ms: u64,
    combo1_mult: f64,
    combo2_base_mult: f64,
    combo2_per_layer_mult: f64,
    combo2_crit_rate: f64,
    combo2_crit_dmg: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_crit_dmg: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Rossi;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let c1 = view.bb(SkillSlotKey::Combo, 0);
        let c2 = view.bb(SkillSlotKey::Combo, 1);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let claw_dot = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk_scale_bleed"))
            .copied()
            .unwrap_or(0.0);
        let claw_dur = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("duration_bleed"))
            .copied()
            .unwrap_or(15.0);
        let claw_vuln = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("damage_up"))
            .copied()
            .unwrap_or(0.0);
        let boil_base = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("bleed_critical_damage_scale"))
            .copied()
            .unwrap_or(0.0);

        let u_p5_scale = bb_val(&ubb, "potential_5_damage_scale", 1.0);

        Self {
            skills: view.skill_labels(),
            battle_wolf_label: view.battle_sub("狼之珀"),
            combo_p2_label: view.combo_sub("二段"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            base_mult: bb_val(&bbb, "atk_scale_1", 1.92),
            break_bonus_mult: bb_val(&bbb, "atk_scale_3", 2.88),
            base_usp: bb_val(&bbb, "usp_1", 15.0),
            break_usp: bb_val(&bbb, "usp_2", 10.0),
            sp_return: bb_val(&bbb, "atb_return", if view.potential >= 1 { 10.0 } else { 0.0 }),
            claw_dot_mult: claw_dot,
            claw_dur_ms: (claw_dur * 1000.0).round() as u64,
            claw_vuln,
            boil_mult: boil_base + if view.potential >= 3 && boil_base > 0.0 { 0.08 } else { 0.0 },
            combo_cd_ms: view.combo_base_cd_ms(),
            combo1_mult: bb_val(&c1, "atk_scale", 1.5),
            combo2_base_mult: bb_val(&c2, "atk_scale_s", 3.0),
            combo2_per_layer_mult: bb_val(&c2, "damage_add", 1.8),
            combo2_crit_rate: bb_val(&c2, "crit_increase_rate", 0.25),
            combo2_crit_dmg: bb_val(&c2, "crit_damage_increase_rate", 0.50),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: (bb_val(&ubb, "display_atk_scale_1_max", 6.0)
                + bb_val(&ubb, "atk_scale_2", 2.5)
                + bb_val(&ubb, "atk_scale_3", 7.5))
                * u_p5_scale,
            ult_crit_dmg: bb_val(&ubb, "crit_damage_up_to_bleed", 0.60)
                + bb_val(&ubb, "potential_5_critical_damage", 0.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State {
            next_claw_id: 1,
            ..State::default()
        }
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
            840,
            Cue::BattleSlash,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if view.target_break_stacks > 0 {
            "破防挂斫痕"
        } else {
            "施加破防"
        };
        out.push(battle);

        let in_p2 = state.combo2_expires_ms > view.combat_ms;
        let combo_block = if in_p2 {
            Some("当前处于燎影时刻二段窗口")
        } else if view.my_combo_cd_remain_ms > 0 {
            Some("燎影时刻尚在冷却中")
        } else if view.target_break_stacks == 0 || view.target_inflict_stacks == 0 {
            Some("需目标同时带有破防与法术附着触发燎影时刻")
        } else {
            None
        };
        let mut c1 = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            view.active_combo_prompt.is_some(),
            220,
            620,
            Cue::ComboStage1,
            combo_block,
        );
        c1.cue_hint = "破防附着按";
        out.push(c1);

        let mut c2 = LocalMoveSpec::combo(
            "rossi_combo_p2",
            self.combo_p2_label,
            0,
            false,
            260,
            740,
            Cue::ComboStage2,
            if in_p2 {
                None
            } else {
                Some("需先施放一段连携解锁燎影时刻 二段")
            },
        );
        c2.starts_combo_cd_ms = None;
        c2.short_label = "二段连";
        c2.derived_policy_key = Some("rossi_combo_p2");
        c2.ergonomics_cost = 14;
        c2.cue_hint = "二段叠2破防";
        out.push(c2);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1400,
            1080,
            [(380, Cue::UltCrimson)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "高暴伤火爆发";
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
            Cue::BattleSlash => {
                let had_break = view.target_break_stacks > 0;
                let mut usp = self.base_usp;
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.base_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    5.0,
                )));
                if had_break {
                    usp += self.break_usp;
                    if self.sp_return > 0.0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: (self.sp_return * 1000.0).round() as i64,
                        });
                    }
                    if self.claw_vuln > 0.0 {
                        let cid = state.next_claw_id.max(1);
                        state.next_claw_id = cid.wrapping_add(1).max(1);
                        state.active_claw_id = cid;
                        state.claw_expires_ms = view.combat_ms + self.claw_dur_ms;
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                            key: "rossi_claw_phys_vuln",
                            label: "斫痕物理脆弱",
                            kind: BuffKind::EnemyVuln,
                            elem_filter: ElemFilter::Exact(Elem::Physical),
                            value: self.claw_vuln,
                            dur_combat_ms: self.claw_dur_ms,
                            triggers_changxi: true,
                            triggers_spell_vuln_wpn: true,
                            triggers_phys_vuln_wpn_from_battle: Some(true),
                        }));
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                            key: "rossi_claw_fire_vuln",
                            label: "斫痕灼热脆弱",
                            kind: BuffKind::EnemyVuln,
                            elem_filter: ElemFilter::Exact(Elem::Fire),
                            value: self.claw_vuln,
                            dur_combat_ms: self.claw_dur_ms,
                            triggers_changxi: false,
                            triggers_spell_vuln_wpn: false,
                            triggers_phys_vuln_wpn_from_battle: None,
                        }));
                        if self.claw_dot_mult > 0.0 {
                            fx.schedule_cue(1000, Cue::ClawBleedTick(cid, 1));
                        }
                    }
                    let mut wolf_m = self.break_bonus_mult;
                    if state.claw_expires_ms > view.combat_ms && self.boil_mult > 0.0 {
                        wolf_m += view.runtime_crit_rate
                            * self.boil_mult
                            * if view.target_burning { 1.5 } else { 1.0 };
                    }
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Fire,
                        wolf_m,
                        HitSkillKind::Battle,
                        self.battle_wolf_label,
                        15.0,
                    )));
                }
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Battle,
                });
            }
            Cue::ClawBleedTick(cid, tick_idx) => {
                if state.active_claw_id == cid && state.claw_expires_ms > view.combat_ms {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Physical,
                        self.claw_dot_mult,
                        HitSkillKind::Battle,
                        "斫痕 流血",
                        0.0,
                    )));
                    if tick_idx < 8 && view.combat_ms + 1000 <= state.claw_expires_ms {
                        fx.schedule_cue(1000, Cue::ClawBleedTick(cid, tick_idx + 1));
                    }
                }
            }
            Cue::ComboStage1 => {
                // Stage 1 leaves Arts intact and opens 4.5s timed continuation!
                state.combo2_expires_ms = view.combat_ms + 4500;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo1_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    0.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: 10_000,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboStage2 => {
                state.combo2_expires_ms = 0;
                let layers = view.target_inflict_stacks.max(1);
                if view.target_inflict_stacks > 0 {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: None,
                        emit_consume_fact: true,
                    });
                }
                fx.emit(WorldEffect::TriggerComboLaunchWeaponProc);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "rossi_combo2_crit",
                    label: "红狼暴击提升",
                    kind: BuffKind::SelfCrit,
                    elem_filter: ElemFilter::All,
                    value: self.combo2_crit_rate,
                    dur_combat_ms: 15_000,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "rossi_combo2_crit_dmg",
                    label: "红狼暴伤提升",
                    kind: BuffKind::SelfCritDmg,
                    elem_filter: ElemFilter::All,
                    value: self.combo2_crit_dmg,
                    dur_combat_ms: 15_000,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                // Precision link adds +2 Break total (1 normal PhysAnomaly::Break + 1 extra Break)
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::AddBreakStacksDirectly { count: 1 });

                let mult =
                    self.combo2_base_mult + (layers as f64) * self.combo2_per_layer_mult;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Combo,
                    self.combo_p2_label,
                    10.0,
                )));
                if state.claw_expires_ms > view.combat_ms && self.boil_mult > 0.0 {
                    let eff_c = (view.runtime_crit_rate + self.combo2_crit_rate).clamp(0.0, 1.0);
                    let bm = eff_c
                        * self.boil_mult
                        * if view.target_burning { 1.5 } else { 1.0 };
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Fire,
                        bm,
                        HitSkillKind::Combo,
                        "沸血追击",
                        0.0,
                    )));
                }
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: 10_000,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltCrimson => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Fire,
                    from_battle: false,
                });
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    25.0,
                );
                hit.hit_segments = 4;
                hit.is_anchor_payoff = true;
                hit.extra_crit_dmg = self.ult_crit_dmg;
                fx.emit(WorldEffect::DealHit(hit));
                if state.claw_expires_ms > view.combat_ms && self.boil_mult > 0.0 {
                    let bm = view.runtime_crit_rate
                        * self.boil_mult
                        * if view.target_burning { 1.5 } else { 1.0 };
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Fire,
                        bm,
                        HitSkillKind::Ultimate,
                        "沸血终爆",
                        0.0,
                    )));
                }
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
        match *fact {
            CombatFact::ArtsInflictionApplied {
                elem, new_stacks, ..
            } if new_stacks > 0 && view.target_break_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "破防与法术附着并存触发燎影时刻",
                    dur_combat_ms: 4000,
                    consumed_stacks: new_stacks,
                    elem: Some(elem),
                });
            }
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Break,
                new_break_stacks,
                ..
            } if new_break_stacks > 0 && view.target_inflict_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "破防与法术附着并存触发燎影时刻",
                    dur_combat_ms: 4000,
                    consumed_stacks: view.target_inflict_stacks,
                    elem: view.target_inflict_elem,
                });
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
        if state.combo2_expires_ms > view.combat_ms {
            let rem = (state.combo2_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Fire,
                label: "二段窗".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: Some(rem),
                total_sec: Some(4.5),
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
            rule: ComboTriggerRule::OnPhysBreakAndInfliction,
        });
        out.push(TacticalContract::ProducesPhysBreak {
            action: InstructionActionKind::Battle,
            stacks_added: 1,
        });
        out.push(TacticalContract::DerivedFollowUp {
            trigger_action: InstructionActionKind::Combo,
            follow_action: InstructionActionKind::Combo,
            follow_form_id: "rossi_combo_p2",
            policy_key: "rossi_combo_p2",
            ergonomics_cost: 14,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Fire,
                first_hit_combat_ms: 380,
                last_hit_combat_ms: 380,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 1,
                prefers_damage_pool: false,
                priority: 950,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "rossi_combo_p2".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 燎影时刻衔接二段连携", Self::OP.zh_name()),
            detail: "施放一段连携后在 4.5s 窗口内衔接二段，消耗法术附着额外叠加 2 层破防并提升暴击暴伤。"
                .to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Combo,
            form_id: "rossi_combo_p2",
            label: "二段连携",
        });
    }
}
