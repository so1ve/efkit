<script lang="ts">
  import { Switch } from "bits-ui";

  let {
    checked = false,
    ariaLabel,
    disabled = false,
    onchange,
  }: {
    checked: boolean;
    ariaLabel: string;
    disabled?: boolean;
    onchange: (next: boolean) => void;
  } = $props();
</script>

<Switch.Root
  {checked}
  {disabled}
  aria-label={ariaLabel}
  onCheckedChange={onchange}
  class="ef-switch"
>
  <Switch.Thumb class="ef-switch-thumb" />
</Switch.Root>

<style>
  :global(.ef-switch) {
    position: relative;
    display: inline-flex;
    align-items: center;
    width: 2.25rem;
    height: 1.25rem;
    flex-shrink: 0;
    border: 0;
    border-radius: 999px;
    padding: 0;
    background: color-mix(in srgb, var(--border-strong) 65%, transparent);
    transition: background-color 0.15s ease;
  }
  :global(.ef-switch[data-state="checked"]) {
    background: var(--accent-bright);
  }
  :global(.ef-switch:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
  :global(.ef-switch-thumb) {
    display: block;
    width: 0.875rem;
    height: 0.875rem;
    border-radius: 999px;
    background: var(--surface);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2);
    transform: translateX(3px);
    transition: transform 0.15s ease;
  }
  :global(.ef-switch-thumb[data-state="checked"]) {
    transform: translateX(19px);
  }
</style>
