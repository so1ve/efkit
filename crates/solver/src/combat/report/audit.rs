use crate::combat::api::{
    AuditIssueCode, AuditIssueReport, AuditSeverity, BuffCategory, BuffCoverageSpan,
    ChainStageSpan, ChargeStatusCode, ComparisonNote, CoverageWarning, CueInstructionReport,
    DamageWindowEnd, DroppedBuffEntry, HitTickReport, InstructionActionKind, LimitingCastKind,
    OperatorDiffRow, ProgramComparisonReport, ScenarioMode, SectionKind, SlotChargeReport, TierKey,
    TierSolutionReport,
};
use crate::combat::engine::world::WorldState;

use super::energy::required_eff_without_tactical;

pub(super) fn audit_tactical_item_charges(
    scenario: ScenarioMode,
    world: &WorldState,
    charge_reports: &[SlotChargeReport],
    issues: &mut Vec<AuditIssueReport>,
) {
    if scenario != ScenarioMode::Sustained {
        return;
    }
    for (cr, sw) in charge_reports.iter().zip(world.active_slots()) {
        if cr.tactical_item_energy <= 0.0
            || cr.status.is_shortfall()
            || cr.required_eff > cr.actual_eff
            || !matches!(
                cr.limiting_cast,
                LimitingCastKind::FirstCycle | LimitingCastKind::NthCast { .. }
            )
        {
            continue;
        }
        let required = required_eff_without_tactical(sw, cr.limiting_cast);
        if required.is_none_or(|eff| eff > cr.actual_eff) {
            issues.push(AuditIssueReport {
                code: AuditIssueCode::TacticalItemFiniteCharges,
                severity: AuditSeverity::Info,
                slot: Some(cr.slot),
                operator_id: Some(cr.operator_id.clone()),
                program_index: None,
                press_number: None,
                action_key: None,
                block_reason: None,
                coverage_warning: None,
                limiting_cast: Some(cr.limiting_cast),
                value_a: Some(f64::from(cr.tactical_item_uses)),
                value_b: required.map(|eff| eff * 100.0),
            });
        }
    }
}

