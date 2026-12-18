import assert from 'node:assert/strict';
import { test } from 'node:test';
import { answerFits, isVisible, isoDate, longDate, nextPost, postPath, sortPosts } from './posts.ts';

const day = (iso: string): Date => new Date(`${iso}T00:00:00Z`);

test('a post lives under /blog/ unless it names its own address', () => {
  assert.equal(postPath({ id: '3-minute-testimony' }), '/blog/3-minute-testimony/');
  assert.equal(postPath({ id: 'what-is-grassroots-organizing', permalink: '/grassroots-organizing/' }), '/grassroots-organizing/');
});

test('a custom address must start and end with a slash', () => {
  assert.throws(() => postPath({ id: 'x', permalink: 'grassroots-organizing' }), /must start and end with "\/"/);
  assert.throws(() => postPath({ id: 'x', permalink: '/grassroots-organizing' }), /must start and end with "\/"/);
});

test('review builds show every post; launch builds show only approved ones', () => {
  assert.equal(isVisible({ approved: false }, false), true);
  assert.equal(isVisible({ approved: true }, false), true);
  assert.equal(isVisible({ approved: false }, true), false);
  assert.equal(isVisible({ approved: true }, true), true);
});

test('posts sort by their order number, then newest first, then name', () => {
  const posts = [
    { id: 'b', order: 2, pubDate: day('2026-12-01') },
    { id: 'c', order: 2, pubDate: day('2026-12-06') },
    { id: 'a', order: 1, pubDate: day('2026-11-01') },
    { id: 'd', order: 2, pubDate: day('2026-12-06') },
  ];
  assert.deepEqual(
    sortPosts(posts).map((post) => post.id),
    ['a', 'c', 'd', 'b'],
  );
  assert.equal(posts[0].id, 'b', 'the list passed in is left alone');
});

test('the next post follows the current one and wraps around at the end', () => {
  const posts = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];
  assert.equal(nextPost(posts, 'a')?.id, 'b');
  assert.equal(nextPost(posts, 'c')?.id, 'a');
});

test('there is no next post when the post stands alone or is not in the list', () => {
  assert.equal(nextPost([{ id: 'a' }], 'a'), undefined);
  assert.equal(nextPost([{ id: 'a' }, { id: 'b' }], 'zzz'), undefined);
  assert.equal(nextPost([], 'a'), undefined);
});

test('dates print the calendar day that was written, whatever the time zone', () => {
  assert.equal(isoDate(day('2026-12-06')), '2026-12-06');
  assert.equal(longDate(day('2026-12-06')), 'December 6, 2026');
  assert.equal(longDate(day('2027-01-01')), 'January 1, 2027');
});

test('the short answer under a headline is 40 to 60 words', () => {
  const words = (count: number): string => Array.from({ length: count }, () => 'word').join(' ');
  assert.equal(answerFits(words(39)), false);
  assert.equal(answerFits(words(40)), true);
  assert.equal(answerFits(words(60)), true);
  assert.equal(answerFits(words(61)), false);
  assert.equal(answerFits(''), false);
});
