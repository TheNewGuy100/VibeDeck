/**
 * A scripted run over the real player (cold start, next, previous, pause, seek, automatic advance,
 * repeat, shuffle) that measures how long each change takes and reports what is slow or wrong.
 * It only reads and plays: nothing here writes to a playlist, library or account.
 *
 * The runner knows nothing about Vue or Tauri: it drives a `PlayerTestDriver`, so it can be tested
 * against a simulator and run in the app against the real player.
 */

export type TestRepeatMode = 'off' | 'playlist' | 'track';

export interface PlayerSample {
  trackId: string | null;
  queueIndex: number;
  playing: boolean;
  /** A start was requested and the player has not confirmed it yet. */
  pending: boolean;
  position: number;
  duration: number;
  repeat: TestRepeatMode;
}

export interface PlayerTestDriver {
  playlistName(): string;
  /** Tracks the queue can actually play (unavailable ones excluded). */
  playableCount(): number;
  /** Starts the playlist from its first playable track, as a click would. */
  playFirst(): Promise<void>;
  next(): void;
  previous(): void;
  seekTo(seconds: number): void;
  togglePause(): Promise<void>;
  setRepeat(mode: TestRepeatMode): Promise<void>;
  shuffle(): void;
  /**
   * Starts a track from a different library or playlist than the one under test, as a click on its
   * card would. Returns false when there is nothing else to play (the step is then skipped).
   */
  playOtherLibrary?(): Promise<boolean>;
  sample(): Promise<PlayerSample>;
  sleep(ms: number): Promise<void>;
  now(): number;
  log(message: string): void;
}

export type StepStatus = 'pending' | 'running' | 'pass' | 'warn' | 'fail' | 'skip';

export interface StepResult {
  id: string;
  label: string;
  status: StepStatus;
  /** Milliseconds (keys end in `Ms`) and counts, as measured. */
  metrics: Record<string, number>;
  note: string | null;
}

export interface PlayerTestReport {
  title: string;
  playlist: string;
  startedAt: number;
  finishedAt: number | null;
  running: boolean;
  cancelled: boolean;
  steps: StepResult[];
}

export interface PlayerTestConfig {
  /** Wait between spaced "next" presses, long enough for the next track to be prepared. */
  spacedWaitMs: number;
  spacedCount: number;
  rapidGapMs: number;
  rapidCount: number;
  /** How far from the end the automatic-advance steps seek to. */
  endGapSeconds: number;
  /** Start longer than this is a warning; it never starting is a failure. */
  startWarnMs: number;
  startTimeoutMs: number;
  /** Silence between the end of a track and the next one starting. */
  gapWarnMs: number;
  endTimeoutMs: number;
  pollMs: number;
}

export const DEFAULT_PLAYER_TEST_CONFIG: PlayerTestConfig = {
  spacedWaitMs: 12_000,
  spacedCount: 3,
  rapidGapMs: 1_500,
  rapidCount: 4,
  endGapSeconds: 6,
  startWarnMs: 2_500,
  startTimeoutMs: 20_000,
  gapWarnMs: 1_500,
  endTimeoutMs: 45_000,
  pollMs: 50,
};

/**
 * Local files have no network in the way, so the same steps run with tighter limits: a local start
 * that takes a second is already a regression. `local` also checks switching between libraries.
 */
export type PlayerScriptId = 'player' | 'local';

export interface PlayerScriptProfile {
  id: PlayerScriptId;
  title: string;
  config: Partial<PlayerTestConfig>;
  librarySwitch: boolean;
}

export const PLAYER_SCRIPTS: Record<PlayerScriptId, PlayerScriptProfile> = {
  player: { id: 'player', title: 'Roteiro do player', config: {}, librarySwitch: false },
  local: {
    id: 'local',
    title: 'Roteiro local',
    config: { spacedWaitMs: 2_000, rapidGapMs: 300, startWarnMs: 800, startTimeoutMs: 8_000, gapWarnMs: 700, endTimeoutMs: 30_000 },
    librarySwitch: true,
  },
};

