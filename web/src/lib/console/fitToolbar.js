/** A panel toolbar that doesn't fit its panel (a 1280x800 laptop, longer Bulgarian labels)
    first moves its buttons closer ('tight'), then shows its labelled buttons as icons with the
    label in the tooltip ('icons-only'). Measured, not guessed, so it holds for any language
    and window. Checked again only when the toolbar's size or content changes, at most once a
    frame: measuring forces a layout, which must not happen in the middle of every update while
    the console loads (that cost ~50 ms of load time at 4x CPU throttle). */
export function fitToolbar(node) {
  const fits = () => node.scrollWidth <= node.clientWidth + 1;
  let frame = 0;
  const fit = () => {
    frame = 0;
    if (!node.isConnected) return;
    const tight = node.classList.contains('tight');
    // Already fitting without help: nothing to change, nothing more to measure.
    if (!tight && fits()) return;
    node.classList.remove('tight', 'icons-only');
    if (fits()) return;
    node.classList.add('tight');
    if (!fits()) node.classList.add('icons-only');
  };
  const later = () => {
    if (!frame) frame = requestAnimationFrame(fit);
  };
  const ro = new ResizeObserver(later);
  ro.observe(node);
  const mo = new MutationObserver(later);
  mo.observe(node, { childList: true, subtree: true, characterData: true });
  return () => {
    cancelAnimationFrame(frame);
    ro.disconnect();
    mo.disconnect();
  };
}
