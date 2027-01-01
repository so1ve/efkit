use crate::api::*;
use crate::engine::clock::DualClock;
use crate::engine::observers::*;
use crate::engine::types::{BuffRequest, MovePresentation};
use crate::engine::world::SquadSlotStatic;
use crate::rules::{BuffConsumeOn, BuffStackMode, BuffStat, SkillMask};

#[derive(Clone, Copy, Debug, Default)]
pub struct WaitChainCounts {
    pub basic_stages: u8,
    pub final_strikes: u8,
    pub enhanced_attacks: u8,
    pub aerial_attacks: u8,
    pub had_finisher: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct AerialVolleySummary {
    pub shots_fired: u8,
    pub ended_with_controller_heavy: bool,
    pub actual_duration_combat_ms: u32,
}

pub struct ExecutedCueRecord {
    pub press_number: Option<u32>,
    pub resolved_slot: u8,
    pub operator_id: String,
    pub action: InstructionActionKind,
    pub display: MovePresentation,
    pub cue_hint_sec: Option<f64>,
    pub form_id: &'static str,
    pub footwork_ms: Option<u32>,
    pub is_off_field: bool,
    pub combo_source_slot: Option<u8>,
    pub wait_started_elapsed_ms: u64,
    pub wait_started_combat_ms: u64,
    pub wait_controller_slot: u8,
    pub wait_reason: Option<CueWaitKind>,
    pub wait_chains: WaitChainCounts,
    pub linkage: Option<CueLinkageKind>,
    pub consumed_link_stacks: u8,
    pub controller_slot_at_press: u8,
    pub controller_slot_after: u8,
    pub active_stance_owner_slot: Option<u8>,
    pub press_elapsed_ms: u64,
    pub release_elapsed_ms: u64,
    pub press_combat_ms: u64,
    pub release_combat_ms: u64,
    pub cinematic_ms: u32,
    pub sp_before: f64,
    pub sp_after: f64,
    pub sp_cost: f64,
    pub sp_delta: f64,
    pub ult_pct_after: [f64; 4],
    pub enemy_badges: Vec<EnemyBadgeEntry>,
    pub covered_buffs: Vec<String>,
    pub blocked_reason: Option<MoveBlockReason>,
}
#[derive(Clone, Debug, Default)]
pub struct StepDamageBucket {
    pub direct: f64,
    pub reaction: f64,
    pub follow_up: f64,
    pub follow_up_operator_id: Option<String>,
    pub primary_breakdown: Option<DamageBreakdownReport>,
    pub primary_max_hit: f64,
    pub reaction_breakdown: Option<DamageBreakdownReport>,
    pub reaction_max_hit: f64,
    pub grants_link: bool,
    pub sp_recovered_milli: i64,
    pub combo_cd_reduced_ms: u32,
    pub seeded_reaction: bool,
    pub opened_plunge_field: Option<(&'static str, u32)>,
    pub aerial_volley: Option<AerialVolleySummary>,
    pub defense_events: Vec<StepDefenseSupportEvent>,
    pub hud_badges: Vec<HudBadgeSpec>,
    pub secondary_summary: Option<SecondaryTargetSummary>,
    pub squad_health_shields: Option<[SlotHealthShieldSnap; 4]>,
}

#[derive(Default)]
pub struct ProjectedTrace {
    last_ult_program_index_by_slot: [Option<usize>; 4],
    last_field_program_index: Vec<(&'static str, usize)>,
    active_prompt_span: [Option<usize>; 4],
    pub cue_records: Vec<ExecutedCueRecord>,
    pub step_buckets: Vec<StepDamageBucket>,
    pub controller_chains: Vec<ChainStageSpan>,
    pub actor_spans: Vec<ActorActionSpan>,
    pub cinematic_spans: Vec<CinematicSpan>,
    pub hits: Vec<HitTickReport>,
    pub buff_spans: Vec<BuffCoverageSpan>,
    pub combo_prompt_spans: Vec<ComboPromptSpan>,
    pub tactical_item_events: Vec<TacticalItemTriggerReport>,
    pub controller_spans: Vec<ControllerSpanReport>,
    pub stance_spans: Vec<StanceWindowSpan>,
}

impl ProjectedTrace {
    fn record_controller_transition(
        &mut self,
        slot: u8,
        operator_id: &str,
        kind: ControllerSpanKind,
        source_program_index: Option<usize>,
        clock: DualClock,
    ) {
        if let Some(last) = self.controller_spans.last_mut() {
            if last.slot == slot && last.kind == kind {
                return;
            }
            last.end_elapsed_ms = clock.elapsed_ms;
            last.end_combat_ms = clock.combat_ms;
            if last.start_combat_ms == last.end_combat_ms
                && last.start_elapsed_ms == last.end_elapsed_ms
            {
                self.controller_spans.pop();
            }
        }
        self.controller_spans.push(ControllerSpanReport {
            slot,
            operator_id: operator_id.to_string(),
            kind,
            source_program_index,
            start_elapsed_ms: clock.elapsed_ms,
            end_elapsed_ms: clock.elapsed_ms,
            start_combat_ms: clock.combat_ms,
            end_combat_ms: clock.combat_ms,
        });
    }

