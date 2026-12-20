<script>
  let { path = '', size = 16 } = $props();
</script>

<svg
  class="mdi-icon"
  viewBox="0 0 24 24"
  width={size}
  height={size}
  aria-hidden="true"
>
  <path d={path} fill="currentColor" />
</svg>

<style>
  .mdi-icon {
    display: inline-block;
    vertical-align: middle;
    flex-shrink: 0;
  }
</style>
