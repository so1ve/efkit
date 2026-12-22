<script lang="ts">
  import type { SquadMemberPreview } from "#lib/combat";
  import type { OperatorProfileEntry } from "#lib/profile";
  import SquadOperatorTile from "./SquadOperatorTile.svelte";

  let {
    members,
    size = "md",
    showWeapons = true,
    roster,
    plannedOperatorNames,
    onSelectMember,
  }: {
    members: readonly SquadMemberPreview[];
    size?: "sm" | "md";
    showWeapons?: boolean;
    roster?: Record<string, OperatorProfileEntry>;
    plannedOperatorNames?: ReadonlySet<string>;
    onSelectMember?: (member: SquadMemberPreview) => void;
  } = $props();
</script>

<div class="lineup-strip">
  {#each members as m (m.operatorId)}
    <SquadOperatorTile
      member={m}
      {size}
      showWeapon={showWeapons}
      owned={Boolean(roster?.[m.name]?.owned)}
      queued={Boolean(plannedOperatorNames?.has(m.name))}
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
