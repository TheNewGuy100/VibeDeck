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

// Focus starts on "later": a stray press of the remote must not install anything. Closing gives it back.
let before: HTMLElement | null = null;
watch(updateNotice, async (key, previous) => {
  if (key && !previous) before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  await nextTick();
  if (key) later.value?.focus();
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
      <p v-if="updateStatus.notes" class="update-notes">{{ updateStatus.notes }}</p>
      <p v-if="updateStatus.error" class="update-error" role="alert">{{ t(errorKey(updateStatus.error)) }}</p>
      <div class="lib-dialog-actions">
        <button ref="later" type="button" class="lib-btn" :disabled="installing" @click="dismissUpdateNotice()">{{ t('updates.later') }}</button>
        <button type="button" class="lib-btn primary" :disabled="installing" @click="accept">{{ t(installing ? 'updates.installing' : available ? 'updates.download' : 'updates.install') }}</button>
      </div>
    </section>
  </div>
</template>

<style>
.update-dialog p { margin: 0; font-size: 13px; line-height: 1.5; color: #aab2c0; }
.update-dialog .update-notes { max-height: 30vh; overflow-y: auto; white-space: pre-wrap; overflow-wrap: anywhere; }
.update-dialog .update-error { color: #ffb4a8; }
.light-theme .update-dialog p { color: #46505c; }
.light-theme .update-dialog .update-error { color: #a3261a; }
</style>
