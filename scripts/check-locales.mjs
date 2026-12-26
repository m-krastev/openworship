// For translators: what a language file in web/src/lib/locales/ lacks, has too much, or gets wrong.
//   node scripts/check-locales.mjs            all languages, in numbers
//   node scripts/check-locales.mjs pl         Polish, key by key
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { checkLocale } from '../web/src/lib/localeCheck.js';
import { BUILT_IN } from '../web/src/lib/i18n.js';

const dir = path.join(path.dirname(fileURLToPath(import.meta.url)), '../web/src/lib/locales');
const only = process.argv[2];
let wrong = 0;
for (const file of fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort()) {
  const lang = file.slice(0, -5);
  if (only && lang !== only) continue;
  const r = checkLocale(BUILT_IN, JSON.parse(fs.readFileSync(path.join(dir, file), 'utf8')));
  wrong += r.wrong.length;
  console.log(`${lang}: ${r.missing.length} missing, ${r.unused.length} unused, ${r.wrong.length} wrong, ${r.long.length} long`);
  if (!only) continue;
  for (const k of r.missing) console.log(`  missing  ${k}: ${BUILT_IN.en[k]}`);
  for (const k of r.unused) console.log(`  unused   ${k}`);
  for (const w of r.wrong) console.log(`  wrong    ${w}`);
  for (const w of r.long) console.log(`  long     ${w}`);
}
process.exitCode = wrong ? 1 : 0;
