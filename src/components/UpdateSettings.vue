<script setup lang="ts">
/** The updates rows in the general settings: what is installed, what is waiting, and the choices. */
import { computed } from 'vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import { checkForUpdates, downloadPercent, downloadUpdate, errorKey, installUpdate, setUpdateAutoDownload, updateStatus } from '../services/updates';

const props = defineProps<{ locale: Locale }>();
const t = (key: MessageKey) => translate(props.locale, key);
const busy = computed(() => ['checking', 'downloading', 'installing'].includes(updateStatus.value?.phase ?? ''));

const message = computed(() => {
  const status = updateStatus.value;
  if (!status) return '';
  const version = status.version ?? '';
  if (status.error) return t(errorKey(status.error));
  if (status.phase === 'checking') return t('updates.checking');
  if (status.phase === 'downloading') return t('updates.downloading').replace('{version}', version).replace('{percent}', String(downloadPercent(status)));
  if (status.phase === 'installing') return t('updates.installing');
  if (status.phase === 'ready') return t('updates.ready').replace('{version}', version);
  if (status.phase === 'available') return t('updates.available').replace('{version}', version);
  return status.upToDate ? t('updates.upToDate') : '';
});

const action = computed(() => {
  const phase = updateStatus.value?.phase;
  if (phase === 'ready') return { label: 'updates.install' as const, run: installUpdate };
  if (phase === 'available') return { label: 'updates.download' as const, run: downloadUpdate };
  return { label: 'updates.check' as const, run: checkForUpdates };
});
</script>

<template>
  <div v-if="updateStatus" class="update-settings">
    <div class="setting-row">
      <span><strong>{{ t('updates.version.label').replace('{version}', updateStatus.current) }}</strong><small aria-live="polite">{{ updateStatus.enabled ? message : t('updates.off') }}</small></span>
      <button v-if="updateStatus.enabled" type="button" class="update-action" :disabled="busy" @click="action.run()">{{ t(action.label) }}</button>
    </div>
    <label v-if="updateStatus.enabled" class="setting-row">
      <span><strong>{{ t('updates.auto.label') }}</strong><small>{{ t('updates.auto.hint') }}</small></span>
      <span class="switch-control"><input type="checkbox" :checked="updateStatus.autoDownload" @change="setUpdateAutoDownload(($event.target as HTMLInputElement).checked)" /><i></i></span>
    </label>
  </div>
</template>

<style>
.update-action { flex: none; padding: 7px 14px; border: 1px solid #303744; border-radius: 999px; background: transparent; color: #c3cad6; font: inherit; font-size: 12px; cursor: pointer; }
.update-action:disabled { opacity: .4; cursor: default; }
.tv-layout .update-action { min-height: 44px; font-size: 15px; }
.light-theme .update-action { color: #46505c; }
</style>
