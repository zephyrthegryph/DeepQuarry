import { describe, expect, test } from 'bun:test';
import { LinkLedger, mintToken, R_ADMIN, verifyToken } from './auth';

const secret = 'test-secret';
const now = 1_000_000;

describe('viewer links', () => {
  test('a minted link verifies and carries who it is for', () => {
    const token = mintToken('someone', R_ADMIN, now + 60, secret);
    expect(verifyToken(token, secret, now)).toEqual({
      ckey: 'someone',
      rights: R_ADMIN,
      expires: now + 60,
    });
  });

  test('a tampered or expired link is refused', () => {
    const token = mintToken('someone', R_ADMIN, now + 60, secret);
    expect(
      verifyToken(token.replace('someone', 'other'), secret, now),
    ).toBeNull();
    expect(verifyToken(token, 'another-secret', now)).toBeNull();
    expect(verifyToken(token, secret, now + 61)).toBeNull();
  });

  test('a link without a nonce is refused', () => {
    expect(verifyToken('someone|2|1000060|deadbeef', secret, now)).toBeNull();
  });

  test('two links for the same ckey and second differ', () => {
    const a = mintToken('someone', R_ADMIN, now + 60, secret);
    const b = mintToken('someone', R_ADMIN, now + 60, secret);
    expect(a).not.toBe(b);
  });

  test('a link is redeemed once', () => {
    const ledger = new LinkLedger();
    const token = mintToken('someone', R_ADMIN, now + 60, secret);
    expect(ledger.redeem(token, now + 60, now)).toBe(true);
    expect(ledger.redeem(token, now + 60, now + 1)).toBe(false);
  });
});
