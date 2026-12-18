import { CONTACT_EMAIL } from './mailto.ts';

/** Facts about the site that more than one page needs. */
export const SITE = {
  name: 'Grassroots Organizing',
  url: 'https://grassrootsorganizing.org',
  email: CONTACT_EMAIL,
  publisher: 'Mental Wealth Solutions',
  publisherUrl: 'https://mentalwealthsolutions.org',
  author: 'Matthew Sexton',
  authorTitle: 'Licensed Clinical Social Worker',
  /** The short plain answer to "what is this?" Used on the home page and in structured data. */
  summary:
    'Grassroots Organizing is a privacy-first, local-first toolkit for community groups. It gives neighbors walk maps, a three-minute testimony timer, follow-up loops, and an anonymous mode. It runs on your own machine, with no ads and no data selling.',
} as const;

export interface NavItem {
  label: string;
  href: string;
}

export const BLOG_HREF = '/blog/';

export const NAV: readonly NavItem[] = [
  { label: 'Features', href: '/features/' },
  { label: 'Free tools', href: '/tools/' },
  { label: 'Blog', href: BLOG_HREF },
  { label: 'Pricing', href: '/pricing/' },
  { label: 'Privacy-first', href: '/privacy-first/' },
  { label: 'About', href: '/about/' },
];

/** The honesty badges. Wording follows the repo truth check, not the first draft of the brief. */
export const BADGES: readonly string[] = [
  'Self-hosted free',
  'Managed Pod $19/mo',
  'Zero ads',
  'Zero data selling',
  'Anonymous Mode available',
  'Optional offline helper · off by default',
];

export function absoluteUrl(path: string): string {
  return new URL(path, SITE.url).toString();
}
