<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue';
import { ArrowDownToLine } from '@lucide/vue';
import type { Playlist } from '../models/library';
import { cacheEntries, downloadReport, enabledPlaylists, reportText, setPlaylistDownload } from '../services/track-cache';
import '../library-manager.css';

const props = defineProps<{ playlist: Playlist }>();

const active = computed(() => enabledPlaylists.value.has(props.playlist.id));
const report = computed(() => downloadReport(props.playlist.tracks, cacheEntries));
const progress = computed(() => ({ saved: report.value.saved, total: report.value.total }));
const text = computed(() => reportText(report.value));
const label = computed(() => {
  if (!active.value) return 'Baixar esta playlist para ouvir sem rede';
  const { saved, total, pending, failed, removed } = report.value;
  const note = removed > 0 ? ` ${removed === 1 ? '1 música saiu' : `${removed} músicas saíram`} do YouTube Music e não entra${removed === 1 ? '' : 'm'} na conta.` : '';
  const state = pending === 0 && failed === 0 ? `Baixada neste dispositivo (${total} músicas).` : `Baixando: ${saved} de ${total} músicas.`;
  return `${state}${note} Toque para remover`;
});

// The confirmation is the app's own dialog: the native one needs a permission this app does not grant,
// and an in-app dialog also works the same on the phone.
const confirming = ref(false);
const busy = ref(false);
const trigger = ref<HTMLButtonElement | null>(null);
const cancelButton = ref<HTMLButtonElement | null>(null);

watch(confirming, (open) => {
  void nextTick(() => (open ? cancelButton.value : trigger.value)?.focus());
});

async function toggle() {
  if (busy.value) return;
  if (!active.value) {
    busy.value = true;
    try { await setPlaylistDownload(props.playlist.id, true); } finally { busy.value = false; }
    return;
  }
  // Nothing saved yet: there is nothing to lose, so turning it off needs no question.
  if (progress.value.saved === 0) {
    busy.value = true;
    try { await setPlaylistDownload(props.playlist.id, false); } finally { busy.value = false; }
    return;
  }
  confirming.value = true;
}

async function confirmRemoval() {
  busy.value = true;
  try {
    await setPlaylistDownload(props.playlist.id, false);
  } finally {
    busy.value = false;
    confirming.value = false;
  }
}
</script>

<template>
  <span v-if="active" class="download-report" role="status">{{ text }}</span>
  <button
    ref="trigger"
    type="button"
    :class="['playlist-download-button', { active }]"
    :aria-pressed="active"
    :aria-label="label"
    :title="label"
    @click="toggle"
  >
    <ArrowDownToLine :size="16" :stroke-width="active ? 2.4 : 1.8" aria-hidden="true" />
  </button>

  <Teleport to="body">
    <div v-if="confirming" class="lib-overlay" @click.self="confirming = false" @keydown.esc="confirming = false">
      <div class="lib-dialog" role="alertdialog" aria-modal="true" aria-labelledby="download-off-title" aria-describedby="download-off-text">
        <h3 id="download-off-title">Parar de baixar “{{ playlist.name }}”?</h3>
        <p id="download-off-text">
          {{ progress.saved === 1 ? 'A música baixada' : `As ${progress.saved} músicas baixadas` }} desta playlist serão removidas deste dispositivo.
          As que também estão em outra playlist baixada continuam salvas.
        </p>
        <div class="lib-dialog-actions">
          <button ref="cancelButton" type="button" class="lib-btn" :disabled="busy" @click="confirming = false">Cancelar</button>
          <button type="button" class="lib-btn primary danger" :disabled="busy" @click="confirmRemoval">Remover downloads</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>
