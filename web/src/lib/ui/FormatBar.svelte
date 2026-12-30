<script>
  /**
   * FormatBar — buttons that format the words selected in the text fields inside it, with OpenLP's
   * tags (lib/formatText.js): only what a slide's words can have; fonts, sizes and places are the
   * theme's. The buttons work on the field that has, or had last, the cursor. `lead` stands before
   * them in the same row.
   */
  import * as icons from '../icons.js';
  import { comboFromEvent } from '../shortcuts.js';
  import { BOLD, COLOURS, ITALIC, SUBSCRIPT, SUPERSCRIPT, UNDERLINE, UPPERCASE, allTags, breakText, formatText } from '../formatText.js';
  import { placeSplit } from '../songText.js';
  import { setText } from '../textField.js';
  import Button from './Button.svelte';
  import Menu from './Menu.svelte';
  import MenuItem from './MenuItem.svelte';

  let {
    t,
    /** The operator's own tags (Settings). */
    customTags = [],
    /** (text) => (line, number) => true for lines that no tag may reach over. */
    ends = null,
    /** With a button that splits a slide. */
    split = false,
    lead = undefined,
    children
  } = $props();

  const BUTTONS = [
    [BOLD, 'fmt_bold', icons.mdiFormatBold, 'Ctrl+B'],
    [ITALIC, 'fmt_italic', icons.mdiFormatItalic, 'Ctrl+I'],
    [UNDERLINE, 'fmt_underline', icons.mdiFormatUnderline, 'Ctrl+U'],
    [SUPERSCRIPT, 'fmt_superscript', icons.mdiFormatSuperscript],
    [SUBSCRIPT, 'fmt_subscript', icons.mdiFormatSubscript]
  ];
  const tags = $derived(allTags(customTags));
  const own = $derived(tags.filter((x) => (customTags ?? []).includes(x)));
  const name = (tag) => t(`fmt_${tag.start_tag.slice(1, -1)}`);
  const swatch = (tag) => /color: ([^;]+);/.exec(tag.start_html)?.[1];

  let host = $state(null);
  let last = $state.raw(null);
  let colours = $state(false);
  function field() {
    if (last?.isConnected && host.contains(last)) return last;
    const all = host.querySelectorAll('textarea');
    if (all.length === 1) return all[0];
    // Which one isn't known yet: the cursor goes into the first.
    all[0]?.focus();
    return null;
  }

  function format(tag) {
    colours = false;
    const el = field();
    if (!el) return;
    const without = COLOURS.includes(tag) ? COLOURS.filter((x) => x !== tag) : [];
    const { text, start, end } = formatText(el.value, el.selectionStart, el.selectionEnd, tag, { tags, without, isEnd: ends?.(el.value) });
    setText(el, text, start, end);
  }

  function splitHere() {
    const el = field();
    if (!el) return;
    const { left, right } = breakText(el.value, el.selectionStart, { tags, isEnd: ends?.(el.value) });
    const text = left + right;
    const { at, insert, caret } = placeSplit(text, left.length);
    setText(el, text.slice(0, at) + insert + text.slice(at), caret);
  }

  function onkeydown(e) {
    if (e.target.tagName !== 'TEXTAREA') return;
    const button = BUTTONS.find(([, , , keys]) => keys && keys === comboFromEvent(e));
    if (!button) return;
    // Not the browser's page source, nor Undo in the service.
    e.preventDefault();
    e.stopPropagation();
    format(button[0]);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="ow-format" bind:this={host} {onkeydown} onfocusin={(e) => e.target.tagName === 'TEXTAREA' && (last = e.target)}>
  <div class="bar">
    {@render lead?.()}
    <!-- The field keeps the focus and its selection. -->
    <div class="tools" role="group" onmousedown={(e) => e.preventDefault()}>
      {#each BUTTONS as [tag, key, icon, keys] (key)}
        <Button variant="ghost" size="xs" {icon} title={keys ? `${t(key)} (${keys})` : t(key)} ariaLabel={t(key)} onclick={() => format(tag)} />
      {/each}
      <Menu bind:open={colours} label={t('fmt_color')} class="ow-format-colours">
        {#snippet trigger(props)}
          <Button variant="ghost" size="xs" icon={icons.mdiPaletteOutline} title={t('fmt_color')} ariaLabel={t('fmt_color')} {...props} />
        {/snippet}
        {#each COLOURS as tag (tag.start_tag)}
          <MenuItem onclick={() => format(tag)}><span class="swatch" style:background={swatch(tag)}></span>{name(tag)}</MenuItem>
        {/each}
        <div class="ow-menu-sep"></div>
        <MenuItem onclick={() => format(UPPERCASE)}>{t('fmt_uppercase')}</MenuItem>
        {#each own as tag (tag.start_tag)}
          <MenuItem onclick={() => format(tag)}>{tag.desc || tag.start_tag}</MenuItem>
        {/each}
      </Menu>
      <Button variant="ghost" size="xs" icon={icons.mdiFormatClear} title={t('fmt_clear')} ariaLabel={t('fmt_clear')} onclick={() => format(null)} />
      {#if split}
        <Button variant="ghost" size="xs" icon={icons.mdiFormatPageBreak} title={t('fmt_split')} ariaLabel={t('fmt_split')} onclick={splitHere} />
      {/if}
    </div>
  </div>
  {@render children?.()}
</div>

<style>
  .ow-format {
    display: contents;
  }
  .bar,
  .tools {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
  }
  .bar {
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-3);
  }
  .swatch {
    display: inline-block;
    width: 12px;
    height: 12px;
    margin-right: var(--sp-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-sm);
    vertical-align: -1px;
  }
</style>
