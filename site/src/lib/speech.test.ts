import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  DEFAULT_WPM,
  clampWpm,
  countWords,
  estimateSeconds,
  fit,
  formatClock,
  maxWords,
  phaseFor,
} from './speech.ts';

test('countWords ignores extra spaces, line breaks and empty text', () => {
  assert.equal(countWords(''), 0);
  assert.equal(countWords('   \n  '), 0);
  assert.equal(countWords('Hello world'), 2);
  assert.equal(countWords('Hello,   world!\nNew line'), 4);
  assert.equal(countWords("don't stop"), 2);
  assert.equal(countWords('well-known fact'), 2);
});

test('estimateSeconds uses 130 words a minute by default', () => {
  assert.equal(DEFAULT_WPM, 130);
  assert.equal(estimateSeconds(390), 180);
  assert.equal(estimateSeconds(130), 60);
  assert.equal(estimateSeconds(65), 30);
  assert.equal(estimateSeconds(0), 0);
  assert.equal(estimateSeconds(150, 150), 60);
});

test('estimateSeconds never divides by a bad pace', () => {
  assert.equal(estimateSeconds(130, 0), 60);
  assert.equal(estimateSeconds(130, Number.NaN), 60);
});

test('maxWords tells you how many words fit a time limit', () => {
  assert.equal(maxWords(180), 390);
  assert.equal(maxWords(120), 260);
  assert.equal(maxWords(90), 195);
  assert.equal(maxWords(0), 0);
});

test('formatClock shows minutes and seconds, and marks overtime with a plus', () => {
  assert.equal(formatClock(180), '3:00');
  assert.equal(formatClock(65), '1:05');
  assert.equal(formatClock(7), '0:07');
  assert.equal(formatClock(0), '0:00');
  assert.equal(formatClock(600), '10:00');
  assert.equal(formatClock(-5), '+0:05');
});

test('phaseFor moves from ready to go to wrap to last to over', () => {
  assert.equal(phaseFor(180, false), 'ready');
  assert.equal(phaseFor(100, true), 'go');
  assert.equal(phaseFor(31, true), 'go');
  assert.equal(phaseFor(30, true), 'wrap');
  assert.equal(phaseFor(11, true), 'wrap');
  assert.equal(phaseFor(10, true), 'last');
  assert.equal(phaseFor(1, true), 'last');
  assert.equal(phaseFor(0, true), 'over');
  assert.equal(phaseFor(-3, true), 'over');
});

test('fit says whether a draft fits the limit and by how much it runs over', () => {
  assert.deepEqual(fit(300, 180), { seconds: 138, overBy: 0, fits: true, maxWords: 390 });
  assert.deepEqual(fit(400, 180), { seconds: 185, overBy: 5, fits: false, maxWords: 390 });
  assert.deepEqual(fit(390, 180), { seconds: 180, overBy: 0, fits: true, maxWords: 390 });
});

test('clampWpm keeps the pace in a sane speaking range', () => {
  assert.equal(clampWpm(50), 90);
  assert.equal(clampWpm(500), 200);
  assert.equal(clampWpm(130), 130);
  assert.equal(clampWpm(Number.NaN), 130);
});
