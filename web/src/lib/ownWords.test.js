import { test } from 'node:test';
import assert from 'node:assert/strict';
import { intoOther, whereNow } from './ownWords.js';

// "V1=words" or "id:V1=words"; without an id, the place in the list.
const list = (text) =>
  text.split(' ').map((x, i) => {
    const [, id = `s${i}`, tag, raw_text] = x.match(/^(?:(\w+):)?(\w+)=(.*)$/);
    return { id, tag, raw_text };
  });
const was = list('a:V1=a r:C1=r b:V2=b r2:C1=r');
const slides = (...texts) => texts.map((text, from) => ({ from, text }));
const texts = (all) => all.map((s) => s.text).join(' ');

test('the same verse, and the same one of several', () => {
  const at = (now) => [0, 1, 2, 3].map((i) => whereNow(i, was, list(now)));
  assert.deepEqual(at('n0:I1=i n1:V1=a n2:C1=r n3:V2=b n4:C1=r'), [1, 2, 3, 4]);
  // Changed by somebody else, in a song edited in the library (other ids): by the tag.
  assert.deepEqual(at('n0:V1=new n1:C1=new n2:V2=b n3:C1=new'), [0, 1, 2, 3]);
  // Left out: nowhere, and not at the nearest one.
  assert.deepEqual(at('r:C1=r a:V1=a'), [1, 0, -1, 0]);
  assert.deepEqual(at('a:V1=a r:C1=new'), [0, 1, -1, -1]);
});

test('what both changed is kept, and of the same slide what was typed here', () => {
  // The other one changed V1; here V2.
  assert.equal(texts(intoOther(was, slides('a', 'r', 'mine', 'r'), list('a:V1=theirs r:C1=r b:V2=b r2:C1=r'))), 'theirs r mine r');
  assert.equal(texts(intoOther(was, slides('a', 'r', 'mine', 'r'), list('a:V1=a r:C1=r b:V2=theirs r2:C1=r'))), 'a r mine r');
  // The other one put V2 first and left the last chorus out.
  assert.deepEqual(intoOther(was, slides('mine', 'r', 'b', 'r'), list('b:V2=b a:V1=a r:C1=r')), [{ from: 0, text: 'b' }, { from: 1, text: 'mine' }, { from: 2, text: 'r' }]);
  // Put in another order here.
  const turned = [{ from: 2, text: 'b' }, { from: 0, text: 'mine' }];
  assert.deepEqual(intoOther(was, turned, list('a:V1=a r:C1=r b:V2=theirs r2:C1=r')), [{ from: 2, text: 'theirs' }, { from: 0, text: 'mine' }]);
});

test('a slide that the other one left out does not overwrite another', () => {
  assert.equal(intoOther(was, slides('a', 'r', 'mine', 'r'), list('a:V1=a r:C1=r r2:C1=r')), null);
  // The rest can still be saved, and a chorus that is there once less has its new words.
  assert.equal(texts(intoOther(was, slides('mine', 'r', 'b', 'r'), list('a:V1=a r:C1=r r2:C1=r'))), 'mine r r');
  assert.equal(texts(intoOther(was, slides('a', 'mine', 'b', 'mine'), list('a:V1=a r:C1=r b:V2=b'))), 'a mine b');
  // Custom slides are numbered anew: the second one is now the first.
  const custom = list('x:1=a y:2=b z:3=c');
  assert.equal(texts(intoOther(custom, slides('a', 'b', 'mine'), list('y:1=b z:2=c'), true)), 'b mine');
  assert.equal(intoOther(custom, slides('mine', 'b', 'c'), list('y:1=b z:2=c'), true), null);
  assert.equal(intoOther(custom, [{ from: 0, text: 'a' }], list('y:1=b z:2=c'), true), null);
});
