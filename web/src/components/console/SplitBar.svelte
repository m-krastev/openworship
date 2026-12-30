<script>
  // A bar between two panes of a Show column: drag it, or focus it and use the arrow keys.
  import { clampSplit, saveSplit } from '../../lib/showLayout.js';
  import { useConsole } from '../../lib/console/console.svelte.js';

  let { pane, label } = $props();
  const { show } = useConsole();

  /** Dragging a Show split bar. `pane` ('library' or 'preview') is the pane below the bar; its
      share follows the pointer and is remembered on release. */
  function startSplit(e, pane) {
    if (e.button !== 0) return;
    e.preventDefault();
    const bar = e.currentTarget;
    const box = bar.parentElement.getBoundingClientRect();
    bar.setPointerCapture(e.pointerId);
    let frame = 0;
    let y = e.clientY;
    const apply = () => {
      frame = 0;
      const f = (y - box.top) / box.height;
      const v = clampSplit(1 - f);
      if (v != null && v !== show.split[pane]) show.split = { ...show.split, [pane]: v };
    };
    const move = (ev) => {
      y = ev.clientY;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const done = () => {
      cancelAnimationFrame(frame);
      apply();
      bar.removeEventListener('pointermove', move);
      bar.removeEventListener('pointerup', done);
      bar.removeEventListener('pointercancel', done);
      saveSplit(pane, show.split[pane]);
    };
    bar.addEventListener('pointermove', move);
    bar.addEventListener('pointerup', done);
    bar.addEventListener('pointercancel', done);
  }
  /** The split bar from the keyboard: arrows move it, Home / End to the ends. The keys stay
      here (Up / Down are also Live's slide keys). */
  function splitKey(e, pane) {
    const step = { ArrowUp: -0.05, ArrowDown: 0.05, PageUp: -0.2, PageDown: 0.2, Home: -1, End: 1 }[e.key];
    if (step == null) return;
    e.preventDefault();
    e.stopPropagation();
    const v = clampSplit(show.split[pane] - step);
    show.split = { ...show.split, [pane]: v };
    saveSplit(pane, v);
  }
</script>

<!-- A focusable separator is a widget (WAI-ARIA window splitter); Svelte counts it as static. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="split-bar"
  role="separator"
  aria-orientation="horizontal"
  aria-label={label}
  aria-valuemin="20"
  aria-valuemax="80"
  aria-valuenow={Math.round(show.split[pane] * 100)}
  tabindex="0"
  title={label}
  data-pane={pane}
  onpointerdown={(e) => startSplit(e, pane)}
  onkeydown={(e) => splitKey(e, pane)}
></div>

<style>
  @import './console.css';

  /* The bar between two panes: the gap between them, a short grip in its middle. */
  .split-bar {
    position: relative;
    cursor: row-resize;
    touch-action: none;
    border-radius: var(--r-sm);
    outline: none;
  }
  .split-bar::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 50%;
    width: 36px;
    height: 4px;
    margin: calc(-1 * var(--sp-1)) 0 0 calc(-1 * var(--sp-4));
    border-radius: var(--r-sm);
    background: var(--line-strong);
  }
  .split-bar:hover::after,
  .split-bar:focus-visible::after {
    background: var(--accent-hover);
  }
  .split-bar:focus-visible {
    background: var(--accent-tint);
  }
</style>
