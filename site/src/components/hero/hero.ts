/**
 * Plays the hero story once, then lets it rest on the sunrise scene.
 *
 * The drawing is plain SVG and CSS. This file only adds and removes classes:
 * b1…b5 for the story beats, "live" to switch the small loops on, "paused" to hold them.
 */

const BEAT_NAMES = ['The porch light', 'Neighbors connect', 'The walk', 'The mic', 'The change'];
/** How long each beat stays on screen before the next one, in milliseconds. */
const BEAT_HOLD_MS = [2500, 3100, 3100, 3700];
const LAST_BEAT = 5;

function initHero(): void {
  const stage = document.querySelector<SVGSVGElement>('#hero-stage');
  const frame = document.querySelector<HTMLElement>('.hero-frame');
  const tilt = document.querySelector<HTMLElement>('.hero-tilt');
  const toggle = document.querySelector<HTMLButtonElement>('#hero-toggle');
  const replay = document.querySelector<HTMLButtonElement>('#hero-replay');
  const timer = document.querySelector<SVGTextElement>('#hero-timer');
  const status = document.querySelector<HTMLElement>('#hero-status');
  if (!stage || !frame || !toggle || !replay) return;

  let beat = stage.dataset.boot === 'play' ? 1 : LAST_BEAT;
  let playing = false;
  let stepTimer = 0;
  let countdown = 0;

  function showBeat(next: number): void {
    beat = next;
    for (let n = 1; n <= LAST_BEAT; n += 1) {
      stage!.classList.toggle(`b${n}`, n <= next);
    }
    window.clearInterval(countdown);
    if (timer) {
      timer.textContent = next >= LAST_BEAT ? '✓' : '3:00';
      if (next === 4) {
        let seconds = 180;
        countdown = window.setInterval(() => {
          seconds -= 1;
          if (seconds < 171) {
            window.clearInterval(countdown);
            return;
          }
          timer.textContent = `2:${String(seconds - 120).padStart(2, '0')}`;
        }, 430);
      }
    }
    if (status) status.textContent = `Scene ${next} of ${LAST_BEAT}: ${BEAT_NAMES[next - 1]}`;
  }

  function label(): void {
    if (!stage!.classList.contains('live')) toggle!.textContent = 'Play the story';
    else if (stage!.classList.contains('paused')) toggle!.textContent = 'Play';
    else toggle!.textContent = beat >= LAST_BEAT ? 'Pause motion' : 'Pause';
  }

  function queueNext(): void {
    window.clearTimeout(stepTimer);
    if (beat >= LAST_BEAT) {
      playing = false;
      label();
      return;
    }
    stepTimer = window.setTimeout(() => {
      if (document.hidden) {
        queueNext();
        return;
      }
      showBeat(beat + 1);
      queueNext();
    }, BEAT_HOLD_MS[beat - 1]);
  }

  function start(fromBeat: number): void {
    stage!.classList.remove('paused', 'rewind');
    stage!.classList.add('live');
    playing = true;
    showBeat(fromBeat);
    queueNext();
    label();
  }

  function pause(): void {
    playing = false;
    window.clearTimeout(stepTimer);
    window.clearInterval(countdown);
    stage!.classList.add('paused');
    stage!.style.removeProperty('--mx');
    stage!.style.removeProperty('--my');
    if (tilt) tilt.style.transform = '';
    label();
  }

  toggle.addEventListener('click', () => {
    const live = stage.classList.contains('live');
    const paused = stage.classList.contains('paused');
    if (!live) {
      // first play for someone who asked for reduced motion and now wants to see it
      stage.classList.add('rewind');
      showBeat(1);
      window.requestAnimationFrame(() => start(1));
    } else if (paused) {
      stage.classList.remove('paused');
      if (beat < LAST_BEAT) {
        playing = true;
        queueNext();
      }
      label();
    } else {
      pause();
    }
  });

  replay.addEventListener('click', () => {
    window.clearTimeout(stepTimer);
    stage.classList.add('rewind');
    showBeat(1);
    window.requestAnimationFrame(() => start(1));
  });

  // depth on mouse move: fine pointers only, never while paused or before play
  frame.addEventListener('pointermove', (event) => {
    if (event.pointerType !== 'mouse' || !stage.classList.contains('live') || stage.classList.contains('paused')) return;
    const box = frame.getBoundingClientRect();
    const mx = ((event.clientX - box.left) / box.width - 0.5) * 2;
    const my = ((event.clientY - box.top) / box.height - 0.5) * 2;
    stage.style.setProperty('--mx', mx.toFixed(3));
    stage.style.setProperty('--my', my.toFixed(3));
    if (tilt) tilt.style.transform = `rotateY(${(mx * 1.2).toFixed(2)}deg) rotateX(${(-my * 0.9).toFixed(2)}deg)`;
  });
  frame.addEventListener('pointerleave', () => {
    stage.style.setProperty('--mx', '0');
    stage.style.setProperty('--my', '0');
    if (tilt) tilt.style.transform = '';
  });

  toggle.hidden = false;
  replay.hidden = false;

  if (stage.dataset.boot === 'play') {
    // motion is welcome: play once when the hero is on screen and the page is settled
    const begin = (): void => {
      window.requestAnimationFrame(() => start(1));
    };
    const whenIdle = (): void => {
      if ('requestIdleCallback' in window) {
        window.requestIdleCallback(begin, { timeout: 1200 });
      } else {
        window.setTimeout(begin, 300);
      }
    };
    if ('IntersectionObserver' in window) {
      // wait until the bottom of the scene (the roots) is on screen, so nobody misses the point
      const sentinel = document.querySelector('.hero-controls') ?? frame;
      const seen = new IntersectionObserver(
        (entries) => {
          if (entries.some((entry) => entry.isIntersecting)) {
            seen.disconnect();
            whenIdle();
          }
        },
        { threshold: 1 },
      );
      seen.observe(sentinel);
    } else {
      whenIdle();
    }
  } else {
    showBeat(LAST_BEAT);
  }
  label();
}

initHero();
