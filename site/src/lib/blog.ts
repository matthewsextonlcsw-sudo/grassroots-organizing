/**
 * The one place pages ask for blog posts. It applies the launch rule and the sort order,
 * so the index, the feed, the post pages and llms-full.txt can never disagree.
 */
import { type CollectionEntry, getCollection } from 'astro:content';
import { isVisible, postPath, sortPosts } from './posts.ts';
import { LAUNCH } from './stage.ts';

export interface Post {
  id: string;
  /** Site path with leading and trailing slash. */
  path: string;
  order: number;
  pubDate: Date;
  entry: CollectionEntry<'blog'>;
}

/** The guide every other post points back to. */
export const GUIDE_ID = 'what-is-grassroots-organizing';

export async function getPosts(): Promise<Post[]> {
  const entries = await getCollection('blog', ({ data }) => isVisible(data, LAUNCH));
  return sortPosts(
    entries.map((entry) => ({
      id: entry.id,
      path: postPath({ id: entry.id, permalink: entry.data.permalink }),
      order: entry.data.order,
      pubDate: entry.data.pubDate,
      entry,
    })),
  );
}
