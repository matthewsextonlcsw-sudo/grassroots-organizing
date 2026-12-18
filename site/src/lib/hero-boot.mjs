/**
 * The one inline script on the site. It runs before the first paint.
 *
 * The hero is drawn in its finished "sunrise" state, so it looks right with scripts off
 * and for anyone who asked their device for less motion. If motion is welcome, this
 * rewinds the scene to the first beat (with transitions held off) so the story can play
 * from the start with no flash. hero.ts takes over from there.
 *
 * astro.config.mjs hashes this exact text for the Content Security Policy.
 * Keep it tiny and never build it from outside input.
 */
export const HERO_BOOT =
  "(function(){var s=document.getElementById('hero-stage');if(!s)return;" +
  "var calm=window.matchMedia&&window.matchMedia('(prefers-reduced-motion: reduce)').matches;" +
  "if(!calm){s.setAttribute('class','stage b1 rewind');s.setAttribute('data-boot','play');}})();";