    fn finalize_controller_spans(&mut self, clock: DualClock) {
        let has_prior = self.controller_spans.len() > 1;
        if let Some(last) = self.controller_spans.last_mut() {
            last.end_elapsed_ms = clock.elapsed_ms;
            last.end_combat_ms = clock.combat_ms;
            if has_prior
                && last.start_combat_ms == last.end_combat_ms
                && last.start_elapsed_ms == last.end_elapsed_ms
            {
                self.controller_spans.pop();
            }
        }
    }
    fn record_corrosion(&mut self, clock: DualClock, owner: u8, until: u64, initial_shred: f64) {
        use crate::api::{BuffCategory, BuffScope, BuffStatKind};
        use crate::api::{BuffTarget, ElemFilter};

        self.close_buff_span("status_corrupt", None, clock);
        self.buff_spans.push(BuffCoverageSpan {
            key: format!("status_corrupt_{}", clock.combat_ms),
            buff_key: "status_corrupt".into(),
            category: BuffCategory::Shred,
            damage_window_end: Some(DamageWindowEnd::Expiry),
            scope: BuffScope::Enemy,
            stat: BuffStatKind::ResShred,
            owner_slot: Some(owner),
            element: None,
            elem_filter: ElemFilter::All,
            target: BuffTarget::Enemy,
            value: initial_shred,
            start_elapsed_ms: clock.elapsed_ms,
            end_elapsed_ms: clock.elapsed_ms + (until - clock.combat_ms),
            start_combat_ms: clock.combat_ms,
            end_combat_ms: until,
        });
    }

    fn close_buff_span(&mut self, key: &str, owner: Option<u8>, clock: DualClock) {
        if let Some(span) = self.buff_spans.iter_mut().rev().find(|s| {
            s.buff_key == key
                && (owner.is_none() || s.owner_slot == owner)
                && s.end_combat_ms > clock.combat_ms
        }) {
            span.end_combat_ms = clock.combat_ms;
            span.end_elapsed_ms = clock.elapsed_ms;
            span.damage_window_end = span.damage_window_end.map(|_| DamageWindowEnd::Removal);
        }
    }

    fn upsert_buff_span(
        &mut self,
        owner_fslot: u8,
        clock: DualClock,
        req: &BuffRequest,
        operator: bool,
        independent: Option<u8>,
        eff_value: f64,
    ) {
        let now = clock.combat_ms;
        let elapsed_now = clock.elapsed_ms;
        let exp = now + req.dur_combat_ms;
        let target = req.target;
        let span_key = if let Some(index) = independent {
            format!("{}_{}_{}_{}", req.key, owner_fslot, now, index)
        } else if let BuffTarget::Slot(i) = req.target {
            format!("{}_{}_to_{}", req.key, owner_fslot, i)
        } else if let ElemFilter::Exact(e) = req.elem_filter
            && req.stack_mode == BuffStackMode::SharedAura
        {
            format!("{}_{}_{}", req.key, owner_fslot, e.idx())
        } else {
            format!("{}_{}", req.key, owner_fslot)
        };
        let element = match req.elem_filter {
            ElemFilter::Exact(e) => Some(e),
            _ => None,
        };
        let (cat, is_damage_window) = match req.stat {
            BuffStat::Vuln | BuffStat::ConductOmni => (BuffCategory::Vuln, true),
            BuffStat::Amp => (BuffCategory::Amp, true),
            BuffStat::IgnoreRes | BuffStat::ResShred => (BuffCategory::Shred, true),
            BuffStat::AtkPct
            | BuffStat::CritRate
            | BuffStat::CritDmg
            | BuffStat::DmgBonus(SkillMask::ALL) => (BuffCategory::Buff, true),
            _ => (BuffCategory::Buff, false),
        };
        let damage_window_end = (operator
            && !matches!(req.target, BuffTarget::SelfOnly)
            && is_damage_window
            && req.consume_on == BuffConsumeOn::Never)
            .then_some(DamageWindowEnd::Expiry);
        if let Some(live_span) = self
            .buff_spans
            .iter_mut()
            .rev()
            .find(|sp| sp.key == span_key && sp.end_combat_ms >= now)
        {
            if exp > live_span.end_combat_ms {
                live_span.end_combat_ms = exp;
                live_span.end_elapsed_ms = elapsed_now + (exp - now);
            }
            live_span.stat = req.stat.api_kind();
            live_span.category = cat;
            live_span.scope = req.target.scope();
            live_span.elem_filter = req.elem_filter;
            live_span.element = element;
            live_span.target = target;
            live_span.damage_window_end = damage_window_end;
            live_span.value = eff_value;
        } else {
            self.buff_spans.push(BuffCoverageSpan {
                key: span_key,
                buff_key: req.key.to_string(),
                category: cat,
                scope: req.target.scope(),
                stat: req.stat.api_kind(),
                owner_slot: Some(owner_fslot),
                element,
                elem_filter: req.elem_filter,
                target,
                damage_window_end,
                value: eff_value,
                start_elapsed_ms: elapsed_now,
                end_elapsed_ms: elapsed_now + req.dur_combat_ms,
                start_combat_ms: now,
                end_combat_ms: exp,
            });
        }
    }

