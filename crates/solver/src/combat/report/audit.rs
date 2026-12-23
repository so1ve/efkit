use crate::combat::api::{
    AuditIssueCode, AuditIssueReport, AuditSeverity, BuffCategory, BuffCoverageSpan,
    ChainStageSpan, ChargeStatusCode, ComparisonNote, CoverageWarning, CueInstructionReport,
    DroppedBuffEntry, HitTickReport, InstructionActionKind, OperatorDiffRow,
    ProgramComparisonReport, SectionKind, SlotChargeReport, TierKey, TierSolutionReport,
};

/// Computes remaining buff/vulnerability/pool slack (in ms) for each instruction and flags dropped coverages on multi-hit payoffs.
pub fn audit_coverage_and_slack(
    tier: TierKey,
    cues: &mut [CueInstructionReport],
    hits: &mut [HitTickReport],
    controller_chains: &[ChainStageSpan],
    buff_spans: &[BuffCoverageSpan],
    charge_reports: &[SlotChargeReport],
    sp_overflow_total: f64,
) -> (u32, Vec<AuditIssueReport>) {
    let mut issues = Vec::new();
    let mut tightest_anchor_slack_ms: Option<u32> = None;

    let has_charge_phase = cues
        .iter()
        .any(|c| matches!(c.section, SectionKind::ChargeLoop | SectionKind::ChargeTail));
    let burst_start_combat_ms = if has_charge_phase {
        cues.iter()
            .find(|c| c.section == SectionKind::BurstPayoff && c.blocked_reason.is_none())
            .map(|c| c.press_combat_ms)
            .unwrap_or(0)
    } else {
        0
    };

    // Identify burst-relevant team debuffs/amps/pools that were opened during the rotation
    let important_spans: Vec<&BuffCoverageSpan> = buff_spans
        .iter()
        .filter(|b| {
            matches!(
                b.category,
                BuffCategory::Vuln | BuffCategory::Amp | BuffCategory::Shred | BuffCategory::Pool
            )
        })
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

        // Charging-phase non-Ultimate steps are energy-building cycles rather than burst payoffs;
        // do not flag incidental tail overlap with short charging debuffs as burst coverage drops.
        if matches!(
            cue.section,
            SectionKind::ChargeLoop | SectionKind::ChargeTail
        ) && !matches!(
            cue.action,
            InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
        ) {
            cue.slack_ms = 5_000;
            continue;
        }

        // Inspect all hits belonging to this instruction
        let mut cue_min_slack: Option<u32> = None;
        let mut dropped_entries: Vec<DroppedBuffEntry> = Vec::new();
        let press_cb = cue.press_combat_ms;

        let hit_indices_for_cue: Vec<usize> = hits
            .iter()
            .enumerate()
            .filter(|(_, h)| h.program_index == Some(cue.program_index) && !h.is_fixed_true_dmg)
            .map(|(i, _)| i)
            .collect();

        for h_idx in hit_indices_for_cue {
            let h_combat_ms = hits[h_idx].combat_ms;
            let h_element = hits[h_idx].element;
            let h_is_anchor = hits[h_idx].is_anchor_hit;
            let h_key = hits[h_idx].hit_key.clone();

            // Group compatible spans opened at or before `h_combat_ms` by distinct `(category, buff_key)`
            // taking the latest instance so refreshed buffs are evaluated against their latest window.
            let mut latest_by_key: Vec<&BuffCoverageSpan> = Vec::new();
            for sp in &important_spans {
                if sp.start_combat_ms > h_combat_ms {
                    continue;
                }
                if sp.element.is_some_and(|e| e != h_element) && sp.category != BuffCategory::Pool {
                    continue;
                }
                if let Some(existing) = latest_by_key
                    .iter_mut()
                    .find(|x| x.buff_key == sp.buff_key && x.category == sp.category)
                {
                    if sp.end_combat_ms > existing.end_combat_ms {
                        *existing = sp;
                    }
                } else {
                    latest_by_key.push(sp);
                }
            }

            for sp in latest_by_key {
                let active_at_press = sp.start_combat_ms <= press_cb && sp.end_combat_ms > press_cb;
                // Ignore residual charging-round spans that started before `BurstPayoff` and merely
                // overlap the start of the burst window: short buffs/debuffs (`<= 16s`), or a
                // charging-phase damage pool that already expired before this cue was pressed.
                // A pool still active at press (`active_at_press`) that expires mid-cast before
                // an anchor finisher lands is a real coverage drop and must be audited.
                let span_dur = sp.end_combat_ms.saturating_sub(sp.start_combat_ms);
                let is_residual_charge_span = cue.section == SectionKind::BurstPayoff
                    && sp.start_combat_ms < burst_start_combat_ms
                    && if sp.category == BuffCategory::Pool {
                        !active_at_press
                            && sp.end_combat_ms.saturating_sub(burst_start_combat_ms) < span_dur / 2
                    } else {
                        span_dur <= 16_000
                    };
                if is_residual_charge_span {
                    continue;
                }
                // Flag anchor hits both when a buff expired mid-cast AND when a buff/pool opened inside the
                // current burst window already expired before this anchor button was pressed (unless `sp`
                // already covered an earlier anchor hit in the burst window).
                let already_covered_earlier_anchor = h_is_anchor
                    && (hits[..h_idx].iter().any(|eh| {
                        eh.is_anchor_hit
                            && eh.combat_ms >= sp.start_combat_ms
                            && eh.combat_ms < sp.end_combat_ms
                    }) || controller_chains.iter().any(|cc| {
                        cc.is_enhanced_form
                            && cc.damage > 0.0
                            && cc.hit_combat_ms >= sp.start_combat_ms
                            && cc.hit_combat_ms < sp.end_combat_ms
                            && cc.hit_combat_ms < h_combat_ms
                    }));
                if already_covered_earlier_anchor && sp.category != BuffCategory::Pool {
                    continue;
                }
                let expired_in_burst_before_press = h_is_anchor
                    && !already_covered_earlier_anchor
                    && cue.section == SectionKind::BurstPayoff
                    && sp.start_combat_ms >= burst_start_combat_ms
                    && h_combat_ms >= sp.end_combat_ms;

                if active_at_press && h_combat_ms < sp.end_combat_ms {
                    let rem = (sp.end_combat_ms - h_combat_ms).min(u32::MAX as u64) as u32;
                    cue_min_slack = Some(cue_min_slack.map_or(rem, |prev| prev.min(rem)));
                } else if h_is_anchor && (active_at_press || expired_in_burst_before_press) {
                    cue_min_slack = Some(0);
                    if !hits[h_idx]
                        .missed_coverages
                        .iter()
                        .any(|x| x == &sp.buff_key)
                    {
                        hits[h_idx].missed_coverages.push(sp.buff_key.clone());
                    }
                    let entry = DroppedBuffEntry {
                        hit_key: h_key.clone(),
                        buff_key: sp.buff_key.clone(),
                        expired_before_press: !active_at_press,
                    };
                    if !dropped_entries.contains(&entry) {
                        dropped_entries.push(entry);
                    }
                }
            }
        }

        let slack = cue_min_slack.unwrap_or(5_000);
        cue.slack_ms = slack;

        let has_anchor = hits
            .iter()
            .any(|h| h.program_index == Some(cue.program_index) && h.is_anchor_hit);
        if has_anchor && cue_min_slack.is_some() {
            tightest_anchor_slack_ms =
                Some(tightest_anchor_slack_ms.map_or(slack, |prev| prev.min(slack)));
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
            // Hard Warn only when genuinely edge-clipping (< 150ms); wider tier cushions
            // (Standard 400ms / Easy 1000ms) guide solver scoring smoothly and report Info if tight.
            if slack < 150 {
                cue.coverage_warning = Some(warn.clone());
                issues.push(AuditIssueReport {
                    code: AuditIssueCode::TightCoverageSlack,
                    severity: AuditSeverity::Warn,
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
            } else {
                issues.push(AuditIssueReport {
                    code: AuditIssueCode::CoverageSlackInfo,
                    severity: AuditSeverity::Info,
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
    }

    for cr in charge_reports {
        if cr.status == ChargeStatusCode::Deficit {
            issues.push(AuditIssueReport {
                code: AuditIssueCode::ChargeDeficit,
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
                value_b: Some(cr.required_eff * 100.0),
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

    let final_slack = tightest_anchor_slack_ms.unwrap_or(2_500);
    if issues.is_empty() && !cues.is_empty() {
        let verified_anchor_coverage =
            tightest_anchor_slack_ms.is_some() && !important_spans.is_empty();
        if verified_anchor_coverage {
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

    (final_slack, issues)
}

pub fn compare_manual_vs_benchmark(
    manual: &TierSolutionReport,
    bench: &TierSolutionReport,
) -> ProgramComparisonReport {
    let delta_pct = if bench.elapsed_dps > 1e-6 {
        ((manual.elapsed_dps - bench.elapsed_dps) / bench.elapsed_dps) * 100.0
    } else {
        0.0
    };

    let mut by_operator = Vec::new();
    for m_op in &manual.by_operator {
        let b_op = bench
            .by_operator
            .iter()
            .find(|x| x.operator_id == m_op.operator_id);
        let b_dmg = b_op.map(|x| x.total_damage).unwrap_or(0.0);
        let b_ults = b_op.map(|x| x.ult_casts).unwrap_or(0);
        let op_delta = if b_dmg > 1e-6 {
            ((m_op.total_damage - b_dmg) / b_dmg) * 100.0
        } else {
            0.0
        };
        by_operator.push(OperatorDiffRow {
            operator_id: m_op.operator_id.clone(),
            manual_damage: m_op.total_damage,
            benchmark_damage: b_dmg,
            delta_pct: op_delta,
            manual_ults: m_op.ult_casts,
            benchmark_ults: b_ults,
        });
    }

    let mut notes = Vec::new();
    if delta_pct >= 0.5 {
        notes.push(ComparisonNote::DpsHigher {
            delta_pct,
            manual_presses: manual.button_press_count,
            benchmark_presses: bench.button_press_count,
        });
    } else if delta_pct <= -0.5 {
        notes.push(ComparisonNote::DpsLower {
            delta_pct: -delta_pct,
            manual_sec: manual.elapsed_ms as f64 / 1000.0,
            benchmark_sec: bench.elapsed_ms as f64 / 1000.0,
        });
    } else {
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
