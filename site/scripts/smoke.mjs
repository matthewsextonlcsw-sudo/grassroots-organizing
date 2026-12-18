#!/usr/bin/env node
/**
 * Browser smoke test for the built site. It drives a real Chrome through the things
 * that unit tests can't see: the security policy, the hero's three modes, the tools.
 *
 *   pnpm build && pnpm preview        (in one terminal)
 *   pnpm test:e2e                     (in another)
 *
 * Uses the Chrome already on this Mac, with a throwaway profile. It downloads nothing.
 */
import puppeteer from 'puppeteer-core';

const BASE = process.env.SITE_URL ?? 'http://127.0.0.1:4321';
const CHROME = process.env.CHROME_PATH ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const SITE = 'https://grassrootsorganizing.org';
const FINAL_SCENE = 'stage b1 b2 b3 b4 b5';

/** Every page the build lists in its sitemap, so a new page is tested the day it is added. */
async function sitemapPages() {
  const xml = await (await fetch(`${BASE}/sitemap-0.xml`)).text();
  const paths = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1].replace(SITE, ''));
  if (paths.length === 0) throw new Error(`no pages found in ${BASE}/sitemap-0.xml. Is \`pnpm preview\` running?`);
  return paths.sort();
}

const PAGES = await sitemapPages();

const results = [];
function check(name, ok, detail = '') {
  results.push({ check: name, result: ok ? 'pass' : 'FAIL', detail: ok ? '' : String(detail).slice(0, 140) });
}

const browser = await puppeteer.launch({
  executablePath: CHROME,
  headless: true,
  // the mock keychain keeps this throwaway browser from asking macOS for the real one
  args: ['--no-first-run', '--disable-extensions', '--use-mock-keychain', '--password-store=basic'],
});

/** Opens a page that records console errors, policy violations and requests to other sites. */
async function open(path, setup) {
  const page = await browser.newPage();
  const problems = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(String(error)));
  page.on('request', (request) => {
    const url = request.url();
    if (!url.startsWith(BASE) && !url.startsWith('data:')) problems.push(`request to another site: ${url}`);
  });
  await page.evaluateOnNewDocument(() => {
    document.addEventListener('securitypolicyviolation', (event) => {
      console.error(`security policy blocked ${event.violatedDirective}: ${event.blockedURI || 'inline'}`);
    });
  });
  await page.setViewport({ width: 1440, height: 900 });
  if (setup) await setup(page);
  const response = await page.goto(BASE + path, { waitUntil: 'networkidle0' });
  return { page, problems, status: response?.status() ?? 0 };
}

const stageClass = (page) => page.$eval('#hero-stage', (stage) => stage.getAttribute('class'));

