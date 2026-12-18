/**
 * Structured data builders. They say who wrote a page and when, and nothing else.
 * No star ratings and no reviews: there are none, so the site never claims any.
 */
import { isoDate } from './posts.ts';
import { SITE, absoluteUrl } from './site.ts';

type Schema = Record<string, unknown>;

const PUBLISHER = { '@type': 'Organization', name: SITE.publisher, url: SITE.publisherUrl } as const;

export interface PostSchemaInput {
  title: string;
  description: string;
  path: string;
  pubDate: Date;
  updatedDate?: Date;
}

export function blogPostingSchema(post: PostSchemaInput): Schema {
  const url = absoluteUrl(post.path);
  return {
    '@context': 'https://schema.org',
    '@type': 'BlogPosting',
    headline: post.title,
    description: post.description,
    url,
    mainEntityOfPage: url,
    inLanguage: 'en',
    datePublished: isoDate(post.pubDate),
    dateModified: isoDate(post.updatedDate ?? post.pubDate),
    author: { '@type': 'Person', name: SITE.author, jobTitle: SITE.authorTitle, url: absoluteUrl('/about/') },
    publisher: PUBLISHER,
  };
}

export interface PageSchemaInput {
  title: string;
  description: string;
  path: string;
  /** The day the page's facts were last checked, as YYYY-MM-DD. */
  checked: string;
}

export function webPageSchema(page: PageSchemaInput): Schema {
  return {
    '@context': 'https://schema.org',
    '@type': 'WebPage',
    name: page.title,
    description: page.description,
    url: absoluteUrl(page.path),
    inLanguage: 'en',
    dateModified: page.checked,
    publisher: PUBLISHER,
  };
}
