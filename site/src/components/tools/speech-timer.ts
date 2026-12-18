/**
 * The public comment timer. Everything happens in the browser.
 * Nothing typed here is sent anywhere; a draft is saved on the device only if the person asks.
 */
import { DEFAULT_WPM, type Phase, clampWpm, countWords, fit, formatClock, phaseFor } from '../../lib/speech.ts';

const STORAGE_KEY = 'go-speech-draft-v1';
const DEFAULT_LIMIT = 180;
const MIN_LIMIT = 30;
const MAX_LIMIT = 20 * 60;

const PHASE_MESSAGES: Record<Phase, string> = {
  ready: 'Press Start when you are ready.',
  go: 'Timer running.',
  wrap: '30 seconds left. Get to your ask.',
  last: '10 seconds. Say the ask.',
  over: 'Time.',
};

interface Draft {
  parts: string[];
}

function byId<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`speech timer: missing #${id}`);
  return element as T;
}

function initSpeechTimer(): void {
  if (!document.getElementById('timer')) return;

  const parts = [byId<HTMLTextAreaElement>('part-1'), byId<HTMLTextAreaElement>('part-2'), byId<HTMLTextAreaElement>('part-3')];
  const fitBox = byId<HTMLElement>('fit');
  const keep = byId<HTMLInputElement>('keep');
  const clear = byId<HTMLButtonElement>('clear');
  const printButton = byId<HTMLButtonElement>('print');
  const timerCard = byId<HTMLElement>('timer');
  const clock = byId<HTMLElement>('clock');
  const progress = byId<HTMLProgressElement>('progress');
  const phaseMsg = byId<HTMLElement>('phase-msg');
  const startButton = byId<HTMLButtonElement>('start');
  const resetButton = byId<HTMLButtonElement>('reset');
  const pace = byId<HTMLInputElement>('pace');
  const paceOut = byId<HTMLOutputElement>('pace-out');
  const customMinutes = byId<HTMLInputElement>('custom-min');
  const prompter = byId<HTMLElement>('prompter-text');
  const printComment = byId<HTMLElement>('print-comment');
  const limitRadios = Array.from(document.querySelectorAll<HTMLInputElement>('input[name="limit"]'));

  let limit = DEFAULT_LIMIT;
  let wpm = DEFAULT_WPM;
  let running = false;
  let started = false;
  let elapsedBefore = 0;
  let startedAt = 0;
  let ticker = 0;
  let lastPhase: Phase = 'ready';

  const fullText = (): string =>
    parts
      .map((part) => part.value.trim())
      .filter((text) => text !== '')
      .join('\n\n');

  function renderFit(): void {
    const words = parts.reduce((sum, part) => sum + countWords(part.value), 0);
    const text = fullText();
    prompter.textContent = text === '' ? 'Your words will show up here as you type.' : text;
    prompter.dataset.empty = String(text === '');
    printComment.textContent = text;

    fitBox.replaceChildren();
    if (words === 0) {
      fitBox.dataset.state = 'empty';
      fitBox.textContent = `Start typing to see if it fits. About ${fit(0, limit, wpm).maxWords} words fit in ${formatClock(limit)}.`;
      return;
    }
    const result = fit(words, limit, wpm);
    const detail = document.createElement('small');
    if (result.fits) {
      fitBox.dataset.state = 'fits';
      fitBox.append(`It fits. About ${formatClock(result.seconds)} of your ${formatClock(limit)}.`);
      detail.textContent = `${words} words. You have room for about ${result.maxWords - words} more.`;
    } else {
      fitBox.dataset.state = 'over';
      fitBox.append(`About ${formatClock(result.overBy)} too long.`);
      detail.textContent = `${words} words. Cut about ${words - result.maxWords} to fit ${formatClock(limit)}.`;
    }
    fitBox.append(detail);
  }

  function elapsed(): number {
    return elapsedBefore + (running ? (performance.now() - startedAt) / 1000 : 0);
  }

  function renderClock(): void {
    const remaining = limit - elapsed();
    const whole = remaining > 0 ? Math.ceil(remaining) : -Math.floor(-remaining);
    clock.textContent = formatClock(whole === 0 ? 0 : whole);
    progress.max = limit;
    progress.value = Math.max(0, remaining);
    const phase = phaseFor(Math.ceil(remaining), started);
    timerCard.dataset.phase = phase;
    if (phase !== lastPhase) {
      lastPhase = phase;
      phaseMsg.textContent = PHASE_MESSAGES[phase];
    }
  }

  function stopTicker(): void {
    window.clearInterval(ticker);
    ticker = 0;
  }

  function pause(): void {
    if (!running) return;
    elapsedBefore = elapsed();
    running = false;
    stopTicker();
    startButton.textContent = 'Resume';
    renderClock();
  }

  function start(): void {
    if (running) return;
    running = true;
    started = true;
    startedAt = performance.now();
    startButton.textContent = 'Pause';
    stopTicker();
    ticker = window.setInterval(renderClock, 200);
    renderClock();
  }

  function reset(): void {
    running = false;
    started = false;
    elapsedBefore = 0;
    stopTicker();
    startButton.textContent = 'Start';
    lastPhase = 'over'; // forces the "ready" message to be written again
    renderClock();
  }

  function setLimit(seconds: number): void {
    limit = Math.min(MAX_LIMIT, Math.max(MIN_LIMIT, Math.round(seconds)));
    reset();
    renderFit();
  }

  function save(): void {
    try {
      if (keep.checked) {
        const draft: Draft = { parts: parts.map((part) => part.value) };
        window.localStorage.setItem(STORAGE_KEY, JSON.stringify(draft));
      } else {
        window.localStorage.removeItem(STORAGE_KEY);
      }
    } catch {
      // storage can be blocked; the tool still works without it
    }
  }

  function restore(): void {
    try {
      const raw = window.localStorage.getItem(STORAGE_KEY);
      if (!raw) return;
      const draft: unknown = JSON.parse(raw);
      if (typeof draft !== 'object' || draft === null || !Array.isArray((draft as Draft).parts)) return;
      (draft as Draft).parts.slice(0, parts.length).forEach((text, index) => {
        if (typeof text === 'string') parts[index].value = text;
      });
      keep.checked = true;
    } catch {
      // a broken or blocked draft is simply ignored
    }
  }

  for (const part of parts) {
    part.addEventListener('input', () => {
      renderFit();
      save();
    });
  }
  keep.addEventListener('change', save);
  clear.addEventListener('click', () => {
    for (const part of parts) part.value = '';
    keep.checked = false;
    save();
    renderFit();
    parts[0].focus();
  });
  printButton.addEventListener('click', () => window.print());

  for (const radio of limitRadios) {
    radio.addEventListener('change', () => {
      if (radio.checked) {
        customMinutes.value = '';
        setLimit(Number(radio.value));
      }
    });
  }
  customMinutes.addEventListener('input', () => {
    const minutes = Number.parseFloat(customMinutes.value);
    if (!Number.isFinite(minutes) || minutes <= 0) return;
    for (const radio of limitRadios) radio.checked = false;
    setLimit(minutes * 60);
  });

  pace.addEventListener('input', () => {
    wpm = clampWpm(Number(pace.value));
    paceOut.textContent = String(wpm);
    renderFit();
  });

  startButton.addEventListener('click', () => (running ? pause() : start()));
  resetButton.addEventListener('click', reset);

  document.addEventListener('keydown', (event) => {
    const target = event.target;
    if (target instanceof HTMLElement && (target.isContentEditable || ['TEXTAREA', 'INPUT', 'SELECT', 'BUTTON', 'A'].includes(target.tagName))) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    if (event.code === 'Space') {
      event.preventDefault();
      if (running) pause();
      else start();
    } else if (event.key.toLowerCase() === 'r') {
      reset();
    }
  });

  restore();
  renderFit();
  reset();
}

initSpeechTimer();
