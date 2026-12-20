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
    pub oath_charges: u8,
    pub sp_bank_milli: i64,
    pub banner_stacks: u8,
    pub banner_expires_ms: u64,
    pub last_consumed_break: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleFracture,
    ComboBanner,
    UltOathRush,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    ult_oath_hit_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    battle_sp_return: f64,
    combo_cd_ms: u64,
    combo_layer_mults: [f64; 4],
    combo_layer_atbs: [f64; 4],
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_rush_mult: f64,
    oath_hit_mult: f64,
    oath_final_mult: f64,
    banner_threshold_milli: i64,
    banner_max_stacks: u8,
    banner_atk_per_stack: f64,
    banner_arts_per_stack: f64,
    teach_ally_buff_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Pogranichnik;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let s1 = bb_val(&cbb, "atk_scale", 0.95);
        let s2 = s1 + bb_val(&cbb, "atk_scale2", 1.22);
        let s3 = s2 + bb_val(&cbb, "atk_scale3", 1.49);
        let s4 = s1 + bb_val(&cbb, "atk_scale2", 1.22) + bb_val(&cbb, "atk_scale4", 2.97);
        let p5_atb = if view.potential >= 5 { 1.2 } else { 1.0 };

        let banner_atk = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk_up"))
            .copied()
            .unwrap_or(0.0);
        let banner_em = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("physpell_up"))
            .copied()
            .unwrap_or(0.0);
        let teach_dur = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("duration"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            ult_oath_hit_label: view.ult_sub("铁誓"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 1.92) + bb_val(&bbb, "atk_scale2", 2.38),
            battle_sp_return: bb_val(&bbb, "atb_return", 0.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_layer_mults: [s1, s2, s3, s4],
            combo_layer_atbs: [
                bb_val(&cbb, "atb1", 5.0) * p5_atb,
                (bb_val(&cbb, "atb1", 5.0) + bb_val(&cbb, "atb2", 7.0)) * p5_atb,
                (bb_val(&cbb, "atb1", 5.0)
                    + bb_val(&cbb, "atb2", 7.0)
                    + bb_val(&cbb, "atb3", 13.0))
                    * p5_atb,
                (bb_val(&cbb, "atb1", 5.0)
                    + bb_val(&cbb, "atb2", 7.0)
                    + bb_val(&cbb, "atb4", 23.0))
                    * p5_atb,
            ],
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_rush_mult: bb_val(&ubb, "atk_scale_rush", 3.0),
            oath_hit_mult: bb_val(&ubb, "atk_scale_trigger", 1.0),
            oath_final_mult: bb_val(&ubb, "atk_scale_final", 4.5),
            banner_threshold_milli: if view.potential >= 3 { 60_000 } else { 80_000 },
            banner_max_stacks: if view.potential >= 3 { 5 } else { 3 },
            banner_atk_per_stack: banner_atk,
            banner_arts_per_stack: banner_em,
            teach_ally_buff_ms: (teach_dur * 1000.0).round() as u64,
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
            300,
            840,
            Cue::BattleFracture,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if view.target_break_stacks >= 3 {
            "消破挂碎甲"
        } else {
            "碎甲或补破防"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("盈月邀击尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需消耗破防层数触发盈月邀击")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            740,
            Cue::ComboBanner,
            combo_block,
        );
        combo.cue_hint = "消破防回技";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1300,
            820,
            [(280, Cue::UltOathRush)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "开5层铁誓";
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
            Cue::BattleFracture => {
                if self.battle_sp_return > 0.0 {
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (self.battle_sp_return * 1000.0).round() as i64,
                    });
                }
                let brk = view.target_break_stacks.min(4) as usize;
                if brk > 0 {
                    let sp_milli = [0, 5_000, 15_000, 25_000, 35_000][brk];
                    fx.emit(WorldEffect::RecoverSkillSp { sp_milli });
                    self.credit_sp_bank(state, view.combat_ms, sp_milli, fx);
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Fracture,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    5.0,
                )));
            }
            Cue::ComboBanner => {
                let idx = (state.last_consumed_break.clamp(1, 4) - 1) as usize;
                let mut mult = self.combo_layer_mults[idx];
                let mut sp_milli = (self.combo_layer_atbs[idx] * 1000.0).round() as i64;
                if state.oath_charges > 0 {
                    state.oath_charges -= 1;
                    let is_final = state.oath_charges == 0;
                    mult += if is_final {
                        self.oath_final_mult
                    } else {
                        self.oath_hit_mult
                    };
                    sp_milli += if is_final { 40_000 } else { 10_000 };
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    9.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp { sp_milli });
                self.credit_sp_bank(state, view.combat_ms, sp_milli, fx);
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltOathRush => {
                state.oath_charges = 5;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.ult_rush_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
                )));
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
        if let CombatFact::PhysAnomalyApplied {
            source_slot,
            consumed_break_stacks,
            ..
        } = *fact
        {
            if consumed_break_stacks > 0 {
                state.last_consumed_break = consumed_break_stacks;
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "消耗破防触发盈月邀击",
                    dur_combat_ms: 4000,
                    consumed_stacks: consumed_break_stacks,
                    elem: None,
                });
            }
            if state.oath_charges > 0 && source_slot != view.my_slot {
                state.oath_charges -= 1;
                let is_final = state.oath_charges == 0;
                let sp_milli = if is_final { 40_000 } else { 10_000 };
                fx.emit(WorldEffect::RecoverSkillSp { sp_milli });
                self.credit_sp_bank(state, view.combat_ms, sp_milli, fx);
                if self.teach_ally_buff_ms > 0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "pogranichnik_oath_team_atk",
                        label: "战术教导攻刃",
                        kind: BuffKind::TeamOthersAtk,
                        elem_filter: ElemFilter::All,
                        value: 0.08,
                        dur_combat_ms: self.teach_ally_buff_ms,
                        triggers_changxi: false,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    if is_final {
                        self.oath_final_mult
                    } else {
                        self.oath_hit_mult
                    },
                    HitSkillKind::Ultimate,
                    self.ult_oath_hit_label,
                    0.0,
                )));
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.oath_charges > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: "铁誓".to_string(),
                value_text: format!("{}/5", state.oath_charges),
                icon_slot: "ult".to_string(),
                stacks: Some(state.oath_charges),
                max_stacks: Some(5),
                remain_sec: None,
                total_sec: None,
            });
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnPhysBreakConsumed,
        });
        out.push(TacticalContract::ConsumesPhysBreak {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            min_stacks: 2,
            kind: PhysAnomalyKind::Fracture,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Combo,
            net_sp_gain_milli: 35_000,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::Exact(Elem::Physical),
            dur_combat_ms: 15_000,
            is_damage_pool: false,
            value_weight: 240,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(Elem::Physical),
            dur_combat_ms: 20_000,
            is_damage_pool: false,
            value_weight: 260,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Ultimate,
            net_sp_gain_milli: 80_000,
        });
    }
}

