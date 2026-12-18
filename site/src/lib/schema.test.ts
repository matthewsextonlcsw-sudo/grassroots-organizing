import assert from 'node:assert/strict';
import { test } from 'node:test';
import { blogPostingSchema, webPageSchema } from './schema.ts';

const day = (iso: string): Date => new Date(`${iso}T00:00:00Z`);

test('a post is marked up as a blog post with a named author and publisher', () => {
  const schema = blogPostingSchema({
    title: 'How to speak for three minutes',
    description: 'A short description.',
    path: '/blog/3-minute-testimony/',
    pubDate: day('2026-12-06'),
  });

  assert.equal(schema['@context'], 'https://schema.org');
  assert.equal(schema['@type'], 'BlogPosting');
  assert.equal(schema.headline, 'How to speak for three minutes');
  assert.equal(schema.url, 'https://grassrootsorganizing.org/blog/3-minute-testimony/');
  assert.equal(schema.mainEntityOfPage, schema.url);
  assert.equal(schema.datePublished, '2026-12-06');
  assert.equal(schema.dateModified, '2026-12-06');
  assert.deepEqual(schema.author, {
    '@type': 'Person',
    name: 'Matthew Sexton',
    jobTitle: 'Licensed Clinical Social Worker',
    url: 'https://grassrootsorganizing.org/about/',
  });
  assert.deepEqual(schema.publisher, { '@type': 'Organization', name: 'Mental Wealth Solutions', url: 'https://mentalwealthsolutions.org' });
});

test('an edited post reports the day it was last changed', () => {
  const schema = blogPostingSchema({
    title: 'T',
    description: 'D',
    path: '/blog/t/',
    pubDate: day('2026-12-06'),
    updatedDate: day('2027-02-01'),
  });
  assert.equal(schema.datePublished, '2026-12-06');
  assert.equal(schema.dateModified, '2027-02-01');
});

test('no post markup ever claims a star rating or a review', () => {
  const text = JSON.stringify(blogPostingSchema({ title: 'T', description: 'D', path: '/blog/t/', pubDate: day('2026-12-06') }));
  assert.equal(/rating|review/i.test(text), false);
});

test('a compare page is a plain web page with the day its facts were checked', () => {
  const schema = webPageSchema({
    title: 'Grassroots Organizing vs Signal',
    description: 'A fair comparison.',
    path: '/compare/signal/',
    checked: '2026-12-06',
  });
  assert.equal(schema['@type'], 'WebPage');
  assert.equal(schema.name, 'Grassroots Organizing vs Signal');
  assert.equal(schema.url, 'https://grassrootsorganizing.org/compare/signal/');
  assert.equal(schema.dateModified, '2026-12-06');
  assert.equal(/rating|review/i.test(JSON.stringify(schema)), false);
});
