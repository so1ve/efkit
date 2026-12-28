<script lang="ts">
  let {
    size = 18,
    class: className = "",
  }: {
    size?: number;
    class?: string;
  } = $props();
</script>

<svg
  viewBox="0 0 24 24"
  fill="none"
  aria-hidden="true"
  width={className ? undefined : size}
  height={className ? undefined : size}
  class={className || undefined}
>
  <path
    d="M11.48 2.48Q12.00 2.18 12.52 2.48L19.62 6.58Q20.14 6.88 19.62 7.18L12.52 11.28Q12.00 11.58 11.48 11.28L4.38 7.18Q3.86 6.88 4.38 6.58Z"
    fill="var(--accent)"
  />
  <path
    d="M3.86 9.15Q3.86 8.55 4.38 8.85L10.76 12.53Q11.28 12.83 11.28 13.43L11.28 20.80Q11.28 21.40 10.76 21.10L4.38 17.42Q3.86 17.12 3.86 16.52Z"
    fill="currentColor"
  />
  <path
    d="M12.72 13.35Q12.72 12.83 13.17 12.57L19.69 8.81Q20.14 8.55 20.14 9.07L20.14 11.48Q20.14 12.00 19.69 12.26L13.17 16.02Q12.72 16.28 12.72 15.76Z"
    fill="currentColor"
  />
  <path
    d="M12.72 18.47Q12.72 17.95 13.17 17.69L19.69 13.92Q20.14 13.66 20.14 14.18L20.14 16.60Q20.14 17.12 19.69 17.38L13.17 21.14Q12.72 21.40 12.72 20.88Z"
    fill="currentColor"
  />
</svg>
