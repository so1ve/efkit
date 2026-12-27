use crate::combat::api::{
    ActorActionSpan, BuffCoverageSpan, ChainStageSpan, CinematicSpan, ControllerSpanKind,
    ControllerSpanReport, CueLinkageKind, CueWaitKind, DamageBreakdownReport, DamageWindowEnd,
    Elem, EnemyBadgeEntry, HitTickReport, HudKeyframe, InstructionActionKind, MoveBlockReason,
    StanceWindowSpan, TacticalItemTriggerReport,
};
use crate::combat::equipment::SlotDamageSensitivity;
use crate::combat::operators::StanceMetadata;

#[derive(Clone, Copy, Debug)]
pub enum PendingPlayerOpSpec {
    EnhancedStance {
        meta: StanceMetadata,
        span_idx: usize,
    },
    AerialVolley {
        window_key: &'static str,
        max_shots: u8,
        duration_combat_ms: u32,
        span_idx: usize,
    },
    ChanneledCast {
        duration_combat_ms: u32,
    },
    FinalStrikeCounter {
        window_key: &'static str,
        required_final_strikes: u8,
        window_combat_ms: u32,
    },
    ManualSwitch {
        from_slot: u8,
        to_slot: u8,
    },
    GroundPickup {
        controller_slot: u8,
        footwork_ms: u32,
    },
    GuardCounter {
        window_combat_ms: u32,
    },
}

#[derive(Clone, Debug)]
pub struct ExecutedCueRecord {
    pub press_number: Option<u32>,
    pub resolved_slot: u8,
    pub operator_id: String,
    pub action: InstructionActionKind,
    pub action_key: String,
    pub variant_key: Option<String>,
    pub form_id: String,
    pub icon_kind: String,
    pub cue_hint_key: String,
    pub cue_hint_sec: Option<f64>,
    pub visual_tag: String,
    pub elem_hint: Option<Elem>,
    pub is_off_field: bool,
    pub combo_source_slot: Option<u8>,
    pub wait_started_elapsed_ms: u64,
    pub wait_started_combat_ms: u64,
    pub wait_controller_slot: u8,
    pub wait_reason: Option<CueWaitKind>,
    pub linkage: Option<CueLinkageKind>,
    pub pending_player_op: Option<PendingPlayerOpSpec>,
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
}

#[derive(Clone, Debug, Default)]
pub struct TraceSink {
    pub audit_only: bool,
    pub active_program_index: Option<usize>,
    pub burning_program_index: Option<usize>,
    pub active_press_slot: Option<u8>,
    pub last_ult_program_index_by_slot: [Option<usize>; 4],
    pub last_field_program_index: Vec<(&'static str, usize)>,
    pub cue_records: Vec<ExecutedCueRecord>,
    pub step_buckets: Vec<StepDamageBucket>,
    pub controller_chains: Vec<ChainStageSpan>,
    pub chain_source_program: Vec<Option<usize>>,
    pub actor_spans: Vec<ActorActionSpan>,
    pub cinematic_spans: Vec<CinematicSpan>,
    pub hits: Vec<HitTickReport>,
    pub buff_spans: Vec<BuffCoverageSpan>,
    pub hud_keyframes: Vec<HudKeyframe>,
    pub tactical_item_events: Vec<TacticalItemTriggerReport>,
    pub controller_spans: Vec<ControllerSpanReport>,
    pub stance_spans: Vec<StanceWindowSpan>,
}

impl TraceSink {
    pub fn record_controller_transition(
        &mut self,
        slot: u8,
        operator_id: &str,
        kind: ControllerSpanKind,
        source_program_index: Option<usize>,
        clock: super::clock::DualClock,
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

    pub fn finalize_controller_spans(&mut self, clock: super::clock::DualClock) {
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
    pub fn record_corrosion(
        &mut self,
        clock: super::clock::DualClock,
        owner: u8,
        until: u64,
        initial_shred: f64,
    ) {
        use crate::combat::api::{BuffCategory, BuffScope, BuffStatKind};
        use crate::combat::operators::{BuffTarget, ElemFilter};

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

    pub fn close_buff_span(
        &mut self,
        key: &str,
        owner: Option<u8>,
        clock: super::clock::DualClock,
    ) {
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

    pub fn with_program_len(program_len: usize) -> Self {
        let mut step_buckets = Vec::with_capacity(program_len);
        step_buckets.resize_with(program_len, StepDamageBucket::default);
        Self {
            cue_records: Vec::with_capacity(program_len),
            step_buckets,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct SimObservers<'a> {
    pub trace: Option<&'a mut TraceSink>,
    pub sensitivity: Option<&'a mut [SlotDamageSensitivity; 4]>,
}

impl<'a> SimObservers<'a> {
    #[inline]
    pub fn none() -> Self {
        Self {
            trace: None,
            sensitivity: None,
        }
    }

    #[inline]
    pub fn with_trace(trace: &'a mut TraceSink) -> Self {
        Self {
            trace: Some(trace),
            sensitivity: None,
        }
    }

    #[inline]
    pub fn with_sensitivity(sensitivity: &'a mut [SlotDamageSensitivity; 4]) -> Self {
        Self {
            trace: None,
            sensitivity: Some(sensitivity),
        }
    }

    #[inline]
    pub fn trace_enabled(&self) -> bool {
        self.trace.is_some()
    }

    #[inline]
    pub fn active_program_index(&self) -> Option<usize> {
        self.trace.as_deref().and_then(|t| t.active_program_index)
    }

    #[inline]
    pub fn active_press_slot(&self) -> Option<u8> {
        self.trace.as_deref().and_then(|t| t.active_press_slot)
    }

    #[inline]
    pub fn trace_mut(&mut self) -> Option<&mut TraceSink> {
        self.trace.as_deref_mut()
    }
}
