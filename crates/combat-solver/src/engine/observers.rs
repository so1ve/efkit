use super::clock::DualClock;
use super::damage::SlotDamageSensitivity;
use super::types::{BuffRequest, MovePresentation};
use crate::api::*;
use crate::rules::StateTags;

/// Attribution is local to an effect batch, including nested reactions.
#[derive(Clone, Copy, Default)]
pub struct Source {
    pub program_index: Option<usize>,
    pub press_slot: Option<u8>,
}

pub trait SimSink {
    const ENABLED: bool;
    const SENSITIVITY: bool = false;
    fn on_cast(&mut self, _tags_at_press: StateTags, _combo_source: Option<usize>) {}
    fn emit(&mut self, _event: SimEvent) {}
    fn wants_step_details(&self) -> bool {
        false
    }
    fn sensitivity_mut(&mut self) -> Option<&mut [SlotDamageSensitivity; 4]> {
        None
    }
    fn push_breakdown(&mut self, _value: DamageBreakdownReport) -> u32 {
        unreachable!()
    }
    fn source(&self) -> Source {
        Source::default()
    }
    fn replace_source(&mut self, _source: Source) -> Source {
        Source::default()
    }
    fn remember_burning(&mut self) {}
    fn burning_source(&self) -> Option<usize> {
        None
    }
    fn status(&mut self, clock: DualClock, slot: u8, change: StatusChangeKind) {
        if Self::ENABLED {
            self.emit(SimEvent::TargetStatusChanged {
                program_index: self.source().program_index,
                clock,
                slot,
                change,
            });
        }
    }
    fn defense(&mut self, clock: DualClock, slot: u8, kind: DefenseSupportKind) {
        if Self::ENABLED {
            self.emit(SimEvent::DefenseAndSupport {
                program_index: self.source().program_index,
                clock,
                slot,
                kind,
            });
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct NoopSink;
impl SimSink for NoopSink {
    const ENABLED: bool = false;
}

pub struct SensitivitySink<'a>(pub &'a mut [SlotDamageSensitivity; 4]);
impl SimSink for SensitivitySink<'_> {
    const ENABLED: bool = false;
    const SENSITIVITY: bool = true;
    fn sensitivity_mut(&mut self) -> Option<&mut [SlotDamageSensitivity; 4]> {
        Some(self.0)
    }
}

#[derive(Default)]
pub struct EventLogSink {
    pub events: Vec<SimEvent>,
    pub breakdowns: Vec<DamageBreakdownReport>,
    pub include_step_details: bool,
    source: Source,
    burning_program_index: Option<usize>,
}

impl EventLogSink {
    pub fn new(include_step_details: bool) -> Self {
        Self {
            include_step_details,
            ..Self::default()
        }
    }
}

impl SimSink for EventLogSink {
    const ENABLED: bool = true;
    fn emit(&mut self, event: SimEvent) {
        self.events.push(event);
    }
    fn wants_step_details(&self) -> bool {
        self.include_step_details
    }
    fn source(&self) -> Source {
        self.source
    }
    fn replace_source(&mut self, source: Source) -> Source {
        std::mem::replace(&mut self.source, source)
    }
    fn remember_burning(&mut self) {
        self.burning_program_index = self.source.program_index;
    }
    fn burning_source(&self) -> Option<usize> {
        self.burning_program_index
    }
    fn push_breakdown(&mut self, value: DamageBreakdownReport) -> u32 {
        let idx = self.breakdowns.len() as u32;
        self.breakdowns.push(value);
        idx
    }
}

pub struct StepStart {
    pub program_index: usize,
    pub press_number: Option<u32>,
    pub slot: u8,
    pub action: InstructionActionKind,
    pub form_id: Option<&'static str>,
    pub presentation: MovePresentation,
    pub wait_start: DualClock,
    pub wait_controller_slot: u8,
    pub wait_reason: Option<CueWaitKind>,
    pub press: DualClock,
    pub sp_before: f64,
    pub sp_cost: f64,
    pub is_off_field: bool,
    pub controller_slot: u8,
    pub consumed_link_stacks: u8,
    pub occupy_slot: u8,
    pub footwork_ms: Option<u32>,
}

pub struct StepEnd {
    pub program_index: usize,
    pub release: DualClock,
    pub cinematic_ms: u32,
    pub sp_after: f64,
    pub ult_pct_after: [f64; 4],
    pub controller_slot: u8,
    pub active_stance_owner_slot: Option<u8>,
    pub blocked_reason: Option<MoveBlockReason>,
    pub covered_buffs: Vec<String>,
    pub enemy_badges: Vec<EnemyBadgeEntry>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HitEventKind {
    Direct,
    ArtsReaction,
    PhysReaction,
    FixedTrue,
}

pub enum StatusChangeKind {
    BuffUpserted {
        request: BuffRequest,
        operator: bool,
        independent: Option<u8>,
        value: f64,
    },
    BuffRecalculated {
        key: &'static str,
        value: f64,
        until: u64,
    },
    BuffClosed {
        key: &'static str,
        owner: Option<u8>,
    },
    LinkGained {
        stacks: u8,
        until: u64,
    },
    FieldOpened {
        key: &'static str,
        until: u64,
        plunge: bool,
    },
    FieldClosed {
        key: &'static str,
    },
    PoolOpened {
        key: &'static str,
        until: u64,
        rate: f64,
    },
    PoolClosed,
    CorrosionApplied {
        until: u64,
        initial_shred: f64,
    },
    CorrosionCleared,
    ReactionSeeded {
        ultimate: bool,
    },
    SpRecovered {
        milli: i64,
        ultimate: bool,
    },
    ComboCdReduced {
        ms: u64,
        ultimate: bool,
    },
    TacticalItemTriggered(TacticalItemTriggerReport),
}

pub enum SimEvent {
    StepStarted(Box<StepStart>),
    StepFinished(Box<StepEnd>),
    BasicStageResolved {
        program_index: Option<usize>,
        slot: u8,
        stage_index: u8,
        total_stages: u8,
        is_final_strike: bool,
        is_enhanced: bool,
        is_finisher: bool,
        is_aerial: bool,
        triggered_by_slot: Option<u8>,
        damage: f64,
        start_elapsed_ms: u64,
        end_elapsed_ms: u64,
        hit: DualClock,
    },
    HitDealt {
        program_index: Option<usize>,
        press_slot: Option<u8>,
        slot: u8,
        hit_key: &'static str,
        elem: Elem,
        kind: HitEventKind,
        is_anchor_hit: bool,
        is_final_strike: bool,
        clock: DualClock,
        damage: f64,
        active_coverages: Vec<String>,
        breakdown_idx: Option<u32>,
    },
    TargetStatusChanged {
        program_index: Option<usize>,
        slot: u8,
        clock: DualClock,
        change: StatusChangeKind,
    },
    CausalLinkRecorded {
        consumer_program_index: usize,
        kind: CueLinkageKind,
    },
    DefenseAndSupport {
        program_index: Option<usize>,
        slot: u8,
        clock: DualClock,
        kind: DefenseSupportKind,
    },
    ControllerChanged {
        program_index: Option<usize>,
        from_slot: u8,
        to_slot: u8,
        kind: ControllerSpanKind,
        clock: DualClock,
        forced_until_ms: Option<u64>,
    },
    ComboPromptOpened {
        slot: u8,
        trigger_key: &'static str,
        source_slot: Option<u8>,
        source_program_index: Option<usize>,
        causal_fact_key: Option<&'static str>,
        controller_slot: u8,
        clock: DualClock,
        ready_combat_ms: u64,
        expires_combat_ms: u64,
    },
    ComboPromptReadyUpdated {
        slot: u8,
        ready_combat_ms: u64,
    },
    ComboPromptClosed {
        slot: u8,
    },
    StepStateSnapshot(Box<StepSnapshot>),
}

pub struct StepSnapshot {
    pub program_index: usize,
    pub badges: Vec<HudBadgeSpec>,
    pub secondary_summary: Option<SecondaryTargetSummary>,
    pub squad_health_shields: Option<[SlotHealthShieldSnap; 4]>,
}