    fn status(
        &mut self,
        slot: u8,
        elem: Elem,
        clock: DualClock,
        idx: Option<usize>,
        change: &StatusChangeKind,
    ) {
        use StatusChangeKind::*;
        let now = clock.combat_ms;
        let elapsed_now = clock.elapsed_ms;
        let owner_fslot = slot;
        match *change {
            BuffRecalculated { key, value, until } => {
                let span_key = format!("{key}_{slot}");
                if let Some(sp) = self
                    .buff_spans
                    .iter_mut()
                    .rev()
                    .find(|sp| sp.key == span_key && sp.end_combat_ms >= now)
                {
                    sp.value = value;
                    if until > sp.end_combat_ms {
                        sp.end_combat_ms = until;
                        sp.end_elapsed_ms = elapsed_now + (until - now);
                    }
                }
            }
            BuffUpserted {
                ref request,
                operator,
                independent,
                value: eff_value,
            } => self.upsert_buff_span(
                owner_fslot,
                clock,
                request,
                operator,
                independent,
                eff_value,
            ),
            BuffClosed { key, owner } => self.close_buff_span(key, owner, clock),
            CorrosionApplied {
                until,
                initial_shred,
            } => self.record_corrosion(clock, slot, until, initial_shred),
            CorrosionCleared => self.close_buff_span("status_corrupt", None, clock),
            TacticalItemTriggered(ref item) => self.tactical_item_events.push(item.clone()),
            LinkGained { stacks, until } => {
                if let Some(i) = idx {
                    self.step_buckets[i].grants_link = true;
                }
                self.close_buff_span("link", None, clock);
                self.buff_spans.push(BuffCoverageSpan {
                    key: format!("link_{}", clock.combat_ms),
                    buff_key: "link".to_owned(),
                    category: BuffCategory::Buff,
                    damage_window_end: None,
                    scope: BuffScope::Team,
                    stat: BuffStatKind::Link,
                    owner_slot: Some(slot),
                    element: None,
                    elem_filter: ElemFilter::All,
                    target: BuffTarget::AllAllies,
                    value: f64::from(stacks),
                    start_elapsed_ms: clock.elapsed_ms,
                    end_elapsed_ms: clock.elapsed_ms + (until - clock.combat_ms),
                    start_combat_ms: clock.combat_ms,
                    end_combat_ms: until,
                });
            }
            FieldClosed { key } => self.close_buff_span(key, None, clock),
            FieldOpened { key, until, plunge } => {
                self.close_buff_span(key, None, clock);
                self.last_field_program_index.retain(|(k, _)| *k != key);
                if let Some(i) = idx {
                    self.last_field_program_index.push((key, i));
                    if plunge {
                        self.step_buckets[i].opened_plunge_field =
                            Some((key, (until - now).min(u32::MAX as u64) as u32));
                    }
                }
                self.buff_spans.push(BuffCoverageSpan {
                    key: format!("field_{key}_{now}"),
                    buff_key: key.to_string(),
                    category: BuffCategory::Field,
                    damage_window_end: None,
                    scope: BuffScope::Team,
                    stat: BuffStatKind::Field,
                    owner_slot: Some(owner_fslot),
                    element: Some(elem),
                    elem_filter: ElemFilter::All,
                    target: BuffTarget::AllAllies,
                    value: 1.0,
                    start_elapsed_ms: elapsed_now,
                    end_elapsed_ms: elapsed_now + (until - now),
                    start_combat_ms: now,
                    end_combat_ms: until,
                });
            }
            PoolClosed | PoolOpened { .. } => {
                if let Some(sp) = self.buff_spans.iter_mut().rev().find(|s| {
                    s.category == BuffCategory::Pool
                        && s.owner_slot == Some(slot)
                        && s.end_combat_ms > now
                }) {
                    sp.damage_window_end = Some(DamageWindowEnd::Removal);
                    sp.end_combat_ms = now;
                    sp.end_elapsed_ms = elapsed_now;
                }
                if let PoolOpened { key, until, rate } = *change {
                    self.buff_spans.push(BuffCoverageSpan {
                        key: format!("pool_{owner_fslot}_{now}"),
                        buff_key: key.to_string(),
                        category: BuffCategory::Pool,
                        damage_window_end: Some(DamageWindowEnd::Expiry),
                        scope: BuffScope::Enemy,
                        stat: BuffStatKind::DamagePool,
                        owner_slot: Some(owner_fslot),
                        element: Some(elem),
                        elem_filter: ElemFilter::All,
                        target: BuffTarget::Enemy,
                        value: rate,
                        start_elapsed_ms: elapsed_now,
                        end_elapsed_ms: elapsed_now + (until - now),
                        start_combat_ms: now,
                        end_combat_ms: until,
                    });
                }
            }
            ReactionSeeded { ultimate }
            | SpRecovered { ultimate, .. }
            | ComboCdReduced { ultimate, .. } => {
                let source = if ultimate {
                    self.last_ult_program_index_by_slot[slot as usize].or(idx)
                } else {
                    idx
                };
                if let Some(i) = source {
                    let bucket = &mut self.step_buckets[i];
                    match *change {
                        ReactionSeeded { .. } => bucket.seeded_reaction = true,
                        SpRecovered { milli, .. } => bucket.sp_recovered_milli += milli,
                        ComboCdReduced { ms, .. } => {
                            bucket.combo_cd_reduced_ms = bucket
                                .combo_cd_reduced_ms
                                .saturating_add(ms.min(u32::MAX as u64) as u32)
                        }
                        _ => unreachable!(),
                    }
                }
            }
        }
    }

