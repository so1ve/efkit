<script lang="ts">
  import { Check } from "@lucide/svelte";

  let {
    filled,
    fillAmount,
    itemName,
    onclick,
  }: {
    filled: boolean;
    fillAmount: number;
    itemName: string;
    onclick: () => void;
  } = $props();
</script>

<button
  type="button"
  aria-pressed={filled}
  class={["ef-btn ef-btn--sm ef-btn--icon", filled && "ef-btn--ok"]}
  title={filled ? "清零此项库存" : `一键标为已齐（填入 ${Math.ceil(fillAmount)}）`}
  aria-label={filled ? `清零 ${itemName} 库存` : `将 ${itemName} 标为已齐`}
  {onclick}
>
  <Check size={14} />
</button>