/// Computes remaining buff/vulnerability/pool slack (in ms) for each instruction and flags dropped coverages on multi-hit payoffs.
pub fn audit_coverage_and_slack(
    tier: TierKey,
    cues: &mut [CueInstructionReport],
    hits: &mut [HitTickReport],
    controller_chains: &[ChainStageSpan],
    buff_spans: &[BuffCoverageSpan],
    charge_reports: &[SlotChargeReport],
    sp_overflow_total: f64,
) -> (Option<u32>, Vec<AuditIssueReport>) {
    let mut issues = Vec::new();
    let mut burst_or_ult_slack: Option<u32> = None;
    let mut charge_anchor_slack: Option<u32> = None;

    // A new charge round starts a fresh buildup. Buffs crossing its boundary
    // still matter if they were active when the payoff was pressed.
    let mut buildup_start = 0;
    let mut previous_round = None;

    let important_spans: Vec<_> = buff_spans
        .iter()
        .filter(|b| b.damage_window_end.is_some())
        .collect();

    for cue in cues.iter_mut() {
        if let Some(ref reason) = cue.blocked_reason {
            issues.push(AuditIssueReport {
                code: AuditIssueCode::ActionBlocked,
                severity: AuditSeverity::Error,
                slot: Some(cue.slot),
                operator_id: Some(cue.operator_id.clone()),
                program_index: Some(cue.program_index),
                press_number: cue.press_number,
                action_key: Some(cue.action_key.clone()),
                block_reason: Some(reason.clone()),
                coverage_warning: None,
                limiting_cast: None,
                value_a: None,
                value_b: None,
            });
            continue;
        }

        let charging = matches!(
            cue.section,
            SectionKind::ChargeLoop | SectionKind::ChargeTail
        );
        let round = charging.then_some(cue.loop_round);
        if round != previous_round {
            buildup_start = cue.press_combat_ms;
            previous_round = round;
        }
        let has_anchor = hits.iter().any(|h| {
            h.program_index == Some(cue.program_index) && h.is_anchor_hit && !h.is_fixed_true_dmg
        });
        let is_burst_or_ult = !charging
            || matches!(
                cue.action,
                InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
            );
        if !is_burst_or_ult && !has_anchor {
            continue;
        }

        // Inspect all hits belonging to this instruction
        let mut cue_min_slack: Option<u32> = None;
        let mut dropped_entries: Vec<DroppedBuffEntry> = Vec::new();
        let press_cb = cue.press_combat_ms;

        for h_idx in 0..hits.len() {
            let (earlier, rest) = hits.split_at_mut(h_idx);
            let hit = &mut rest[0];
            if hit.program_index != Some(cue.program_index) || hit.is_fixed_true_dmg {
                continue;
            }
            let h_combat_ms = hit.combat_ms;

            // Group compatible spans opened at or before `h_combat_ms` by distinct `(category, buff_key)`
            // taking the latest instance so refreshed buffs are evaluated against their latest window.
            let mut latest_by_key: Vec<&BuffCoverageSpan> = Vec::new();
            for sp in &important_spans {
                if sp.start_combat_ms > h_combat_ms {
                    continue;
                }
                if !sp.elem_filter.matches(hit.element)
                    || !sp
                        .target
                        .applies_to_slot(sp.owner_slot.unwrap_or(hit.slot), hit.slot)
                {
                    continue;
                }
                if let Some(existing) = latest_by_key
                    .iter_mut()
                    .find(|x| x.buff_key == sp.buff_key && x.category == sp.category)
                {
                    if sp.end_combat_ms >= existing.end_combat_ms {
                        *existing = sp;
                    }
                } else {
                    latest_by_key.push(sp);
                }
            }

            for sp in latest_by_key {
                let active_at_press = sp.start_combat_ms <= press_cb && sp.end_combat_ms > press_cb;
                if active_at_press && h_combat_ms < sp.end_combat_ms {
                    let rem = (sp.end_combat_ms - h_combat_ms).min(u32::MAX as u64) as u32;
                    cue_min_slack = Some(cue_min_slack.map_or(rem, |prev| prev.min(rem)));
                    continue;
                }
                // A hit can consume its own buff. Its runtime coverage takes
                // precedence over the coincident close timestamp.
                if !hit.is_anchor_hit || hit.active_coverages.contains(&sp.buff_key) {
                    continue;
                }
                // Even a fresh window at press would expire before this hit.
                if sp.start_combat_ms <= press_cb
                    && sp.damage_window_end == Some(DamageWindowEnd::Expiry)
                    && sp.end_combat_ms.saturating_sub(sp.start_combat_ms)
                        <= h_combat_ms.saturating_sub(press_cb)
                {
                    continue;
                }
                if !active_at_press {
                    // A stance canceled or a pool consumed before this press
                    // was closed deliberately, not lost to a late payoff.
                    if !is_burst_or_ult
                        || sp.damage_window_end != Some(DamageWindowEnd::Expiry)
                        || sp.end_combat_ms > press_cb
                        || sp.start_combat_ms < buildup_start
                        || !(charging || cue.section == SectionKind::BurstPayoff)
                    {
                        continue;
                    }
                    // Only an already-expired window can belong to a previous payoff.
                    let already_covered_earlier_anchor = earlier.iter().any(|h| {
                        h.combat_ms >= sp.start_combat_ms
                            && h.combat_ms <= sp.end_combat_ms
                            && h.active_coverages.contains(&sp.buff_key)
                            && (h.is_anchor_hit
                                || controller_chains.iter().any(|cc| {
                                    cc.is_enhanced_form
                                        && cc.damage > 0.0
                                        && cc.slot == h.slot
                                        && cc.hit_combat_ms == h.combat_ms
                                        && h.program_index.is_none()
                                }))
                    });
                    if already_covered_earlier_anchor {
                        continue;
                    }
                }
                cue_min_slack = Some(0);
                if !hit.missed_coverages.contains(&sp.buff_key) {
                    hit.missed_coverages.push(sp.buff_key.clone());
                }
                // Charging anchors retain overlap diagnostics. Only a pool
                // lost during the cast warrants a warning on a builder.
                if !is_burst_or_ult && sp.category != BuffCategory::Pool {
                    continue;
                }
                let entry = DroppedBuffEntry {
                    hit_key: hit.hit_key.clone(),
                    buff_key: sp.buff_key.clone(),
                    expired_before_press: !active_at_press,
                };
                if !dropped_entries.contains(&entry) {
                    dropped_entries.push(entry);
                }
            }
        }

        cue.slack_ms = cue_min_slack;
        let Some(slack) = cue_min_slack else { continue };
        if has_anchor {
            let tightest = if is_burst_or_ult {
                &mut burst_or_ult_slack
            } else {
                &mut charge_anchor_slack
            };
            *tightest = Some(tightest.map_or(slack, |prev| prev.min(slack)));
        }

        if !dropped_entries.is_empty() {
            let warn = CoverageWarning::DroppedBuffs {
                entries: dropped_entries,
            };
            cue.coverage_warning = Some(warn.clone());
            issues.push(AuditIssueReport {
                code: AuditIssueCode::BuffCoverageDropped,
                severity: AuditSeverity::Warn,
                slot: Some(cue.slot),
                operator_id: Some(cue.operator_id.clone()),
                program_index: Some(cue.program_index),
                press_number: cue.press_number,
                action_key: Some(cue.action_key.clone()),
                block_reason: None,
                coverage_warning: Some(warn),
                limiting_cast: None,
                value_a: None,
                value_b: None,
            });
        } else if has_anchor
            && tier.safety_margin_ms() > 0
            && slack < tier.safety_margin_ms() as u32
        {
            let warn = CoverageWarning::TightSlack {
                slack_ms: slack,
                recommended_ms: tier.safety_margin_ms() as u32,
                tier,
            };
            let (code, severity) = if is_burst_or_ult && slack < 150 {
                cue.coverage_warning = Some(warn.clone());
                (AuditIssueCode::TightCoverageSlack, AuditSeverity::Warn)
            } else {
                (AuditIssueCode::CoverageSlackInfo, AuditSeverity::Info)
            };
            issues.push(AuditIssueReport {
                code,
                severity,
                slot: Some(cue.slot),
                operator_id: Some(cue.operator_id.clone()),
                program_index: Some(cue.program_index),
                press_number: cue.press_number,
                action_key: Some(cue.action_key.clone()),
                block_reason: None,
                coverage_warning: Some(warn),
                limiting_cast: None,
                value_a: Some(slack as f64),
                value_b: Some(tier.safety_margin_ms() as f64),
            });
        }
    }

    for cr in charge_reports {
        if cr.status.is_shortfall() {
            issues.push(AuditIssueReport {
                code: if cr.status == ChargeStatusCode::Unreachable {
                    AuditIssueCode::ChargeUnreachable
                } else {
                    AuditIssueCode::ChargeDeficit
                },
                severity: AuditSeverity::Warn,
                slot: Some(cr.slot),
                operator_id: Some(cr.operator_id.clone()),
                program_index: None,
                press_number: None,
                action_key: None,
                block_reason: None,
                coverage_warning: None,
                limiting_cast: Some(cr.limiting_cast),
                value_a: Some(cr.actual_eff * 100.0),
                value_b: (cr.status == ChargeStatusCode::Deficit)
                    .then_some(cr.required_eff * 100.0),
            });
        }
    }

    if sp_overflow_total >= 75.0 {
        issues.push(AuditIssueReport {
            code: AuditIssueCode::SpOverflow,
            severity: AuditSeverity::Info,
            slot: None,
            operator_id: None,
            program_index: None,
            press_number: None,
            action_key: None,
            block_reason: None,
            coverage_warning: None,
            limiting_cast: None,
            value_a: Some(sp_overflow_total),
            value_b: None,
        });
    }

    let tightest_anchor_slack_ms = burst_or_ult_slack.or(charge_anchor_slack);
    if issues.is_empty() && !cues.is_empty() {
        if let Some(final_slack) = tightest_anchor_slack_ms {
            issues.push(AuditIssueReport {
                code: AuditIssueCode::HealthyWithCoverage,
                severity: AuditSeverity::Info,
                slot: None,
                operator_id: None,
                program_index: None,
                press_number: None,
                action_key: None,
                block_reason: None,
                coverage_warning: None,
                limiting_cast: None,
                value_a: Some(final_slack as f64),
                value_b: None,
            });
        } else {
            issues.push(AuditIssueReport {
                code: AuditIssueCode::HealthyClean,
                severity: AuditSeverity::Info,
                slot: None,
                operator_id: None,
                program_index: None,
                press_number: None,
                action_key: None,
                block_reason: None,
                coverage_warning: None,
                limiting_cast: None,
                value_a: None,
                value_b: None,
            });
        }
    }

    (tightest_anchor_slack_ms, issues)
}