    fn shift_for_cinematic(&mut self, press: DualClock, add_el: u64) {
        let press_cb = press.combat_ms;
        for span in &mut self.controller_chains {
            if span.end_elapsed_ms > press.elapsed_ms {
                span.end_elapsed_ms += add_el;
            }
        }
        for sp in &mut self.buff_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
        for record in &mut self.cue_records {
            if record.release_combat_ms > press_cb {
                record.release_elapsed_ms += add_el;
            }
        }
        for sp in &mut self.actor_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
        for sp in &mut self.stance_spans {
            if sp.end_combat_ms > press_cb {
                sp.end_elapsed_ms += add_el;
            }
        }
    }

    fn resolve_link(&self, start: &StepStart, mut link: CueLinkageKind) -> CueLinkageKind {
        match &mut link {
            CueLinkageKind::FieldInteraction {
                field_key,
                field_program_index,
                ..
            } => {
                *field_program_index = self
                    .last_field_program_index
                    .iter()
                    .rev()
                    .find(|(key, _)| *key == field_key)
                    .map(|(_, i)| *i);
            }
            CueLinkageKind::DerivedFollowUp {
                parent_program_index,
                ..
            } => {
                let display = start.presentation;
                let expected = display.followup_parent_action;
                let mut prior =
                    self.cue_records.iter().enumerate().rev().filter(|(_, r)| {
                        r.resolved_slot == start.slot && r.blocked_reason.is_none()
                    });
                *parent_program_index = prior
                    .clone()
                    .find(|(_, r)| {
                        expected.is_none_or(|a| r.action == a)
                            && display
                                .followup_parent_form
                                .is_none_or(|form| r.form_id == form)
                    })
                    .or_else(|| prior.next())
                    .map(|(i, _)| i);
            }
            CueLinkageKind::ComboFromTrigger { .. } => {}
        }
        link
    }

