import rss from '@astrojs/rss';
import type { APIContext } from 'astro';
import { getPosts } from '../lib/blog.ts';
import { SITE } from '../lib/site.ts';

/** The blog's RSS feed. It lists the same posts the blog page does, so drafts never leak into a launch build. */
export async function GET(context: APIContext): Promise<Response> {
  const posts = await getPosts();
  return rss({
    title: `${SITE.name} blog`,
    description: 'Plain how-to guides for local organizers. Every claim is sourced.',
    site: context.site ?? SITE.url,
    trailingSlash: true,
    items: posts.map((post) => ({
      title: post.entry.data.title,
      description: post.entry.data.description,
      pubDate: post.pubDate,
      link: post.path,
    })),
    customData: '<language>en-us</language>',
  });
}
