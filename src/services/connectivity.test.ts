import { describe, expect, it } from 'vitest';
import { connectivityLabel, parseNetState } from './connectivity';

describe('parseNetState', () => {
  it('accepts the three states the native side sends and nothing else', () => {
    expect(parseNetState('online')).toBe('online');
    expect(parseNetState('service-down')).toBe('service-down');
    expect(parseNetState('offline')).toBe('offline');
    expect(parseNetState('Offline')).toBeNull();
    expect(parseNetState(undefined)).toBeNull();
    expect(parseNetState(3)).toBeNull();
  });
});

describe('connectivityLabel', () => {
  it('says nothing while online and tells a dead network from a dead service', () => {
    expect(connectivityLabel('online')).toBeNull();
    expect(connectivityLabel('offline')?.short).toBe('Sem rede');
    expect(connectivityLabel('service-down')?.short).toBe('YouTube indisponível');
    expect(connectivityLabel('offline')?.long).not.toBe(connectivityLabel('service-down')?.long);
  });
});
