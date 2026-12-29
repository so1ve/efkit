<script lang="ts">
  import { Building2 } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { getSkillPicture } from "#lib/utils/assets/skills";

  let { shipOp, onOpenBuild }: { shipOp?: CatalogOperator; onOpenBuild: () => void } = $props();
</script>

<section class="ef-panel--subtle">
  <header>
    <h2 class="ef-sec-title">{t.baseSkills}</h2>
    <div class="actions">
      <button type="button" class="ef-btn ef-btn--xs" onclick={onOpenBuild}>{t.adjustNodes}</button>
      <a href="/dijiang" class="ef-btn ef-btn--xs">
        <Building2 size={12} />{t.schedule}
      </a>
    </div>
  </header>
  {#if shipOp?.skills.length}
    <div class="ef-grid-2--md base-skills">
      {#each shipOp.skills as skill (skill.skillId)}
        <div class="base-skill">
          {#if skill.icon}
            <EnhancedImg picture={getSkillPicture(skill.icon)} alt="" class="base-skill-icon" />
          {/if}
          <div>
            <h3>
              {skill.name}
              <span class="ef-badge">{skill.roomName}</span>
              <span class="ef-sec-meta tabular-nums">E{skill.unlock}{t.unlock}</span>
            </h3>
            <p>{skill.desc}</p>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <p class="empty">{t.noBaseSkills}</p>
  {/if}
</section>

<style>
  section { padding: 0.75rem 0.875rem; }
  header, .actions, h3 { display: flex; align-items: center; gap: 0.375rem; }
  header, h3 { flex-wrap: wrap; }
  .actions { margin-left: auto; }
  .base-skills { margin-top: 0.75rem; gap: 0; }
  .base-skill { display: flex; align-items: flex-start; gap: 0.625rem; }
  .base-skill:nth-child(odd) { padding-right: 1rem; }
  .base-skill:nth-child(even) { border-left: 1px solid var(--border); padding-left: 1rem; }
  .base-skill:nth-child(n+3) { border-top: 1px solid var(--border); margin-top: 0.625rem; padding-top: 0.625rem; }
  :global(.base-skill-icon) { width: 1.875rem; height: 1.875rem; object-fit: contain; flex-shrink: 0; }
  h3 { margin: 0; font-size: 0.75rem; }
  .ef-sec-meta { font-weight: 400; }
  p { margin: 0.25rem 0 0; white-space: pre-line; font-size: 0.75rem; line-height: 1.55; color: var(--ink-secondary); }
  .empty { color: var(--ink-muted); }
  @media (max-width: 767px) {
    .base-skill:nth-child(odd) { padding-right: 0; }
    .base-skill + .base-skill { border: 0; border-top: 1px solid var(--border); margin-top: 0.625rem; padding: 0.625rem 0 0; }
  }
</style>
