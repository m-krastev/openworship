<script>
  // One scrolling ticker item. It moves with a CSS transform only (one composited layer, no
  // layout or paint per frame), so it stays cheap on the church laptop's old GPU. Its text is
  // measured once per text change; the crossing time follows from the item's width and speed.
  import { itemBoxStyle, tickerSeconds, CANVAS_H, CANVAS_W } from '../lib/layoutItems.js';

  let { item } = $props();

  let textW = $state(0);
  let boxPx = $derived.by(() => {
    const pad = ((item.style?.padding ?? 1) / 100) * CANVAS_H;
    return Math.max(0, (item.w / 100) * CANVAS_W - 2 * pad);
  });
  let secs = $derived(tickerSeconds(boxPx, textW, item.ticker?.speed));
  let loop = $derived(item.ticker?.loop !== false);
  // A new text or speed starts the run again from the right edge.
  let runKey = $derived(`${item.text}|${secs}|${loop}`);
</script>

<div class="ow-item ow-ticker" style={itemBoxStyle(item)}>
  {#key runKey}
    <span
      class="ow-ticker-text"
      class:run={textW > 0}
      bind:offsetWidth={textW}
      style="--ow-from: {boxPx}px; --ow-to: {-textW}px; animation-duration: {secs}s; animation-iteration-count: {loop ? 'infinite' : 1};"
    >{item.text}</span>
  {/key}
</div>

<style>
  .ow-item {
    position: absolute;
    display: flex;
    align-items: center;
    overflow: hidden;
    box-sizing: border-box;
    line-height: 1.15;
  }
  .ow-ticker {
    justify-content: flex-start !important;
  }
  .ow-ticker-text {
    flex: none;
    white-space: nowrap;
    visibility: hidden;
  }
  .ow-ticker-text.run {
    visibility: visible;
    will-change: transform;
    animation-name: ow-ticker;
    animation-timing-function: linear;
    animation-fill-mode: both;
  }
  @keyframes ow-ticker {
    from {
      transform: translate3d(var(--ow-from), 0, 0);
    }
    to {
      transform: translate3d(var(--ow-to), 0, 0);
    }
  }
</style>
