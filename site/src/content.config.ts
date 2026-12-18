import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';
import { z } from 'astro/zod';
import { ANSWER_MAX_WORDS, ANSWER_MIN_WORDS, answerFits } from './lib/posts.ts';

/**
 * Blog posts live in src/content/blog as Markdown files. The top of each file answers these
 * questions, and the build stops with a clear message if one is missing or out of bounds.
 */
const blog = defineCollection({
  loader: glob({ base: './src/content/blog', pattern: '*.md' }),
  schema: z.object({
    /** The headline, word for word. */
    title: z.string().min(10),
    /** One or two sentences for search results and link previews. */
    description: z.string().min(50).max(165),
    /** The short plain answer shown under the headline. Written to be quoted whole. */
    answer: z.string().refine(answerFits, { message: `the short answer must be ${ANSWER_MIN_WORDS} to ${ANSWER_MAX_WORDS} words` }),
    /** A few words above the headline. */
    kicker: z.string().min(3).max(32),
    /** The day it went public. Set this when the post is approved. */
    pubDate: z.coerce.date(),
    /** The day the words were last changed, if they were. */
    updatedDate: z.coerce.date().optional(),
    /** The day the facts and links were last checked against their sources. */
    lastChecked: z.coerce.date(),
    /** Where the post sits in the list. 1 comes first. */
    order: z.number().int().positive(),
    /** Stays false until the owner has read the post and said yes. Launch builds leave unapproved posts out. */
    approved: z.boolean().default(false),
    /** Only for a post that lives outside /blog/. */
    permalink: z
      .string()
      .regex(/^\/[a-z0-9-]+\/$/)
      .optional(),
    /** The one free tool or page that fits this post. */
    tool: z.object({
      href: z.string().regex(/^\/[a-z0-9/#-]*$/),
      label: z.string().min(4),
      blurb: z.string().min(20),
    }),
    /** Where the facts came from. Primary sources first. A page on this site is given as a path, like "/features/". */
    sources: z
      .array(
        z.object({
          label: z.string().min(6),
          url: z.string().regex(/^(https:\/\/\S+|\/[a-z0-9/#-]*)$/),
        }),
      )
      .min(1),
    /** Adds the one-line "general information, not legal advice" note. Only the 501(c)(3) post uses it. */
    legalNote: z.boolean().default(false),
    /** A checked table to show under the short answer. */
    dataset: z.enum(['city-comment-rules']).optional(),
  }),
});

export const collections = { blog };
