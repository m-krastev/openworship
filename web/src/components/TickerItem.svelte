<script>
  // One scrolling ticker item. It moves with a CSS transform only (one composited layer, no
  // layout or paint per frame), so it stays cheap on the church laptop's old GPU. Its text is
  // measured once per text change; the crossing time follows from the item's width and speed.
  // Resizing the item (the editor's handles, a new font size) only updates the run's ends and
  // duration in place; the run starts again from the right only for new text, speed or loop.
  import { itemBoxStyle, tickerRun, CANVAS_H, CANVAS_W } from '../lib/layoutItems.js';

  let { item } = $props();

  let textW = $state(0);
  let padPx = $derived(((item.style?.padding ?? 1) / 100) * CANVAS_H);
  let boxPx = $derived(Math.max(0, (item.w / 100) * CANVAS_W - 2 * padPx));
  let loop = $derived(item.ticker?.loop !== false);
  let run = $derived(tickerRun(boxPx, padPx, textW, item.ticker?.speed, loop));
  // Only what the operator changes on purpose restarts the run, never a measured size.
  let runKey = $derived(`${item.text}|${item.ticker?.speed}|${loop}`);
</script>

<div class="ow-item ow-ticker" style={itemBoxStyle(item)}>
  {#key runKey}
    <span
      class="ow-ticker-text"
      class:run={textW > 0}
      bind:offsetWidth={textW}
      style="--ow-from: {run.from}px; --ow-to: {run.to}px; animation-duration: {run.secs}s; animation-iteration-count: {loop ? 'infinite' : 1};"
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
