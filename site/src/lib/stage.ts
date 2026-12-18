/**
 * Two kinds of build.
 *
 *   pnpm build          the review build. Every post is in it, drafts included, so the owner can read them.
 *   pnpm build:launch   the build that goes live. Posts he has not approved are left out.
 */
export const LAUNCH = process.env.SITE_LAUNCH === '1';
