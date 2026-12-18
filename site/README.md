# grassrootsorganizing.org

The public site for Grassroots Organizing: home page with the paper-craft hero, features, pricing, pilot, privacy pages, two free tools, a blog, and sourced comparison pages. Static HTML built with Astro 7. No backend.

## Run it

```bash
pnpm install        # once
pnpm dev            # live-reload at http://127.0.0.1:4321 (no security policy in dev)
pnpm build          # the review build: writes dist/ with every post in it, drafts included
pnpm build:launch   # the build that goes live: unapproved posts left out, then the launch check
pnpm preview        # serves dist/ the way production will, security policy included
pnpm astro preview stop
```

Anything deployed uses `build:launch` (see `vercel.json`), so a draft can't reach a live address by accident.

## Check it

```bash
pnpm test           # unit tests: speech math, email links, color contrast
pnpm verify         # tests + build + the quality gate
pnpm test:e2e       # real-browser smoke test (needs `pnpm preview` running)
node scripts/check-dist.mjs --launch   # the gate, but draft notes count as errors
```

Speed report: run Lighthouse against the preview server, then `pnpm lighthouse:summary`.

## Write or approve a blog post

Posts are Markdown files in `src/content/blog/`. The top of each file holds the headline, the 40 to 60 word short answer, the one tool that fits, and the sources. The build stops with a plain message if one is missing.

- **A new post starts as a draft.** `approved: false` keeps it out of the launch build and puts a red draft note on it in the review build.
- **To publish:** the owner reads it, sets `approved: true`, and sets `pubDate` to the day it goes out.
- **After an edit:** set `updatedDate`. After re-checking the facts, move `lastChecked`.
- **The file name is the address.** `90-day-rule.md` becomes `/blog/90-day-rule/`. Only the guide has a `permalink`.
- **Links between posts:** the four launch posts link only to tools, features and compare pages, so they can go live without the other four. The "read next" links at the bottom of each post are built from whatever posts the build contains.

## Rules this site lives by

- **Honest wording only.** `scripts/check-dist.mjs` fails the build on words the product can't back yet (the list is at the top of that file). Change the list only when the product changes.
- **Draft notes block launch.** `<DraftNote>` marks copy that still needs the owner's words. The launch gate refuses to pass while any remain.
- **No inline styles and no inline event handlers.** The Content Security Policy blocks them. Use classes.
- **One inline script, hashed.** `src/lib/hero-boot.mjs` is the only one; `astro.config.mjs` hashes it. Don't add others.
- **Nothing loads from another site.** Fonts are self-hosted at build time. No trackers, no ad pixels.
- **The free tools never send what people type.** Drafts are saved on the device only when someone ticks the box.
- **Every post carries a named author, a checked date and its sources.** The gate checks each one.
- **Facts about another tool come from that tool's own site.** `src/data/compare.test.ts` refuses any other source, and every compare page says when the other tool is the better pick.
- **The city table only cites each city's own pages.** `src/data/city-comment-rules.test.ts` enforces it. A row that can't be confirmed comes out; it doesn't get a guess.
- **One legal note, one place.** The "general information, not legal advice" line is on the 501(c)(3) post and nowhere else. The gate checks both halves of that.

## Where things are

- `src/pages/` — one file per page. `[...post].astro` builds every blog post; `compare/[tool].astro` builds the five tool pages
- `src/content/blog/` — the posts
- `src/data/` — the comparison table and the city public comment table, each with its sources and the day it was checked
- `src/layouts/Post.astro` — the frame every post shares
- `src/components/hero/` — the hero drawing (`HeroScene.astro`), its script (`hero.ts`), styles in `src/styles/hero.css`
- `src/components/tools/` — the timer and Action Sheet scripts
- `src/lib/` — small tested helpers
- `scripts/` — quality gate, smoke test, Lighthouse summary
- `vercel.json` — security headers for deployment (nothing is deployed yet)
