// Read by vite and by the editor's Svelte plugin.
import fs from 'node:fs';
import path from 'node:path';

const IMPORT = /@import\s+'(\.[^']+\.css)';/g;

/** `@import './shared.css'` inside a component's <style> puts that file's rules in the component, so
 *  they are scoped to it like its own and the ones it doesn't use are left out. (Left alone, the
 *  import would load them once for the whole page, unscoped.) */
const scopedImports = {
  name: 'scoped-css-imports',
  style({ content, filename }) {
    const dependencies = [];
    const code = content.replace(IMPORT, (_, file) => {
      const full = path.resolve(path.dirname(filename), file);
      dependencies.push(full);
      return fs.readFileSync(full, 'utf8');
    });
    return dependencies.length ? { code, dependencies } : undefined;
  }
};

export default {
  // Without this, a component that has no rune of its own is compiled in Svelte 4's mode, where a
  // write to a store of the console (lib/console/) counts as a change of the whole store.
  compilerOptions: { runes: true },
  preprocess: [scopedImports],
  onwarn(warning, handler) {
    // A component that takes in the console's shared rules never uses all of them.
    if (warning.code === 'css_unused_selector' && /[\\/]console[\\/]|[\\/]Control\.svelte$/.test(warning.filename ?? '')) return;
    handler(warning);
  }
};
