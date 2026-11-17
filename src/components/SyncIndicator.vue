<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { CircleCheck, CloudOff, RefreshCw, TriangleAlert } from '@lucide/vue';
import '../sync-indicator.css';
import type { LibrarySyncSnapshot } from '../services/library-sync/types';
import { summarizeSync } from '../services/library-sync/sync-status';

const props = defineProps<{ snapshot: LibrarySyncSnapshot }>();
const emit = defineEmits<{ connect: [providerId: string]; refresh: [providerId: string]; retry: [playlistId: string]; prefetch: [providerId: string, enabled: boolean] }>();

const MAX_ISSUES = 8;
const open = ref(false);
const root = ref<HTMLElement | null>(null);
const trigger = ref<HTMLButtonElement | null>(null);
const panelId = 'library-sync-panel';

const summary = computed(() => summarizeSync(props.snapshot));
const visibleIssues = computed(() => summary.value.issues.slice(0, MAX_ISSUES));
const hiddenIssues = computed(() => Math.max(0, summary.value.issues.length - MAX_ISSUES));

function close(restoreFocus = false) {
  if (!open.value) return;
  open.value = false;
  if (restoreFocus) requestAnimationFrame(() => trigger.value?.focus());
}
function onDocumentClick(event: MouseEvent) {
  if (!root.value?.contains(event.target as Node)) close();
}
function onDocumentKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && open.value) {
    event.preventDefault();
    close(true);
  }
}
watch(open, (value) => {
  if (value) requestAnimationFrame(() => root.value?.querySelector<HTMLElement>('button.sync-action, button.sync-retry')?.focus());
});
onMounted(() => {
  document.addEventListener('click', onDocumentClick);
  document.addEventListener('keydown', onDocumentKeydown);
});
onBeforeUnmount(() => {
  document.removeEventListener('click', onDocumentClick);
  document.removeEventListener('keydown', onDocumentKeydown);
});
</script>

<template>
  <div ref="root" class="sync-root">
    <button ref="trigger" type="button" :class="['sync-chip', summary.tone]" :aria-expanded="open" :aria-controls="panelId" aria-haspopup="true" :title="summary.label" @click="open = !open">
      <RefreshCw v-if="summary.tone === 'busy'" class="sync-spin" :size="14" :stroke-width="2.2" aria-hidden="true" />
      <TriangleAlert v-else-if="summary.tone === 'error' || summary.tone === 'warn'" :size="14" :stroke-width="2.2" aria-hidden="true" />
      <CloudOff v-else-if="summary.tone === 'off'" :size="14" :stroke-width="2.2" aria-hidden="true" />
      <CircleCheck v-else :size="14" :stroke-width="2.2" aria-hidden="true" />
      <span class="sync-label">{{ summary.label }}</span>
    </button>

    <section v-if="open" :id="panelId" class="sync-panel" aria-label="Sincronização das contas" aria-live="polite">
      <header><strong>Sincronização</strong><span :class="['sync-tone', summary.tone]">{{ summary.label }}</span></header>

      <ul class="sync-providers">
        <li v-for="provider in summary.providers" :key="provider.id">
          <span :class="['sync-dot', provider.auth]" aria-hidden="true"></span>
          <span class="sync-provider-text"><strong>{{ provider.label }}</strong><small>{{ provider.text }}</small></span>
          <button v-if="provider.auth === 'signed-out' || provider.auth === 'error'" type="button" class="sync-action" @click="emit('connect', provider.id); close()">Conectar</button>
          <button v-else-if="provider.connected" type="button" class="sync-action" @click="emit('refresh', provider.id)">Atualizar lista</button>
          <template v-if="provider.connected">
            <p v-if="provider.total" class="sync-ready">{{ provider.ready }} de {{ provider.total }} playlists prontas para tocar<template v-if="provider.prefetch.state === 'stopped' && provider.prefetch.reason"> · {{ provider.prefetch.reason }}</template></p>
            <label class="sync-switch"><input type="checkbox" :checked="provider.prefetch.enabled" @change="emit('prefetch', provider.id, ($event.target as HTMLInputElement).checked)" /><span>Preparar playlists em segundo plano</span></label>
          </template>
        </li>
        <li v-if="!summary.providers.length" class="sync-empty">Nenhum serviço registrado.</li>
      </ul>

      <ul v-if="visibleIssues.length" class="sync-issues" aria-label="Playlists em andamento ou com problema">
        <li v-for="issue in visibleIssues" :key="issue.playlistId" :class="['sync-issue', issue.status]">
          <span class="sync-issue-name">{{ issue.name }}</span>
          <span class="sync-issue-text">{{ issue.text }}</span>
          <span v-if="issue.status === 'loading'" class="sync-bar" :class="{ indeterminate: issue.percent === null }" role="progressbar" :aria-valuenow="issue.percent ?? undefined" aria-valuemin="0" aria-valuemax="100" :aria-label="`Carregando ${issue.name}`"><i :style="issue.percent === null ? undefined : { width: `${issue.percent}%` }"></i></span>
          <button v-if="issue.status === 'error' || issue.status === 'partial'" type="button" class="sync-retry" @click="emit('retry', issue.playlistId)">Tentar de novo</button>
        </li>
        <li v-if="hiddenIssues" class="sync-more">e mais {{ hiddenIssues }}…</li>
      </ul>
      <p v-else-if="summary.tone === 'ok'" class="sync-quiet">Tudo carregado. As faixas de cada playlist são baixadas quando você abre ou toca.</p>
    </section>
  </div>
</template>
