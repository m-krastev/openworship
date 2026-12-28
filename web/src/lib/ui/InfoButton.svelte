<script>
  import { mdiInformationOutline } from '@mdi/js';
  import Icon from '../../components/Icon.svelte';
  import Popover from './Popover.svelte';

  /** InfoButton — an ⓘ that opens an explanation, so the text doesn't stand there all the time. */
  let { text, label } = $props();
</script>

<Popover {label} align="start" width="300px">
  {#snippet trigger(props)}
    <button type="button" class="ow-info" aria-label={label} title={label} {...props}><Icon path={mdiInformationOutline} size={18} /></button>
  {/snippet}
  <p class="ow-info-text">{text}</p>
</Popover>

<style>
  .ow-info {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: var(--h-sm);
    height: var(--h-sm);
    padding: 0;
    border: 0;
    border-radius: var(--r-sm);
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
  }
  .ow-info:hover,
  .ow-info[aria-expanded='true'] {
    background: var(--surface-2);
    color: var(--text-1);
  }
  .ow-info-text {
    margin: 0;
    font-size: var(--text-md);
    line-height: var(--lh-md);
    white-space: normal;
  }
</style>
