import { normalizeBridgeError } from '../interfaces/bridge';

const CODE_LIKE = /^[A-Za-z][A-Za-z0-9_]{2,60}$/;

/**
 * A short, safe reason for the log when starting a track failed: a typed error code or a
 * snake_case native code. Anything else (free text from the provider or the HTTP client may carry
 * URLs or ids) is reported as `unclassified`.
 */
export function activationFailureReason(error: unknown): string {
  const normalized = normalizeBridgeError(error, 'play');
  if (normalized.code !== 'bridge_error' && CODE_LIKE.test(normalized.code)) return normalized.code;
  const message = normalized.message.trim();
  return CODE_LIKE.test(message) ? message : 'unclassified';
}
