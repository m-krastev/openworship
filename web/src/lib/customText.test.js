import { test } from 'node:test';
import assert from 'node:assert/strict';
import { customSlidesToText, customTextToSlides } from './customText.js';

test('slides separated by blank lines', () => {
  assert.deepEqual(customTextToSlides('Добре дошли\n\nМолитва\nред 2\n\n\n'), ['Добре дошли', 'Молитва\nред 2']);
  assert.deepEqual(customTextToSlides(''), []);
});

test('a slide with a blank line inside survives opening and saving', () => {
  const slides = ['Обяви\n\nвторник: молитва', 'Неделя'];
  const text = customSlidesToText(slides);
  assert.equal(text, 'Обяви\n\nвторник: молитва\n[===]\nНеделя');
  assert.deepEqual(customTextToSlides(text), slides);
});

test('[===] lines separate slides when typed', () => {
  assert.deepEqual(customTextToSlides('a\n\nb\n  [===]  \nc'), ['a\n\nb', 'c']);
  assert.deepEqual(customTextToSlides('a\r\n[===]\r\nb'), ['a', 'b']);
});

test('ordinary slides round-trip as before', () => {
  const slides = ['МОЛИМ ДА\nИЗКЛЮЧИТЕ ЗВУКА', 'НИЕ СМЕ ЗАПАЛЕНО СВЕТИЛО,\n ПОСТАВЕНО НА СВЕТИЛНИК'];
  assert.equal(customSlidesToText(slides), slides.join('\n\n'));
  assert.deepEqual(customTextToSlides(customSlidesToText(slides)), slides);
});
