#!/usr/bin/env node
/**
 * Prints the scores and the failed checks from the Lighthouse reports in reports/.
 * Read-only. Run Lighthouse first (see the README section in package.json scripts).
 */
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const DIR = fileURLToPath(new URL('../reports/', import.meta.url));
const files = readdirSync(DIR).filter((name) => name.endsWith('.report.json'));

const rows = [];
const problems = [];

for (const name of files) {
  const report = JSON.parse(readFileSync(`${DIR}${name}`, 'utf8'));
  const score = (id) => Math.round((report.categories[id]?.score ?? 0) * 100);
  const metric = (id) => report.audits[id]?.displayValue ?? 'n/a';
  rows.push({
    page: name.replace('.report.json', ''),
    performance: score('performance'),
    accessibility: score('accessibility'),
    'best practices': score('best-practices'),
    seo: score('seo'),
    'largest paint': metric('largest-contentful-paint'),
    'layout shift': metric('cumulative-layout-shift'),
    'blocking time': metric('total-blocking-time'),
  });
  for (const category of Object.values(report.categories)) {
    for (const ref of category.auditRefs) {
      const audit = report.audits[ref.id];
      if (!audit || audit.score === null || audit.score >= 0.9) continue;
      if (audit.scoreDisplayMode === 'informative' || audit.scoreDisplayMode === 'notApplicable' || audit.scoreDisplayMode === 'manual') continue;
      const items = (audit.details?.items ?? [])
        .slice(0, 3)
        .map((item) => item.node?.snippet ?? item.url ?? item.source?.url ?? '')
        .filter(Boolean)
        .map((text) => String(text).slice(0, 110));
      problems.push(`${name.replace('.report.json', '')} · ${category.title} · ${audit.title}${items.length ? `\n      ${items.join('\n      ')}` : ''}`);
    }
  }
}

console.table(rows);
if (problems.length === 0) console.log('No failed checks.');
else console.log(`Failed checks:\n  - ${[...new Set(problems)].join('\n  - ')}`);
