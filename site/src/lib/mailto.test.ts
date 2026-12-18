import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CONTACT_EMAIL, DRAFTS, buildMailto } from './mailto.ts';

test('buildMailto encodes the subject and body', () => {
  assert.equal(
    buildMailto({ to: 'a@b.org', subject: 'Hi there', body: 'Line 1\nLine 2' }),
    'mailto:a@b.org?subject=Hi%20there&body=Line%201%0D%0ALine%202',
  );
});

test('buildMailto escapes characters that would break the link', () => {
  const link = buildMailto({ to: 'a@b.org', subject: 'A&B? #1 + 2', body: 'x' });
  assert.ok(link.includes('subject=A%26B%3F%20%231%20%2B%202'));
});

test('buildMailto does not double up existing Windows line endings', () => {
  const link = buildMailto({ to: 'a@b.org', subject: 's', body: 'a\r\nb' });
  assert.ok(link.endsWith('body=a%0D%0Ab'));
});

test('buildMailto encodes non-ASCII characters as UTF-8', () => {
  const link = buildMailto({ to: 'a@b.org', subject: 'Pilot — demo', body: 'x' });
  assert.ok(link.includes('Pilot%20%E2%80%94%20demo'));
});

test('buildMailto refuses addresses that could smuggle in extra headers', () => {
  assert.throws(() => buildMailto({ to: 'not-an-email', subject: 's', body: 'b' }));
  assert.throws(() => buildMailto({ to: 'a@b.org?cc=x@y.org', subject: 's', body: 'b' }));
  assert.throws(() => buildMailto({ to: 'a@b.org,c@d.org', subject: 's', body: 'b' }));
});

test('every ready-made draft goes to the contact inbox and is a clean link', () => {
  const keys = Object.keys(DRAFTS);
  assert.ok(keys.length >= 3);
  for (const key of keys) {
    const draft = DRAFTS[key as keyof typeof DRAFTS];
    assert.equal(draft.to, CONTACT_EMAIL);
    const link = buildMailto(draft);
    assert.ok(link.startsWith(`mailto:${CONTACT_EMAIL}?subject=`), key);
    assert.ok(!/[\s]/.test(link), `${key} has raw whitespace`);
    assert.ok(draft.body.includes('Hi Matthew'), key);
  }
});
