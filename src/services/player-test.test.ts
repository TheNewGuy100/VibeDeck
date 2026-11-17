import { describe, expect, it } from 'vitest';
import { DEFAULT_PLAYER_TEST_CONFIG, formatReport, PLAYER_SCRIPTS, PlayerTestRunner, scriptEligibility, type PlayerSample, type PlayerTestConfig, type PlayerTestDriver, type TestRepeatMode } from './player-test';

interface SimOptions {
  tracks?: number;
  duration?: number;
  coldMs?: number;
  nextMs?: number;
  endGapMs?: number;
  /** Presses of "next" that are swallowed (the queue does not move). */
  dropNextAt?: number[];
  neverStartsOnNext?: boolean;
  resumeMs?: number;
  /** Whether another library exists to switch to. */
  hasOther?: boolean;
}

/** A virtual-time player: tracks start after a latency, play at 1x and end on their own. */
class Simulator implements PlayerTestDriver {
  t = 0;
  logs: string[] = [];
  private index = -1;
  private prefix = 't';
  private pendingUntil: number | null = null;
  private playing = false;
  private paused = false;
  private anchorT = 0;
  private anchorPos = 0;
  private position = 0;
  private seekAt: number | null = null;
  private seekTarget = 0;
  private repeat: TestRepeatMode = 'off';
  private nextPresses = 0;
  readonly opts: Required<Omit<SimOptions, 'dropNextAt'>> & { dropNextAt: number[] };

  constructor(options: SimOptions = {}) {
    this.opts = { tracks: 12, duration: 40, coldMs: 1800, nextMs: 700, endGapMs: 600, neverStartsOnNext: false, resumeMs: 150, hasOther: true, dropNextAt: [], ...options };
  }

  playlistName() { return 'Simulada'; }
  playableCount() { return this.opts.tracks; }
  now() { return this.t; }
  log(message: string) { this.logs.push(message); }
  async sleep(ms: number) { this.t += ms; }

  private begin(index: number, latency: number, prefix = this.prefix) {
    this.index = index;
    this.prefix = prefix;
    this.pendingUntil = Number.isFinite(latency) ? this.t + latency : Number.POSITIVE_INFINITY;
    this.playing = false;
    this.paused = false;
    this.position = 0;
  }

  /** Like the real player: the call resolves only once the start was confirmed. */
  async playFirst() {
    this.begin(0, this.opts.coldMs);
    await this.sleep(this.opts.coldMs);
  }
  next() {
    this.nextPresses += 1;
    if (this.opts.dropNextAt.includes(this.nextPresses)) return;
    this.begin(this.index + 1, this.opts.neverStartsOnNext ? Number.POSITIVE_INFINITY : this.opts.nextMs);
  }
  previous() { this.begin(Math.max(0, this.index - 1), this.opts.nextMs); }
  seekTo(seconds: number) { this.seekAt = this.t + 300; this.seekTarget = seconds; }
  async togglePause() {
    this.tick();
    if (this.paused) {
      this.paused = false;
      this.playing = true;
      this.anchorT = this.t + this.opts.resumeMs;
      this.anchorPos = this.position;
    } else {
      this.paused = true;
      this.playing = false;
    }
  }
  async setRepeat(mode: TestRepeatMode) { this.repeat = mode; }
  shuffle() { this.begin(0, this.opts.nextMs, `s${this.nextPresses}-`); }
  async playOtherLibrary() {
    if (!this.opts.hasOther) return false;
    this.begin(0, this.opts.nextMs, 'other-');
    await this.sleep(this.opts.nextMs);
    return true;
  }

  private tick() {
    if (this.pendingUntil !== null && this.t >= this.pendingUntil) {
      this.pendingUntil = null;
      this.playing = true;
      this.anchorT = this.t;
      this.anchorPos = 0;
    }
    if (this.seekAt !== null && this.t >= this.seekAt && this.playing) {
      this.seekAt = null;
      this.anchorT = this.t;
      this.anchorPos = this.seekTarget;
    }
    if (this.playing && this.pendingUntil === null) {
      const position = Math.max(this.position, this.anchorPos + Math.max(0, this.t - this.anchorT) / 1000);
      if (position >= this.opts.duration) {
        this.playing = false;
        this.position = this.opts.duration;
        this.begin(this.repeat === 'track' ? this.index : this.index + 1, this.opts.endGapMs);
      } else {
        this.position = this.seekAt === null && position < this.anchorPos ? this.anchorPos : position;
        if (this.anchorT > this.t) this.position = this.anchorPos;
      }
    }
  }

