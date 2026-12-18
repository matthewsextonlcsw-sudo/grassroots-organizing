import { createHash } from 'node:crypto';
import sitemap from '@astrojs/sitemap';
import { defineConfig, fontProviders } from 'astro/config';
import { HERO_BOOT } from './src/lib/hero-boot.mjs';

// The hero's tiny boot script is the only inline script on the site.
// Hashing its exact text lets the Content Security Policy allow it and nothing else.
const heroBootHash = `sha256-${createHash('sha256').update(HERO_BOOT).digest('base64')}`;

export default defineConfig({
  site: 'https://grassrootsorganizing.org',
  trailingSlash: 'always',
  // Astro 7 strips spaces between inline elements by default. Prose pages need them kept.
  compressHTML: true,
  build: { format: 'directory' },
  server: { host: '127.0.0.1', port: 4321 },
  integrations: [sitemap({ filter: (page) => !page.includes('/404') })],
  // no code samples on this site, and the default highlighter needs inline styles the policy below forbids
  markdown: { syntaxHighlight: false },
  security: {
    csp: {
      directives: [
        "default-src 'self'",
        "img-src 'self' data:",
        "font-src 'self'",
        "connect-src 'self'",
        "object-src 'none'",
        "base-uri 'self'",
        "form-action 'self'",
      ],
      scriptDirective: { hashes: [heroBootHash] },
    },
  },
  fonts: [
    {
      provider: fontProviders.fontsource(),
      name: 'Fredoka',
      cssVariable: '--font-display',
      weights: [500, 600],
      styles: ['normal'],
      subsets: ['latin'],
      fallbacks: ['ui-rounded', 'system-ui', 'sans-serif'],
    },
  ],
});
