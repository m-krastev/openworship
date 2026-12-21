import { test } from 'node:test';
import assert from 'node:assert/strict';
import { favouriteSet, filterFavourites, loadFavouritesOnly, saveFavouritesOnly, toggledValue } from './favourites.js';

const songs = [
  { id: 79, title: '79-mrazen-i-syden' },
  { id: 12, title: 'Amazing Grace' },
  { id: 336, title: 'Как велик си Ти' }
];

test('a snapshot without favourites gives an empty set', () => {
  assert.equal(favouriteSet(undefined).size, 0);
  assert.equal(favouriteSet(null).size, 0);
  assert.deepEqual([...favouriteSet([336, 12])], [336, 12]);
});

test('search results keep their order; the filter keeps only favourites', () => {
  const favs = favouriteSet([336, 12]);
  assert.equal(filterFavourites(songs, favs, false), songs, 'unfiltered: the same list');
  assert.deepEqual(filterFavourites(songs, favs, true).map((s) => s.id), [12, 336]);
  assert.deepEqual(filterFavourites(songs, favouriteSet([]), true), []);
  assert.deepEqual(filterFavourites(null, favs, true), []);
});

test('clicking the star toggles', () => {
  const favs = favouriteSet([12]);
  assert.equal(toggledValue(favs, 12), false);
  assert.equal(toggledValue(favs, 79), true);
});

test('the filter choice is remembered, and storage errors are ignored', () => {
  const mem = new Map();
  const storage = { getItem: (k) => mem.get(k) ?? null, setItem: (k, v) => mem.set(k, v) };
  assert.equal(loadFavouritesOnly(storage), false);
  saveFavouritesOnly(true, storage);
  assert.equal(loadFavouritesOnly(storage), true);
  saveFavouritesOnly(false, storage);
  assert.equal(loadFavouritesOnly(storage), false);
  const broken = { getItem: () => { throw new Error('denied'); }, setItem: () => { throw new Error('full'); } };
  assert.equal(loadFavouritesOnly(broken), false);
  saveFavouritesOnly(true, broken);
  assert.equal(loadFavouritesOnly(undefined), false);
});
