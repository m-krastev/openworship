// Builds a test service of ~25 real songs / ~250 slides on a running OpenWorship server.
// Run the server on a COPY of the church data, never on the live OpenLP folder.
//
//   node scripts/show-layout/build-service.mjs [base] [items] [slides]
//
// Songs with a verse order come first (repeated choruses give real section bars); sizes are
// picked so the total lands near the target. Replaces the server's current service.
import { pathToFileURL } from 'node:url';

export async function buildService(base = 'http://127.0.0.1:4503', wantItems = 25, wantSlides = 250) {
  const j = async (url, opts = {}) => {
    const r = await fetch(base + url, { headers: { 'Content-Type': 'application/json' }, ...opts });
    if (!r.ok) throw new Error(`${url}: ${r.status} ${await r.text()}`);
    return r.json();
  };
  await j('/api/service/clear', { method: 'POST' });
  const list = await j('/api/songs?q=&limit=500');
  const ordered = [...list.filter((s) => s.verse_order), ...list.filter((s) => !s.verse_order)];
  const items = [];
  let slides = 0;
  for (const s of ordered) {
    if (items.length >= wantItems) break;
    const item = await j(`/api/songs/${s.id}`);
    const n = item.slides.length;
    const target = (wantSlides - slides) / (wantItems - items.length);
    if (n < Math.min(9, Math.floor(target)) || n > Math.max(14, target + 4)) continue;
    items.push(item);
    slides += n;
  }
  for (const it of items) await j('/api/service/add', { method: 'POST', body: JSON.stringify(it) });
  const st = await j('/api/state');
  return { items: st.service.length, slides: st.service.reduce((a, it) => a + it.slides.length, 0) };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [, , base, items, slides] = process.argv;
  console.log(JSON.stringify(await buildService(base, Number(items || 25), Number(slides || 250))));
}
