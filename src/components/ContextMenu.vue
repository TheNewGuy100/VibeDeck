<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch, type Component } from 'vue';

export interface ContextMenuItem {
  id: string;
  label: string;
  icon?: Component;
  danger?: boolean;
  /** Draws a line above the item, to group actions. */
  separated?: boolean;
}

/**
 * A menu of actions for one thing (a playlist, a track, a card). Opened by right click on the desktop, a long
 * press on the phone and a long press of OK on the TV remote. Arrows move, Enter picks, Escape or a click
 * outside closes, and the focus goes back to what opened it. On TV it shows as a sheet on the right.
 */
const props = defineProps<{
  open: boolean;
  x: number;
  y: number;
  title: string;
  subtitle?: string;
  items: ContextMenuItem[];
  /** Where the focus returns on close. */
  origin?: HTMLElement | null;
}>();
const emit = defineEmits<{ select: [id: string]; close: [] }>();

const menu = ref<HTMLElement | null>(null);
const position = ref({ left: 0, top: 0 });

function buttons() {
  return Array.from(menu.value?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? []);
}
function place() {
  const element = menu.value;
  if (!element) return;
  const margin = 8;
  const { width, height } = element.getBoundingClientRect();
  position.value = {
    left: Math.max(margin, Math.min(props.x, window.innerWidth - width - margin)),
    top: Math.max(margin, Math.min(props.y, window.innerHeight - height - margin)),
  };
}
// Kept from the opening: the parent may clear `origin` together with `open`.
let returnFocus: HTMLElement | null = null;
watch(() => props.open, (open, wasOpen) => {
  if (open) {
    returnFocus = props.origin ?? null;
    position.value = { left: props.x, top: props.y };
    void nextTick(() => { place(); buttons()[0]?.focus(); });
  } else if (wasOpen) {
    const origin = returnFocus;
    returnFocus = null;
    if (origin?.isConnected) void nextTick(() => origin.focus());
  }
}, { immediate: true });

function close() {
  emit('close');
}
function pick(id: string) {
  emit('select', id);
  close();
}
function handleKeydown(event: KeyboardEvent) {
  const list = buttons();
  const at = list.indexOf(document.activeElement as HTMLButtonElement);
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault();
    event.stopPropagation();
    const step = event.key === 'ArrowDown' ? 1 : -1;
    list[(at + step + list.length) % list.length]?.focus();
  } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    // The menu is one column: sideways arrows stay put instead of leaving it (TV zones would move on).
    event.preventDefault();
    event.stopPropagation();
  } else if (event.key === 'Escape' || event.key === 'Backspace' || event.key === 'GoBack') {
    event.preventDefault();
    event.stopPropagation();
    close();
  } else if (event.key === 'Tab') {
    event.preventDefault();
    const step = event.shiftKey ? -1 : 1;
    list[(at + step + list.length) % list.length]?.focus();
  }
}
const closeOnResize = () => { if (props.open) close(); };
window.addEventListener('resize', closeOnResize);
onBeforeUnmount(() => window.removeEventListener('resize', closeOnResize));
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="context-menu-layer" @click.self="close" @contextmenu.prevent.self="close">
      <div ref="menu" class="context-menu" role="menu" :aria-label="title" :style="{ left: `${position.left}px`, top: `${position.top}px` }" @keydown="handleKeydown">
        <div class="context-menu-heading"><strong>{{ title }}</strong><small v-if="subtitle">{{ subtitle }}</small></div>
        <button v-for="item in items" :key="item.id" :class="['context-menu-item', { danger: item.danger, separated: item.separated }]" type="button" role="menuitem" @click="pick(item.id)">
          <component :is="item.icon" v-if="item.icon" :size="16" :stroke-width="1.9" aria-hidden="true" />
          <span>{{ item.label }}</span>
        </button>
      </div>
    </div>
  </Teleport>
</template>

<style>
.context-menu-layer { position: fixed; inset: 0; z-index: var(--z-popover, 35); }
.context-menu { position: fixed; display: grid; min-width: 220px; max-width: min(320px, calc(100vw - 16px)); max-height: calc(100vh - 16px); padding: 6px; overflow-y: auto; border: 1px solid #ffffff1f; border-radius: 12px; background: #141922f2; box-shadow: 0 18px 44px #00000080; color: #eef1f5; backdrop-filter: blur(10px); animation: context-menu-in .12s ease-out; }
.context-menu-heading { display: grid; gap: 2px; padding: 8px 10px 8px; margin-bottom: 4px; border-bottom: 1px solid #ffffff14; }
.context-menu-heading strong { overflow: hidden; font-size: .88rem; text-overflow: ellipsis; white-space: nowrap; }
.context-menu-heading small { overflow: hidden; color: #ffffff80; font-size: .76rem; text-overflow: ellipsis; white-space: nowrap; }
.context-menu-item { display: flex; align-items: center; gap: 10px; min-height: 36px; padding: 0 10px; border: 0; border-radius: 8px; background: none; color: inherit; font: inherit; font-size: .9rem; text-align: left; cursor: pointer; }
.context-menu-item svg { display: block; flex: 0 0 auto; color: #ffffffa6; }
.context-menu-item:hover, .context-menu-item:focus-visible { outline: none; background: #b9f36b22; }
.context-menu-item:focus-visible { box-shadow: inset 0 0 0 2px #b9f36b; }
.context-menu-item.danger { color: #ff8a80; }
.context-menu-item.danger svg { color: currentColor; }
.context-menu-item.separated { margin-top: 5px; position: relative; }
.context-menu-item.separated::before { content: ''; position: absolute; top: -3px; right: 6px; left: 6px; height: 1px; background: #ffffff14; }
.light-theme .context-menu { border-color: #dbe0d9; background: #fbfcfaf5; color: #20252e; }
.light-theme .context-menu-heading { border-color: #e2e5e1; }
.light-theme .context-menu-heading small, .light-theme .context-menu-item svg { color: #6f7782; }
.light-theme .context-menu-item:hover, .light-theme .context-menu-item:focus-visible { background: #e2eddc; }
@keyframes context-menu-in { from { opacity: 0; transform: translateY(-4px); } }
@media (prefers-reduced-motion: reduce) { .context-menu { animation: none; } }
</style>
