mod clues;
mod facility;
mod mood_trace;

use crate::mask::round_scaled;
use crate::types::{
    Category, DijiangGoalKey, FacilityLevels, GrowAllocation, GrowGradeKey, GrowOutputItem,
    MfgKind, ProductionSummary, RoomKey, RoomResult, TimelineSegment,
};

pub(crate) use clues::{
    evaluate_clue_distribution, fast_clue_score_from_sigs, resolve_clue_weights,
};
pub(crate) use facility::{
    AssistPlanInternal, RoomSchedule, SimOutcome, SimScratch, assist_to_result, build_assist_plan,
    crew_stats_mask, op_bonus_for_room, op_mood_down_for_room, shift_assist_avg_mood,
    shift_work_upper_bound, simulate_facility, simulate_facility_with_scratch,
};
pub(crate) use mood_trace::{trace_center_mood_curves, trace_facility_mood_curves};

const REC_BASE: f64 = 0.12;
pub(super) const COST_BASE: f64 = 0.072;
pub(super) const HEAD: f64 = 0.40;
const CENTER_CAP: f64 = 1.0 / COST_BASE; // 13.888888... hours
pub(crate) const ASSIST_MOOD: f64 = 0.30;
pub(crate) const EPS: f64 = 1e-9;

const PROGRESS_PER_HOUR: f64 = 100.0 * 3600.0; // 360,000
pub(super) const CLUE_HOURS_PER_UNIT: f64 = 8_800_000.0 / PROGRESS_PER_HOUR; // 24.444444...
const EXP_PER_SANITY: f64 = 170_000.0 / 80.0; // 2125.0

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RoomKind {
    Guest,
    Mfg1,
    Mfg2,
    Grow,
}

#[derive(Debug, Clone)]
pub(crate) struct RoomSpec {
    pub kind: RoomKind,
    pub key: RoomKey,
    pub category: Category,
    pub level: u8,
    pub slots: u8,
    /// Weights for sub-kinds:
    /// - Guest: [1.0, 0.0, 0.0]
    /// - Mfg:   [1.0, 0.0, 0.0] (either OpExp or WpExp)
    /// - Grow:  [crystal_slots, fungus_slots, mineral_slots]
    pub weights: [f64; 3],
    pub num_kinds: usize,
}

