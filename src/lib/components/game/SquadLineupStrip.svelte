<script lang="ts">
  import type { SquadMemberPreview } from "#lib/domains/combat";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import type { ProfileRosterMap } from "#lib/domains/roster";
  import SquadOperatorTile from "./SquadOperatorTile.svelte";

  let {
    members,
    size = "md",
    showWeapons = true,
    roster,
    plannedOperatorIds,
    onSelectMember,
  }: {
    members: readonly SquadMemberPreview[];
    size?: "sm" | "md";
    showWeapons?: boolean;
    roster?: Partial<ProfileRosterMap>;
    plannedOperatorIds?: ReadonlySet<OperatorId>;
    onSelectMember?: (member: SquadMemberPreview) => void;
  } = $props();
</script>

<div class="lineup-strip">
  {#each members as m (m.operatorId)}
    <SquadOperatorTile
      member={m}
      {size}
      showWeapon={showWeapons}
      owned={Boolean(roster?.[m.operatorId]?.owned)}
      queued={Boolean(plannedOperatorIds?.has(m.operatorId))}
      onSelect={onSelectMember ? () => onSelectMember(m) : undefined}
    />
  {/each}
</div>

<style>
  .lineup-strip {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.35rem;
  }
</style>
