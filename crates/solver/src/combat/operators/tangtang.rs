use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView,
    TacticalContract, TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub vortices: u8,
    pub vortex_expires_ms: u64,
    pub active_graphic_id: u16,
    pub next_graphic_id: u16,
    pub graphic_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleTornado,
    ComboVortex,
    UltOpenField,
    NaturalWave(u16),
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    ult_field_label: &'static str,
    ult_wave_label: &'static str,
    ult_plunge_wave_label: &'static str,
    attack_chain: AttackChainSpec,
    water_mult: f64,
    tornado_mult: f64,
    sp_return_1: f64,
    sp_return_2: f64,
    vuln_1: f64,
    vuln_2: f64,
    vuln_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    vortex_dur_ms: u64,
    ult_cd_ms: u64,
    ult_field_mult: f64,
    natural_wave_mult: f64,
    plunge_wave_mult: f64,
    plunge_poise: f64,
    graphic_dur_ms: u64,
    plunge_tornado_scale: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Tangtang;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let talent_wave_up = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("dmg_up_water_ult"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            ult_field_label: view.ult_sub("古老图形"),
            ult_wave_label: view.ult_sub("巨浪"),
            ult_plunge_wave_label: view.ult_sub("强化巨浪"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Cryst,
            ),
            water_mult: bb_val(&bbb, "display_atk_scale1", 1.8),
            tornado_mult: bb_val(&bbb, "display_atk_scale2", 3.0),
            sp_return_1: bb_val(&bbb, "atb_return", 20.0),
            sp_return_2: bb_val(&bbb, "atb_return_02", 40.0)
                + if view.potential >= 1 { 10.0 } else { 0.0 },
            vuln_1: bb_val(&bbb, "rate_spellvulnerable", 0.05),
            vuln_2: bb_val(&bbb, "rate_spellvulnerable_02", 0.10),
            vuln_dur_ms: (bb_val(&bbb, "duration_spellvulnerable", 15.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.4),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            vortex_dur_ms: (bb_val(&cbb, "duration_water", 30.0) * 1000.0).round() as u64,
            ult_cd_ms: view.ult_cd_ms(),
            ult_field_mult: bb_val(&ubb, "display_atk_scale", 3.2),
            natural_wave_mult: bb_val(&ubb, "atk_scale_2", 4.0),
            plunge_wave_mult: bb_val(&ubb, "atk_scale_3", 7.0),
            plunge_poise: bb_val(&ubb, "poise3", 20.0),
            graphic_dur_ms: (bb_val(&ubb, "display_duration", 4.0) * 1000.0).round() as u64,
            plunge_tornado_scale: if view.potential >= 5 {
                2.4
            } else {
                1.0 + talent_wave_up
            },
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State {
            next_graphic_id: 1,
            ..State::default()
        }
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let live_vortex = if state.vortex_expires_ms > view.combat_ms {
            state.vortices
        } else {
            0
        };
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            340,
            920,
            Cue::BattleTornado,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = if live_vortex >= 2 {
            "2涡流返技"
        } else if live_vortex == 1 {
            "1涡流返技"
        } else {
            "满1格挂冰"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("河水，助我！尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需寒冷附着或法术爆发触发河水，助我！")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            280,
            780,
            Cue::ComboVortex,
            combo_block,
        );
        combo.cue_hint = "挂冰亮起按";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            820,
            [(240, Cue::UltOpenField)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "开水阵爆浪";
        out.push(ult);

        if view.is_controlled() {
            let mut plunge = LocalMoveSpec::battle(
                "plunge",
                "下落攻击",
                0,
                360,
                820,
                Cue::BattleTornado,
                None,
            );
            plunge.action = InstructionActionKind::Plunge;
            plunge.icon_kind = "plunge";
            plunge.cue_hint = "水阵内跳劈";
            plunge.can_off_field = false;
            plunge.cues.clear();
            out.push(plunge);
        }
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleTornado => {
                let v_cnt = if state.vortex_expires_ms > view.combat_ms {
                    state.vortices
                } else {
                    0
                };
                state.vortices = 0;
                state.vortex_expires_ms = 0;

                let p3 = if self.potential >= 3 { 1.1 } else { 1.0 };
                let mult = (self.water_mult + (1.0 + v_cnt as f64) * self.tornado_mult) * p3;
                if v_cnt > 0 {
                    let refund = if v_cnt >= 2 {
                        self.sp_return_2
                    } else {
                        self.sp_return_1
                    };
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (refund * 1000.0).round() as i64,
                    });
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "tangtang_spell_vuln",
                        label: "涡流法术脆弱",
                        kind: BuffKind::EnemyVuln,
                        elem_filter: ElemFilter::AllSpell,
                        value: if v_cnt >= 2 { self.vuln_2 } else { self.vuln_1 },
                        dur_combat_ms: self.vuln_dur_ms,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: true,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: true,
                });
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                );
                hit.hit_segments = 1 + v_cnt;
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboVortex => {
                let cur = if state.vortex_expires_ms > view.combat_ms {
                    state.vortices
                } else {
                    0
                };
                state.vortices = (cur + 1).min(2);
                state.vortex_expires_ms = view.combat_ms + self.vortex_dur_ms;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.combo_mult,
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
            Cue::UltOpenField => {
                let gid = state.next_graphic_id.max(1);
                state.next_graphic_id = gid.wrapping_add(1).max(1);
                state.active_graphic_id = gid;
                state.graphic_expires_ms = view.combat_ms + self.graphic_dur_ms;

                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 3000,
                    slow_ms: 0,
                });
                let mut field_hit = HitOrder::new(
                    Elem::Cryst,
                    self.ult_field_mult,
                    HitSkillKind::Ultimate,
                    self.ult_field_label,
                    0.0,
                );
                field_hit.hit_segments = 4;
                fx.emit(WorldEffect::DealHit(field_hit));
                fx.schedule_cue(self.graphic_dur_ms, Cue::NaturalWave(gid));
            }
            Cue::NaturalWave(gid) => {
                // Single active instance guard: only fires if plunge did NOT already close this graphic!
                if state.active_graphic_id == gid {
                    state.active_graphic_id = 0;
                    state.graphic_expires_ms = 0;
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Cryst,
                        self.natural_wave_mult,
                        HitSkillKind::Ultimate,
                        self.ult_wave_label,
                        15.0,
                    )));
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
                elem: Elem::Cryst, ..
            }
            | CombatFact::SpellBurstTriggered { .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "寒冷附着或法术爆发",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Cryst),
                });
            }
            CombatFact::PlungeImpact { .. } => {
                if state.active_graphic_id != 0 && view.combat_ms < state.graphic_expires_ms {
                    state.active_graphic_id = 0;
                    state.graphic_expires_ms = 0;
                    let v_cnt = if state.vortex_expires_ms > view.combat_ms {
                        state.vortices
                    } else {
                        0
                    };
                    state.vortices = 0;
                    state.vortex_expires_ms = 0;

                    let tornado_m =
                        (1.0 + v_cnt as f64) * self.tornado_mult * self.plunge_tornado_scale;
                    if v_cnt >= 1 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                            key: "tangtang_spell_vuln",
                            label: "爆浪涡流法术脆弱",
                            kind: BuffKind::EnemyVuln,
                            elem_filter: ElemFilter::AllSpell,
                            value: if v_cnt >= 2 { self.vuln_2 } else { self.vuln_1 },
                            dur_combat_ms: self.vuln_dur_ms,
                            triggers_changxi: true,
                            triggers_spell_vuln_wpn: true,
                            triggers_phys_vuln_wpn_from_battle: None,
                        }));
                    }
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Cryst,
                        from_battle: false,
                    });
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Cryst,
                        self.plunge_wave_mult + tornado_m,
                        HitSkillKind::Ultimate,
                        self.ult_plunge_wave_label,
                        self.plunge_poise,
                    )));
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
        if state.vortices > 0 && state.vortex_expires_ms > view.combat_ms {
            let rem = (state.vortex_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "涡流".to_string(),
                value_text: format!("{}/2", state.vortices),
                icon_slot: "combo".to_string(),
                stacks: Some(state.vortices),
                max_stacks: Some(2),
                remain_sec: Some(rem),
                total_sec: Some(self.vortex_dur_ms as f64 / 1000.0),
            });
        }
        if state.active_graphic_id != 0 && state.graphic_expires_ms > view.combat_ms {
            let rem = (state.graphic_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "水阵".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "ult".to_string(),
                stacks: None,
                max_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.graphic_dur_ms as f64 / 1000.0),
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
            rule: ComboTriggerRule::OnArtsInflictionApplied {
                elem_filter: ElemFilter::Exact(Elem::Cryst),
                min_stacks: 1,
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Cryst,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::PlungeInteractiveField {
            ult_window_combat_ms: self.graphic_dur_ms,
            produces_elem: Elem::Cryst,
            provides_spell_vuln_with_vortex: true,
            policy_key: "tangtang_plunge",
            ergonomics_cost: 15,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::AllSpell,
            dur_combat_ms: self.vuln_dur_ms,
            is_damage_pool: false,
            value_weight: 100,
        });
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "tangtang_plunge".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 水阵内主控下落引爆巨浪", Self::OP.zh_name()),
            detail: "古老图形 4s 存活期内由主控穿插下落攻击，将自然巨浪替换为 700% 强化巨浪并免费卷起水龙卷挂寒冷附着与法术脆弱。".to_string(),
        });
    }
}