    fn finish_step(
        &mut self,
        start: &StepStart,
        end: &StepEnd,
        squad: &[SquadSlotStatic],
        linkage: Option<CueLinkageKind>,
        details: bool,
    ) {
        let slot = start.slot;
        let operator_id = squad
            .iter()
            .find(|s| s.slot == slot)
            .map_or("", |s| s.operator_id);
        let mut display = start.presentation;
        let mut cue_hint_sec = None;
        if let Some(CueWaitKind::ExplicitHold { hold_kind }) = start.wait_reason {
            let key = match hold_kind {
                HoldKind::MaxStacks => "hold_max_stacks",
                HoldKind::PoolSettle => "hold_pool_settle",
                HoldKind::CustomDuration => "hold_custom_duration",
            };
            display = MovePresentation::new(
                key,
                "hold",
                if end.blocked_reason.is_none() {
                    "hold_duration"
                } else {
                    "hold_timeout"
                },
            );
            display.variant_key = Some(key);
            if end.blocked_reason.is_none() {
                cue_hint_sec =
                    Some((end.release.combat_ms - start.press.combat_ms) as f64 / 1000.0);
            }
        } else if end.blocked_reason.is_some() {
            if start.press_number.is_none() {
                display = if matches!(end.blocked_reason, Some(MoveBlockReason::HorizonExceeded)) {
                    MovePresentation::new("blocked_horizon", "hold", "blocked_horizon")
                } else {
                    MovePresentation::new(
                        "blocked_missing_operator",
                        "battle",
                        "blocked_missing_operator",
                    )
                };
                display.variant_key = Some(display.action_key);
            } else {
                display.icon_kind = match start.action {
                    InstructionActionKind::Battle => "battle",
                    InstructionActionKind::Combo => "combo",
                    InstructionActionKind::Ultimate
                        if start.action.is_derived_ult(start.form_id) =>
                    {
                        "ult_sub"
                    }
                    InstructionActionKind::Ultimate => "ult",
                    InstructionActionKind::Plunge => "plunge",
                    InstructionActionKind::Pickup => "attack",
                    InstructionActionKind::SwitchController => "switch_controller",
                    InstructionActionKind::Hold => "hold",
                };
                display.cue_hint_key = "blocked";
            }
        } else {
            let post_cin = start.press.elapsed_ms + u64::from(end.cinematic_ms);
            if end.cinematic_ms > 0 {
                self.shift_for_cinematic(start.press, u64::from(end.cinematic_ms));
                if details {
                    self.cinematic_spans.push(CinematicSpan {
                        slot,
                        operator_id: operator_id.into(),
                        action_key: display.action_key.into(),
                        start_elapsed_ms: start.press.elapsed_ms,
                        end_elapsed_ms: post_cin,
                        frozen_combat_ms: start.press.combat_ms,
                    });
                }
            }
            if start.action == InstructionActionKind::Ultimate
                && !start.action.is_derived_ult(start.form_id)
            {
                self.last_ult_program_index_by_slot[slot as usize] = Some(start.program_index);
            }
            if details {
                let actor = squad.iter().find(|s| s.slot == start.occupy_slot).unwrap();
                self.actor_spans.push(ActorActionSpan {
                    slot: actor.slot,
                    operator_id: actor.operator_id.into(),
                    program_index: Some(start.program_index),
                    press_number: start.press_number,
                    action: start.action,
                    action_key: display.action_key.into(),
                    is_off_field: start.is_off_field,
                    start_elapsed_ms: start.press.elapsed_ms,
                    end_elapsed_ms: end.release.elapsed_ms,
                    start_combat_ms: start.press.combat_ms,
                    end_combat_ms: end.release.combat_ms,
                });
            }
            let mut open = |kind, key: &str, ms: u32, takes_forced_control| {
                self.stance_spans.push(StanceWindowSpan {
                    slot,
                    operator_id: operator_id.into(),
                    kind,
                    stance_key: if details { key.into() } else { String::new() },
                    takes_forced_control,
                    source_program_index: Some(start.program_index),
                    start_elapsed_ms: post_cin,
                    end_elapsed_ms: post_cin + u64::from(ms),
                    start_combat_ms: start.press.combat_ms,
                    end_combat_ms: start.press.combat_ms + u64::from(ms),
                })
            };
            if let Some(meta) = display.opens_enhanced_stance_meta {
                open(
                    StanceWindowKind::EnhancedBasicStance,
                    meta.stance_key,
                    meta.duration_combat_ms,
                    meta.takes_forced_control,
                );
            }
            if let Some((key, _, ms)) = display.opens_aerial_volley {
                open(StanceWindowKind::AerialVolley, key, ms, false);
            }
            if let Some(ms) = display.channeled_duration_ms {
                open(
                    StanceWindowKind::ChanneledCast,
                    display.action_key,
                    ms,
                    false,
                );
            }
        }
        if start.action == InstructionActionKind::Combo && end.blocked_reason.is_none() {
            self.combo_prompt_closed(slot);
        }
        let combo_source_slot = match &linkage {
            Some(CueLinkageKind::ComboFromTrigger { source_slot, .. }) => *source_slot,
            _ => None,
        };
        self.cue_records.push(ExecutedCueRecord {
            press_number: start.press_number,
            resolved_slot: slot,
            operator_id: operator_id.into(),
            action: start.action,
            display,
            form_id: start.form_id.unwrap_or_default(),
            cue_hint_sec,
            footwork_ms: start.footwork_ms,
            is_off_field: start.is_off_field,
            combo_source_slot,
            wait_started_elapsed_ms: start.wait_start.elapsed_ms,
            wait_started_combat_ms: start.wait_start.combat_ms,
            wait_controller_slot: start.wait_controller_slot,
            wait_reason: start.wait_reason.clone(),
            wait_chains: WaitChainCounts::default(),
            linkage,
            consumed_link_stacks: start.consumed_link_stacks,
            controller_slot_at_press: start.controller_slot,
            controller_slot_after: end.controller_slot,
            active_stance_owner_slot: end.active_stance_owner_slot,
            press_elapsed_ms: start.press.elapsed_ms,
            press_combat_ms: start.press.combat_ms,
            release_elapsed_ms: end.release.elapsed_ms,
            release_combat_ms: end.release.combat_ms,
            cinematic_ms: end.cinematic_ms,
            sp_before: start.sp_before,
            sp_after: end.sp_after,
            sp_cost: start.sp_cost,
            sp_delta: if start.action == InstructionActionKind::Hold {
                end.sp_after - start.sp_before
            } else {
                -start.sp_cost
            },
            ult_pct_after: end.ult_pct_after,
            enemy_badges: end.enemy_badges.clone(),
            covered_buffs: end.covered_buffs.clone(),
            blocked_reason: end.blocked_reason.clone(),
        });
    }

