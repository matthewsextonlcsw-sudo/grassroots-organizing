import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { contrastRatio } from './contrast.ts';

const css = readFileSync(new URL('../styles/tokens.css', import.meta.url), 'utf8');

function token(name: string): string {
  const match = css.match(new RegExp(`--${name}:\\s*(#[0-9a-fA-F]{6})\\s*;`));
  assert.ok(match, `token --${name} not found in tokens.css`);
  return match[1];
}

test('contrastRatio matches the known black and white values', () => {
  assert.equal(Math.round(contrastRatio('#000000', '#ffffff')), 21);
  assert.equal(contrastRatio('#ffffff', '#ffffff'), 1);
});

// Every pair below is a real text-on-background combination used on the site.
// WCAG AA needs 4.5 to 1 for normal text.
const TEXT_PAIRS: Array<[string, string]> = [
  ['ink', 'paper'],
  ['ink', 'paper-2'],
  ['ink', 'card'],
  ['ink', 'mustard'],
  ['ink', 'mustard-soft'],
  ['ink', 'teal-soft'],
  ['ink', 'green-soft'],
  ['ink', 'red-soft'],
  ['ink', 'coral'],
  ['ink-soft', 'paper'],
  ['ink-soft', 'card'],
  ['ink-soft', 'paper-2'],
  ['white', 'brick'],
  ['white', 'brick-deep'],
  ['white', 'teal'],
  ['white', 'dusk'],
  ['paper', 'ink'],
  ['brick-deep', 'paper'],
  ['brick-deep', 'mustard-soft'],
  ['teal', 'paper'],
  ['green', 'green-soft'],
  ['paper', 'soil'],
  ['root', 'soil'],
];

for (const [fg, bg] of TEXT_PAIRS) {
  test(`${fg} on ${bg} passes AA contrast`, () => {
    const ratio = contrastRatio(token(fg), token(bg));
    assert.ok(ratio >= 4.5, `${fg} on ${bg} is only ${ratio.toFixed(2)} to 1`);
  });
}