  async sample(): Promise<PlayerSample> {
    this.tick();
    return {
      trackId: this.index < 0 ? null : `${this.prefix}${this.index}`,
      queueIndex: this.index,
      playing: this.playing,
      pending: this.pendingUntil !== null,
      position: this.position,
      duration: this.opts.duration,
      repeat: this.repeat,
    };
  }
}

const FAST: Partial<PlayerTestConfig> = { spacedWaitMs: 1000, spacedCount: 3, rapidGapMs: 200, rapidCount: 4, startTimeoutMs: 6000, endTimeoutMs: 20000 };

describe('PlayerTestRunner', () => {
  it('passes every step on a healthy player and logs each one', async () => {
    const sim = new Simulator();
    const report = await new PlayerTestRunner(sim, FAST).run();
    expect(report.running).toBe(false);
    expect(report.steps.map((step) => [step.id, step.status])).toEqual([
      ['cold-start', 'pass'], ['next-spaced', 'pass'], ['next-rapid', 'pass'], ['previous', 'pass'], ['pause-resume', 'pass'],
      ['seek', 'pass'], ['auto-advance', 'pass'], ['repeat-track', 'pass'], ['shuffle', 'pass'],
    ]);
    const byId = Object.fromEntries(report.steps.map((step) => [step.id, step]));
    expect(byId['cold-start'].metrics.audibleMs).toBeGreaterThanOrEqual(1800);
    expect(byId['cold-start'].metrics.audibleMs).toBeLessThan(2100);
    expect(byId['next-spaced'].metrics.presses).toBe(3);
    expect(byId['auto-advance'].metrics.gapMs).toBeGreaterThanOrEqual(500);
    expect(byId['auto-advance'].metrics.gapMs).toBeLessThan(1500);
    expect(sim.logs.filter((line) => line.startsWith('player test: step=')).length).toBe(9);
    expect(sim.logs.at(-1)).toContain('finished: cancelled=false, pass=9, warn=0, fail=0');
  });

  it('counts the first track as started even when the same track was already loaded', async () => {
    const sim = new Simulator();
    await sim.playFirst();
    const report = await new PlayerTestRunner(sim, FAST).run();
    expect(report.steps.find((step) => step.id === 'cold-start')).toMatchObject({ status: 'pass' });
  });

  it('warns when starts are slow and says which', async () => {
    const report = await new PlayerTestRunner(new Simulator({ coldMs: 4000, nextMs: 3500 }), FAST).run();
    const status = (id: string) => report.steps.find((step) => step.id === id)!;
    expect(status('cold-start').status).toBe('warn');
    expect(status('next-spaced').status).toBe('warn');
    expect(status('next-spaced').note).toContain('Pior troca');
    expect(status('cold-start').note).toContain('ms até o som');
  });

  it('fails a step whose track never starts and keeps going with the rest', async () => {
    const report = await new PlayerTestRunner(new Simulator({ neverStartsOnNext: true }), { ...FAST, startTimeoutMs: 3000 }).run();
    const spaced = report.steps.find((step) => step.id === 'next-spaced')!;
    expect(spaced.status).toBe('fail');
    expect(spaced.note).toContain('não começou');
    expect(report.steps.find((step) => step.id === 'cold-start')!.status).toBe('pass');
    expect(report.steps.every((step) => step.status !== 'pending' && step.status !== 'running')).toBe(true);
  });

  it('detects a swallowed press (the queue ended up on the wrong track)', async () => {
    const report = await new PlayerTestRunner(new Simulator({ dropNextAt: [5] }), FAST).run();
    const rapid = report.steps.find((step) => step.id === 'next-rapid')!;
    expect(rapid.status).toBe('fail');
    expect(rapid.note).toContain('em vez da');
  });

  it('flags silence between tracks above the limit', async () => {
    const report = await new PlayerTestRunner(new Simulator({ endGapMs: 2600 }), FAST).run();
    const advance = report.steps.find((step) => step.id === 'auto-advance')!;
    expect(advance.status).toBe('warn');
    expect(advance.metrics.gapMs).toBeGreaterThan(DEFAULT_PLAYER_TEST_CONFIG.gapWarnMs);
  });

  it('measures the restart with repeat-track and puts repeat back to off', async () => {
    const sim = new Simulator();
    const report = await new PlayerTestRunner(sim, FAST).run();
    expect(report.steps.find((step) => step.id === 'repeat-track')!.status).toBe('pass');
    expect((await sim.sample()).repeat).toBe('off');
  });

  it('shrinks the counts for a short playlist and refuses one with fewer than four tracks', async () => {
    const short = await new PlayerTestRunner(new Simulator({ tracks: 6 }), FAST).run();
    expect(short.steps.find((step) => step.id === 'next-rapid')!.metrics.presses).toBeLessThan(4);
    expect(short.steps.every((step) => step.status === 'pass' || step.status === 'warn')).toBe(true);
    const tiny = await new PlayerTestRunner(new Simulator({ tracks: 3 }), FAST).run();
    expect(tiny.steps[0]).toMatchObject({ id: 'cold-start', status: 'fail' });
    expect(tiny.steps[0].note).toContain('pelo menos 4');
  });

  it('can be cancelled: pending steps become skipped and the report says so', async () => {
    const controller = new AbortController();
    const sim = new Simulator();
    const runner = new PlayerTestRunner(sim, FAST);
    runner.onUpdate((report) => {
      if (report.steps.find((step) => step.id === 'cold-start')?.status === 'pass') controller.abort();
    });
    const report = await runner.run(controller.signal);
    expect(report.cancelled).toBe(true);
    expect(report.running).toBe(false);
    expect(report.steps[0].status).toBe('pass');
    expect(report.steps.slice(1).every((step) => step.status === 'skip')).toBe(true);
  });

  it('runs the local script with a library switch as the last step and its own title', async () => {
    const sim = new Simulator({ coldMs: 150, nextMs: 120, endGapMs: 150, resumeMs: 60 });
    const report = await new PlayerTestRunner(sim, { ...FAST, spacedWaitMs: 300 }, PLAYER_SCRIPTS.local).run();
    expect(report.title).toBe('Roteiro local');
    expect(report.steps.map((step) => step.id).at(-1)).toBe('library-switch');
    const status = Object.fromEntries(report.steps.map((step) => [step.id, step.status]));
    expect(status['library-switch']).toBe('pass');
    expect(report.steps.every((step) => step.status === 'pass')).toBe(true);
    expect(formatReport(report)).toContain('Roteiro local');
  });

  it('applies tighter limits to local starts and skips the switch when there is no other library', async () => {
    expect(PLAYER_SCRIPTS.local.config.startWarnMs).toBeLessThan(DEFAULT_PLAYER_TEST_CONFIG.startWarnMs);
    const slow = await new PlayerTestRunner(new Simulator({ coldMs: 1200, nextMs: 120, endGapMs: 150, resumeMs: 60 }), { ...FAST, spacedWaitMs: 300 }, PLAYER_SCRIPTS.local).run();
    expect(slow.steps.find((step) => step.id === 'cold-start')!.status).toBe('warn');
    const alone = await new PlayerTestRunner(new Simulator({ coldMs: 150, nextMs: 120, endGapMs: 150, resumeMs: 60, hasOther: false }), { ...FAST, spacedWaitMs: 300 }, PLAYER_SCRIPTS.local).run();
    expect(alone.steps.find((step) => step.id === 'library-switch')).toMatchObject({ status: 'skip' });
  });

  it('decides which script can run on the open playlist', () => {
    const local = Array.from({ length: 4 }, () => ({ source: 'local' }));
    const mixed = [...local.slice(0, 3), { source: 'youtube' }];
    expect(scriptEligibility('player', mixed).eligible).toBe(true);
    expect(scriptEligibility('local', local).eligible).toBe(true);
    expect(scriptEligibility('local', mixed)).toMatchObject({ eligible: false });
    expect(scriptEligibility('local', mixed).hint).toContain('locais');
    expect(scriptEligibility('player', local.slice(0, 3))).toMatchObject({ eligible: false, playable: 3 });
  });

  it('publishes progress and formats a plain-text report', async () => {
    const runner = new PlayerTestRunner(new Simulator(), FAST);
    const seen: boolean[] = [];
    runner.onUpdate((report) => seen.push(report.running));
    const report = await runner.run();
    expect(seen[0]).toBe(true);
    expect(seen.at(-1)).toBe(false);
    const text = formatReport(report);
    expect(text).toContain('Roteiro do player');
    expect(text).toContain('Tocar a primeira faixa');
    expect(text).toContain('OK');
    expect(text).toContain('audibleMs=');
  });
});
