use crate::combat::api::{
    AuditIssueReport, AuditSeverity, BuffCoverageSpan, ChainStageSpan, ChargeStatusKind,
    CueInstructionReport, HitTickReport, InstructionActionKind, OperatorDiffRow,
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
        .filter(|b| matches!(b.category.as_str(), "vuln" | "amp" | "shred" | "pool"))
        .collect();

    for cue in cues.iter_mut() {
        if let Some(ref reason) = cue.blocked_reason {
            issues.push(AuditIssueReport {
                severity: AuditSeverity::Error,
                category: "触发受阻".to_string(),
                program_index: Some(cue.program_index),
                press_number: cue.press_number,
                operator_name: Some(cue.operator_name.clone()),
                title: format!(
                    "#{} {} {} 未能触发",
                    cue.press_number.unwrap_or(0),
                    cue.operator_name,
                    cue.action_label
                ),
                detail: reason.clone(),
                suggestion: "请检查前置附着/破防层数、终结技能量或连携触发事件顺序".to_string(),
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
        let mut dropped_notes: Vec<String> = Vec::new();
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
            let h_label = hits[h_idx].label.clone();

            // Group compatible spans opened at or before `h_combat_ms` by distinct `(category, label)`
            // taking the latest instance so refreshed buffs are evaluated against their latest window.
            let mut latest_by_label: Vec<&BuffCoverageSpan> = Vec::new();
            for sp in &important_spans {
                if sp.start_combat_ms > h_combat_ms {
                    continue;
                }
                if sp.element.is_some_and(|e| e != h_element) && sp.category != "pool" {
                    continue;
                }
                if let Some(existing) = latest_by_label
                    .iter_mut()
                    .find(|x| x.label == sp.label && x.category == sp.category)
                {
                    if sp.end_combat_ms > existing.end_combat_ms {
                        *existing = sp;
                    }
                } else {
                    latest_by_label.push(sp);
                }
            }

            for sp in latest_by_label {
                // Ignore residual charging-round spans that started before `BurstPayoff` and merely
                // overlap the start of the burst window: short buffs/debuffs (`<= 16s`), or a
                // charging-phase damage pool that already spent over half its duration before burst.
                let span_dur = sp.end_combat_ms.saturating_sub(sp.start_combat_ms);
                let is_residual_charge_span = cue.section == SectionKind::BurstPayoff
                    && sp.start_combat_ms < burst_start_combat_ms
                    && if sp.category == "pool" {
                        sp.end_combat_ms.saturating_sub(burst_start_combat_ms) < span_dur / 2
                    } else {
                        span_dur <= 16_000
                    };
                if is_residual_charge_span {
                    continue;
                }
                let active_at_press = sp.start_combat_ms <= press_cb && sp.end_combat_ms > press_cb;
                // Flag anchor hits both when a buff expired mid-cast AND when a buff/pool opened inside the
                // current burst window already expired before this anchor button was pressed (unless `sp`
                // already covered an earlier anchor hit in the burst window, e.g. 2nd 天理合真 late in 20s 奔霆)!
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
                // If a non-pool buff already delivered full coverage to an earlier anchor hit in the same
                // burst (e.g., 1st enhanced skill inside a 15-25s takeover form), do not flag a later
                // repeated anchor hit when that shorter team buff naturally runs out.
                if already_covered_earlier_anchor && sp.category != "pool" {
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
                    if !hits[h_idx].missed_coverages.iter().any(|x| x == &sp.label) {
                        hits[h_idx].missed_coverages.push(sp.label.clone());
                    }
                    let note = if active_at_press {
                        format!("{} 掉出 {} 覆盖", h_label, sp.label)
                    } else {
                        format!("{} 施放前 {} 已过期中断", h_label, sp.label)
                    };
                    if !dropped_notes.contains(&note) {
                        dropped_notes.push(note);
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

        if !dropped_notes.is_empty() {
            let joined = dropped_notes.join("；");
            cue.coverage_warning = Some(joined.clone());
            issues.push(AuditIssueReport {
                severity: AuditSeverity::Warn,
                category: "增益中断".to_string(),
                program_index: Some(cue.program_index),
                press_number: cue.press_number,
                operator_name: Some(cue.operator_name.clone()),
                title: format!("{} 后段命中掉出增益窗口", cue.action_label),
                detail: joined,
                suggestion: "建议将短时脆弱/增幅延后至主C终结技前施放，缩短爆发前置耗时"
                    .to_string(),
            });
        } else if has_anchor
            && tier.safety_margin_ms() > 0
            && slack < tier.safety_margin_ms() as u32
        {
            let warn = format!(
                "增益覆盖剩余 {}ms，低于{}建议余量 {}ms",
                slack,
                tier.zh_label(),
                tier.safety_margin_ms()
            );
            // Hard Warn only when genuinely edge-clipping (< 150ms); wider tier cushions
            // (Standard 400ms / Easy 1000ms) guide solver scoring smoothly and report Info if tight.
            if slack < 150 {
                cue.coverage_warning = Some(warn.clone());
                issues.push(AuditIssueReport {
                    severity: AuditSeverity::Warn,
                    category: "时间偏紧".to_string(),
                    program_index: Some(cue.program_index),
                    press_number: cue.press_number,
                    operator_name: Some(cue.operator_name.clone()),
                    title: format!("{} 覆盖余量偏紧 ({}ms)", cue.action_label, slack),
                    detail: warn,
                    suggestion: "实战容错偏低，若延迟按键可能丢失尾刀增益，可切换省心循环"
                        .to_string(),
                });
            } else {
                issues.push(AuditIssueReport {
                    severity: AuditSeverity::Info,
                    category: "余量提示".to_string(),
                    program_index: Some(cue.program_index),
                    press_number: cue.press_number,
                    operator_name: Some(cue.operator_name.clone()),
                    title: format!("{} 覆盖余量 {}ms", cue.action_label, slack),
                    detail: warn,
                    suggestion: "当前窗口仍可稳定覆盖，注意按提示及时衔接即可".to_string(),
                });
            }
        }
    }

    for cr in charge_reports {
        if cr.status == ChargeStatusKind::Deficit {
            issues.push(AuditIssueReport {
                severity: AuditSeverity::Warn,
                category: "充能缺口".to_string(),
                program_index: None,
                press_number: None,
                operator_name: Some(cr.operator_name.clone()),
                title: format!("{} 终结技充能存在缺口", cr.operator_name),
                detail: format!(
                    "当前充能效率 {:.1}%，{} 实际需要 {:.1}%",
                    cr.actual_eff * 100.0,
                    cr.limiting_cast_label,
                    cr.required_eff * 100.0
                ),
                suggestion: "可启用自动配装补足充能散件，或在循环中多编入1轮战技补能".to_string(),
            });
        }
    }

    if sp_overflow_total >= 75.0 {
        issues.push(AuditIssueReport {
            severity: AuditSeverity::Info,
            category: "技力溢出".to_string(),
            program_index: None,
            press_number: None,
            operator_name: None,
            title: format!("整轮自然技力溢出 {:.0} 点", sp_overflow_total),
            detail: "部分时段技力达到300上限未及时泄放".to_string(),
            suggestion: "可在满3格技力前穿插后台战技以提升全队大招充能转化".to_string(),
        });
    }

    let final_slack = tightest_anchor_slack_ms.unwrap_or(2_500);
    if issues.is_empty() && !cues.is_empty() {
        let verified_anchor_coverage =
            tightest_anchor_slack_ms.is_some() && !important_spans.is_empty();
        if verified_anchor_coverage {
            issues.push(AuditIssueReport {
                severity: AuditSeverity::Info,
                category: "排轴健康".to_string(),
                program_index: None,
                press_number: None,
                operator_name: None,
                title: "全部步骤合法，核心爆发增益覆盖完整".to_string(),
                detail: format!("最紧增益余量 {}ms，所有连携与充能均达标", final_slack),
                suggestion: "可直接按排轴提示实战操作".to_string(),
            });
        } else {
            issues.push(AuditIssueReport {
                severity: AuditSeverity::Info,
                category: "排轴健康".to_string(),
                program_index: None,
                press_number: None,
                operator_name: None,
                title: "全部步骤合法，充能与技力充足".to_string(),
                detail: "当前排轴未检测到受阻动作、增益中断或充能缺口".to_string(),
                suggestion: "可直接按排轴提示实战操作".to_string(),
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
            .find(|x| x.operator_id == m_op.operator_id || x.operator_name == m_op.operator_name);
        let b_dmg = b_op.map(|x| x.total_damage).unwrap_or(0.0);
        let b_ults = b_op.map(|x| x.ult_casts).unwrap_or(0);
        let op_delta = if b_dmg > 1e-6 {
            ((m_op.total_damage - b_dmg) / b_dmg) * 100.0
        } else {
            0.0
        };
        by_operator.push(OperatorDiffRow {
            operator_id: m_op.operator_id.clone(),
            operator_name: m_op.operator_name.clone(),
            manual_damage: m_op.total_damage,
            benchmark_damage: b_dmg,
            delta_pct: op_delta,
            manual_ults: m_op.ult_casts,
            benchmark_ults: b_ults,
        });
    }

    let mut notes = Vec::new();
    if delta_pct >= 0.5 {
        notes.push(format!(
            "自定义轴实机秒伤较推荐方案高出 {:+.1}%（按键 {} 次 vs {} 次）",
            delta_pct, manual.button_press_count, bench.button_press_count
        ));
    } else if delta_pct <= -0.5 {
        notes.push(format!(
            "自定义轴实机秒伤较推荐方案低 {:.1}%（总耗时 {:.1}s vs {:.1}s）",
            -delta_pct,
            manual.elapsed_ms as f64 / 1000.0,
            bench.elapsed_ms as f64 / 1000.0
        ));
    } else {
        notes.push("自定义轴与推荐方案实机秒伤基本持平".to_string());
    }

    let blocked_cnt = manual
        .cues
        .iter()
        .filter(|c| c.blocked_reason.is_some())
        .count();
    if blocked_cnt > 0 {
        notes.push(format!(
            "自定义轴存在 {} 处未满足前置条件的步骤，已在对应图标标红",
            blocked_cnt
        ));
    }
    let dropped_cnt = manual
        .cues
        .iter()
        .filter(|c| c.coverage_warning.is_some())
        .count();
    if dropped_cnt > 0 {
        notes.push(format!(
            "自定义轴有 {} 处技能存在后段增益中断或时间偏紧风险",
            dropped_cnt
        ));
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
