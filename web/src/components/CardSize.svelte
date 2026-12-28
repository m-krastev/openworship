<script>
  // How large the slides are in a grid: one button, whose picture is the size there is now. A press
  // makes them larger, and after the largest starts again from the smallest.
  import { GRID_SIZES } from '../lib/slideGrid.js';
  import { useConsole } from '../lib/console/console.svelte.js';
  import Icon from './Icon.svelte';

  let { size, onchange } = $props();
  const { t } = useConsole();

  const square = (x, y, s, r = s / 5) =>
    `M${x + r} ${y}h${s - 2 * r}a${r} ${r} 0 0 1 ${r} ${r}v${s - 2 * r}a${r} ${r} 0 0 1 ${-r} ${r}h${2 * r - s}a${r} ${r} 0 0 1 ${-r} ${-r}v${2 * r - s}a${r} ${r} 0 0 1 ${r} ${-r}z`;
  /** `cols` x `rows` squares of `s`, in the middle of the 24x24 picture. */
  const squares = (cols, rows, s, gap) => {
    const at = (n, i) => (24 - n * s - (n - 1) * gap) / 2 + i * (s + gap);
    return Array.from({ length: cols * rows }, (_, i) => square(at(cols, i % cols), at(rows, Math.floor(i / cols)), s)).join('');
  };
  const PICTURES = { s: squares(3, 2, 5.4, 1.6), m: squares(2, 2, 8, 2), l: squares(2, 1, 9.8, 1.8) };
  const said = $derived(t(`slides_size_${size}`));
</script>

<button
  type="button"
  class="card-size"
  title={said}
  aria-label={said}
  onclick={() => onchange(GRID_SIZES[(GRID_SIZES.indexOf(size) + 1) % GRID_SIZES.length])}
><Icon path={PICTURES[size]} size={20} /></button>

<style>
  .card-size {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 32px;
    height: 28px;
    padding: 0;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--r-sm);
    color: var(--text-2);
  }
  .card-size:hover {
    background: var(--bg);
    border-color: var(--border);
    color: var(--text-1);
  }
</style>
