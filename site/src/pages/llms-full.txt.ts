/**
 * /llms-full.txt: the site's long-form content as one plain-text file, for AI tools that read it.
 * Built from the same data as the pages, so it can't drift: the posts in this build, the
 * city table, and the comparison table.
 */
import { CENSUS_SOURCE, CITY_RULES, CITY_RULES_CHECKED } from '../data/city-comment-rules.ts';
import { COMPARE_CHECKED, COMPARE_ROWS, COMPARE_SOURCES, OTHER_TOOLS, OURS } from '../data/compare.ts';
import { getPosts } from '../lib/blog.ts';
import { isoDate } from '../lib/posts.ts';
import { SITE, absoluteUrl } from '../lib/site.ts';

const RULE = '\n\n---\n\n';

function cityTable(): string {
  const rows = CITY_RULES.map((row) =>
    [
      `### ${row.city}, ${row.state} (${row.body})`,
      `- How long you get: ${row.speak}`,
      `- How to sign up: ${row.signUp}`,
      ...(row.note ? [`- Note: ${row.note}`] : []),
      ...row.sources.map((source) => `- Source: ${source.label}: ${source.url}`),
    ].join('\n'),
  );
  return [
    `Public comment rules at the city councils of the ten largest U.S. cities. Checked on ${CITY_RULES_CHECKED}.`,
    `The ten cities are the most populous in the 2020 Census (${CENSUS_SOURCE.url}).`,
    ...rows,
  ].join('\n\n');
}

function compareSection(): string {
  const tools = [OURS, ...OTHER_TOOLS];
  const rows = COMPARE_ROWS.map((row) =>
    [
      `### ${row.label}`,
      ...tools.map((tool) => {
        const cell = row.cells[tool.id];
        const sources = cell.sources.map((key) => (tool.id === 'us' ? absoluteUrl(key) : COMPARE_SOURCES[key].url)).join(' , ');
        return `- ${tool.name}: ${cell.text} (${sources})`;
      }),
    ].join('\n'),
  );
  const picks = OTHER_TOOLS.map((tool) =>
    [
      `### ${tool.name} or ${OURS.name}?`,
      `Page: ${absoluteUrl(`/compare/${tool.id}/`)}`,
      tool.answer,
      `Pick ${tool.name} when: ${tool.betterWhen.join(' ')}`,
      `Pick ${OURS.name} when: ${tool.pickUsWhen.join(' ')}`,
      `Using both: ${tool.together}`,
    ].join('\n'),
  );
  return [
    `# Organizing tools compared`,
    `Page: ${absoluteUrl('/compare/')}`,
    `Every fact about another tool comes from that tool's own site, read on ${COMPARE_CHECKED}. Prices and features change.`,
    ...rows,
    ...picks,
  ].join('\n\n');
}

export async function GET(): Promise<Response> {
  const posts = await getPosts();

  const intro = [
    `# ${SITE.name}: full text`,
    `> ${SITE.summary} It is nonpartisan and open to any lawful group.`,
    `Published by ${SITE.publisher}. Posts are written by ${SITE.author}, ${SITE.authorTitle}. Contact: ${SITE.email}`,
    `Short index of the site: ${absoluteUrl('/llms.txt')}`,
  ].join('\n\n');

  const articles = posts.map((post) => {
    const { data, body } = post.entry;
    return [
      `# ${data.title}`,
      `Page: ${absoluteUrl(post.path)}`,
      `By ${SITE.author}, ${SITE.authorTitle}. Facts last checked ${isoDate(data.lastChecked)}.`,
      `Short answer: ${data.answer}`,
      ...(data.dataset === 'city-comment-rules' ? [cityTable()] : []),
      // links inside a post are written as site paths; spell them out so they work outside the site
      (body ?? '').trim().replace(/\]\(\//g, `](${SITE.url}/`),
      ...(data.legalNote ? ['This post is general information, not legal advice.'] : []),
      ['Sources:', ...data.sources.map((source) => `- ${source.label}: ${source.url.startsWith('/') ? absoluteUrl(source.url) : source.url}`)].join('\n'),
    ].join('\n\n');
  });

  const text = [intro, ...articles, compareSection()].join(RULE);
  return new Response(`${text}\n`, { headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
}
