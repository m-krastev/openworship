<script>
  /**
   * Chip — section tag (V1, C1, B1, P1) or status chip (НА ЕКРАНА, СЛЕДВА, ЧЕРНО).
   * tone: 'neutral' | 'live' | 'next' | 'warn' | 'ok' | 'verse' | 'chorus' | 'bridge' | 'pre' | 'other'
   */
  let {
    tone = 'neutral',
    dot = false,
    uppercase = false,
    label = '',
    class: className = '',
    children,
  } = $props();
</script>

<span class="ow-chip tone-{tone} {uppercase ? 'is-upper' : ''} {className}">
  {#if dot}
    <span class="ow-chip-dot" aria-hidden="true"></span>
  {/if}
  {#if children}
    {@render children()}
  {:else}
    {label}
  {/if}
</span>

<style>
  .ow-chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    min-height: 20px;
    padding: 0 var(--sp-2);
    border-radius: var(--r-sm);
    font-size: var(--text-xs);
    line-height: 1;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    flex-shrink: 0;
    border: 1px solid transparent;
  }

  .ow-chip.is-upper {
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-weight: 600;
  }

  .ow-chip-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    flex-shrink: 0;
  }

  .tone-neutral {
    background: var(--surface-2);
    color: var(--text-2);
    border-color: var(--line);
  }
  .tone-live {
    background: var(--live-tint);
    color: var(--live-text);
    border-color: var(--live-line);
  }
  .tone-live .ow-chip-dot {
    background: var(--live);
  }
  .tone-next {
    background: transparent;
    color: var(--text-2);
    border: 1px dashed var(--text-3);
  }
  .tone-warn {
    background: var(--warn-tint);
    color: var(--warn-text);
    border-color: var(--warn-line);
  }
  .tone-warn .ow-chip-dot {
    background: var(--warn);
  }
  .tone-ok {
    background: var(--ok-tint);
    color: var(--ok-text);
    border-color: var(--ok-line);
  }
  .tone-ok .ow-chip-dot {
    background: var(--ok);
  }

  .tone-verse {
    background: var(--sec-verse-tint);
    color: var(--sec-verse);
  }
  .tone-chorus {
    background: var(--sec-chorus-tint);
    color: var(--sec-chorus);
  }
  .tone-bridge {
    background: var(--sec-bridge-tint);
    color: var(--sec-bridge);
  }
  .tone-pre {
    background: var(--sec-pre-tint);
    color: var(--sec-pre);
  }
  .tone-other {
    background: var(--sec-other-tint);
    color: var(--sec-other);
  }
</style>
