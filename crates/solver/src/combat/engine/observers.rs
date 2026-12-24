use crate::combat::api::{
    ActorActionSpan, BuffCoverageSpan, ChainStageSpan, CinematicSpan, DamageBreakdownReport,
    DamageWindowEnd, Elem, EnemyBadgeEntry, HitTickReport, HudKeyframe, MoveBlockReason,
    TacticalItemTriggerReport,
};
use crate::combat::equipment::SlotDamageSensitivity;

#[derive(Clone, Debug)]
pub struct ExecutedCueRecord {
    pub press_number: Option<u32>,
    pub resolved_slot: u8,
    pub operator_id: String,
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
}

#[derive(Clone, Debug, Default)]
pub struct TraceSink {
    pub audit_only: bool,
    pub active_program_index: Option<usize>,
    pub burning_program_index: Option<usize>,
    pub active_press_slot: Option<u8>,
    pub cue_records: Vec<ExecutedCueRecord>,
    pub step_buckets: Vec<StepDamageBucket>,
    pub controller_chains: Vec<ChainStageSpan>,
    pub actor_spans: Vec<ActorActionSpan>,
    pub cinematic_spans: Vec<CinematicSpan>,
    pub hits: Vec<HitTickReport>,
    pub buff_spans: Vec<BuffCoverageSpan>,
    pub hud_keyframes: Vec<HudKeyframe>,
    pub tactical_item_events: Vec<TacticalItemTriggerReport>,
}

impl TraceSink {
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
