import { describe, expect, it } from 'vitest';
import { isRadioId, mirroredRadio, radioListId, radioQueueIndex, radioRepeatMode, songRadioSeed } from './radio';
import { isHomeListId } from './home-feed';

describe('radio', () => {
  it('plays under an id that is a browsed list and is recognised as a radio', () => {
    const id = radioListId(songRadioSeed('vid00000001'));
    expect(isRadioId(id)).toBe(true);
    expect(isHomeListId(id)).toBe(true);
    expect(isRadioId('home:VLPLabc')).toBe(false);
    expect(isRadioId(null)).toBe(false);
  });

  it('asks for the song radio the service names after the video', () => {
    expect(songRadioSeed('abc')).toEqual({ videoId: 'abc', playlistId: 'RDAMVMabc', params: 'wAEB' });
  });

  it('keeps the list equal to the queue as its window moves', () => {
    const [a, b, c] = ['a', 'b', 'c'].map((id) => ({ id }));
    expect(mirroredRadio([a, b], [b, c])).toEqual([b, c]);
    expect(mirroredRadio([a, b], [a, b])).toBeNull();
    expect(mirroredRadio([a, b], [])).toBeNull();
  });

  it('moves along the queue when a track of the playing radio is picked', () => {
    const queue = ['a', 'b', 'c'].map((id) => ({ id }));
    const radio = 'home:radio-RDEMabc';
    expect(radioQueueIndex(radio, radio, queue, 'c')).toBe(2);
    expect(radioQueueIndex(radio, radio, queue, 'x')).toBe(-1);
    expect(radioQueueIndex(radio, 'VLPLother', queue, 'c')).toBe(-1);
    expect(radioQueueIndex('VLPLmine', 'VLPLmine', queue, 'c')).toBe(-1);
  });

  it('does not repeat a whole radio', () => {
    expect(radioRepeatMode('playlist')).toBe('off');
    expect(radioRepeatMode('track')).toBe('track');
  });
});
