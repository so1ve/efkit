use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, CompileView, CompiledSkillLabels,
    ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind,
    LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TacticalContract,
    TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub infusion_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleArm,
    ComboShatter,
    UltSlash1,
    UltSlash2,
    UltSlash3,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_mirage_label: &'static str,
    ult_slash1_label: &'static str,
    ult_slash2_label: &'static str,
    ult_slash3_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mirage_mult: f64,
    battle_sp_refund: f64,
    battle_usp: f64,
    infuse_dur_ms: u64,
    combo_cd_ms: u64,
    combo_base_mult: f64,
    combo_per_layer_mult: f64,
    combo_usp_base: f64,
    combo_usp_per_extra: f64,
    vuln_per_layer: f64,
    vuln_dur_ms: u64,
    ult_vuln_rate: f64,
    ult_cd_ms: u64,
    ult_slash12_mult: f64,
    ult_slash3_mult: f64,
    ult_poise12: f64,
    ult_poise3: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::LastRite;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let vuln_per_layer = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("crystal_up"))
            .copied()
            .unwrap_or(0.0);
        let vuln_dur_sec = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("duration"))
            .copied()
            .unwrap_or(15.0);
        let ult_vuln_rate = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("rate"))
            .copied()
            .unwrap_or(1.0);

        Self {
            skills: view.skill_labels(),
            battle_mirage_label: view.battle_sub("幻影追击"),
            ult_slash1_label: view.ult_sub("第1斩"),
            ult_slash2_label: view.ult_sub("第2斩"),
            ult_slash3_label: view.ult_sub("第3斩"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Cryst,
            ),
            battle_mirage_mult: bb_val(&bbb, "atk_scale", 3.2)
                + if view.potential >= 1 { 0.2 } else { 0.0 },
            battle_sp_refund: bb_val(&bbb, "atb", 30.0),
            battle_usp: bb_val(&bbb, "usp", 16.0),
            infuse_dur_ms: (bb_val(&bbb, "duration", 15.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_base_mult: bb_val(&cbb, "atk_scale", 1.6) + bb_val(&cbb, "atk_scale2", 1.6),
            combo_per_layer_mult: bb_val(&cbb, "atk_scale3", 2.4),
            combo_usp_base: bb_val(&cbb, "usp_base", 40.0),
            combo_usp_per_extra: bb_val(&cbb, "usp", 15.0),
            vuln_per_layer,
            vuln_dur_ms: (vuln_dur_sec * 1000.0).round() as u64,
            ult_vuln_rate,
            ult_cd_ms: view.ult_cd_ms(),
            ult_slash12_mult: bb_val(&ubb, "atk_scale", 4.0),
            ult_slash3_mult: bb_val(&ubb, "atk_scale2", 8.0),
            ult_poise12: bb_val(&ubb, "poise1", 5.0),
            ult_poise3: bb_val(&ubb, "poise2", 10.0),
            potential: view.potential,
        }
    }

    fn accepts_team_sp_convert(&self) -> bool {
        false
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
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
        let occupy = if view.is_controlled() { 380 } else { 620 };
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            160,
            occupy,
            Cue::BattleArm,
            view.sp_block_reason(100_000),
        );
        battle.preserves_controller_chain = true;
        battle.cue_hint = "重击前灌注";
        out.push(battle);

        let cryst_stacks = if view.target_inflict_elem == Some(Elem::Cryst) {
            view.target_inflict_stacks
        } else {
            0
        };
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("噬冬尚在冷却中")
        } else if cryst_stacks < 3 {
            Some("目标寒冷附着不足3层，噬冬未解锁")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            false,
            320,
            840,
            Cue::ComboShatter,
            combo_block,
        );
        combo.cue_hint = if cryst_stacks >= 4 {
            "满4层冰按"
        } else {
            "3-4层冰按"
        };
        out.push(combo);

        // 3 distinct slash impacts across post-cutscene greatsword combo!
        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1500,
            2020,
            [
                (360, Cue::UltSlash1),
                (960, Cue::UltSlash2),
                (1720, Cue::UltSlash3),
            ],
            view.ult_block_reason(),
        );
        ult.cue_hint = "满拐窗口按";
        out.push(ult);

        if view.is_controlled() {
            let mut plunge = LocalMoveSpec::battle("plunge", "下落攻击", 0, 360, 820, Cue::BattleArm, None);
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
            Cue::BattleArm => {
                state.infusion_expires_ms = view.combat_ms + self.infuse_dur_ms;
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.battle_sp_refund * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.battle_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Battle,
                });
            }
            Cue::ComboShatter => {
                let layers = if view.target_inflict_elem == Some(Elem::Cryst) {
                    view.target_inflict_stacks.max(3)
                } else {
                    3
                };
                fx.emit(WorldEffect::ConsumeArtsInfliction {
                    filter: Some(Elem::Cryst),
                    emit_consume_fact: true,
                });
                if self.vuln_per_layer > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "last_rite_cryst_vuln",
                        label: "噬冬寒冷脆弱",
                        kind: BuffKind::EnemyVuln,
                        elem_filter: ElemFilter::Exact(Elem::Cryst),
                        value: self.vuln_per_layer * (layers as f64),
                        dur_combat_ms: self.vuln_dur_ms,
                        triggers_changxi: true,
                        triggers_spell_vuln_wpn: true,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                let mult = self.combo_base_mult + self.combo_per_layer_mult * (layers as f64);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    15.0,
                )));
                let usp = self.combo_usp_base
                    + ((layers.saturating_sub(2)) as f64) * self.combo_usp_per_extra;
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltSlash1 | Cue::UltSlash2 | Cue::UltSlash3 => {
                let (mult, poise, label) = match cue {
                    Cue::UltSlash1 => (self.ult_slash12_mult, self.ult_poise12, self.ult_slash1_label),
                    Cue::UltSlash2 => (self.ult_slash12_mult, self.ult_poise12, self.ult_slash2_label),
                    Cue::UltSlash3 => (self.ult_slash3_mult, self.ult_poise3, self.ult_slash3_label),
                    _ => unreachable!(),
                };
                let mut hit = HitOrder::new(Elem::Cryst, mult, HitSkillKind::Ultimate, label, poise);
                hit.is_anchor_payoff = true;
                if self.ult_vuln_rate > 1.0 {
                    hit.elem_vuln_amp = Some((Elem::Cryst, self.ult_vuln_rate));
                }
                fx.emit(WorldEffect::DealHit(hit));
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
        if matches!(fact, CombatFact::FinalStrikeImpact { .. })
            && state.infusion_expires_ms > view.combat_ms
        {
            state.infusion_expires_ms = 0;
            fx.emit(WorldEffect::ApplyArtsInfliction {
                elem: Elem::Cryst,
                from_battle: false,
            });
            let poise = if self.potential >= 1 { 5.0 } else { 0.0 };
            fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Cryst,
                self.battle_mirage_mult,
                HitSkillKind::Battle,
                self.battle_mirage_label,
                poise,
            )));
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.infusion_expires_ms > view.combat_ms {
            let rem = (state.infusion_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "灌注".to_string(),
                value_text: "待发".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: Some(rem),
                total_sec: Some(self.infuse_dur_ms as f64 / 1000.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Cryst,
            needs_final_strike_followup: true,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ConsumesInflictionForVuln {
            action: InstructionActionKind::Combo,
            elem: Elem::Cryst,
            min_stacks: 3,
            ideal_stacks: 4,
            vuln_dur_ms: self.vuln_dur_ms,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Cryst,
                first_hit_combat_ms: 360,
                last_hit_combat_ms: 1720,
                is_takeover_window_ms: None,
                requires_inflict_consume: Some((Elem::Cryst, 4)),
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: true,
                priority: 1000,
            });
        }
    }
}
