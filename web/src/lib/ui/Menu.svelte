<script>
  /**
   * Menu — a list of actions next to a button (`anchor`, or the `trigger` snippet) or at the mouse
   * (`at`, a right-click). Fill it with MenuItem, SubMenu and the .ow-menu-sep / .ow-menu-label
   * classes. It is drawn whole on screen, and closes on Escape or a press elsewhere; beside a
   * button also when the page scrolls or the window changes size.
   *
   * The owner shows it with {#if} and takes it away in `onClose(why)`; with `trigger` it opens
   * and closes itself.
   *
   * Arrow keys, Home, End, Enter and Space work in the menu only while the focus is in it. A menu
   * left open after a click must not take a presentation clicker's keys: Page Up/Down and, until
   * something in the menu has the focus, the arrows keep moving the slides.
   */
  let {
    open = $bindable(false),
    trigger = undefined,
    anchor = null,
    at = null,
    align = 'start',
    gap = 4,
    role = 'menu',
    label = undefined,
    focusFirst = false,
    onClose = undefined,
    class: className = '',
    children,
    ...rest
  } = $props();

  const EDGE = 8;
  let ownAnchor = $state.raw(null);
  const opener = $derived(anchor ?? ownAnchor);

  function close(why) {
    if (onClose) onClose(why);
    open = false;
  }

  function toggle(e) {
    ownAnchor = e.currentTarget;
    open = !open;
  }

  function items(node) {
    return [...node.querySelectorAll('[role^="menuitem"]:not(:disabled)')].filter((el) => el.getClientRects().length > 0);
  }

  function place(node) {
    const r = at ? { left: at.x, right: at.x, top: at.y, bottom: at.y } : opener?.getBoundingClientRect();
    if (!r) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const w = node.offsetWidth;
    const tall = node.offsetHeight > vh - 2 * EDGE;
    // Scrolls only when it must: scrolling would cut off a submenu.
    if (tall) node.style.overflowY = 'auto';
    const h = Math.min(node.offsetHeight, vh - 2 * EDGE);
    const left = Math.max(EDGE, Math.min(align === 'end' ? r.right - w : r.left, vw - w - EDGE));
    let top = at ? r.top : r.bottom + gap;
    // Too low: a right-click menu moves up, a button's menu goes above its button.
    if (top + h > vh - EDGE) top = Math.max(EDGE, at ? vh - h - EDGE : r.top - gap - h);
    if (top + h > vh - EDGE) top = Math.max(EDGE, vh - h - EDGE);
    node.style.left = `${Math.round(left)}px`;
    node.style.top = `${Math.round(top)}px`;
  }

  function mount(node) {
    place(node);
    if (focusFirst) items(node)[0]?.focus();
    const down = (e) => {
      // Its own button closes it on click.
      if (!node.contains(e.target) && !opener?.contains(e.target)) close('outside');
    };
    // Capture, ahead of the console's own keys: Escape here only closes the menu.
    const key = (e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      const inside = node.contains(document.activeElement);
      if (inside) opener?.focus?.();
      close('escape');
    };
    // Only when its button moves away with it: slides that scroll elsewhere (they follow Live)
    // must not take an open menu away.
    const scroll = (e) => {
      if (e.target.contains(opener)) close('scroll');
    };
    const resize = () => close('resize');
    // A question opened over it with a key (Ctrl+S): Escape is that one's.
    const focus = (e) => {
      const dialog = e.target.closest?.('[aria-modal="true"]');
      if (dialog && !dialog.contains(node)) close('outside');
    };
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('focusin', focus);
    window.addEventListener('keydown', key, true);
    if (!at) window.addEventListener('scroll', scroll, true);
    window.addEventListener('resize', resize);
    return () => {
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('focusin', focus);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('scroll', scroll, true);
      window.removeEventListener('resize', resize);
    };
  }

  function onkeydown(e) {
    if (e.ctrlKey || e.metaKey || e.altKey || role !== 'menu') return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.stopPropagation(); // the item's own click, not "next slide"
      return;
    }
    if (!['ArrowDown', 'ArrowUp', 'ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    const active = document.activeElement;
    const list = items(active.closest('[role="menu"]')).filter((el) => el.closest('[role="menu"]') === active.closest('[role="menu"]'));
    const i = list.indexOf(active);
    if (e.key === 'ArrowDown') list[(i + 1) % list.length]?.focus();
    else if (e.key === 'ArrowUp') list[(i < 0 ? list.length : i + list.length - 1) % list.length]?.focus();
    else if (e.key === 'Home') list[0]?.focus();
    else if (e.key === 'End') list.at(-1)?.focus();
  }
</script>

{#snippet surface()}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div
    class="ow-menu {className}"
    {role}
    aria-label={label}
    tabindex="-1"
    data-ow-overlay="true"
    onclick={(e) => e.stopPropagation()}
    {onkeydown}
    {@attach mount}
    {...rest}
  >
    {@render children?.()}
  </div>
{/snippet}

{#if trigger}
  {@render trigger({ onclick: toggle, 'aria-haspopup': role === 'menu' ? 'menu' : 'dialog', 'aria-expanded': open })}
  {#if open}{@render surface()}{/if}
{:else}
  {@render surface()}
{/if}

<style>
  .ow-menu {
    position: fixed;
    left: 0;
    top: 0;
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
    min-width: 190px;
    max-height: calc(100vh - 16px);
    padding: var(--sp-1);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-md);
    box-shadow: var(--shadow-overlay);
    color: var(--text-1);
    font-size: var(--text-md);
    outline: none;
  }
  /* A menu with ticks: every entry lines up after the tick column. */
  .ow-menu:has(> :global(.ow-menu-item > .ow-menu-check:not(.end))) > :global(.ow-menu-item:not(:has(> .ow-menu-check))) {
    padding-left: var(--sp-8);
  }
  .ow-menu :global(.ow-menu-sep) {
    height: 1px;
    flex-shrink: 0;
    margin: var(--sp-1) var(--sp-1);
    background: var(--line);
  }
  .ow-menu :global(.ow-menu-label) {
    padding: var(--sp-1) var(--sp-3);
    font-size: var(--text-xs);
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
