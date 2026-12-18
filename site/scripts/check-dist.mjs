#!/usr/bin/env node
/**
 * Quality gate for the built site. Run after `astro build`.
 *
 *   node scripts/check-dist.mjs            everyday check (draft notes are a warning)
 *   node scripts/check-dist.mjs --launch   launch check (draft notes are an error)
 *
 * It reads dist/ only. It changes nothing.
 */
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';

const DIST = fileURLToPath(new URL('../dist/', import.meta.url));
const LAUNCH = process.argv.includes('--launch');
const SITE = 'https://grassrootsorganizing.org';

/** Words the repo truth check says the site may not use yet. */
const BANNED = [
  [/zero[- ]knowledge/i, '"zero-knowledge" (the relay is a stub)'],
  [/100% anonymous/i, '"100% anonymous" (a typed-in name is kept)'],
  [/zero[- ]pii/i, '"zero-PII" (a typed-in name is kept)'],
  [/hipaa/i, '"HIPAA"'],
  [/soc ?2/i, '"SOC 2"'],
  [/#1\b/, '"#1" (no proof)'],
  [/military[- ]grade/i, '"military-grade"'],
  [/free pilot/i, '"free pilot" (pilot terms are not set)'],
  [/schoolhouse rock/i, 'the show name (not ours to use)'],
];

/** First-load JavaScript budget per page, compressed. */
const JS_BUDGET_GZ = 30 * 1024;

const errors = [];
const warnings = [];
const fail = (page, message) => errors.push(`${page}: ${message}`);
const warn = (page, message) => warnings.push(`${page}: ${message}`);

function walk(dir) {
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name);
    return statSync(full).isDirectory() ? walk(full) : [full];
  });
}

const files = walk(DIST);
const rel = (file) => relative(DIST, file).split(sep).join('/');
const fileSet = new Set(files.map(rel));
const htmlFiles = files.filter((file) => file.endsWith('.html'));

function urlPathFor(file) {
  const path = rel(file);
  if (path === 'index.html') return '/';
  if (path.endsWith('/index.html')) return `/${path.slice(0, -'index.html'.length)}`;
  return `/${path}`;
}

