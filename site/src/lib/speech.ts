/**
 * Speaking-time math for the public comment timer.
 * 130 words a minute is an easy, unhurried pace and matches the product's own coach.
 */

export const DEFAULT_WPM = 130;
const MIN_WPM = 90;
const MAX_WPM = 200;

/** Where a running timer is: before start, plenty of time, wrapping up, final seconds, or over. */
export type Phase = 'ready' | 'go' | 'wrap' | 'last' | 'over';

export interface Fit {
  /** Estimated speaking time in seconds. */
  seconds: number;
  /** Seconds past the limit, or 0. */
  overBy: number;
  fits: boolean;
  /** The most words that fit the limit at this pace. */
  maxWords: number;
}

function safeWpm(wpm: number): number {
  return Number.isFinite(wpm) && wpm > 0 ? wpm : DEFAULT_WPM;
}

/** Keeps a typed-in pace inside a believable speaking range. */
export function clampWpm(wpm: number): number {
  if (!Number.isFinite(wpm)) return DEFAULT_WPM;
  return Math.min(MAX_WPM, Math.max(MIN_WPM, Math.round(wpm)));
}

export function countWords(text: string): number {
  const trimmed = text.trim();
  return trimmed === '' ? 0 : trimmed.split(/\s+/).length;
}

export function estimateSeconds(words: number, wpm: number = DEFAULT_WPM): number {
  return Math.round((Math.max(0, words) / safeWpm(wpm)) * 60);
}

export function maxWords(limitSeconds: number, wpm: number = DEFAULT_WPM): number {
  return Math.floor((Math.max(0, limitSeconds) / 60) * safeWpm(wpm));
}

/** 180 becomes "3:00". Negative values are overtime and show as "+0:05". */
export function formatClock(seconds: number): string {
  const total = Math.abs(Math.trunc(seconds));
  const minutes = Math.floor(total / 60);
  const rest = String(total % 60).padStart(2, '0');
  return `${seconds < 0 ? '+' : ''}${minutes}:${rest}`;
}

export function phaseFor(remainingSeconds: number, started: boolean): Phase {
  if (!started) return 'ready';
  if (remainingSeconds <= 0) return 'over';
  if (remainingSeconds <= 10) return 'last';
  if (remainingSeconds <= 30) return 'wrap';
  return 'go';
}

export function fit(words: number, limitSeconds: number, wpm: number = DEFAULT_WPM): Fit {
  const seconds = estimateSeconds(words, wpm);
  const overBy = Math.max(0, seconds - limitSeconds);
  return { seconds, overBy, fits: overBy === 0, maxWords: maxWords(limitSeconds, wpm) };
}
