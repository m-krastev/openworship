import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cssUrl } from './cssUrl.js';

test('plain addresses are wrapped in a quoted url()', () => {
  assert.equal(cssUrl('/api/themes/A%20B/bg?v=1&w=960'), 'url("/api/themes/A%20B/bg?v=1&w=960")');
});

test("quotes, backslashes and line breaks can't break out of the url", () => {
  assert.equal(cssUrl("/x/Pastor's.jpg"), `url("/x/Pastor's.jpg")`);
  assert.equal(cssUrl('/x/a"); color: red; ("'), 'url("/x/a\\"); color: red; (\\"")');
  assert.equal(cssUrl('C:\\pics\\a.jpg'), 'url("C:\\\\pics\\\\a.jpg")');
  assert.equal(cssUrl('/a\nb'), 'url("/a%0Ab")');
  assert.equal(cssUrl(null), 'url("")');
});
