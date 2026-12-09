<script setup lang="ts">
/**
 * The Mix Room on the phone: a button at the right end of the player's transport row, and a sheet to join a room
 * (with its code), to pick one that was paired, and to control it: what plays, play and pause, previous and next,
 * the volume and the queue. The player of the host does everything; this only asks.
 * Development builds only for now (the commands behind it are registered there only).
 */
import { ChevronDown, ChevronUp, LoaderCircle, Pause, Play, RadioTower, SkipBack, SkipForward, X } from '@lucide/vue';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { t } from '../i18n/current';
import {
  commands, connectTo, defaultDeviceName, forgetHost, isPlayingRow, leave, listenRemote, pairWithCode, refreshHosts,
  remoteHosts, remoteLink, remoteNotAdmitted, remoteRefusal, remoteState, sendCommand, type RemoteCommand,
} from '../services/mix-remote';
import '../styles/mix-remote.css';

const open = ref(false);
const busy = ref(false);
const code = ref('');
const problem = ref<string | null>(null);
const waitingForOwner = ref(false);
const deviceName = ref('');
const closeButton = ref<HTMLButtonElement | null>(null);
const triggerButton = ref<HTMLButtonElement | null>(null);
const volume = ref(50);
let volumeTimer = 0;
let volumeTouchedAt = 0;

const state = remoteState;
const connected = computed(() => remoteLink.value === 'connected' && state.value !== null);
const linkText = computed(() => t(remoteLink.value === 'connected' ? 'mixRemote.linkOn' : remoteLink.value === 'off' ? 'mixRemote.linkOff' : 'mixRemote.linkTrying'));
const refusalText = computed(() => (remoteRefusal.value ? t(`mixRemote.refusal.${remoteRefusal.value}` as Parameters<typeof t>[0]) : ''));

try {
  deviceName.value = localStorage.getItem('vibedeck:mix-device-name') || defaultDeviceName(navigator.userAgent);
} catch {
  deviceName.value = defaultDeviceName(navigator.userAgent);
}
function rememberName() {
  try { localStorage.setItem('vibedeck:mix-device-name', deviceName.value.trim()); } catch { /* a convenience only */ }
}

async function guarded(work: () => Promise<void>, failure: string) {
  busy.value = true;
  problem.value = null;
  try {
    await work();
  } catch (error) {
    problem.value = typeof error === 'string' && /bad code/.test(error) ? t('mixRemote.badCode')
      : typeof error === 'string' && /declined/.test(error) ? t('mixRemote.declined')
      : failure;
  } finally {
    busy.value = false;
    waitingForOwner.value = false;
  }
}

const join = () => guarded(async () => {
  rememberName();
  waitingForOwner.value = true;
  const host = await pairWithCode(code.value, deviceName.value.trim() || defaultDeviceName(navigator.userAgent));
  code.value = '';
  await connectTo(host.key);
}, t('mixRemote.pairFailed'));
const connect = (key: string) => guarded(() => connectTo(key), t('mixRemote.connectFailed'));
const disconnect = () => guarded(leave, t('mixRemote.connectFailed'));
const forget = (key: string) => guarded(() => forgetHost(key), t('mixRemote.connectFailed'));

async function send(command: RemoteCommand | null) {
  if (!command) return;
  try {
    await sendCommand(command);
  } catch {
    problem.value = t('mixRemote.notConnected');
  }
}

async function pasteCode() {
  try {
    code.value = (await navigator.clipboard.readText()).trim();
  } catch {
    // Pasting by hand still works.
  }
}

function onVolume() {
  volumeTouchedAt = Date.now();
  window.clearTimeout(volumeTimer);
  volumeTimer = window.setTimeout(() => void send(commands.volume(volume.value)), 120);
}
// The slider follows the host, except right after it was moved by hand.
watch(() => state.value?.volume_level, (level) => {
  if (level !== undefined && Date.now() - volumeTouchedAt > 1500) volume.value = level;
}, { immediate: true });

function closeSheet() {
  open.value = false;
  nextTick(() => triggerButton.value?.focus());
}
watch(open, (isOpen) => {
  if (!isOpen) return;
  nextTick(() => closeButton.value?.focus());
  void refreshHosts().catch(() => undefined);
});

let unlisten: (() => void) | null = null;
onMounted(async () => {
  // Listening comes first and on its own: a failure to list the hosts must not leave the screen deaf to the link.
  try {
    unlisten = await listenRemote();
  } catch (error) {
    console.error('Mix Room: could not listen to the link', error);
  }
  try {
    await refreshHosts();
  } catch {
    // Outside the app there is no controller to hear.
  }
});
onBeforeUnmount(() => {
  window.clearTimeout(volumeTimer);
  unlisten?.();
});
</script>