impl Kit {
    fn credit_sp_bank(
        &self,
        state: &mut State,
        now_ms: u64,
        sp_milli: i64,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if self.banner_atk_per_stack <= 0.0 || sp_milli <= 0 {
            return;
        }
        state.sp_bank_milli += sp_milli;
        let gained = (state.sp_bank_milli / self.banner_threshold_milli) as u8;
        if gained == 0 {
            return;
        }
        state.sp_bank_milli -= (gained as i64) * self.banner_threshold_milli;
        let prev = if state.banner_expires_ms > now_ms {
            state.banner_stacks
        } else {
            0
        };
        let next = (prev + gained).min(self.banner_max_stacks);
        state.banner_stacks = next;
        state.banner_expires_ms = now_ms + 20_000;
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "pogranichnik_banner_atk",
            label: "活着的旗帜攻刃",
            kind: BuffKind::SelfAtk,
            elem_filter: ElemFilter::All,
            value: self.banner_atk_per_stack * (next as f64),
            dur_combat_ms: 20_000,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "pogranichnik_banner_arts",
            label: "活着的旗帜技艺",
            kind: BuffKind::SelfArts,
            elem_filter: ElemFilter::All,
            value: self.banner_arts_per_stack * (next as f64),
            dur_combat_ms: 20_000,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
    }
}
