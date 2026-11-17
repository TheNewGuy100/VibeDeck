import { describe, expect, it } from 'vitest';
import { activationFailureReason } from './playback-diagnostics';

describe('activationFailureReason', () => {
  it('keeps typed codes and snake_case native codes', () => {
    expect(activationFailureReason('{"code":"missingFile"}')).toBe('missingFile');
    expect(activationFailureReason(new Error('native_range_header_incomplete'))).toBe('native_range_header_incomplete');
    expect(activationFailureReason('youtube_session_missing_auth_cookie')).toBe('youtube_session_missing_auth_cookie');
  });

  it('never lets free text through (it can carry URLs or ids)', () => {
    expect(activationFailureReason(new Error('error sending request for url (https://rr1.example/videoplayback?id=abc)'))).toBe('unclassified');
    expect(activationFailureReason('Faça login no YouTube Music antes de reproduzir uma faixa online.')).toBe('unclassified');
    expect(activationFailureReason(undefined)).toBe('unclassified');
    expect(activationFailureReason({ message: 'x'.repeat(200) })).toBe('unclassified');
  });
});
