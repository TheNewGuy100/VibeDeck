<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue';
import { Search } from '@lucide/vue';
import '../logs-drawer.css';
import { t, tn } from '../i18n/current';
import type { AppLogEntry, AppWebviewInfo, LogLevel } from '../services/app-logs';
import { countLogs, filterLogs, formatLogDetails, formatLogTime, isNearBottom, logEntryToText, sourceHue } from '../services/log-view';

const props = defineProps<{
  open: boolean;
  logs: AppLogEntry[];
  webviews: AppWebviewInfo[];
  changingWebviewLabel: string | null;
}>();
const emit = defineEmits<{
  'update:open': [value: boolean];
  export: [];
  refreshWebviews: [];
  toggleWebview: [webview: AppWebviewInfo];
  copied: [count: number];
}>();

const tab = ref<'events' | 'webviews'>('events');
const search = ref('');
const minLevel = ref<LogLevel>('debug');
const sources = ref(new Set<string>());
const expandedId = ref<number | null>(null);
const following = ref(true);
const unseen = ref(0);
const list = ref<HTMLElement | null>(null);
const dialog = ref<HTMLElement | null>(null);
let returnFocus: HTMLElement | null = null;

const counts = computed(() => countLogs(props.logs));
const visible = computed(() => filterLogs(props.logs, { minLevel: minLevel.value, sources: sources.value, search: search.value }));
const filtering = computed(() => minLevel.value !== 'debug' || sources.value.size > 0 || search.value.trim() !== '');
const levelOptions = computed<{ id: LogLevel; label: string; count: number }[]>(() => {
  const { debug, info, warn, error } = counts.value.byLevel;
  return [
    { id: 'debug', label: t('logs.all'), count: debug + info + warn + error },
    { id: 'info', label: t('logs.infoUp'), count: info + warn + error },
    { id: 'warn', label: t('logs.warnUp'), count: warn + error },
    { id: 'error', label: t('logs.errors'), count: error },
  ];
});

function close() { emit('update:open', false); }

function toggleSource(source: string) {
  const next = new Set(sources.value);
  if (next.has(source)) next.delete(source); else next.add(source);
  sources.value = next;
}
function resetFilters() { search.value = ''; minLevel.value = 'debug'; sources.value = new Set(); }
function toggleExpanded(id: number) { expandedId.value = expandedId.value === id ? null : id; }

function scrollToEnd() {
  const element = list.value;
  if (!element) return;
  element.scrollTop = element.scrollHeight;
  following.value = true;
  unseen.value = 0;
}
function onScroll() {
  const element = list.value;
  if (!element) return;
  following.value = isNearBottom(element.scrollTop, element.clientHeight, element.scrollHeight);
  if (following.value) unseen.value = 0;
}

