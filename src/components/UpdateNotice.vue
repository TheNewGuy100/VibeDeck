<script setup lang="ts">
/**
 * "Version X is ready": it never installs by itself, and the music keeps playing. It uses the app's
 * dialog classes, so the TV remote and the back button treat it like the other dialogs.
 */
import { computed, nextTick, ref, watch } from 'vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import '../library-manager.css';
import { dismissUpdateNotice, downloadUpdate, errorKey, installUpdate, updateNotice, updateStatus } from '../services/updates';

const props = defineProps<{ locale: Locale }>();
const t = (key: MessageKey) => translate(props.locale, key);
const available = computed(() => updateStatus.value?.phase === 'available');
const installing = computed(() => updateStatus.value?.phase === 'installing');
const later = ref<HTMLButtonElement | null>(null);
const notes = ref<HTMLElement | null>(null);
/** On the TV, notes that do not fit are read with the remote before the buttons. */
const readFirst = ref(false);

// Focus starts on "later": a stray press of the remote must not install anything. Closing gives it back.
let before: HTMLElement | null = null;
watch(updateNotice, async (key, previous) => {
  if (key && !previous) before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  await nextTick();
  if (key) {
    const box = notes.value;
    readFirst.value = Boolean(box && document.documentElement.classList.contains('tv-layout') && box.scrollHeight > box.clientHeight + 1);
    if (readFirst.value) {
      // The hint takes some height: it is drawn before the text is focused.
      await nextTick();
      box!.scrollTop = 0;
      box!.focus();
    } else later.value?.focus();
  }
  else if (previous && before?.isConnected) before.focus();
}, { immediate: true });

function accept() {
  if (available.value) {
    dismissUpdateNotice();
    void downloadUpdate();
  } else {
    void installUpdate();
  }
}
</script>

<template>
  <div v-if="updateNotice && updateStatus" class="lib-overlay update-overlay" @keydown.esc="dismissUpdateNotice()">
    <section class="lib-dialog update-dialog" role="dialog" aria-modal="true" aria-labelledby="update-title">
      <h3 id="update-title">{{ t(available ? 'updates.available' : 'updates.ready').replace('{version}', updateStatus.version ?? '') }}</h3>
      <p>{{ t(available ? 'updates.availableHint' : 'updates.readyHint') }}</p>
      <div v-if="updateStatus.notes" ref="notes" class="update-notes" tabindex="0" role="region" :aria-label="t('updates.notes')" data-tv-scroll>{{ updateStatus.notes }}</div>
      <p v-if="readFirst" class="update-scroll-hint">{{ t('updates.scrollHint') }}</p>
      <p v-if="updateStatus.error" class="update-error" role="alert">{{ t(errorKey(updateStatus.error)) }}</p>
      <div class="lib-dialog-actions">
        <button ref="later" data-tv-after-scroll type="button" class="lib-btn" :disabled="installing" @click="dismissUpdateNotice()">{{ t('updates.later') }}</button>
        <button type="button" class="lib-btn primary" :disabled="installing" @click="accept">{{ t(installing ? 'updates.installing' : available ? 'updates.download' : 'updates.install') }}</button>
      </div>
    </section>
  </div>
</template>

<style>
.update-dialog p { margin: 0; font-size: 13px; line-height: 1.5; color: var(--panel-soft); }
.update-dialog .update-notes { max-height: 30vh; overflow-y: auto; white-space: pre-wrap; overflow-wrap: anywhere; font-size: 13px; line-height: 1.5; color: var(--panel-soft); border: 1px solid var(--panel-border); border-radius: 10px; padding: 10px 12px; }
.update-dialog .update-notes:focus-visible { outline: 2px solid var(--accent-line); outline-offset: 2px; }
/* Read from the sofa: a wider dialog, a taller box for the notes and a ring that shows the remote is on them. */
.tv-layout .lib-dialog.update-dialog { width: min(760px, 86vw); max-width: none; max-height: 92vh; }
.tv-layout .update-dialog .update-notes { max-height: 44vh; font-size: 17px; }
.tv-layout .update-dialog .update-notes:focus { outline: 3px solid var(--focus-ring); outline-offset: 2px; }
.tv-layout .update-dialog p { font-size: 15px; }
.update-dialog .update-error { color: var(--danger-text); }
</style>
