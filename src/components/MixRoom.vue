<script setup lang="ts">
/**
 * The Mix Room on the desktop: a button beside the queue's and a panel that opens the room, shows the code that
 * pairs a device (a QR code and its text), asks the owner before a device gets in, and lists the paired ones.
 * Only in development builds for now (the commands behind it are registered there only).
 */
import qrcode from 'qrcode-generator';
import { Check, Copy, RadioTower, Users } from '@lucide/vue';
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { t } from '../i18n/current';
import {
  answerRequest, closeRoom, failureKind, formatCountdown, listenForRequests, newCode, openRoom, pairingRequest,
  refreshDevices, revokeDevice, roomCode, roomDevices, roomStatus, secondsLeft,
} from '../services/mix-room';
import '../styles/mix-room.css';

const props = defineProps<{ queueOpen: boolean }>();
const emit = defineEmits<{ (event: 'opened'): void }>();

const open = ref(false);
const busy = ref(false);
const problem = ref<'network' | 'other' | null>(null);
const copied = ref(false);
const now = ref(Date.now());
const closeButton = ref<HTMLButtonElement | null>(null);
const triggerButton = ref<HTMLButtonElement | null>(null);

const left = computed(() => (roomCode.value ? secondsLeft(roomCode.value.expiresAt, now.value) : 0));
const codeExpired = computed(() => Boolean(roomCode.value) && left.value === 0);
const roomOn = computed(() => Boolean(roomStatus.value));
/** The QR code as an SVG: the quiet zone is part of it, so it reads on the dark theme too. */
const qrSvg = computed(() => {
  if (!roomCode.value || codeExpired.value) return '';
  const code = qrcode(0, 'M');
  code.addData(roomCode.value.text);
  code.make();
  return code.createSvgTag({ cellSize: 4, margin: 4, scalable: true });
});

async function guarded(work: () => Promise<void>) {
  busy.value = true;
  problem.value = null;
  try {
    await work();
  } catch (failure) {
    problem.value = failureKind(failure);
  } finally {
    busy.value = false;
  }
}

const toggleRoom = () => guarded(() => (roomOn.value ? closeRoom() : openRoom()));
const renewCode = () => guarded(newCode);
const answer = (approve: boolean) => guarded(() => answerRequest(approve));
const remove = (key: string) => guarded(() => revokeDevice(key));

async function copyCode() {
  if (!roomCode.value) return;
  try {
    await navigator.clipboard.writeText(roomCode.value.text);
    copied.value = true;
    window.setTimeout(() => { copied.value = false; }, 1800);
  } catch {
    // Copying is a convenience; the code is on the screen as a QR code.
  }
}

function closePanel() {
  open.value = false;
  nextTick(() => triggerButton.value?.focus());
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.stopPropagation();
    closePanel();
  }
}

watch(open, (isOpen) => {
  if (!isOpen) return;
  emit('opened');
  nextTick(() => closeButton.value?.focus());
  void refreshDevices().catch(() => undefined);
});
// One panel at a time on that side of the screen.
watch(() => props.queueOpen, (queueOpened) => { if (queueOpened) open.value = false; });

let tick = 0;
let beats = 0;
let unlisten: (() => void) | null = null;
onMounted(async () => {
  // The clock runs only for the countdown and for the list of devices, and only while the panel is open.
  tick = window.setInterval(() => {
    now.value = Date.now();
    beats += 1;
    if (open.value && roomOn.value && beats % 5 === 0) void refreshDevices().catch(() => undefined);
  }, 1000);
  try {
    unlisten = await listenForRequests(() => { open.value = true; });
  } catch {
    // Outside the app (a browser tab in development) there is no host to hear.
  }
});
onBeforeUnmount(() => {
  window.clearInterval(tick);
  unlisten?.();
});
</script>