/** Does a site-relative link point at a real file in dist? */
function resolves(path) {
  const clean = path.replace(/^\//, '');
  if (clean === '') return fileSet.has('index.html');
  if (fileSet.has(clean)) return true;
  if (clean.endsWith('/')) return fileSet.has(`${clean}index.html`);
  return false;
}

const text = (html) =>
  html
    .replace(/<script[\s\S]*?<\/script>/gi, ' ')
    .replace(/<style[\s\S]*?<\/style>/gi, ' ')
    .replace(/<[^>]+>/g, ' ')
    .replace(/&[a-z#0-9]+;/gi, ' ')
    .replace(/\s+/g, ' ');

/** Turns the handful of HTML entities Astro writes back into the characters people see. */
const decode = (value) =>
  value
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&quot;/g, '"')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&');

const wordCount = (value) => {
  const trimmed = value.trim();
  return trimmed === '' ? 0 : trimmed.split(/\s+/).length;
};

/** The one post that carries the "not legal advice" line. The owner's call: that post only, nowhere else. */
const LEGAL_NOTE_PAGE = '/blog/501c3-safe-organizing-checklist/';
const LEGAL_NOTE = /not legal advice/i;

/** Every short answer under a headline is 40 to 60 words, so it can be quoted whole. */
const ANSWER_WORDS = [40, 60];

const pages = new Map();
for (const file of htmlFiles) pages.set(urlPathFor(file), readFileSync(file, 'utf8'));

let draftNotes = 0;
const summary = [];
const postPages = [];

for (const [page, html] of pages) {
  const is404 = page === '/404.html';

  // --- basics every page needs ---
  if (!/<html[^>]*\slang="en"/.test(html)) fail(page, 'missing lang="en" on <html>');
  const h1s = html.match(/<h1[\s>]/g) ?? [];
  if (h1s.length !== 1) fail(page, `expected exactly one <h1>, found ${h1s.length}`);

  const title = decode(/<title>([^<]*)<\/title>/.exec(html)?.[1] ?? '');
  if (title === '') fail(page, 'missing <title>');
  else if (title.length > 65) warn(page, `title is ${title.length} characters (aim for 65 or fewer)`);

  const description = decode(/<meta name="description" content="([^"]*)"/.exec(html)?.[1] ?? '');
  if (description === '') fail(page, 'missing meta description');
  else if (description.length < 50 || description.length > 165) warn(page, `description is ${description.length} characters (aim for 50 to 165)`);

  const canonical = /<link rel="canonical" href="([^"]*)"/.exec(html)?.[1] ?? '';
  if (!is404) {
    if (canonical !== `${SITE}${page}`) fail(page, `canonical is "${canonical}", expected "${SITE}${page}"`);
  }

  // --- security: the policy is present and nothing needs to be exempted from it ---
  if (!/http-equiv="content-security-policy"/i.test(html)) fail(page, 'missing Content Security Policy meta tag');
  const inlineStyles = html.match(/\sstyle="/g) ?? [];
  if (inlineStyles.length > 0) fail(page, `${inlineStyles.length} inline style attribute(s); the security policy blocks these`);
  const handlers = html.match(/\son[a-z]+="/g) ?? [];
  if (handlers.length > 0) fail(page, `${handlers.length} inline event handler(s)`);

  // --- nothing is loaded from another site ---
  const loads = [...html.matchAll(/<(?:script|img|link|iframe|source|video|audio)\b[^>]*?\s(?:src|href)="([^"]+)"/gi)];
  for (const [tag, url] of loads) {
    if (/^https?:\/\//i.test(url) && !url.startsWith(SITE) && !/rel="(?:canonical|sitemap)"/.test(tag)) {
      fail(page, `loads a file from another site: ${url}`);
    }
  }
  if (/@import\s+url\(\s*["']?https?:/i.test(html) || /url\(\s*["']?https?:/i.test(html)) fail(page, 'CSS loads a file from another site');

  // --- links: every internal link and anchor goes somewhere real ---
  const ids = new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((match) => match[1]));
  for (const [, href] of html.matchAll(/<a\b[^>]*?\shref="([^"]+)"/gi)) {
    if (/^(mailto:|tel:)/i.test(href)) continue;
    if (/^https?:\/\//i.test(href)) {
      if (href.includes('mobiusrelay.org')) fail(page, 'links to mobiusrelay.org (must never be linked)');
      if (/^http:\/\//i.test(href)) fail(page, `links to a page without https: ${href}`);
      continue;
    }
    if (href.startsWith('#')) {
      if (href.length > 1 && !ids.has(href.slice(1))) fail(page, `anchor ${href} has no matching id`);
      continue;
    }
    if (!href.startsWith('/')) {
      fail(page, `relative link "${href}" (use a path starting with /)`);
      continue;
    }
    const [path, hash] = href.split('#');
    if (!resolves(path)) {
      fail(page, `broken link ${href}`);
      continue;
    }
    if (!path.endsWith('/') && !/\.[a-z0-9]+$/i.test(path)) fail(page, `link ${href} is missing its trailing slash`);
    if (hash) {
      const target = pages.get(path);
      if (target && !new RegExp(`\\sid="${hash}"`).test(target)) fail(page, `link ${href} points at a missing id`);
    }
  }

  // --- structured data parses ---
  for (const [, json] of html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)) {
    try {
      const block = JSON.parse(json);
      if (!block['@context'] || !block['@type']) fail(page, 'structured data block is missing @context or @type');
      if (JSON.stringify(block).includes('aggregateRating')) fail(page, 'structured data claims a rating; there are no real reviews');
    } catch (error) {
      fail(page, `structured data does not parse: ${error instanceof Error ? error.message : String(error)}`);
    }
  }

  // --- wording the truth check ruled out ---
  const visible = text(html);
  for (const [pattern, label] of BANNED) {
    if (pattern.test(visible)) fail(page, `uses ${label}`);
  }

  // --- the short answer under a headline is the right length ---
  for (const [, answer] of html.matchAll(/<p[^>]*\sdata-answer(?=[\s>])[^>]*>([\s\S]*?)<\/p>/g)) {
    const words = wordCount(text(answer));
    if (words < ANSWER_WORDS[0] || words > ANSWER_WORDS[1]) fail(page, `short answer is ${words} words (keep it between ${ANSWER_WORDS[0]} and ${ANSWER_WORDS[1]})`);
  }

  // --- blog posts: a named author, a checked date, sources, and honest markup ---
  const isPost = /<article[^>]*\sdata-post="/.test(html);
  if (isPost) {
    postPages.push(page);
    if (!/data-byline[^>]*>[\s\S]{0,200}?Matthew Sexton/.test(html)) fail(page, 'post has no named author');
    if (!/data-last-checked[^>]*>[\s\S]{0,120}?<time datetime="\d{4}-\d{2}-\d{2}"/.test(html)) fail(page, 'post has no "facts last checked" date');
    if (!/\sdata-answer(?=[\s>])/.test(html)) fail(page, 'post has no short answer under its headline');
    const sources = /<ol[^>]*\sdata-sources(?=[\s>])[^>]*>([\s\S]*?)<\/ol>/.exec(html)?.[1] ?? '';
    if ((sources.match(/<a\b/g) ?? []).length === 0) fail(page, 'post lists no sources');
    if (!/"@type":"BlogPosting"/.test(html) || !/"author":\{"@type":"Person","name":"Matthew Sexton"/.test(html)) {
      fail(page, 'post is missing BlogPosting markup with a named author');
    }
    if (!/<meta property="og:type" content="article"/.test(html)) fail(page, 'post should be og:type "article"');
  }

  // --- compare pages: fair by construction ---
  if (/^\/compare\/[a-z0-9-]+\/$/.test(page)) {
    if (!/\sdata-better-when(?=[\s>])/.test(html)) fail(page, 'compare page does not say when the other tool is the better pick');
    const sources = /<ol[^>]*\sdata-sources(?=[\s>])[^>]*>([\s\S]*?)<\/ol>/.exec(html)?.[1] ?? '';
    if ((sources.match(/<a\b/g) ?? []).length === 0) fail(page, 'compare page lists no sources');
    if (!/<time datetime="\d{4}-\d{2}-\d{2}"/.test(html)) fail(page, 'compare page has no "checked on" date');
  }

  // --- the legal note lives on one post only ---
  const hasLegalNote = LEGAL_NOTE.test(text(html));
  if (page === LEGAL_NOTE_PAGE && !hasLegalNote) fail(page, 'is missing its one-line "general information, not legal advice" note');
  if (page !== LEGAL_NOTE_PAGE && hasLegalNote) fail(page, 'carries a "not legal advice" line; that note belongs on the 501(c)(3) post only');

  // --- draft notes block a launch ---
  const notes = (html.match(/data-draft-note/g) ?? []).length;
  draftNotes += notes;

  // --- first-load JavaScript budget ---
  let jsBytes = 0;
  for (const [, body] of html.matchAll(/<script(?![^>]*type="application\/ld\+json")[^>]*>([\s\S]*?)<\/script>/g)) {
    jsBytes += gzipSync(Buffer.from(body)).length;
  }
  for (const [, src] of html.matchAll(/<script[^>]*\ssrc="(\/[^"]+)"/g)) {
    const file = src.replace(/^\//, '');
    if (fileSet.has(file)) jsBytes += gzipSync(readFileSync(join(DIST, file))).length;
    else fail(page, `script ${src} is missing from dist`);
  }
  if (jsBytes > JS_BUDGET_GZ) fail(page, `first-load script is ${(jsBytes / 1024).toFixed(1)} KB compressed (budget ${JS_BUDGET_GZ / 1024} KB)`);

  summary.push({
    page,
    'html gz KB': (gzipSync(Buffer.from(html)).length / 1024).toFixed(1),
    'script gz KB': (jsBytes / 1024).toFixed(1),
    'draft notes': notes,
  });
}

// --- site-wide files ---
for (const required of ['robots.txt', 'sitemap-index.xml', 'llms.txt', 'llms-full.txt', 'feed.xml', 'favicon.svg', '404.html']) {
  if (!fileSet.has(required)) fail('site', `missing ${required}`);
}
if (fileSet.has('robots.txt')) {
  const robots = readFileSync(join(DIST, 'robots.txt'), 'utf8');
  if (!robots.includes(`Sitemap: ${SITE}/sitemap-index.xml`)) fail('robots.txt', 'does not point at the sitemap');
  if (/^Disallow:\s*\/\s*$/m.test(robots)) fail('robots.txt', 'blocks the whole site');
}
const sitemapFiles = [...fileSet].filter((name) => /^sitemap-\d+\.xml$/.test(name));
const sitemapUrls = new Set(sitemapFiles.flatMap((name) => [...readFileSync(join(DIST, name), 'utf8').matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1])));
for (const page of pages.keys()) {
  if (page === '/404.html') continue;
  if (!sitemapUrls.has(`${SITE}${page}`)) fail('sitemap', `is missing ${page}`);
}

// --- llms.txt only points at pages this build really has ---
if (fileSet.has('llms.txt')) {
  const llms = readFileSync(join(DIST, 'llms.txt'), 'utf8');
  for (const [, path] of llms.matchAll(new RegExp(`\\(${SITE}(/[^)\\s]*)\\)`, 'g'))) {
    if (!resolves(path)) fail('llms.txt', `points at ${path}, which is not in this build`);
  }
}

// --- the feed and the full-text file carry exactly the posts this build has ---
if (fileSet.has('feed.xml')) {
  const feed = readFileSync(join(DIST, 'feed.xml'), 'utf8');
  const links = [...feed.matchAll(/<item>[\s\S]*?<link>([^<]+)<\/link>/g)].map((match) => match[1]);
  if (links.length !== postPages.length) fail('feed.xml', `lists ${links.length} post(s) but the site has ${postPages.length}`);
  for (const link of links) {
    if (!link.startsWith(SITE) || !resolves(link.slice(SITE.length))) fail('feed.xml', `lists ${link}, which is not in this build`);
  }
}
if (fileSet.has('llms-full.txt')) {
  const full = readFileSync(join(DIST, 'llms-full.txt'), 'utf8');
  for (const page of postPages) {
    if (!full.includes(`Page: ${SITE}${page}`)) fail('llms-full.txt', `is missing the post at ${page}`);
  }
}
const blogIndex = pages.get('/blog/') ?? '';
for (const page of postPages) {
  if (!blogIndex.includes(`href="${page}"`)) fail('/blog/', `does not link to the post at ${page}`);
}
if (LAUNCH && postPages.length === 0) warn('site', 'this launch build has no approved blog posts, so the blog is empty and left out of the menu');

if (draftNotes > 0) {
  const message = `${draftNotes} draft note(s) still need the owner's words`;
  if (LAUNCH) fail('site', message);
  else warn('site', message);
}

console.table(summary);
for (const message of warnings) console.warn(`WARN  ${message}`);
for (const message of errors) console.error(`ERROR ${message}`);
console.log(`\n${pages.size} pages checked · ${errors.length} error(s) · ${warnings.length} warning(s)${LAUNCH ? ' · launch mode' : ''}`);
process.exit(errors.length > 0 ? 1 : 0);
