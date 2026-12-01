import { t } from '../i18n/current';
import type { MessageKey } from '../i18n';
export interface BridgeErrorDetails {
  [key: string]: unknown;
}

export interface BridgeError {
  code: string;
  operation: string;
  message: string;
  correlationId: string;
  retryable: boolean;
  details?: BridgeErrorDetails;
}

/** Codes the native side returns as the whole message, with what the user should read instead. */
const FRIENDLY_MESSAGES: Record<string, MessageKey> = {
  youtube_unsupported_platform: 'bridge.unsupported',
  youtube_offline: 'bridge.offline',
};

export function normalizeBridgeError(error: unknown, operation: string, correlationId = 'unknown'): BridgeError {
  let value: unknown = error;
  if (typeof value === 'string') {
    try { value = JSON.parse(value); } catch { /* plain native message */ }
  }
  const record = value && typeof value === 'object' ? value as Record<string, unknown> : {};
  const resolvedCorrelationId = typeof record.correlationId === 'string' ? record.correlationId : correlationId;
  const rawMessage = error instanceof Error
    ? error.message
    : typeof record.message === 'string' ? record.message
      : typeof record.error === 'string' ? record.error
        : typeof error === 'string' ? error : t('bridge.unexpected');
  const friendly = FRIENDLY_MESSAGES[rawMessage.trim()];
  const message = friendly ? t(friendly) : rawMessage;
  const code = typeof record.code === 'string' ? record.code : 'bridge_error';
  const retryable = typeof record.retryable === 'boolean' ? record.retryable : false;
  const details = record.details && typeof record.details === 'object'
    ? record.details as BridgeErrorDetails
    : typeof record.detail === 'string' ? { detail: record.detail } : undefined;
  return { code, operation: typeof record.operation === 'string' ? record.operation : operation, message, correlationId: resolvedCorrelationId, retryable, ...(details ? { details } : {}) };
}

export function bridgeErrorMessage(error: unknown, operation = 'bridge'): string {
  return normalizeBridgeError(error, operation).message;
}
