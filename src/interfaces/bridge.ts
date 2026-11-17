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
const FRIENDLY_MESSAGES: Record<string, string> = {
  youtube_unsupported_platform: 'Esta função do YouTube Music ainda não está disponível neste dispositivo.',
  youtube_offline: 'Sem conexão: esta música não está baixada.',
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
        : typeof error === 'string' ? error : 'Falha inesperada na comunicação com o bridge nativo.';
  const message = FRIENDLY_MESSAGES[rawMessage.trim()] ?? rawMessage;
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
