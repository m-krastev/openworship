<script>
  // What is in Preview, small: a web page as it is, before anybody else sees it.
  import { useConsole } from '../../lib/console/console.svelte.js';
  import SlideCanvas from '../SlideCanvas.svelte';
  import WebPagePicture from './WebPagePicture.svelte';

  const { server } = useConsole();
  const page = $derived(server.webPreview);
</script>

<div class="monitor-wrap">
  <div class="monitor-box preview-monitor">
    <SlideCanvas
      slide={server.previewSlide}
      page={server.previewPage}
      theme={server.previewTheme}
      media={server.layers?.media}
      propsLayer={null}
      mask="normal"
      allCaps={server.allCaps}
      customFormatTags={server.customFormatTags}
      showProps={false}
      imageBackground={server.settings?.image_background_color}
      slideItems={server.previewSlideItems}
      balanceLines={server.settings?.balance_lines ?? false}
      slideNumber={server.settings?.include_slide_number_in_footer && server.preview?.item?.slides?.length ? `${(server.preview.slide_index ?? 0) + 1}/${server.preview.item.slides.length}` : null}
    />
    {#if page && page.state !== 'failed'}
      {#key page.item_id}<WebPagePicture of="preview" item={page.item_id} rests={server.webPage?.item_id === page.item_id} />{/key}
    {/if}
  </div>
</div>

<style>
  @import './console.css';

  .preview-monitor {
    position: relative;
  }
</style>
