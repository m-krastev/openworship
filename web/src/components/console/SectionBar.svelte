<script>
  // Section jump bar (ProPresenter's group buttons): one button per section of the live song,
  // in order of first appearance; the live section is lit. One row that scrolls sideways.
  import { api } from '../../lib/api.js';
  import { SHORTCUT_ACTIONS } from '../../lib/shortcuts.js';
  import { sectionKeyActions, sectionKeyAt } from '../../lib/showLayout.js';
  import { useConsole } from '../../lib/console/console.svelte.js';

  let { atBottom = false } = $props();
  const { t, server, keys } = useConsole();

  let liveSectionKey = $derived(sectionKeyAt(server.live?.item, server.live?.slide_index ?? 0));
  /** The server picks the repetition: the closest one at or before the live slide, or the very
      next slide when that starts it (state.rs section_jump_target), as the keys do. */
  function jumpToSection(b) {
    if (!server.live?.item) return;
    api.liveJumpTag(b.tag);
  }
  /** The key that reaches each section button, shown on it: { sectionKey: "1" | "C" ... }. */
  let sectionKeys = $derived.by(() => {
    const ids = sectionKeyActions(server.sections, SHORTCUT_ACTIONS);
    return Object.fromEntries(Object.entries(ids).map(([k, id]) => [k, keys.of(id)]).filter(([, v]) => v));
  });
  /** Keeps the live section's button in sight when the bar scrolls sideways (an attachment:
      it runs again when the live section changes). */
  function keepActiveSection(node) {
    void liveSectionKey;
    const raf = requestAnimationFrame(() => {
      const btn = node.querySelector('.section-btn.active');
      if (!btn || node.scrollWidth <= node.clientWidth) return;
      const l = btn.offsetLeft;
      const r = l + btn.offsetWidth;
      if (l < node.scrollLeft) node.scrollLeft = l - 8;
      else if (r > node.scrollLeft + node.clientWidth) node.scrollLeft = r - node.clientWidth + 8;
    });
    return () => cancelAnimationFrame(raf);
  }
</script>

{#if server.sections.length}
  <div class="section-bar" class:at-bottom={atBottom} role="group" aria-label={t('sections_bar')} {@attach keepActiveSection}>
    {#each server.sections as b (b.key)}
      <button
        type="button"
        class="section-btn"
        class:active={b.key === liveSectionKey}
        aria-pressed={b.key === liveSectionKey}
        style="--pc: {b.color};"
        title={sectionKeys[b.key] ? `${t('section_jump').replace('{tag}', b.tag)} (${sectionKeys[b.key]})` : t('section_jump').replace('{tag}', b.tag)}
        data-key={sectionKeys[b.key] || null}
        onclick={() => jumpToSection(b)}
      >{b.tag}</button>
    {/each}
  </div>
{/if}

<style>
  @import './console.css';

  /* Section jump bar (both layouts): one row that scrolls sideways, never many rows. */
  .section-bar {
    position: relative;
    display: flex;
    flex-wrap: nowrap;
    flex-shrink: 0;
    gap: var(--sp-2);
    padding: var(--sp-1) var(--sp-2);
    overflow-x: auto;
    overflow-y: hidden;
    overscroll-behavior-x: contain;
    scrollbar-width: thin;
    border-bottom: 1px solid var(--line);
    background: var(--surface-1);
  }
  .section-btn {
    flex: 0 0 auto;
    min-width: 46px;
    min-height: 40px;
    padding: var(--sp-1) var(--sp-3);
    border-radius: var(--r-sm);
    font-size: var(--text-md);
    font-weight: 600;
    color: var(--pc);
    background: color-mix(in srgb, var(--pc) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--pc) 45%, transparent);
    touch-action: manipulation;
  }
  .section-bar.at-bottom {
    border-bottom: 0;
    border-top: 1px solid var(--line);
  }

  /* The key that jumps here (1 for V1, C for the chorus): a small keycap after the tag, drawn
     from data-key so the button's text stays the tag (the title names the key too). */
  .section-btn[data-key]::after {
    content: attr(data-key);
    display: inline-block;
    margin-left: var(--sp-2);
    padding: 0 var(--sp-1);
    border: 1px solid currentColor;
    border-radius: var(--r-sm);
    font: inherit;
    font-size: var(--text-xs);
    font-weight: 600;
    line-height: var(--lh-xs);
    opacity: 0.8;
    vertical-align: 1px;
  }
  .section-btn:not(.active):hover {
    background: color-mix(in srgb, var(--pc) 26%, transparent);
  }

  /* The live section is on the projector, so it is red like the live slide, whatever its kind;
     amber while the projector is black, on the theme only or on the desktop. */
  .section-btn.active {
    background: var(--live-tint);
    border-color: var(--live);
    box-shadow: inset 0 0 0 1px var(--live);
    color: var(--text-1);
  }
  :global(.off-air) .section-btn.active {
    background: var(--warn-tint);
    border-color: var(--warn);
    box-shadow: inset 0 0 0 1px var(--warn);
  }
  @media (pointer: coarse) {
    .section-btn {
      min-width: 54px;
      min-height: 44px;
    }
  }
</style>
