<script setup lang="ts">
/**
 * The toasts on screen. Desktop: bottom right, above the player, with a close button. Phone: above
 * the player, swiped away sideways (see mobile.css). TV: top right, bigger, and it never takes the
 * focus of the remote: it has nothing to press.
 */
import { ref, watch } from 'vue';
import { CircleCheck, CircleX, Frown, Info, LoaderCircle, TriangleAlert, X } from '@lucide/vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import { toasts, type ToastTone } from '../services/toasts';

const props = defineProps<{ locale: Locale; tv: boolean }>();
const t = (key: MessageKey) => translate(props.locale, key);
const items = toasts.items;
watch(() => props.tv, (tv) => toasts.setTimeScale(tv ? 1.5 : 1), { immediate: true });

const ICONS: Record<ToastTone, typeof Info> = { success: CircleCheck, info: Info, warning: TriangleAlert, error: CircleX, loading: LoaderCircle };

/** A finger dragging one sideways. */
const drag = ref<{ id: number; from: number; by: number } | null>(null);
const SWIPE_AWAY = 80;
function touchStart(id: number, event: TouchEvent) {
  const touch = event.touches[0];
  if (!touch || props.tv) return;
  toasts.pause();
  drag.value = { id, from: touch.clientX, by: 0 };
}
function touchMove(event: TouchEvent) {
  const touch = event.touches[0];
  if (drag.value && touch) drag.value = { ...drag.value, by: touch.clientX - drag.value.from };
}
function touchEnd() {
  const ended = drag.value;
  drag.value = null;
  if (ended && Math.abs(ended.by) >= SWIPE_AWAY) toasts.dismiss(ended.id);
  toasts.resume();
}
const dragStyle = (id: number) => (drag.value?.id === id
  ? { transform: `translateX(${drag.value.by}px)`, opacity: String(Math.max(0.25, 1 - Math.abs(drag.value.by) / 240)), transition: 'none' }
  : undefined);
// A mouse rests on a toast to read it; a finger's synthetic "enter" has no matching "leave".
const hover = (event: PointerEvent, over: boolean) => { if (event.pointerType === 'mouse') (over ? toasts.pause : toasts.resume)(); };
</script>

<template>
  <TransitionGroup tag="div" name="toast" :class="['toast-stack', { tv }]" aria-live="polite">
    <div
      v-for="toast in items" :key="toast.id" :class="['toast', toast.tone, { sad: toast.face === 'sad' }]" :role="toast.tone === 'error' ? 'alert' : undefined" :style="dragStyle(toast.id)"
      @pointerenter="hover($event, true)" @pointerleave="hover($event, false)"
      @touchstart.stop.passive="touchStart(toast.id, $event)" @touchmove.stop.passive="touchMove" @touchend.stop="touchEnd" @touchcancel.stop="touchEnd"
    >
      <span v-if="toast.cover" class="toast-cover">
        <img :src="toast.cover" alt="" referrerpolicy="no-referrer" draggable="false" />
        <component :is="ICONS[toast.tone]" class="toast-icon badge" :size="14" :stroke-width="2.4" aria-hidden="true" />
      </span>
      <component :is="toast.face === 'sad' ? Frown : ICONS[toast.tone]" v-else class="toast-icon" :size="tv ? 30 : 20" :stroke-width="2" aria-hidden="true" />
      <span class="toast-text"><strong>{{ toast.title }}</strong><small v-if="toast.detail">{{ toast.detail }}</small></span>
      <button v-if="!tv" class="toast-close" type="button" :aria-label="t('toast.close')" @click="toasts.dismiss(toast.id)"><X :size="14" :stroke-width="2" aria-hidden="true" /></button>
    </div>
  </TransitionGroup>
</template>

<style>
.toast-stack { position: fixed; right: 84px; bottom: 108px; z-index: var(--z-toast); width: min(380px, calc(100vw - 40px)); display: flex; flex-direction: column; gap: 10px; pointer-events: none; }
.toast { --tone: #8fb7ff; display: flex; align-items: center; gap: 12px; padding: 11px 12px 11px 14px; border: 1px solid #303744; border-left: 3px solid var(--tone); border-radius: 12px; color: #eef2f7; background: #151923; box-shadow: 0 16px 50px #0009; pointer-events: auto; touch-action: pan-y; transition: transform .22s ease, opacity .22s ease; }
.toast.success { --tone: #b9f36b; }
.toast.warning { --tone: #ffc966; }
.toast.error { --tone: #ff8a80; }
.toast.loading { --tone: #b9f36b; }
.toast-icon { flex: none; color: var(--tone); }
.toast.loading .toast-icon { animation: toast-spin .9s linear infinite; }
@keyframes toast-spin { to { transform: rotate(360deg); } }
.toast-cover { position: relative; flex: none; width: 42px; height: 42px; }
.toast-cover img { width: 100%; height: 100%; border-radius: 8px; object-fit: cover; }
.toast-cover .toast-icon.badge { position: absolute; right: -5px; bottom: -5px; padding: 1px; border-radius: 50%; background: #151923; }
.toast-text { display: grid; gap: 2px; min-width: 0; flex: 1; }
.toast-text strong { font-size: 12.5px; font-weight: 600; line-height: 1.35; overflow-wrap: anywhere; }
.toast-text small { overflow: hidden; color: #9aa3b2; font-size: 11.5px; text-overflow: ellipsis; white-space: nowrap; }
.toast.sad .toast-text small { white-space: normal; }
.toast-close { flex: none; display: grid; place-items: center; width: 26px; height: 26px; border: 0; border-radius: 50%; color: #8a93a4; background: transparent; cursor: pointer; }
.toast-close:hover { color: #eef2f7; background: #ffffff14; }
.toast-enter-from, .toast-leave-to { opacity: 0; transform: translateY(12px); }
/* The one leaving steps out of the column so the others slide into its place. */
.toast-leave-active { position: absolute; width: 100%; pointer-events: none; }
.toast-move { transition: transform .22s ease; }
/* TV: away from the edges some sets cut off, read from the sofa, and out of the remote's way. */
.toast-stack.tv { top: 5vh; right: 5vw; bottom: auto; width: min(520px, 46vw); }
.toast-stack.tv .toast { gap: 18px; padding: 18px 20px; pointer-events: none; }
.toast-stack.tv .toast-cover { width: 64px; height: 64px; }
.toast-stack.tv .toast-text strong { font-size: 19px; }
.toast-stack.tv .toast-text small { font-size: 16px; }
.toast-stack.tv .toast-enter-from, .toast-stack.tv .toast-leave-to { transform: translateY(-12px); }
.light-theme .toast { color: #1c2230; background: #fff; border-color: #d5dae4; border-left-color: var(--tone); box-shadow: 0 16px 40px #1c22302e; }
.light-theme .toast.info { --tone: #2f6fd6; }
.light-theme .toast.success, .light-theme .toast.loading { --tone: #4f8a22; }
.light-theme .toast.warning { --tone: #a86a00; }
.light-theme .toast.error { --tone: #b3261e; }
.light-theme .toast-cover .toast-icon.badge { background: #fff; }
.light-theme .toast-text small { color: #5a6475; }
@media (prefers-reduced-motion: reduce) {
  .toast, .toast-move { transition: opacity .15s ease; }
  .toast-enter-from, .toast-leave-to { transform: none; }
  .toast.loading .toast-icon { animation: none; }
}
</style>
