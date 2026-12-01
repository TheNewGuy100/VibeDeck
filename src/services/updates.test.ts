import { describe, expect, it } from 'vitest';
import { downloadPercent, errorKey, noticeVersion, type UpdateStatus } from './updates';

const status = (patch: Partial<UpdateStatus>): UpdateStatus => ({
  enabled: true, phase: 'ready', current: '0.1.0-beta.2', version: '0.1.0-beta.3', notes: '',
  received: 0, total: 0, error: null, upToDate: false, autoDownload: true, ...patch,
});

describe('update notice', () => {
  it('shows for a ready download and for one waiting for permission', () => {
    expect(noticeVersion(status({}), null)).toBe('ready:0.1.0-beta.3');
    expect(noticeVersion(status({ phase: 'available' }), null)).toBe('available:0.1.0-beta.3');
  });

  it('stays quiet while checking or downloading, and when updates are off', () => {
    for (const phase of ['idle', 'checking', 'downloading'] as const) expect(noticeVersion(status({ phase }), null)).toBeNull();
    expect(noticeVersion(status({ enabled: false }), null)).toBeNull();
    expect(noticeVersion(null, null)).toBeNull();
  });

  it('does not repeat after "later", unless there is something new to say', () => {
    expect(noticeVersion(status({}), 'ready:0.1.0-beta.3')).toBeNull();
    expect(noticeVersion(status({ version: '0.1.0-beta.4' }), 'ready:0.1.0-beta.3')).not.toBeNull();
    // Postponing the download does not hide that it later finished.
    expect(noticeVersion(status({}), 'available:0.1.0-beta.3')).not.toBeNull();
  });
});

describe('update texts', () => {
  it('keeps the progress between 0 and 100', () => {
    expect(downloadPercent({ received: 26, total: 52 })).toBe(50);
    expect(downloadPercent({ received: 5, total: 0 })).toBe(0);
    expect(downloadPercent({ received: 60, total: 52 })).toBe(100);
  });

  it('has a message for any error the backend sends', () => {
    expect(errorKey('no-space')).toBe('updates.error.space');
    expect(errorKey('something-new')).toBe('updates.error.install');
  });
});
