import { beforeEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn();
vi.mock('./native', () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import {
  applyRemoteEvent, commands, connectTo, defaultDeviceName, isPlayingRow, leave, pairWithCode, remoteHosts, remoteLink,
  remoteRefusal, remoteState, sendCommand, type RemoteState,
} from './mix-remote';

const state = (overrides: Partial<RemoteState> = {}): RemoteState => ({
  revision: 1,
  track: { id: 't2', title: 'Two', artist: 'Band', duration_seconds: 100 },
  is_playing: true,
  position_seconds: 0,
  volume_level: 40,
  muted: false,
  queue_index: 11,
  queue_len: 100,
  queue: [
    { id: 't1', title: 'One', artist: 'Band' },
    { id: 't2', title: 'Two', artist: 'Band' },
    { id: 't3', title: 'Three', artist: 'Band' },
  ],
  queue_start: 10,
  room_devices: 1,
  ...overrides,
});

beforeEach(() => {
  invoke.mockReset();
  remoteLink.value = 'off';
  remoteState.value = null;
  remoteRefusal.value = null;
  remoteHosts.value = [];
});

describe('what the host says', () => {
  it('shows the state while connected and forgets it when the link is not up', () => {
    applyRemoteEvent({ kind: 'link', status: 'connected' });
    applyRemoteEvent({ kind: 'state', state: state() });
    expect(remoteLink.value).toBe('connected');
    expect(remoteState.value?.track?.id).toBe('t2');
    applyRemoteEvent({ kind: 'link', status: 'reconnecting' });
    expect(remoteLink.value).toBe('reconnecting');
    expect(remoteState.value).toBeNull();
    applyRemoteEvent({ kind: 'link', status: 'stopped' });
    expect(remoteLink.value).toBe('off');
  });

  it('keeps a refusal to be said, and an acceptance says nothing', () => {
    applyRemoteEvent({ kind: 'response', id: 1, accepted: true, refusal: null });
    expect(remoteRefusal.value).toBeNull();
    applyRemoteEvent({ kind: 'response', id: 2, accepted: false, refusal: 'stale_track' });
    expect(remoteRefusal.value).toBe('stale_track');
  });
});

describe('the commands the screen sends', () => {
  it('name the item they are for, by position in the whole queue and by id', () => {
    const s = state();
    expect(commands.playItem(s, 2)).toEqual({ name: 'play_item', position: 12, track_id: 't3' });
    expect(commands.removeItem(s, 0)).toEqual({ name: 'remove_item', position: 10, track_id: 't1' });
    expect(commands.moveItem(s, 2, -1)).toEqual({ name: 'move_item', position: 12, track_id: 't3', to: 11 });
    expect(commands.next(s)).toEqual({ name: 'next', track_id: 't2' });
    expect(commands.previous(s)).toEqual({ name: 'previous', track_id: 't2' });
  });

  it('send nothing for a row that is not there, or a move off the ends of the queue', () => {
    const s = state();
    expect(commands.playItem(s, 9)).toBeNull();
    expect(commands.moveItem(state({ queue_start: 0, queue_index: 1 }), 0, -1)).toBeNull();
    expect(commands.moveItem(state({ queue_start: 97, queue_len: 100 }), 2, 1)).toBeNull();
    expect(commands.next(state({ track: null }))).toBeNull();
  });

  it('play and pause follow what is playing, and a volume stays between 0 and 100', () => {
    expect(commands.playPause(state({ is_playing: true }))).toEqual({ name: 'pause' });
    expect(commands.playPause(state({ is_playing: false }))).toEqual({ name: 'play' });
    expect(commands.volume(140)).toEqual({ name: 'set_volume', level: 100, muted: false });
    expect(commands.volume(-5)).toEqual({ name: 'set_volume', level: 0, muted: false });
    expect(commands.volume(33.6)).toEqual({ name: 'set_volume', level: 34, muted: false });
  });

  it('add a YouTube track to the queue of the room, and nothing that is only on this device', () => {
    expect(commands.addTrack({ youtubeId: 'dQw4w9WgXcQ', title: 'Song', artist: 'Band' }, 'next')).toEqual({ name: 'add_item', video_id: 'dQw4w9WgXcQ', title: 'Song', artist: 'Band', place: 'next' });
    expect(commands.addTrack({ title: 'Local', artist: 'Band' }, 'end')).toBeNull();
    expect(commands.addTrack({ youtubeId: 'not a video id', title: 'x', artist: 'y' }, 'end')).toBeNull();
  });

  it('start the queue of the room with the first chunk of a list and keep the rest for later', () => {
    const many = Array.from({ length: 60 }, (_, n) => ({ youtubeId: `abcdefghi${String(n).padStart(2, '0')}`, title: `T${n}`, artist: 'B' }));
    const started = commands.startQueue([{ title: 'Local', artist: 'x' }, ...many]);
    expect(started?.start.name).toBe('start_queue');
    expect(started && started.start.name === 'start_queue' && started.start.items.map((item) => item.title).slice(0, 2)).toEqual(['T0', 'T1']);
    expect(started && started.start.name === 'start_queue' && started.start.items).toHaveLength(25);
    expect(started?.rest).toHaveLength(35);
    expect(commands.addRest(started!.rest).map((command) => command.name === 'add_items' && command.items.length)).toEqual([25, 10]);
    expect(commands.startQueue([{ title: 'Local', artist: 'x' }])).toBeNull();
  });

  it('send a list in chunks, the last chunk first for "next" so that the list keeps its order', () => {
    const many = Array.from({ length: 30 }, (_, n) => ({ youtubeId: `abcdefghi${String(n).padStart(2, '0')}`, title: `T${n}`, artist: 'B' }));
    const titles = (place: 'next' | 'end') => commands.addTracks(many, place).map((command) => (command.name === 'add_items' ? command.items[0]!.title : ''));
    expect(titles('end')).toEqual(['T0', 'T25']);
    expect(titles('next')).toEqual(['T25', 'T0']);
    expect(commands.addTracks([many[0]!, many[0]!], 'end')).toHaveLength(1);
  });

  it('know which row is the one that is playing', () => {
    expect(isPlayingRow(state(), 1)).toBe(true);
    expect(isPlayingRow(state(), 0)).toBe(false);
  });
});

describe('talking to the app', () => {
  it('pairs with a code and then lists the hosts', async () => {
    invoke.mockImplementation(async (command: string) => (command === 'mix_pair' ? { key: 'k', name: 'Mix Room ab' } : [{ key: 'k', name: 'Mix Room ab' }]));
    const host = await pairWithCode('vibedeck-link:1;...', 'Moto');
    expect(invoke).toHaveBeenCalledWith('mix_pair', { code: 'vibedeck-link:1;...', name: 'Moto' });
    expect(host.key).toBe('k');
    expect(remoteHosts.value).toHaveLength(1);
  });

  it('connects by key, sends commands and leaves', async () => {
    invoke.mockResolvedValue(1);
    await connectTo('k');
    expect(remoteLink.value).toBe('connecting');
    await sendCommand({ name: 'play' });
    expect(invoke).toHaveBeenCalledWith('mix_send', { command: { name: 'play' } });
    remoteState.value = state();
    await leave();
    expect(remoteLink.value).toBe('off');
    expect(remoteState.value).toBeNull();
  });
});

describe('the name of this device', () => {
  it('uses the model when the user agent has it, and something plain when it does not', () => {
    expect(defaultDeviceName('Mozilla/5.0 (Linux; Android 15; moto g35 5G Build/V1) Chrome/120')).toBe('moto g35 5G');
    expect(defaultDeviceName('Mozilla/5.0 (Linux; Android 10; K) Chrome/120')).toBe('Android');
    expect(defaultDeviceName('Mozilla/5.0 (Windows NT 10.0) Chrome/120')).toBe('VibeDeck');
  });
});