/** Whether a script can run on the playable tracks of the open playlist, and what to tell the user if not. */
export function scriptEligibility(id: PlayerScriptId, playable: { source?: string }[]): { playable: number; eligible: boolean; hint: string | null } {
  const count = playable.length;
  if (count < 4) return { playable: count, eligible: false, hint: 'Abra uma playlist com pelo menos 4 faixas tocáveis e volte aqui.' };
  if (id === 'local' && playable.some((track) => track.source !== 'local')) {
    return { playable: count, eligible: false, hint: 'Este roteiro é só para músicas locais: abra uma biblioteca local (ou os favoritos locais).' };
  }
  return { playable: count, eligible: true, hint: null };
}

const AUDIBLE_POSITION = 0.15;

const STEP_LABELS: Record<string, string> = {
  'cold-start': 'Tocar a primeira faixa',
  'next-spaced': 'Próxima, com tempo entre os toques',
  'next-rapid': 'Próxima, toques seguidos',
  previous: 'Faixa anterior',
  'pause-resume': 'Pausar e retomar',
  seek: 'Pular para o meio da faixa',
  'auto-advance': 'Troca automática no fim da faixa',
  'repeat-track': 'Repetir faixa no fim',
  shuffle: 'Tocar em ordem aleatória',
  'library-switch': 'Trocar para outra biblioteca',
};

class Cancelled extends Error {}

function round(value: number): number {
  return Math.round(value);
}

export class PlayerTestRunner {
  private readonly listeners = new Set<(report: PlayerTestReport) => void>();
  private report: PlayerTestReport;
  private signal: AbortSignal | undefined;
  readonly config: PlayerTestConfig;

  private readonly profile: PlayerScriptProfile;

  constructor(private readonly driver: PlayerTestDriver, config: Partial<PlayerTestConfig> = {}, profile: PlayerScriptProfile = PLAYER_SCRIPTS.player) {
    this.profile = profile;
    this.config = { ...DEFAULT_PLAYER_TEST_CONFIG, ...profile.config, ...config };
    this.report = { title: profile.title, playlist: driver.playlistName(), startedAt: 0, finishedAt: null, running: false, cancelled: false, steps: [] };
  }