<template>
  <div class="mix-room-widget" @keydown="handleKeydown">
    <button
      v-if="open"
      class="mix-room-backdrop"
      type="button"
      :aria-label="t('mixRoom.close')"
      tabindex="-1"
      @click="closePanel"
    />
    <button
      ref="triggerButton"
      class="mix-room-trigger"
      :class="{ on: roomOn }"
      type="button"
      :aria-label="t('mixRoom.title')"
      :aria-expanded="open"
      aria-controls="mix-room-panel"
      :title="t('mixRoom.title')"
      @click="open = !open"
    >
      <RadioTower :size="18" :stroke-width="1.8" aria-hidden="true" />
      <span v-if="roomOn" class="mix-room-count" aria-hidden="true">{{ roomDevices.length }}</span>
    </button>

    <section v-if="open" id="mix-room-panel" class="mix-room-panel" role="dialog" aria-modal="false" aria-labelledby="mix-room-title">
      <header class="mix-room-header">
        <div>
          <span class="mix-room-eyebrow">{{ roomOn ? t('mixRoom.on') : t('mixRoom.off') }}</span>
          <h2 id="mix-room-title">{{ t('mixRoom.title') }}</h2>
        </div>
        <button ref="closeButton" class="mix-room-close" type="button" :aria-label="t('mixRoom.close')" @click="closePanel">×</button>
      </header>

      <p v-if="problem" class="mix-room-problem" role="alert">{{ problem === 'network' ? t('mixRoom.noNetwork') : t('mixRoom.failed') }}</p>

      <section v-if="pairingRequest" class="mix-room-request" role="alertdialog" aria-labelledby="mix-room-request-title">
        <strong id="mix-room-request-title">{{ t('mixRoom.pairTitle', { name: pairingRequest.name }) }}</strong>
        <span>{{ t('mixRoom.pairHint') }}</span>
        <div class="mix-room-actions">
          <button type="button" class="mix-room-primary" :disabled="busy" @click="answer(true)">{{ t('mixRoom.accept') }}</button>
          <button type="button" class="mix-room-quiet" :disabled="busy" @click="answer(false)">{{ t('mixRoom.refuse') }}</button>
        </div>
      </section>

      <template v-if="!roomOn">
        <p class="mix-room-hint">{{ t('mixRoom.offHint') }}</p>
        <button type="button" class="mix-room-primary wide" :disabled="busy" @click="toggleRoom">{{ t('mixRoom.openRoom') }}</button>
      </template>

      <template v-else>
        <div v-if="roomCode && !codeExpired" class="mix-room-code">
          <div class="mix-room-qr" role="img" :aria-label="t('mixRoom.qrLabel')" v-html="qrSvg" />
          <p>{{ t('mixRoom.scanHint') }}</p>
          <small>{{ t('mixRoom.codeLeft', { time: formatCountdown(left) }) }}</small>
          <button type="button" class="mix-room-quiet" @click="copyCode">
            <component :is="copied ? Check : Copy" :size="14" :stroke-width="1.8" aria-hidden="true" />
            {{ copied ? t('mixRoom.copied') : t('mixRoom.copyCode') }}
          </button>
        </div>
        <div v-else class="mix-room-code expired">
          <p>{{ roomCode ? t('mixRoom.codeExpired') : t('mixRoom.addHint') }}</p>
          <button type="button" class="mix-room-primary" :disabled="busy" @click="renewCode">{{ t('mixRoom.newCode') }}</button>
        </div>

        <h3 class="mix-room-subtitle"><Users :size="14" :stroke-width="1.8" aria-hidden="true" /> {{ t('mixRoom.devices') }}</h3>
        <ul v-if="roomDevices.length" class="mix-room-devices">
          <li v-for="device in roomDevices" :key="device.key">
            <span>{{ device.name }}</span>
            <button type="button" class="mix-room-quiet" :aria-label="t('mixRoom.revokeLabel', { name: device.name })" :disabled="busy" @click="remove(device.key)">{{ t('mixRoom.revoke') }}</button>
          </li>
        </ul>
        <p v-else class="mix-room-hint">{{ t('mixRoom.noDevices') }}</p>

        <button type="button" class="mix-room-quiet wide" :disabled="busy" @click="toggleRoom">{{ t('mixRoom.closeRoom') }}</button>
      </template>
    </section>
  </div>
</template>
