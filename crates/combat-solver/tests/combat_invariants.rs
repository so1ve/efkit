use std::time::Instant;

use endfield_combat_solver as combat;
use endfield_combat_solver::api::*;

#[path = "combat_invariants/archetypes.rs"]
pub mod archetypes;
#[path = "combat_invariants/audit_invariants.rs"]
mod audit_invariants;
#[path = "combat_invariants/fixtures.rs"]
mod fixtures;
#[path = "combat_invariants/property_scaffolding.rs"]
mod property_scaffolding;
#[path = "combat_invariants/solver_contract.rs"]
mod solver_contract;

use fixtures::{default_target, mk_op};

fn checked_dps(id: &str, resp: &CombatSolveResponse) -> [f64; 3] {
    assert!(resp.ok, "{id}: {:?}", resp.error);
    assert_eq!(resp.tiers.len(), 3, "{id}");
    let dps = [TierKey::Easy, TierKey::Standard, TierKey::Limit].map(|tier| {
        let report = resp.tiers.iter().find(|t| t.tier == tier).unwrap();
        assert!(
            report.feasible,
            "{id} {tier:?}: {:?}",
            report.infeasible_reason
        );
        report.elapsed_dps
    });
    let [easy, standard, limit] = dps;
    assert!(
        limit + 1.0 >= standard && standard + 1.0 >= easy,
        "{id}: {dps:?}"
    );
    dps
}

#[test]
#[ignore = "Prints Phase 0..3 12-archetype baseline metrics table"]
fn report_archetype_baseline_table() {
    let mut total_sims = 0_u64;
    let mut total_ms = 0;
    println!("| archetype | easy_dps | std_dps | limit_dps | sims_evaluated | solve_ms |");
    println!("|---|---:|---:|---:|---:|---:|");
    for id in archetypes::ARCHETYPE_IDS {
        let req = archetypes::request(id);
        let start = Instant::now();
        let resp = combat::solve(&req);
        let ms = start.elapsed().as_millis();
        let [easy, standard, limit] = checked_dps(id, &resp);
        if req.target.conditions.enemy_attacks {
            assert!(
                resp.tiers.iter().flat_map(|t| &t.cues).any(|cue| matches!(
                    cue.player_ops.first(),
                    Some(PlayerOperationKind::GuardCounterWindow {
                        triggered_counter: true,
                        ..
                    })
                )),
                "{id}: no counter triggered"
            );
        }
        let sims = resp.sims_evaluated;
        total_sims += u64::from(sims);
        total_ms += ms;
        println!("| {id} | {easy:.6} | {standard:.6} | {limit:.6} | {sims} | {ms} |");
    }
    println!("| total | | | | {total_sims} | {total_ms} |");
}