  onUpdate(listener: (report: PlayerTestReport) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  getReport(): PlayerTestReport {
    return this.report;
  }

  async run(signal?: AbortSignal): Promise<PlayerTestReport> {
    this.signal = signal;
    const driver = this.driver;
    this.report = { title: this.profile.title, playlist: driver.playlistName(), startedAt: driver.now(), finishedAt: null, running: true, cancelled: false, steps: [] };
    const plan = this.plan(driver.playableCount());
    this.report.steps = plan.map((id) => ({ id, label: STEP_LABELS[id], status: 'pending', metrics: {}, note: null }));
    this.emit();
    driver.log(`player test started: playlist_tracks=${driver.playableCount()}, steps=${plan.length}`);
    try {
      if (driver.playableCount() < 4) {
        this.finishStep('cold-start', 'fail', {}, 'A playlist precisa de pelo menos 4 faixas tocáveis para o roteiro.');
        return this.finish(false);
      }
      const state = { index: 0, before: await driver.sample() };
      for (const id of plan) {
        this.check();
        this.update(id, { status: 'running' });
        try {
          await this.step(id, state);
        } catch (error) {
          if (error instanceof Cancelled) throw error;
          this.finishStep(id, 'fail', {}, error instanceof Error ? error.message : 'Falha inesperada.');
        }
      }
      return this.finish(false);
    } catch (error) {
      if (error instanceof Cancelled) {
        for (const step of this.report.steps) if (step.status === 'pending' || step.status === 'running') step.status = 'skip';
        return this.finish(true);
      }
      throw error;
    }
  }

  // ---- plan ---------------------------------------------------------------------------------

  /** The steps for a queue of `tracks`: the counts shrink so the script never runs off the end. */
  private plan(tracks: number): string[] {
    const { config } = this;
    // Indexes used: 0 cold start, +spaced, +rapid, then previous (-1) and one automatic advance (+1).
    let spaced = config.spacedCount;
    let rapid = config.rapidCount;
    while (spaced + rapid + 3 > tracks && rapid > 1) rapid -= 1;
    while (spaced + rapid + 3 > tracks && spaced > 1) spaced -= 1;
    this.config.spacedCount = spaced;
    this.config.rapidCount = rapid;
    const steps = ['cold-start', 'next-spaced', 'next-rapid', 'previous', 'pause-resume', 'seek', 'auto-advance', 'repeat-track', 'shuffle'];
    // Last, because it replaces the queue the other steps count on.
    if (this.profile.librarySwitch) steps.push('library-switch');
    return steps;
  }

  // ---- steps --------------------------------------------------------------------------------

  private async step(id: string, state: { index: number; before: PlayerSample }): Promise<void> {
    const { driver, config } = this;
    switch (id) {
      case 'cold-start': {
        const before = await driver.sample();
        // `playFirst` resolves only when the start was confirmed, so the clock starts before it.
        const origin = driver.now();
        await driver.playFirst();
        // `playFirst` already waited for the start, so the track counts as changed even when it is the
        // same one that was loaded (a previous run leaves the first track paused): only audibility is left.
        const start = await this.measureStart(before, 0, config.startTimeoutMs, false, origin, true);
        state.index = 0;
        return this.finishStart(id, start, 0, 'A primeira faixa nunca começou a tocar.');
      }
      case 'next-spaced': {
        const starts: number[] = [];
        for (let press = 1; press <= config.spacedCount; press += 1) {
          await this.sleep(config.spacedWaitMs);
          const before = await driver.sample();
          driver.next();
          state.index += 1;
          const start = await this.measureStart(before, state.index, config.startTimeoutMs);
          if (!start) return this.finishStep(id, 'fail', { presses: press, ...this.numbered(starts) }, `A troca ${press} não começou a tocar.`);
          starts.push(start.audibleMs);
        }
        const metrics = this.numbered(starts);
        metrics.presses = starts.length;
        metrics.lastMs = starts[starts.length - 1];
        metrics.bestMs = Math.min(...starts);
        const worst = Math.max(...starts);
        metrics.worstMs = worst;
        const note = worst > config.startWarnMs ? `Pior troca: ${round(worst)} ms.` : starts.length > 1 && starts[starts.length - 1] < starts[0] * 0.6 ? 'As trocas seguintes foram bem mais rápidas (preparação funcionando).' : null;
        return this.finishStep(id, worst > config.startWarnMs ? 'warn' : 'pass', metrics, note);
      }
      case 'next-rapid': {
        let before = await driver.sample();
        for (let press = 1; press <= config.rapidCount; press += 1) {
          before = await driver.sample();
          driver.next();
          state.index += 1;
          if (press < config.rapidCount) await this.sleep(config.rapidGapMs);
        }
        const start = await this.measureStart(before, state.index, config.startTimeoutMs);
        const sample = await driver.sample();
        if (!start) return this.finishStep(id, 'fail', { presses: config.rapidCount }, 'Depois dos toques seguidos a faixa não começou a tocar.');
        const metrics = { presses: config.rapidCount, finalStartMs: round(start.audibleMs), activationMs: round(start.activationMs ?? start.audibleMs) };
        if (sample.queueIndex !== state.index) return this.finishStep(id, 'fail', { ...metrics, expectedIndex: state.index, actualIndex: sample.queueIndex }, `Tocou a faixa ${sample.queueIndex + 1} em vez da ${state.index + 1}.`);
        return this.finishStep(id, start.audibleMs > config.startWarnMs ? 'warn' : 'pass', metrics, start.audibleMs > config.startWarnMs ? 'A última troca demorou depois dos toques seguidos.' : null);
      }
      case 'previous': {
        const before = await driver.sample();
        driver.previous();
        state.index -= 1;
        const start = await this.measureStart(before, state.index, config.startTimeoutMs);
        return this.finishStart(id, start, state.index, 'A faixa anterior não começou a tocar.');
      }
      case 'pause-resume': {
        await driver.togglePause();
        const paused = await driver.sample();
        await this.sleep(800);
        const later = await driver.sample();
        const stayed = Math.abs(later.position - paused.position) < 0.3 && !later.playing;
        const before = later.position;
        const resumeAt = driver.now();
        await driver.togglePause();
        let resumeMs: number | null = null;
        while (driver.now() - resumeAt < config.startTimeoutMs) {
          this.check();
          const sample = await driver.sample();
          if (sample.playing && sample.position > before + 0.2) { resumeMs = driver.now() - resumeAt; break; }
          await this.sleep(config.pollMs);
        }
        if (resumeMs === null) return this.finishStep(id, 'fail', {}, 'Não voltou a tocar depois de retomar.');
        const metrics = { resumeMs: round(resumeMs) };
        if (!stayed) return this.finishStep(id, 'fail', metrics, 'A posição continuou andando (ou o estado seguiu "tocando") com o áudio pausado.');
        return this.finishStep(id, resumeMs > config.startWarnMs ? 'warn' : 'pass', metrics, null);
      }
      case 'seek': {
        const sample = await driver.sample();
        if (sample.duration <= 20) return this.finishStep(id, 'skip', {}, 'Faixa curta ou sem duração conhecida.');
        const target = sample.duration / 2;
        const startedAt = driver.now();
        driver.seekTo(target);
        let seekMs: number | null = null;
        let last = -1;
        while (driver.now() - startedAt < config.startTimeoutMs) {
          this.check();
          const now = await driver.sample();
          if (Math.abs(now.position - target) <= 2.5 && last >= 0 && now.position > last && now.playing) { seekMs = driver.now() - startedAt; break; }
          if (Math.abs(now.position - target) <= 2.5) last = now.position;
          await this.sleep(config.pollMs);
        }
        if (seekMs === null) return this.finishStep(id, 'fail', {}, 'A posição não chegou perto do ponto pedido.');
        return this.finishStep(id, seekMs > config.startWarnMs ? 'warn' : 'pass', { seekMs: round(seekMs) }, null);
      }
      case 'auto-advance':
        return this.endOfTrack(id, state, 'advance');
      case 'repeat-track': {
        await driver.setRepeat('track');
        await this.endOfTrack(id, state, 'repeat');
        await driver.setRepeat('off');
        return;
      }
      case 'shuffle': {
        const before = await driver.sample();
        driver.shuffle();
        const start = await this.measureStart(before, null, config.startTimeoutMs, true);
        if (!start) return this.finishStep(id, 'fail', {}, 'O aleatório não começou a tocar.');
        const after = await driver.sample();
        const metrics = { audibleMs: round(start.audibleMs), activationMs: round(start.activationMs ?? start.audibleMs) };
        if (after.trackId === before.trackId) return this.finishStep(id, 'warn', metrics, 'Sorteou a mesma faixa que já tocava (possível, mas raro).');
        return this.finishStep(id, start.audibleMs > config.startWarnMs ? 'warn' : 'pass', metrics, null);
      }
      case 'library-switch': {
        if (!driver.playOtherLibrary) return this.finishStep(id, 'skip', {}, 'Este player não sabe trocar de biblioteca.');
        const before = await driver.sample();
        const origin = driver.now();
        if (!(await driver.playOtherLibrary())) return this.finishStep(id, 'skip', {}, 'Não há outra biblioteca com faixas tocáveis para trocar.');
        const start = await this.measureStart(before, null, config.startTimeoutMs, true, origin);
        if (!start) return this.finishStep(id, 'fail', {}, 'A faixa da outra biblioteca não começou a tocar.');
        const after = await driver.sample();
        const metrics = { audibleMs: round(start.audibleMs), activationMs: round(start.activationMs ?? start.audibleMs) };
        if (after.trackId === before.trackId) return this.finishStep(id, 'fail', metrics, 'Continuou tocando a mesma faixa depois de trocar de biblioteca.');
        return this.finishStep(id, start.audibleMs > config.startWarnMs ? 'warn' : 'pass', metrics, start.audibleMs > config.startWarnMs ? `Demorou ${round(start.audibleMs)} ms até o som.` : null);
      }
      default:
        return this.finishStep(id, 'skip', {}, 'Passo desconhecido.');
    }
  }

  /** Seeks near the end and measures the silence until the next track (or the same one, repeated) plays. */
  private async endOfTrack(id: string, state: { index: number }, kind: 'advance' | 'repeat'): Promise<void> {
    const { driver, config } = this;
    const sample = await driver.sample();
    if (sample.duration <= config.endGapSeconds + 10) return this.finishStep(id, 'skip', {}, 'Faixa curta ou sem duração conhecida.');
    const current = sample.trackId;
    const target = sample.duration - config.endGapSeconds;
    driver.seekTo(target);
    const startedAt = driver.now();
    let lastAdvanceAt = driver.now();
    let lastPosition = -1;
    let sawPending = false;
    let reachedTarget = false;
    while (driver.now() - startedAt < config.endTimeoutMs) {
      this.check();
      const now = await driver.sample();
      if (now.trackId === current && now.position > lastPosition + 0.02 && now.position >= target - 3) {
        reachedTarget = true;
        lastAdvanceAt = driver.now();
      }
      const restarted = kind === 'repeat' && now.trackId === current && reachedTarget && lastPosition > target && now.position < lastPosition - 2;
      if (now.pending) sawPending = true;
      const changed = kind === 'advance' && reachedTarget && now.trackId !== current && !now.pending;
      lastPosition = now.trackId === current ? Math.max(lastPosition, now.position) : lastPosition;
      if ((changed || restarted || (kind === 'repeat' && reachedTarget && sawPending && !now.pending && now.position < 5)) && now.playing && now.position >= AUDIBLE_POSITION) {
        const gapMs = driver.now() - lastAdvanceAt;
        if (kind === 'advance') {
          state.index += 1;
          if (now.queueIndex !== state.index) return this.finishStep(id, 'fail', { gapMs: round(gapMs) }, `Foi para a faixa ${now.queueIndex + 1} em vez da ${state.index + 1}.`);
        } else if (now.trackId !== current) {
          return this.finishStep(id, 'fail', { gapMs: round(gapMs) }, 'Com repetir faixa, tocou outra faixa.');
        }
        return this.finishStep(id, gapMs > config.gapWarnMs ? 'warn' : 'pass', { gapMs: round(gapMs) }, gapMs > config.gapWarnMs ? 'Silêncio entre o fim da faixa e o próximo início acima do esperado.' : null);
      }
      await this.sleep(config.pollMs);
    }
    return this.finishStep(id, 'fail', {}, kind === 'advance' ? 'A faixa terminou e a próxima não começou a tocar.' : 'A faixa terminou e não recomeçou.');
  }

  // ---- measuring ----------------------------------------------------------------------------

  /**
   * Waits for a changed track to be confirmed (`activationMs`) and to be heard advancing
   * (`audibleMs`), counted from now. `anyChange` accepts a new start of the same track (shuffle).
   */
  private async measureStart(before: PlayerSample, expectedIndex: number | null, timeoutMs: number, anyChange = false, origin?: number, startConfirmed = false): Promise<{ activationMs: number | null; audibleMs: number } | null> {
    const driver = this.driver;
    const startedAt = origin ?? driver.now();
    let activationMs: number | null = null;
    let sawPending = false;
    while (driver.now() - startedAt < timeoutMs) {
      this.check();
      const sample = await driver.sample();
      if (sample.pending) sawPending = true;
      const changed = startConfirmed || sample.trackId !== before.trackId || (anyChange && sawPending) || (expectedIndex !== null && sample.queueIndex === expectedIndex && sawPending);
      if (changed && !sample.pending && activationMs === null) activationMs = driver.now() - startedAt;
      if (changed && !sample.pending && sample.playing && sample.position >= AUDIBLE_POSITION) {
        return { activationMs, audibleMs: driver.now() - startedAt };
      }
      await this.sleep(this.config.pollMs);
    }
    return null;
  }

  private finishStart(id: string, start: { activationMs: number | null; audibleMs: number } | null, expectedIndex: number, failure: string): void {
    if (!start) return this.finishStep(id, 'fail', {}, failure);
    const metrics = { audibleMs: round(start.audibleMs), activationMs: round(start.activationMs ?? start.audibleMs), index: expectedIndex };
    const slow = start.audibleMs > this.config.startWarnMs;
    this.finishStep(id, slow ? 'warn' : 'pass', metrics, slow ? `Demorou ${round(start.audibleMs)} ms até o som.` : null);
  }

  private numbered(values: number[]): Record<string, number> {
    return Object.fromEntries(values.map((value, index) => [`start${index + 1}Ms`, round(value)]));
  }

  // ---- plumbing -----------------------------------------------------------------------------

  private check(): void {
    if (this.signal?.aborted) throw new Cancelled();
  }

  private async sleep(ms: number): Promise<void> {
    await this.driver.sleep(ms);
    this.check();
  }

  private update(id: string, patch: Partial<StepResult>): void {
    this.report = { ...this.report, steps: this.report.steps.map((step) => (step.id === id ? { ...step, ...patch } : step)) };
    this.emit();
  }

  private finishStep(id: string, status: StepStatus, metrics: Record<string, number>, note: string | null): void {
    this.update(id, { status, metrics, note });
    const parts = Object.entries(metrics).map(([key, value]) => `${key}=${value}`).join(', ');
    this.driver.log(`player test: step=${id}, status=${status}${parts ? `, ${parts}` : ''}`);
  }

  private finish(cancelled: boolean): PlayerTestReport {
    this.report = { ...this.report, running: false, cancelled, finishedAt: this.driver.now() };
    this.emit();
    const counts = this.report.steps.reduce<Record<string, number>>((total, step) => ({ ...total, [step.status]: (total[step.status] ?? 0) + 1 }), {});
    this.driver.log(`player test finished: cancelled=${cancelled}, pass=${counts.pass ?? 0}, warn=${counts.warn ?? 0}, fail=${counts.fail ?? 0}, skip=${counts.skip ?? 0}`);
    return this.report;
  }

  private emit(): void {
    for (const listener of [...this.listeners]) listener(this.report);
  }
}

const STATUS_TEXT: Record<StepStatus, string> = { pending: '…', running: '▶', pass: 'OK', warn: 'ATENÇÃO', fail: 'FALHOU', skip: 'PULADO' };

/** Plain text of a report, for copying into a message or an issue. */
export function formatReport(report: PlayerTestReport): string {
  const lines = [`${report.title} · playlist "${report.playlist}"${report.cancelled ? ' · cancelado' : ''}`];
  for (const step of report.steps) {
    const metrics = Object.entries(step.metrics).map(([key, value]) => `${key}=${value}`).join(' ');
    lines.push(`${STATUS_TEXT[step.status].padEnd(8)} ${step.label}${metrics ? ` — ${metrics}` : ''}${step.note ? ` — ${step.note}` : ''}`);
  }
  return lines.join('\n');
}
