<script>
  import { Dialog as BitsDialog } from 'bits-ui';
  import { mdiClose } from '@mdi/js';
  import Icon from '../../components/Icon.svelte';

  /**
   * Dialog — portalled modal backed by bits-ui.
   * Default interactOutsideBehavior='ignore' prevents accidental dismissal of editors.
   */
  let {
    open = $bindable(false),
    title = '',
    description = '',
    width = '520px',
    closeLabel = 'Затвори',
    closeOnOutsideClick = false,
    onOpenChange = undefined,
    children,
    footer = undefined,
  } = $props();
</script>

<BitsDialog.Root bind:open {onOpenChange}>
  <BitsDialog.Portal>
    <BitsDialog.Overlay class="ow-dialog-backdrop" />
    <BitsDialog.Content
      class="ow-dialog-panel"
      style="--ow-dialog-w: {width}"
      data-ow-overlay="true"
      interactOutsideBehavior={closeOnOutsideClick ? 'close' : 'ignore'}
    >
      <header class="ow-dialog-head">
        <div class="ow-dialog-titles">
          {#if title}
            <BitsDialog.Title class="ow-dialog-title">{title}</BitsDialog.Title>
          {/if}
          {#if description}
            <BitsDialog.Description class="ow-dialog-desc">{description}</BitsDialog.Description>
          {/if}
        </div>
        <BitsDialog.Close class="ow-dialog-close" aria-label={closeLabel} title={closeLabel}>
          <Icon path={mdiClose} size={18} />
        </BitsDialog.Close>
      </header>

      <div class="ow-dialog-body">
        {@render children?.()}
      </div>

      {#if footer}
        <footer class="ow-dialog-foot">
          {@render footer()}
        </footer>
      {/if}
    </BitsDialog.Content>
  </BitsDialog.Portal>
</BitsDialog.Root>

<style>
  :global(.ow-dialog-backdrop) {
    position: fixed;
    inset: 0;
    z-index: var(--z-overlay);
    background: rgba(0, 0, 0, 0.68);
  }

  :global(.ow-dialog-panel) {
    position: fixed;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    z-index: var(--z-dialog);
    width: min(var(--ow-dialog-w, 520px), calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    display: flex;
    flex-direction: column;
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--r-lg);
    box-shadow: var(--shadow-overlay);
    color: var(--text-1);
    overflow: hidden;
  }

  .ow-dialog-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-4) var(--sp-3);
    border-bottom: 1px solid var(--line);
  }

  .ow-dialog-titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  :global(.ow-dialog-title) {
    margin: 0;
    font-size: var(--text-xl);
    line-height: var(--lh-xl);
    font-weight: 600;
    color: var(--text-1);
  }

  :global(.ow-dialog-desc) {
    margin: 0;
    font-size: var(--text-sm);
    line-height: var(--lh-sm);
    color: var(--text-2);
  }

  :global(.ow-dialog-close) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--h-sm);
    height: var(--h-sm);
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
    flex-shrink: 0;
    transition: background var(--t-fast), color var(--t-fast);
  }

  :global(.ow-dialog-close:hover) {
    background: var(--surface-2);
    color: var(--text-1);
  }

  .ow-dialog-body {
    padding: var(--sp-4);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
  }

  .ow-dialog-foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-top: 1px solid var(--line);
    background: var(--surface-1);
  }
</style>