    fn snapshot(&mut self, s: &StepSnapshot) {
        let i = s.program_index;
        if let Some(rec) = self.cue_records.get(i) {
            let b = &mut self.step_buckets[i];
            b.hud_badges = s
                .badges
                .iter()
                .filter(|badge| badge.slot == rec.resolved_slot)
                .cloned()
                .collect();
            b.secondary_summary = s.secondary_summary.clone();
            b.squad_health_shields = s.squad_health_shields;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn combo_prompt_opened(
        &mut self,
        slot: u8,
        trigger_key: &'static str,
        source_slot: Option<u8>,
        source_program_index: Option<usize>,
        causal_fact_key: Option<&'static str>,
        controller_slot: u8,
        clock: DualClock,
        ready_combat_ms: u64,
        expires_combat_ms: u64,
    ) {
        let idx = usize::from(slot);
        if let Some(active_idx) = self.active_prompt_span.get(idx).copied().flatten()
            && let Some(last) = self.combo_prompt_spans.get_mut(active_idx)
            && last.expires_combat_ms > clock.combat_ms
            && last.trigger_key == trigger_key
            && expires_combat_ms <= last.expires_combat_ms.saturating_add(180)
        {
            last.expires_combat_ms = last.expires_combat_ms.max(expires_combat_ms);
            last.ready_combat_ms = last.ready_combat_ms.min(ready_combat_ms);
            if source_slot.is_some() {
                last.source_slot = source_slot;
            }
            if source_program_index.is_some() {
                last.source_program_index = source_program_index;
            }
            if let Some(k) = causal_fact_key {
                last.causal_fact_key = Some(k.to_string());
            }
            return;
        }
        let next_idx = self.combo_prompt_spans.len();
        self.combo_prompt_spans.push(ComboPromptSpan {
            slot,
            trigger_key: trigger_key.to_string(),
            source_slot,
            source_program_index,
            causal_fact_key: causal_fact_key.map(str::to_string),
            controller_slot,
            opened_elapsed_ms: clock.elapsed_ms,
            opened_combat_ms: clock.combat_ms,
            ready_combat_ms,
            expires_combat_ms,
        });
        if let Some(slot_ref) = self.active_prompt_span.get_mut(idx) {
            *slot_ref = Some(next_idx);
        }
    }

    fn combo_prompt_ready_updated(&mut self, slot: u8, ready_combat_ms: u64) {
        if let Some(active_idx) = self
            .active_prompt_span
            .get(usize::from(slot))
            .copied()
            .flatten()
            && let Some(last) = self.combo_prompt_spans.get_mut(active_idx)
        {
            last.ready_combat_ms = last.ready_combat_ms.min(ready_combat_ms);
        }
    }

    fn combo_prompt_closed(&mut self, slot: u8) {
        if let Some(slot_ref) = self.active_prompt_span.get_mut(usize::from(slot)) {
            *slot_ref = None;
        }
    }

    fn finalize_wait_chains(&mut self, aerial_sources: &[(usize, Option<usize>)]) {
        for (idx, rec) in self.cue_records.iter_mut().enumerate() {
            if rec.wait_reason.is_none() {
                continue;
            }
            let wait_combat_ms = rec
                .press_combat_ms
                .saturating_sub(rec.wait_started_combat_ms);
            let wait_elapsed_ms = rec
                .press_elapsed_ms
                .saturating_sub(rec.wait_started_elapsed_ms);
            if wait_combat_ms == 0 && wait_elapsed_ms == 0 {
                continue;
            }
            let mut counts = WaitChainCounts::default();
            for (k, ch) in self.controller_chains.iter().enumerate() {
                if ch.hit_combat_ms <= rec.wait_started_combat_ms
                    || ch.hit_combat_ms > rec.press_combat_ms
                {
                    continue;
                }
                if ch.triggered_by_slot.is_some() {
                    continue;
                }
                if ch.is_aerial {
                    let src_prog = aerial_sources
                        .binary_search_by_key(&k, |&(ci, _)| ci)
                        .ok()
                        .and_then(|pos| aerial_sources[pos].1);
                    if ch.slot != rec.wait_controller_slot || src_prog.is_some_and(|p| p + 1 < idx)
                    {
                        continue;
                    }
                    if ch.damage > 0.0 && counts.aerial_attacks < 5 {
                        counts.aerial_attacks = counts.aerial_attacks.saturating_add(1);
                        if ch.is_final_strike {
                            counts.final_strikes = counts.final_strikes.saturating_add(1);
                        }
                    }
                } else if ch.slot == rec.wait_controller_slot {
                    if ch.is_finisher {
                        counts.had_finisher = true;
                    } else if ch.damage > 0.0 {
                        if ch.is_enhanced_form {
                            counts.enhanced_attacks = counts.enhanced_attacks.saturating_add(1);
                        } else {
                            counts.basic_stages = counts.basic_stages.saturating_add(1);
                        }
                        if ch.is_final_strike {
                            counts.final_strikes = counts.final_strikes.saturating_add(1);
                        }
                    }
                }
            }
            rec.wait_chains = counts;
        }
    }

    fn finalize_aerial_volleys(&mut self, aerial_sources: &[(usize, Option<usize>)]) {
        for (idx, rec) in self.cue_records.iter().enumerate() {
            if rec.blocked_reason.is_some() {
                continue;
            }
            let Some((_, max_shots, duration_combat_ms)) = rec.display.opens_aerial_volley else {
                continue;
            };
            let span_idx = self.stance_spans.iter().position(|sp| {
                sp.source_program_index == Some(idx) && sp.kind == StanceWindowKind::AerialVolley
            });
            let mut shots_fired = 0u8;
            let mut ended_with_controller_heavy = false;
            let mut first_shot: Option<(u64, u64, u64)> = None;
            let mut last_shot: Option<(u64, u64)> = None;
            for &(chain_idx, src_prog) in aerial_sources {
                if src_prog != Some(idx) {
                    continue;
                }
                let ch = &self.controller_chains[chain_idx];
                if ch.slot == rec.resolved_slot && ch.is_aerial {
                    shots_fired = shots_fired.saturating_add(1);
                    if ch.is_final_strike {
                        ended_with_controller_heavy = true;
                    }
                    let shot_dur = ch
                        .end_elapsed_ms
                        .saturating_sub(ch.start_elapsed_ms)
                        .max(380);
                    if first_shot.is_none() {
                        first_shot = Some((ch.hit_combat_ms, ch.hit_elapsed_ms, shot_dur));
                    }
                    last_shot = Some((ch.hit_combat_ms, ch.hit_elapsed_ms));
                }
            }
            if shots_fired == 0 {
                if let Some(sp) = span_idx.and_then(|i| self.stance_spans.get_mut(i)) {
                    sp.end_combat_ms = sp.start_combat_ms;
                    sp.end_elapsed_ms = sp.start_elapsed_ms;
                }
                continue;
            }
            let (first_cb, first_el, first_dur) =
                first_shot.unwrap_or((rec.press_combat_ms, rec.press_elapsed_ms, 380));
            let (last_cb, last_el) = last_shot.unwrap_or((first_cb, first_el));
            let start_cb = first_cb.saturating_sub(first_dur).max(rec.press_combat_ms);
            let start_el = first_el.saturating_sub(first_dur).max(rec.press_elapsed_ms);
            let end_cb = last_cb.max(start_cb);
            let end_el = last_el.max(start_el);
            if let Some(sp) = span_idx.and_then(|i| self.stance_spans.get_mut(i)) {
                sp.start_combat_ms = start_cb;
                sp.end_combat_ms = end_cb;
                sp.start_elapsed_ms = start_el;
                sp.end_elapsed_ms = end_el;
            }
            let actual_duration_combat_ms =
                (end_cb - start_cb).min(u64::from(duration_combat_ms)) as u32;
            self.step_buckets[idx].aerial_volley = Some(AerialVolleySummary {
                shots_fired: shots_fired.min(max_shots),
                ended_with_controller_heavy,
                actual_duration_combat_ms,
            });
        }
    }
}

/// Consume events in settlement order. Only the projected spans are extended
/// when a later cinematic freezes the combat clock.
pub fn project_events(
    log: &EventLogSink,
    squad: &[SquadSlotStatic],
    program_len: usize,
    end: DualClock,
) -> ProjectedTrace {
    let mut trace = ProjectedTrace {
        cue_records: Vec::with_capacity(program_len),
        step_buckets: vec![StepDamageBucket::default(); program_len],
        ..Default::default()
    };
    let member = |slot: u8| squad.iter().find(|s| s.slot == slot).unwrap();
    let mut current = None;
    let mut press = None;
    let mut linkage = None;
    let mut aerial_sources: Vec<(usize, Option<usize>)> = Vec::new();
    for event in &log.events {
        match *event {
            SimEvent::StepStarted(ref start) => {
                current = Some(start.program_index);
                press = Some(start.as_ref());
            }
            SimEvent::StepFinished(ref finish) => {
                let start = press.take().unwrap();
                debug_assert_eq!(start.program_index, finish.program_index);
                trace.finish_step(
                    start,
                    finish,
                    squad,
                    linkage.take(),
                    log.include_step_details,
                );
            }
            SimEvent::CausalLinkRecorded {
                consumer_program_index,
                ref kind,
            } => {
                let start = press.unwrap();
                debug_assert_eq!(start.program_index, consumer_program_index);
                linkage = Some(trace.resolve_link(start, kind.clone()));
            }
            SimEvent::ComboPromptOpened {
                slot,
                trigger_key,
                source_slot,
                source_program_index,
                causal_fact_key,
                controller_slot,
                clock,
                ready_combat_ms,
                expires_combat_ms,
            } => trace.combo_prompt_opened(
                slot,
                trigger_key,
                source_slot,
                source_program_index,
                causal_fact_key,
                controller_slot,
                clock,
                ready_combat_ms,
                expires_combat_ms,
            ),
            SimEvent::ComboPromptReadyUpdated {
                slot,
                ready_combat_ms,
            } => trace.combo_prompt_ready_updated(slot, ready_combat_ms),
            SimEvent::ComboPromptClosed { slot } => trace.combo_prompt_closed(slot),
            SimEvent::StepStateSnapshot(ref snapshot) => trace.snapshot(snapshot),
            SimEvent::DefenseAndSupport {
                program_index,
                slot,
                clock,
                kind,
            } => {
                if (log.include_step_details
                    || matches!(kind, DefenseSupportKind::CounterTriggered))
                    && let Some(i) = program_index.or(current)
                {
                    trace.step_buckets[i]
                        .defense_events
                        .push(StepDefenseSupportEvent {
                            slot,
                            combat_ms: clock.combat_ms,
                            elapsed_ms: clock.elapsed_ms,
                            kind,
                        });
                }
            }
            SimEvent::ControllerChanged {
                program_index,
                from_slot,
                to_slot,
                kind,
                clock,
                forced_until_ms,
            } => {
                if from_slot != to_slot
                    || trace
                        .controller_spans
                        .last()
                        .is_none_or(|sp| sp.kind != kind)
                {
                    trace.record_controller_transition(
                        to_slot,
                        member(to_slot).operator_id,
                        kind,
                        program_index.or_else(|| {
                            forced_until_ms
                                .and(trace.last_ult_program_index_by_slot[to_slot as usize])
                        }),
                        clock,
                    );
                }
                if let Some(until) = forced_until_ms
                    && let Some(sp) = trace.stance_spans.iter_mut().rev().find(|s| {
                        s.slot == to_slot
                            && s.kind == StanceWindowKind::EnhancedBasicStance
                            && until > s.end_combat_ms
                    })
                {
                    sp.end_elapsed_ms += until - sp.end_combat_ms;
                    sp.end_combat_ms = until;
                }
            }
            SimEvent::BasicStageResolved {
                program_index,
                slot,
                stage_index,
                total_stages,
                is_final_strike,
                is_enhanced,
                is_finisher,
                is_aerial,
                triggered_by_slot,
                damage,
                start_elapsed_ms,
                end_elapsed_ms,
                hit,
            } => {
                if is_aerial
                    && trace.controller_chains.last().is_some_and(|c| {
                        c.is_aerial
                            && c.slot == slot
                            && c.hit_combat_ms == hit.combat_ms
                            && c.stage_index == stage_index
                    })
                {
                    continue;
                }
                if is_aerial {
                    aerial_sources.push((trace.controller_chains.len(), program_index));
                }
                trace.controller_chains.push(ChainStageSpan {
                    slot,
                    operator_id: member(slot).operator_id.into(),
                    stage_index,
                    total_stages,
                    is_final_strike,
                    is_enhanced_form: is_enhanced,
                    is_finisher,
                    is_aerial,
                    triggered_by_slot,
                    damage,
                    start_elapsed_ms,
                    end_elapsed_ms,
                    hit_combat_ms: hit.combat_ms,
                    hit_elapsed_ms: hit.elapsed_ms,
                });
            }
            SimEvent::TargetStatusChanged {
                program_index,
                slot,
                clock,
                ref change,
            } => {
                trace.status(
                    slot,
                    member(slot).panel.report.element,
                    clock,
                    program_index,
                    change,
                );
            }
            SimEvent::HitDealt {
                program_index,
                press_slot,
                slot,
                hit_key,
                elem,
                kind,
                is_anchor_hit,
                is_final_strike,
                clock,
                damage,
                ref active_coverages,
                breakdown_idx,
            } => {
                let is_reaction = matches!(
                    kind,
                    HitEventKind::ArtsReaction | HitEventKind::PhysReaction
                );
                let operator_id = member(slot).operator_id;
                trace.hits.push(HitTickReport {
                    elapsed_ms: clock.elapsed_ms,
                    combat_ms: clock.combat_ms,
                    slot,
                    operator_id: operator_id.into(),
                    program_index,
                    hit_key: hit_key.into(),
                    element: elem,
                    damage,
                    is_anchor_hit,
                    is_final_strike,
                    is_reaction,
                    is_fixed_true_dmg: kind == HitEventKind::FixedTrue,
                    active_coverages: active_coverages.clone(),
                    missed_coverages: Vec::new(),
                });
                if let Some(i) = program_index {
                    let b = &mut trace.step_buckets[i];
                    let breakdown = || breakdown_idx.map(|i| log.breakdowns[i as usize].clone());
                    if is_reaction {
                        b.reaction += damage;
                        if damage > b.reaction_max_hit {
                            b.reaction_max_hit = damage;
                            b.reaction_breakdown = breakdown();
                        }
                    } else if press_slot == Some(slot) {
                        b.direct += damage;
                        if breakdown_idx.is_some() && damage > b.primary_max_hit {
                            b.primary_max_hit = damage;
                            b.primary_breakdown = breakdown();
                        }
                    } else {
                        b.follow_up += damage;
                        b.follow_up_operator_id
                            .get_or_insert_with(|| operator_id.into());
                    }
                }
            }
        }
    }
    trace.finalize_controller_spans(end);
    trace
        .combo_prompt_spans
        .retain(|s| s.ready_combat_ms < s.expires_combat_ms);
    for sp in &mut trace.stance_spans {
        if sp.end_combat_ms > end.combat_ms {
            sp.end_combat_ms = end.combat_ms;
            sp.end_elapsed_ms = sp.end_elapsed_ms.min(end.elapsed_ms);
        }
    }
    trace.finalize_wait_chains(&aerial_sources);
    trace.finalize_aerial_volleys(&aerial_sources);
    trace
        .stance_spans
        .retain(|s| s.end_combat_ms > s.start_combat_ms);
    trace
}