async function copyEntries(entries: AppLogEntry[]) {
  try {
    await navigator.clipboard.writeText(entries.map(logEntryToText).join('\n\n'));
    emit('copied', entries.length);
  } catch {
    // Clipboard access can be denied; the export button remains the fallback.
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') { event.preventDefault(); close(); }
}

watch(() => visible.value.length, (length, previous) => {
  if (tab.value !== 'events') return;
  if (following.value) void nextTick(scrollToEnd);
  else if (length > previous) unseen.value += length - previous;
});
watch([search, minLevel, sources], () => { void nextTick(scrollToEnd); });
watch(tab, (value) => { if (value === 'events') void nextTick(scrollToEnd); else if (value === 'webviews') emit('refreshWebviews'); });
watch(() => props.open, (value) => {
  if (value) {
    returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    document.addEventListener('keydown', onKeydown);
    following.value = true;
    void nextTick(() => { scrollToEnd(); dialog.value?.focus(); });
  } else {
    document.removeEventListener('keydown', onKeydown);
    returnFocus?.focus();
    returnFocus = null;
  }
}, { immediate: true });
onBeforeUnmount(() => document.removeEventListener('keydown', onKeydown));
</script>

<template>
  <Transition name="logs-drawer">
    <div v-if="open" ref="dialog" class="logs-drawer" role="dialog" aria-modal="true" :aria-label="t('logs.dialog')" tabindex="-1">
      <header class="logs-drawer-head">
        <div class="logs-drawer-title">
          <p class="eyebrow">{{ t('logs.eyebrow') }}</p>
          <h2>Logs</h2>
        </div>
        <span :class="['logs-live', { paused: !following }]" role="status">
          <span class="logs-live-dot" aria-hidden="true"></span>{{ t(following ? 'logs.live' : 'logs.paused') }}
        </span>
        <div class="logs-drawer-stats">
          <span><strong>{{ counts.total }}</strong> {{ tn('logs.eventsWord', counts.total) }}</span>
          <span :class="{ bad: counts.error > 0 }"><strong>{{ counts.error }}</strong> {{ tn('logs.errorsWord', counts.error) }}</span>
          <span :class="{ warn: counts.byLevel.warn > 0 }"><strong>{{ counts.byLevel.warn }}</strong> {{ tn('logs.warningsWord', counts.byLevel.warn) }}</span>
          <span v-if="filtering"><strong>{{ visible.length }}</strong> {{ tn('logs.shownWord', visible.length) }}</span>
        </div>
        <div class="logs-drawer-actions">
          <button type="button" class="logs-btn" :disabled="!visible.length" @click="copyEntries(visible)">{{ t(filtering ? 'logs.copyFiltered' : 'logs.copy') }}</button>
          <button type="button" class="logs-btn" @click="emit('export')">{{ t('logs.export') }}</button>
          <button type="button" class="logs-btn primary" :aria-label="t('logs.closeLabel')" @click="close">{{ t('logs.close') }} <kbd>Esc</kbd></button>
        </div>
      </header>

      <div class="logs-tabs" role="tablist" :aria-label="t('logs.sections')">
        <button type="button" role="tab" :aria-selected="tab === 'events'" :class="{ active: tab === 'events' }" @click="tab = 'events'">{{ t('logs.events') }}</button>
        <button type="button" role="tab" :aria-selected="tab === 'webviews'" :class="{ active: tab === 'webviews' }" @click="tab = 'webviews'">{{ t('logs.windows') }} <span class="logs-tab-count">{{ webviews.length }}</span></button>
      </div>

      <template v-if="tab === 'events'">
        <div class="logs-filters">
          <label class="logs-search"><span aria-hidden="true"><Search :size="14" :stroke-width="2" /></span>
            <input v-model="search" type="search" :placeholder="t('logs.searchHint')" :aria-label="t('logs.search')" />
          </label>
          <div class="logs-segmented" role="group" :aria-label="t('logs.level')">
            <button v-for="option in levelOptions" :key="option.id" type="button" :class="[`lv-${option.id}`, { active: minLevel === option.id }]" :aria-pressed="minLevel === option.id" :title="option.id === 'debug' ? t('logs.showAll') : t(option.label.endsWith('+') ? 'logs.showAndAbove' : 'logs.showOnly', { level: option.label.replace('+', '') })" @click="minLevel = option.id">
              {{ option.label }} <span>{{ option.count }}</span>
            </button>
          </div>
          <button v-if="filtering" type="button" class="logs-btn ghost" @click="resetFilters">{{ t('logs.clearFilters') }}</button>
        </div>
        <div v-if="counts.bySource.length" class="logs-sources" role="group" :aria-label="t('nav.sources')">
          <button v-for="item in counts.bySource" :key="item.source" type="button" :style="{ '--h': sourceHue(item.source) }" :class="['logs-chip', { active: sources.has(item.source) }]" :aria-pressed="sources.has(item.source)" @click="toggleSource(item.source)">
            {{ item.source }} <span>{{ item.count }}</span><i v-if="item.errors" :title="tn('logs.errorCount', item.errors)">{{ item.errors }}</i>
          </button>
        </div>

        <div class="logs-stream-wrap">
          <div ref="list" class="logs-stream" role="log" aria-live="off" :aria-label="t('logs.stream')" tabindex="0" @scroll.passive="onScroll">
            <div v-for="entry in visible" :key="entry.id" :class="['logs-row', entry.level, { expanded: expandedId === entry.id }]">
              <button type="button" class="logs-row-main" :aria-expanded="expandedId === entry.id" @click="toggleExpanded(entry.id)">
                <time>{{ formatLogTime(entry.timestamp) }}</time>
                <span class="logs-row-level">{{ entry.level }}</span>
                <span class="logs-row-source" :style="{ '--h': sourceHue(entry.source) }">{{ entry.source }}</span>
                <span class="logs-row-message">{{ entry.message }}</span>
                <span v-if="entry.code" class="logs-row-code">{{ entry.code }}</span>
              </button>
              <div v-if="expandedId === entry.id" class="logs-row-detail">
                <dl>
                  <div><dt>{{ t('logs.levelTerm') }}</dt><dd>{{ entry.level }}</dd></div>
                  <div><dt>{{ t('logs.operation') }}</dt><dd>{{ entry.operation }}</dd></div>
                  <div><dt>{{ t('logs.window') }}</dt><dd>{{ entry.window ?? 'main/native' }}</dd></div>
                  <div v-if="entry.code"><dt>{{ t('logs.code') }}</dt><dd>{{ entry.code }}</dd></div>
                  <div v-if="entry.correlationId"><dt>{{ t('logs.correlation') }}</dt><dd>{{ entry.correlationId }}</dd></div>
                  <div><dt>Id</dt><dd>#{{ entry.id }}</dd></div>
                </dl>
                <p class="logs-row-full">{{ entry.message }}</p>
                <pre v-if="formatLogDetails(entry)">{{ formatLogDetails(entry) }}</pre>
                <button type="button" class="logs-btn" @click="copyEntries([entry])">{{ t('logs.copyEvent') }}</button>
              </div>
            </div>
            <div v-if="!visible.length" class="logs-empty">
              <strong>{{ filtering ? t('logs.noMatch') : t('logs.waiting') }}</strong>
              <span>{{ filtering ? t('logs.adjust') : t('logs.doSomething') }}</span>
            </div>
          </div>
          <button v-if="!following" type="button" class="logs-jump" @click="scrollToEnd">
            ↓ {{ unseen > 0 ? tn('logs.newCount', unseen) : t('logs.jumpEnd') }}
          </button>
        </div>
      </template>

      <section v-else-if="tab === 'webviews'" class="logs-webviews" :aria-label="t('logs.activeWindows')">
        <div class="logs-webviews-head">
          <p>{{ t('logs.windowsHint') }}</p>
          <button type="button" class="logs-btn" @click="emit('refreshWebviews')">{{ t('logs.refresh') }}</button>
        </div>
        <article v-for="webview in webviews" :key="webview.label" class="logs-webview-row">
          <span :class="['logs-live-dot', { off: !webview.visible }]" aria-hidden="true"></span>
          <span class="logs-webview-name"><strong>{{ webview.name }}</strong><small>{{ webview.label }}</small></span>
          <span class="logs-tag">{{ t(webview.internal ? 'logs.internal' : 'logs.app') }}</span>
          <span :class="['logs-tag', { on: webview.visible }]">{{ webview.visible ? t('logs.visible') : t('logs.hidden') }}</span>
          <button v-if="webview.internal" type="button" class="logs-btn" :disabled="changingWebviewLabel === webview.label" @click="emit('toggleWebview', webview)">
            {{ changingWebviewLabel === webview.label ? t('logs.changing') : webview.visible ? t('logs.hide') : t('logs.show') }}
          </button>
        </article>
        <div v-if="!webviews.length" class="logs-empty"><strong>{{ t('logs.noWindows') }}</strong><span>{{ t('logs.noWindowsHint') }}</span></div>
      </section>

    </div>
  </Transition>
</template>
