/**
 * Small rules for the blog. No Astro imports here, so all of it runs under `node --test`.
 */
import { countWords } from './speech.ts';

export interface PostAddress {
  /** The file name without ".md". */
  id: string;
  /** Set only when a post lives outside /blog/, like the guide at /grassroots-organizing/. */
  permalink?: string;
}

/** Where a post lives on the site. */
export function postPath(post: PostAddress): string {
  if (post.permalink === undefined) return `/blog/${post.id}/`;
  if (!post.permalink.startsWith('/') || !post.permalink.endsWith('/')) {
    throw new Error(`permalink "${post.permalink}" must start and end with "/"`);
  }
  return post.permalink;
}

/**
 * Review builds show every post so the owner can read them.
 * Launch builds leave out anything he has not approved yet.
 */
export function isVisible(post: { approved: boolean }, launch: boolean): boolean {
  return launch ? post.approved : true;
}

export interface Sortable {
  id: string;
  order: number;
  pubDate: Date;
}

/** Lowest order number first, then newest, then by name. Returns a new list. */
export function sortPosts<T extends Sortable>(posts: readonly T[]): T[] {
  return [...posts].sort((a, b) => a.order - b.order || b.pubDate.getTime() - a.pubDate.getTime() || a.id.localeCompare(b.id));
}

/** The post to read after this one. Wraps to the first post at the end of the list. */
export function nextPost<T extends { id: string }>(posts: readonly T[], currentId: string): T | undefined {
  const index = posts.findIndex((post) => post.id === currentId);
  if (index === -1 || posts.length < 2) return undefined;
  return posts[(index + 1) % posts.length];
}

/** 2026-12-06. Dates in post files are plain calendar days, so they are read as UTC. */
export function isoDate(date: Date): string {
  return date.toISOString().slice(0, 10);
}

/** December 6, 2026 */
export function longDate(date: Date): string {
  return new Intl.DateTimeFormat('en-US', { dateStyle: 'long', timeZone: 'UTC' }).format(date);
}

export const ANSWER_MIN_WORDS = 40;
export const ANSWER_MAX_WORDS = 60;

/** Every post opens with a short plain answer that can be quoted whole. */
export function answerFits(answer: string): boolean {
  const words = countWords(answer);
  return words >= ANSWER_MIN_WORDS && words <= ANSWER_MAX_WORDS;
}
