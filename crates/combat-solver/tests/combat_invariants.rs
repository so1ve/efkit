use endfield_combat_solver::api::{SolveResponse, TierKey};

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

use fixtures::{default_target, fixed_query, mk_op, pinned_of, tiers_of};

fn checked_dps(id: &str, resp: &SolveResponse) -> [f64; 3] {
    assert!(resp.ok, "{id}: {:?}", resp.error);
    let tiers = tiers_of(resp);
    assert_eq!(tiers.len(), 3, "{id}");
    let dps = [TierKey::Easy, TierKey::Standard, TierKey::Limit].map(|tier| {
        let report = tiers.iter().find(|t| t.tier == tier).unwrap();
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