pub fn compare_manual_vs_benchmark(
    manual: &TierSolutionReport,
    bench: &TierSolutionReport,
) -> ProgramComparisonReport {
    let percent_change = |value: f64, baseline: f64| {
        if baseline > 0.0 {
            Some((value - baseline) / baseline * 100.0)
        } else {
            None
        }
    };
    let delta_pct = percent_change(manual.elapsed_dps, bench.elapsed_dps);

    let mut by_operator = Vec::new();
    for m_op in &manual.by_operator {
        let b_op = bench
            .by_operator
            .iter()
            .find(|x| x.operator_id == m_op.operator_id);
        let b_dmg = b_op.map(|x| x.total_damage).unwrap_or(0.0);
        let b_ults = b_op.map(|x| x.ult_casts).unwrap_or(0);
        by_operator.push(OperatorDiffRow {
            operator_id: m_op.operator_id.clone(),
            manual_damage: m_op.total_damage,
            benchmark_damage: b_dmg,
            delta_pct: percent_change(m_op.total_damage, b_dmg),
            manual_ults: m_op.ult_casts,
            benchmark_ults: b_ults,
        });
    }

    let mut notes = Vec::new();
    if let Some(delta_pct) = delta_pct.filter(|&d| d >= 0.5) {
        notes.push(ComparisonNote::DpsHigher {
            delta_pct,
            manual_presses: manual.button_press_count,
            benchmark_presses: bench.button_press_count,
        });
    } else if let Some(delta_pct) = delta_pct.filter(|&d| d <= -0.5) {
        notes.push(ComparisonNote::DpsLower {
            delta_pct: -delta_pct,
            manual_sec: manual.elapsed_ms as f64 / 1000.0,
            benchmark_sec: bench.elapsed_ms as f64 / 1000.0,
        });
    } else if delta_pct.is_some() || manual.elapsed_dps == 0.0 {
        notes.push(ComparisonNote::DpsEven);
    }

    let blocked_cnt = manual
        .cues
        .iter()
        .filter(|c| c.blocked_reason.is_some())
        .count() as u32;
    if blocked_cnt > 0 {
        notes.push(ComparisonNote::BlockedSteps { count: blocked_cnt });
    }
    let dropped_cnt = manual
        .cues
        .iter()
        .filter(|c| c.coverage_warning.is_some())
        .count() as u32;
    if dropped_cnt > 0 {
        notes.push(ComparisonNote::CoverageRisks { count: dropped_cnt });
    }

    ProgramComparisonReport {
        manual_elapsed_dps: manual.elapsed_dps,
        benchmark_elapsed_dps: bench.elapsed_dps,
        elapsed_dps_delta_pct: delta_pct,
        manual_combat_dps: manual.combat_dps,
        benchmark_combat_dps: bench.combat_dps,
        manual_total_damage: manual.total_damage,
        benchmark_total_damage: bench.total_damage,
        manual_elapsed_sec: (manual.elapsed_ms as f64) / 1000.0,
        benchmark_elapsed_sec: (bench.elapsed_ms as f64) / 1000.0,
        manual_presses: manual.button_press_count,
        benchmark_presses: bench.button_press_count,
        by_operator,
        summary_notes: notes,
    }
}
