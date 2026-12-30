<script>
  // A bar between two columns of the console: drag it, or focus it and press Left / Right; a double
  // click brings the usual width back. The narrowest a column can be is in the grid itself
  // (minmax), so the bar stops there by itself and what is remembered is what was on the screen.
  import { useConsole } from '../../lib/console/console.svelte.js';

  /** `column`: whose width it is (lib/showLayout.js). `sizes`: that column is 'before' the bar,
      'after' it, or it is how the two share their place ('share'). */
  let { column, sizes } = $props();
  const { t, layout } = useConsole();
  let bar;
  let now = $state(50);

  const widths = () => [bar.previousElementSibling, bar.nextElementSibling].map((el) => el.getBoundingClientRect().width);
  const value = ([before, after]) => (sizes === 'before' ? before : sizes === 'after' ? after : before / (before + after));
  /** What it would be with the bar `dx` px further right. */
  const moved = ([before, after], dx) => value([before + dx, after - dx]);
  const measure = () => (now = Math.round((bar.offsetLeft / bar.parentElement.clientWidth) * 100));
  function keep() {
    layout.setWidth(column, value(widths()), true);
    measure();
  }

  function onpointerdown(e) {
    if (e.button !== 0) return;
    e.preventDefault();
    const from = widths();
    const x0 = e.clientX;
    let x = x0;
    let frame = 0;
    bar.setPointerCapture(e.pointerId);
    const apply = () => {
      frame = 0;
      layout.setWidth(column, moved(from, x - x0));
    };
    const move = (ev) => {
      x = ev.clientX;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const done = () => {
      cancelAnimationFrame(frame);
      bar.removeEventListener('pointermove', move);
      bar.removeEventListener('pointerup', done);
      bar.removeEventListener('pointercancel', done);
      if (x === x0) return; // a click, or half of a double click
      apply();
      requestAnimationFrame(keep);
    };
    bar.addEventListener('pointermove', move);
    bar.addEventListener('pointerup', done);
    bar.addEventListener('pointercancel', done);
  }

  /** The keys stay here: Left / Right are also Live's slide keys. */
  function onkeydown(e) {
    const dx = { ArrowLeft: -16, ArrowRight: 16 }[e.key];
    if (!dx) return;
    e.preventDefault();
    e.stopPropagation();
    layout.setWidth(column, moved(widths(), dx));
    requestAnimationFrame(keep);
  }
</script>

<!-- A focusable separator is a widget (WAI-ARIA window splitter); Svelte counts it as static. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="column-bar"
  role="separator"
  aria-orientation="vertical"
  aria-label={t('column_width')}
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={now}
  tabindex="0"
  title={t('column_width')}
  data-column={column}
  bind:this={bar}
  onfocus={measure}
  ondblclick={() => layout.setWidth(column, null, true)}
  {onpointerdown}
  {onkeydown}
></div>

<style>
  @import './console.css';

  /* The gap between two columns, a short grip in its middle, as in SplitBar.svelte. */
  .column-bar {
    position: relative;
    cursor: col-resize;
    touch-action: none;
    border-radius: var(--r-sm);
    outline: none;
  }
  .column-bar::after {
    content: '';
    position: absolute;
    left: 2px;
    top: calc(50% - 18px);
    width: 4px;
    height: 36px;
    border-radius: var(--r-sm);
    background: var(--line-strong);
  }
  .column-bar:hover::after,
  .column-bar:focus-visible::after {
    background: var(--accent-hover);
  }
  .column-bar:focus-visible {
    background: var(--accent-tint);
  }
  @media (max-width: 1120px) {
    :global(.show-workspace) > .column-bar {
      display: none;
    }
  }
</style>