try {
  // 1. every page loads with no errors, no blocked content, and nothing fetched from elsewhere
  for (const path of PAGES) {
    const { page, problems, status } = await open(path);
    await new Promise((resolve) => setTimeout(resolve, 300));
    check(`${path} loads clean`, status === 200 && problems.length === 0, `status ${status} ${problems.join(' | ')}`);
    await page.close();
  }

  // 2. phone width: nothing spills sideways
  for (const path of PAGES) {
    const { page } = await open(path, (p) => p.setViewport({ width: 375, height: 812, isMobile: true }));
    const spill = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    check(`${path} fits a 375px phone`, spill <= 0, `${spill}px too wide`);
    await page.close();
  }

  // 3. keyboard: the first Tab lands on a visible "Skip to content" link
  {
    const { page } = await open('/');
    await page.keyboard.press('Tab');
    const skip = await page.evaluate(() => {
      const active = document.activeElement;
      const box = active?.getBoundingClientRect();
      return { text: active?.textContent?.trim(), top: box?.top ?? -1 };
    });
    check('first Tab reaches a visible skip link', skip.text === 'Skip to content' && skip.top >= 0, JSON.stringify(skip));
    await page.close();
  }

  // 4. hero with motion welcome: plays from beat 1 to the sunrise, and Pause really pauses
  {
    const { page } = await open('/');
    await page.waitForFunction(() => document.querySelector('#hero-stage')?.classList.contains('live'), { timeout: 5000 });
    const first = await stageClass(page);
    check('hero starts at the first beat', first.includes('b1') && !first.includes('b3'), first);
    await page.waitForFunction(() => document.querySelector('#hero-stage')?.classList.contains('b5'), { timeout: 20000 });
    check('hero reaches the sunrise on its own', true);
    const resting = await page.$eval('#hero-toggle', (button) => button.textContent);
    check('hero offers "Pause motion" while resting', resting === 'Pause motion', resting);
    await page.click('#hero-toggle');
    const paused = await stageClass(page);
    check('Pause stops the motion', paused.includes('paused'), paused);
    await page.click('#hero-replay');
    await new Promise((resolve) => setTimeout(resolve, 400));
    const replayed = await stageClass(page);
    check('Replay rewinds the story', !replayed.includes('b5') && !replayed.includes('paused'), replayed);
    await page.close();
  }

  // 5. hero for someone who asked for reduced motion: finished scene, nothing moving
  {
    const { page } = await open('/', (p) => p.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]));
    await new Promise((resolve) => setTimeout(resolve, 1500));
    const klass = await stageClass(page);
    const moving = await page.evaluate(() => document.getAnimations().filter((animation) => animation.playState === 'running').length);
    const offer = await page.$eval('#hero-toggle', (button) => button.textContent);
    check('reduced motion shows the finished scene', klass === FINAL_SCENE, klass);
    check('reduced motion has nothing animating', moving === 0, `${moving} running`);
    check('reduced motion still offers "Play the story"', offer === 'Play the story', offer);
    await page.close();
  }

  // 6. hero with scripts off: finished scene, headline readable, no dead buttons showing
  {
    const { page } = await open('/', (p) => p.setJavaScriptEnabled(false));
    const klass = await stageClass(page);
    const headline = await page.$eval('h1', (h1) => h1.textContent?.trim());
    const hiddenControls = await page.$eval('#hero-toggle', (button) => button.hidden);
    check('no scripts: finished scene is shown', klass === FINAL_SCENE, klass);
    check('no scripts: headline is there', Boolean(headline && headline.length > 10), headline);
    check('no scripts: play controls stay hidden', hiddenControls === true);
    await page.close();
  }

  // 7. the timer: checks a draft against the limit and counts down
  {
    const { page } = await open('/tools/speech-timer/');
    await page.type('#part-2', 'Last spring a car clipped a stroller at the corner by the school.');
    const fits = await page.$eval('#fit', (box) => `${box.dataset.state}: ${box.textContent}`);
    check('timer says a short draft fits', fits.startsWith('fits:'), fits);
    await page.click('#start');
    await new Promise((resolve) => setTimeout(resolve, 1300));
    const running = await page.evaluate(() => ({
      clock: document.querySelector('#clock')?.textContent,
      phase: document.querySelector('#timer')?.getAttribute('data-phase'),
    }));
    check('timer counts down after Start', running.clock !== '3:00' && running.phase === 'go', JSON.stringify(running));
    const stored = await page.evaluate(() => window.localStorage.length);
    check('timer stores nothing unless asked', stored === 0, `${stored} item(s) in storage`);
    await page.close();
  }

  // 8. the Action Sheet: typing fills the paper, and typed tags stay plain text
  {
    const { page } = await open('/tools/action-sheet/');
    await page.type('#f-group', 'Maple Street Neighbors');
    await page.type('#f-change', '<b>A crosswalk</b> at Maple and 3rd');
    const sheet = await page.evaluate(() => ({
      group: document.querySelector('[data-out="group-place"]')?.textContent,
      change: document.querySelector('[data-out="change"]')?.textContent,
      injected: Boolean(document.querySelector('[data-out="change"] b')),
    }));
    check('sheet fills in as you type', sheet.group === 'Maple Street Neighbors', JSON.stringify(sheet));
    check('sheet treats typed tags as plain text', sheet.injected === false && String(sheet.change).includes('<b>'), JSON.stringify(sheet));
    await page.close();
  }

  // 9. the blog: the menu knows where you are, and a post carries its author, answer and sources
  {
    const { page } = await open('/blog/3-minute-testimony/');
    const post = await page.evaluate(() => ({
      current: document.querySelector('.nav-wide a[aria-current="page"]')?.textContent?.trim(),
      byline: document.querySelector('[data-byline]')?.textContent?.replace(/\s+/g, ' ').trim(),
      answerWords: document.querySelector('[data-answer]')?.textContent?.trim().split(/\s+/).length ?? 0,
      sources: document.querySelectorAll('[data-sources] a').length,
      draft: Boolean(document.querySelector('[data-draft-note]')),
    }));
    check('a post marks Blog as the current section', post.current === 'Blog', JSON.stringify(post));
    check('a post names its author', String(post.byline).includes('Matthew Sexton'), JSON.stringify(post));
    check('a post opens with a 40 to 60 word answer', post.answerWords >= 40 && post.answerWords <= 60, `${post.answerWords} words`);
    check('a post lists its sources', post.sources >= 1, `${post.sources} source link(s)`);
    await page.close();
  }
  {
    const { page } = await open('/grassroots-organizing/');
    const current = await page.evaluate(() => document.querySelector('.nav-wide a[aria-current="page"]')?.textContent?.trim());
    check('the guide counts as part of the blog in the menu', current === 'Blog', String(current));
    await page.close();
  }

  // 10. wide tables turn into cards on a phone instead of scrolling sideways
  for (const [path, selector] of [
    ['/blog/public-comment-rules-biggest-cities/', '.rules'],
    ['/compare/', '.cmp'],
    ['/compare/signal/', '.cmp'],
  ]) {
    const { page } = await open(path, (p) => p.setViewport({ width: 375, height: 812, isMobile: true }));
    const table = await page.evaluate((root) => {
      const row = document.querySelector(`${root} tbody tr`);
      const cell = document.querySelector(`${root} tbody td`);
      const box = document.querySelector(`${root} table`)?.getBoundingClientRect();
      const rowHead = document.querySelector(`${root} tbody th`)?.getBoundingClientRect();
      return {
        rowDisplay: row ? getComputedStyle(row).display : 'missing',
        label: cell ? getComputedStyle(cell, '::before').content : 'missing',
        right: Math.round(box?.right ?? 9999),
        headHidden: (document.querySelector(`${root} thead`)?.getBoundingClientRect().width ?? 99) <= 1,
        // the row's own heading has to run the full width of its card, not squeeze into a sliver
        rowHeadShare: box && rowHead ? Math.round((rowHead.width / box.width) * 100) : 0,
      };
    }, selector);
    const stacked =
      table.rowDisplay !== 'table-row' && table.label !== 'none' && table.label !== 'missing' && table.right <= 375 && table.headHidden && table.rowHeadShare >= 90;
    check(`${path} table stacks into cards on a phone`, stacked, JSON.stringify(table));
    await page.close();
  }

  // 11. the feed and the full-text file are served as what they are
  for (const [path, type] of [
    ['/feed.xml', 'xml'],
    ['/llms-full.txt', 'text/plain'],
    ['/llms.txt', 'text/plain'],
  ]) {
    const response = await fetch(BASE + path);
    const contentType = response.headers.get('content-type') ?? '';
    check(`${path} is served as ${type}`, response.status === 200 && contentType.includes(type), `status ${response.status}, type ${contentType}`);
  }
} finally {
  await browser.close();
}

const failed = results.filter((row) => row.result !== 'pass');
console.table(results.map((row) => (row.detail ? row : { check: row.check, result: row.result })));
console.log(`\n${results.length} checks · ${failed.length} failed`);
process.exit(failed.length > 0 ? 1 : 0);
