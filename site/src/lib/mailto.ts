/**
 * Pre-filled email links. Every "talk to us" button on the site opens one of these.
 * Nothing is stored and nothing is sent until the visitor presses send in their own mail app.
 */

export const CONTACT_EMAIL = 'matthew@mentalwealthsolutions.org';

export interface MailDraft {
  to: string;
  subject: string;
  body: string;
}

/** One plain address only. Anything else could smuggle extra headers into the link. */
const SINGLE_ADDRESS = /^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}$/;

export function buildMailto(draft: MailDraft): string {
  if (!SINGLE_ADDRESS.test(draft.to)) {
    throw new Error('buildMailto needs one plain email address');
  }
  const body = draft.body.replace(/\r\n|\r|\n/g, '\r\n');
  return `mailto:${draft.to}?subject=${encodeURIComponent(draft.subject)}&body=${encodeURIComponent(body)}`;
}

export const DRAFTS = {
  pilot: {
    to: CONTACT_EMAIL,
    subject: 'Pilot demo request — [your group name]',
    body: [
      'Hi Matthew,',
      '',
      "We'd like a pilot demo of Grassroots Organizing.",
      '',
      'Group name:',
      'Town and state:',
      "What we're working on:",
      'About how many people:',
      'Good times to talk:',
      '',
      '(Please leave out private details about members.)',
    ].join('\n'),
  },
  managedPod: {
    to: CONTACT_EMAIL,
    subject: 'Managed Pod spot ($19/mo) — [your group name]',
    body: [
      'Hi Matthew,',
      '',
      'Please add us to the list for a Managed Pod.',
      '',
      'Group name:',
      'Town and state:',
      'Kind of group (nonprofit, coalition, club, other):',
      "When we'd like to start:",
    ].join('\n'),
  },
  selfHosted: {
    to: CONTACT_EMAIL,
    subject: 'Free self-hosted build',
    body: [
      'Hi Matthew,',
      '',
      "I'd like the free self-hosted build of Grassroots Organizing.",
      '',
      "What I'd run it on (Mac, Windows, Linux):",
      'Group or town (optional):',
    ].join('\n'),
  },
  hello: {
    to: CONTACT_EMAIL,
    subject: 'A question about Grassroots Organizing',
    body: ['Hi Matthew,', '', ''].join('\n'),
  },
} as const satisfies Record<string, MailDraft>;

export type DraftKey = keyof typeof DRAFTS;

export function mailtoFor(key: DraftKey): string {
  return buildMailto(DRAFTS[key]);
}