<template>
  <Teleport defer to=".tv-player-screen .mix-slot">
    <button
      ref="triggerButton"
      class="mix-remote-trigger"
      :class="{ on: remoteLink === 'connected' }"
      type="button"
      :aria-label="t('mixRoom.title')"
      :aria-expanded="open"
      @click="open = !open"
    >
      <RadioTower :size="20" :stroke-width="1.8" aria-hidden="true" />
    </button>
  </Teleport>

  <Teleport to="body">
    <section v-if="open" class="mix-remote-sheet" role="dialog" aria-modal="true" aria-labelledby="mix-remote-title" @keydown.esc.stop="closeSheet">
      <header class="mix-remote-header">
        <div>
          <span class="mix-remote-eyebrow">{{ linkText }}</span>
          <h2 id="mix-remote-title">{{ t('mixRoom.title') }}</h2>
        </div>
        <button ref="closeButton" type="button" class="mix-remote-close" :aria-label="t('mixRoom.close')" @click="closeSheet"><X :size="20" :stroke-width="1.8" aria-hidden="true" /></button>
      </header>

      <p v-if="problem" class="mix-remote-problem" role="alert">{{ problem }}</p>
      <p v-else-if="remoteNotAdmitted" class="mix-remote-problem" role="alert">{{ t('mixRemote.notAdmitted') }}</p>
      <p v-else-if="refusalText" class="mix-remote-problem" role="status">{{ refusalText }}</p>

      <template v-if="connected && state">
        <div class="mix-remote-now">
          <strong>{{ state.track?.title ?? t('mixRemote.nothingPlaying') }}</strong>
          <span>{{ state.track?.artist ?? '' }}</span>
        </div>
        <div class="mix-remote-transport">
          <button type="button" :disabled="!state.track" :aria-label="t('player.previous')" @click="send(commands.previous(state))"><SkipBack :size="22" :stroke-width="1.8" /></button>
          <button type="button" :class="['mix-remote-play', { loading: state.loading }]" :aria-busy="Boolean(state.loading)" :aria-label="state.is_playing ? t('player.pauseAction') : t('player.playAction')" @click="send(commands.playPause(state))">
            <LoaderCircle v-if="state.loading" class="mix-remote-spinner" :size="24" :stroke-width="2.2" aria-hidden="true" />
            <Pause v-else-if="state.is_playing" :size="24" :stroke-width="2.2" />
            <Play v-else :size="24" :stroke-width="0" fill="currentColor" />
          </button>
          <button type="button" :disabled="!state.track" :aria-label="t('player.next')" @click="send(commands.next(state))"><SkipForward :size="22" :stroke-width="1.8" /></button>
        </div>
        <label class="mix-remote-volume">
          <span>{{ t('mixRemote.volume') }} {{ volume }}%</span>
          <input v-model.number="volume" type="range" min="0" max="100" step="1" @input="onVolume" />
        </label>

        <h3 class="mix-remote-subtitle">{{ t('queue.title') }} <small>{{ state.queue_len }}</small></h3>
        <ul class="mix-remote-queue">
          <li v-for="(item, offset) in state.queue" :key="`${state.queue_start + offset}-${item.id}`" :class="{ playing: isPlayingRow(state, offset) }">
            <button type="button" class="mix-remote-row" @click="send(commands.playItem(state, offset))">
              <span class="mix-remote-index">{{ state.queue_start + offset + 1 }}</span>
              <span class="mix-remote-row-text"><strong>{{ item.title }}</strong><small>{{ item.artist }}</small></span>
            </button>
            <span v-if="!isPlayingRow(state, offset)" class="mix-remote-row-actions">
              <button type="button" :aria-label="t('mixRemote.moveUp')" @click="send(commands.moveItem(state, offset, -1))"><ChevronUp :size="18" :stroke-width="1.8" /></button>
              <button type="button" :aria-label="t('mixRemote.moveDown')" @click="send(commands.moveItem(state, offset, 1))"><ChevronDown :size="18" :stroke-width="1.8" /></button>
              <button type="button" :aria-label="t('mixRemote.removeItem')" @click="send(commands.removeItem(state, offset))"><X :size="18" :stroke-width="1.8" /></button>
            </span>
          </li>
        </ul>
        <button type="button" class="mix-remote-quiet" :disabled="busy" @click="disconnect">{{ t('mixRemote.leave') }}</button>
      </template>

      <template v-else>
        <p v-if="remoteLink === 'connecting' || remoteLink === 'reconnecting'" class="mix-remote-hint" role="status">{{ t('mixRemote.connecting') }}</p>

        <section v-if="remoteHosts.length" class="mix-remote-hosts">
          <h3 class="mix-remote-subtitle">{{ t('mixRemote.rooms') }}</h3>
          <ul>
            <li v-for="host in remoteHosts" :key="host.key">
              <span>{{ host.name }}</span>
              <span class="mix-remote-row-actions">
                <button type="button" class="mix-remote-primary" :disabled="busy" @click="connect(host.key)">{{ t('mixRemote.connect') }}</button>
                <button type="button" class="mix-remote-quiet" :disabled="busy" :aria-label="t('mixRemote.forgetLabel', { name: host.name })" @click="forget(host.key)">{{ t('mixRoom.revoke') }}</button>
              </span>
            </li>
          </ul>
        </section>

        <section class="mix-remote-join">
          <h3 class="mix-remote-subtitle">{{ t('mixRemote.join') }}</h3>
          <p class="mix-remote-hint">{{ t('mixRemote.joinHint') }}</p>
          <label class="mix-remote-field">
            <span>{{ t('mixRemote.deviceName') }}</span>
            <input v-model="deviceName" type="text" maxlength="40" autocomplete="off" @change="rememberName" />
          </label>
          <label class="mix-remote-field">
            <span>{{ t('mixRemote.code') }}</span>
            <input v-model="code" type="text" inputmode="text" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="vibedeck-link:…" />
          </label>
          <div class="mix-remote-actions">
            <button type="button" class="mix-remote-quiet" :disabled="busy" @click="pasteCode">{{ t('mixRemote.paste') }}</button>
            <button type="button" class="mix-remote-primary" :disabled="busy || !code.trim()" @click="join">{{ t('mixRemote.joinAction') }}</button>
          </div>
          <p v-if="waitingForOwner" class="mix-remote-hint" role="status">{{ t('mixRemote.waitingOwner') }}</p>
        </section>
      </template>
    </section>
  </Teleport>
</template>
