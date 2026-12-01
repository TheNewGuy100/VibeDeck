<script setup lang="ts">
/**
 * The account and its sync in one control. The badge on the avatar has a shape for each state, not only a
 * color, and a short label stands beside it while something is going on or wrong. Signed out, it is a button
 * to connect. In the TV's side menu it is a card with the state written out.
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Check, Lock, LogOut, RefreshCw, TriangleAlert, UserRound } from '@lucide/vue';
import '../sync-indicator.css';
import { t } from '../i18n/current';
import type { LibrarySyncSnapshot } from '../services/library-sync/types';
import { accountState, summarizeSync } from '../services/library-sync/sync-status';
import type { AccountProfile } from '../services/youtube-profile';

const props = defineProps<{ snapshot: LibrarySyncSnapshot; profile?: AccountProfile | null }>();
const emit = defineEmits<{ connect: []; disconnect: []; switch: []; refresh: [providerId: string]; retry: [playlistId: string]; prefetch: [providerId: string, enabled: boolean] }>();

const MAX_ISSUES = 8;
const open = ref(false);
const root = ref<HTMLElement | null>(null);
const trigger = ref<HTMLButtonElement | null>(null);
const panelId = 'account-panel';

const summary = computed(() => summarizeSync(props.snapshot));
const state = computed(() => accountState(summary.value));
const signedIn = computed(() => summary.value.providers.some((provider) => provider.connected));
const visibleIssues = computed(() => summary.value.issues.slice(0, MAX_ISSUES));
const hiddenIssues = computed(() => Math.max(0, summary.value.issues.length - MAX_ISSUES));
const name = computed(() => props.profile?.name || t('account.google'));
/** A picture that did not load gives the icon back; another address is tried again. */
const broken = ref<string | null>(null);
const photo = computed(() => (state.value !== 'signedOut' && props.profile?.photoUrl && props.profile.photoUrl !== broken.value ? props.profile.photoUrl : null));
const BADGES = { ok: Check, busy: RefreshCw, noAccess: Lock, problem: TriangleAlert };

function close(restoreFocus = false) {
  if (!open.value) return;
  open.value = false;
  if (restoreFocus) requestAnimationFrame(() => trigger.value?.focus());
}
function press() {
  // With no account there is nothing to show: the button connects.
  if (state.value === 'signedOut') emit('connect');
  else open.value = !open.value;
}
function act(event: 'connect' | 'disconnect' | 'switch') {
  close();
  if (event === 'connect') emit('connect');
  else if (event === 'switch') emit('switch');
  else emit('disconnect');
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
  if (value) requestAnimationFrame(() => root.value?.querySelector<HTMLElement>('.sync-panel button')?.focus());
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
  <div ref="root" class="sync-root account-hub">
    <button ref="trigger" type="button" :class="['hub-button', state]" :aria-expanded="state === 'signedOut' ? undefined : open" :aria-controls="state === 'signedOut' ? undefined : panelId" :aria-haspopup="state === 'signedOut' ? undefined : 'true'" :aria-label="state === 'signedOut' ? t('account.connectGoogle') : `${name}: ${summary.label}`" :title="state === 'signedOut' ? t('account.connectGoogle') : summary.label" @click="press">
      <span v-if="state !== 'ok' && state !== 'signedOut'" class="hub-chip">{{ summary.label }}</span>
      <span class="hub-avatar" aria-hidden="true">
        <img v-if="photo" class="hub-photo" :src="photo" alt="" referrerpolicy="no-referrer" draggable="false" @error="broken = photo" />
        <UserRound v-else :size="18" :stroke-width="2" />
        <span v-if="state !== 'signedOut'" class="hub-badge"><component :is="BADGES[state]" :size="9" :stroke-width="3.2" :class="{ 'sync-spin': state === 'busy' }" /></span>
      </span>
      <span class="hub-text"><strong>{{ state === 'signedOut' ? t('account.connect') : name }}</strong><small>{{ summary.label }}</small></span>
    </button>

    <section v-if="open" :id="panelId" class="sync-panel" :aria-label="t('account.panel')" aria-live="polite">
      <header><strong class="hub-name">{{ name }}</strong><span :class="['sync-tone', summary.tone]">{{ summary.label }}</span></header>

      <ul class="sync-providers">
        <li v-for="provider in summary.providers" :key="provider.id">
          <span :class="['sync-dot', state === 'noAccess' && provider.connected ? 'noAccess' : provider.auth]" aria-hidden="true"></span>
          <span class="sync-provider-text"><strong>{{ provider.label }}</strong><small>{{ provider.text }}</small></span>
          <button v-if="provider.auth === 'signed-out' || provider.auth === 'error'" type="button" class="sync-action" @click="act('connect')">{{ t('account.connect') }}</button>
          <button v-else-if="provider.connected" type="button" class="sync-action" @click="emit('refresh', provider.id)">{{ t('account.refresh') }}</button>
          <template v-if="provider.connected && state !== 'noAccess'">
            <p v-if="provider.total" class="sync-ready">{{ t('account.ready', { ready: provider.ready, total: provider.total }) }}<template v-if="provider.prefetch.state === 'stopped' && provider.prefetch.reason"> · {{ provider.prefetch.reason }}</template></p>
            <label class="sync-switch"><input type="checkbox" :checked="provider.prefetch.enabled" @change="emit('prefetch', provider.id, ($event.target as HTMLInputElement).checked)" /><span>{{ t('account.prefetch') }}</span></label>
          </template>
        </li>
        <li v-if="!summary.providers.length" class="sync-empty">{{ t('account.noService') }}</li>
      </ul>

      <ul v-if="visibleIssues.length" class="sync-issues" :aria-label="t('account.issues')">
        <li v-for="issue in visibleIssues" :key="issue.playlistId" :class="['sync-issue', issue.status]">
          <span class="sync-issue-name">{{ issue.name }}</span>
          <span class="sync-issue-text">{{ issue.text }}</span>
          <span v-if="issue.status === 'loading'" class="sync-bar" :class="{ indeterminate: issue.percent === null }" role="progressbar" :aria-valuenow="issue.percent ?? undefined" aria-valuemin="0" aria-valuemax="100" :aria-label="t('card.loading', { name: issue.name })"><i :style="issue.percent === null ? undefined : { width: `${issue.percent}%` }"></i></span>
          <button v-if="issue.status === 'error' || issue.status === 'partial'" type="button" class="sync-retry" @click="emit('retry', issue.playlistId)">{{ t('common.retry') }}</button>
        </li>
        <li v-if="hiddenIssues" class="sync-more">{{ t('account.more', { count: hiddenIssues }) }}</li>
      </ul>

      <div v-if="signedIn" class="hub-actions">
        <button type="button" @click="act('switch')">{{ t('account.switch') }}<RefreshCw :size="14" :stroke-width="2" aria-hidden="true" /></button>
        <button type="button" class="danger" @click="act('disconnect')">{{ t('account.disconnect') }}<LogOut :size="14" :stroke-width="2" aria-hidden="true" /></button>
      </div>
    </section>
  </div>
</template>