impl RoomSpec {
    pub(crate) fn total_weight(&self) -> f64 {
        self.weights[0] + self.weights[1] + self.weights[2]
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Timeline {
    pub h_center: u8,
    pub u_a: f64,
    pub u_b: f64,
    pub segs: Vec<TimelineSegment>,
    /// cum[h] = integral from 0 to h of recovery_rate dt, for h in 0..=24
    pub cum: [f64; 25],
}

impl Timeline {
    pub(crate) fn build(h_center: u8, u_a: f64, u_b: f64) -> Self {
        let h = h_center as f64;
        let mut segs = Vec::with_capacity(4);
        let mut push = |t0: f64, t1: f64, u: f64| {
            if t1 > t0 + EPS {
                segs.push(TimelineSegment {
                    t0,
                    t1,
                    recovery_bonus: u,
                    recovery_rate: REC_BASE * (1.0 + u),
                });
            }
        };
        let a1 = h.min(CENTER_CAP);
        push(0.0, a1, u_a);
        if h > a1 + EPS {
            push(a1, h, 0.0);
        }
        let b_len = 24.0 - h;
        let b1 = b_len.min(CENTER_CAP);
        push(h, h + b1, u_b);
        if b_len > b1 + EPS {
            push(h + b1, 24.0, 0.0);
        }

        let mut cum = [0.0f64; 25];
        for (hour, slot) in cum.iter_mut().enumerate().skip(1) {
            let u = hour as f64;
            let mut s = 0.0;
            for g in &segs {
                let a = g.t0.max(0.0);
                let b = g.t1.min(u);
                if b > a {
                    s += (b - a) * g.recovery_rate;
                }
            }
            *slot = s;
        }
        Self {
            h_center,
            u_a,
            u_b,
            segs,
            cum,
        }
    }

    fn integrate_day(&self, start: f64, end: f64) -> f64 {
        self.segs
            .iter()
            .map(|segment| {
                let a = segment.t0.max(start);
                let b = segment.t1.min(end);
                if b > a {
                    (b - a) * segment.recovery_rate
                } else {
                    0.0
                }
            })
            .sum()
    }

    pub(super) fn integrate_wrap(&self, t0: f64, t1: f64) -> f64 {
        let length = t1 - t0;
        if length <= 0.0 {
            return 0.0;
        }
        let start = t0.rem_euclid(24.0);
        let first = (24.0 - start).min(length);
        let mut total = self.integrate_day(start, start + first);
        let remaining = length - first;
        let full_days = (remaining / 24.0).floor();
        total += full_days * self.cum[24];
        total += self.integrate_day(0.0, remaining - full_days * 24.0);
        total
    }

    /// Recovery during A's rest window [h, 24]
    #[inline]
    pub(crate) fn recovery_a_rest(&self, h: usize) -> f64 {
        self.cum[24] - self.cum[h]
    }

    /// Recovery during B's rest window [0, h]
    #[inline]
    pub(crate) fn recovery_b_rest(&self, h: usize) -> f64 {
        self.cum[h]
    }
}

pub(crate) fn build_room_specs(
    levels: FacilityLevels,
    mfg: [MfgKind; 2],
    grow: GrowAllocation,
) -> Vec<RoomSpec> {
    let mut specs = Vec::with_capacity(4);
    if levels.guest > 0 {
        specs.push(RoomSpec {
            kind: RoomKind::Guest,
            key: RoomKey::Reception,
            category: Category::Clue,
            level: levels.guest,
            slots: levels.slots_for(RoomKey::Reception, grow),
            weights: [1.0, 0.0, 0.0],
            num_kinds: 1,
        });
    }
    let mfg_cat = |k: MfgKind| match k {
        MfgKind::OpExp => Category::OpExp,
        MfgKind::WpExp => Category::WpExp,
    };
    specs.push(RoomSpec {
        kind: RoomKind::Mfg1,
        key: RoomKey::Manufacture1,
        category: mfg_cat(mfg[0]),
        level: levels.mfg1,
        slots: levels.slots_for(RoomKey::Manufacture1, grow),
        weights: [1.0, 0.0, 0.0],
        num_kinds: 1,
    });
    specs.push(RoomSpec {
        kind: RoomKind::Mfg2,
        key: RoomKey::Manufacture2,
        category: mfg_cat(mfg[1]),
        level: levels.mfg2,
        slots: levels.slots_for(RoomKey::Manufacture2, grow),
        weights: [1.0, 0.0, 0.0],
        num_kinds: 1,
    });
    let grow_slots = levels.slots_for(RoomKey::GrowthChamber, grow);
    if grow_slots > 0 {
        specs.push(RoomSpec {
            kind: RoomKind::Grow,
            key: RoomKey::GrowthChamber,
            category: Category::Grow,
            level: levels.grow,
            slots: grow_slots,
            weights: [grow.crystal as f64, grow.fungus as f64, grow.mineral as f64],
            num_kinds: 3,
        });
    }
    specs
}

#[inline]
pub(crate) fn mfg_exp_per_eq_hour(level: u8) -> f64 {
    let (total_progress, exp_per_item) = match level {
        1 => (92_000.0, 200.0),
        2 => (420_000.0, 1_000.0),
        _ => (3_520_000.0, 10_000.0),
    };
    PROGRESS_PER_HOUR / total_progress * exp_per_item
}

pub(crate) fn build_production_summary(
    rooms: &[RoomResult],
    levels: FacilityLevels,
    grow: GrowAllocation,
) -> ProductionSummary {
    let mut op_exp_daily = 0.0;
    let mut wp_exp_daily = 0.0;
    let mut clue_daily = 0.0;
    let mut grow_items = Vec::new();

    for r in rooms {
        match r.category {
            Category::OpExp => {
                op_exp_daily += r.daily_eq_hours * mfg_exp_per_eq_hour(r.level);
            }
            Category::WpExp => {
                wp_exp_daily += r.daily_eq_hours * mfg_exp_per_eq_hour(r.level);
            }
            Category::Clue => {
                clue_daily += r.daily_eq_hours / CLUE_HOURS_PER_UNIT;
            }
            Category::Grow => {
                let (total_progress, grade) = match levels.grow {
                    1 => (6_250_000.0, GrowGradeKey::Purple1),
                    2 => (10_000_000.0, GrowGradeKey::Purple2),
                    _ => (45_000_000.0, GrowGradeKey::Gold),
                };
                let grow_specs = [
                    (DijiangGoalKey::Crystal, grow.crystal, 3.0),
                    (DijiangGoalKey::Fungus, grow.fungus, 1.0),
                    (DijiangGoalKey::Mineral, grow.mineral, 1.0),
                ];
                for (kind, slots, out_cnt) in grow_specs {
                    if slots == 0 {
                        continue;
                    }
                    let eq_h = r
                        .avg_by_kind
                        .iter()
                        .find(|(k, _)| *k == kind)
                        .map(|(_, v)| *v)
                        .unwrap_or(0.0);
                    let units = eq_h * PROGRESS_PER_HOUR / total_progress * out_cnt;
                    grow_items.push(GrowOutputItem {
                        kind,
                        grade,
                        slots,
                        eq_hours: round_scaled(eq_h, 100.0),
                        daily_units: round_scaled(units, 1000.0),
                    });
                }
            }
        }
    }

    let op_exp_sanity = op_exp_daily / EXP_PER_SANITY;
    let wp_exp_sanity = wp_exp_daily / EXP_PER_SANITY;
    ProductionSummary {
        op_exp_daily: round_scaled(op_exp_daily, 100.0),
        op_exp_sanity: round_scaled(op_exp_sanity, 100.0),
        wp_exp_daily: round_scaled(wp_exp_daily, 100.0),
        wp_exp_sanity: round_scaled(wp_exp_sanity, 100.0),
        total_exp_sanity: round_scaled(op_exp_sanity + wp_exp_sanity, 100.0),
        clue_daily: round_scaled(clue_daily, 1000.0),
        grow_items,
    }
}
