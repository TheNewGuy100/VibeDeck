<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { t } from '../i18n/current';

const emit = defineEmits<{ select: [directory: boolean] }>();
const open = ref(false);
const root = ref<HTMLElement | null>(null);
const trigger = ref<HTMLButtonElement | null>(null);
const menuId = 'add-music-picker-menu';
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
  if (value) requestAnimationFrame(() => root.value?.querySelector<HTMLElement>('[role="menuitem"]')?.focus());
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
  <div ref="root" class="picker-menu-root">
    <button ref="trigger" class="playlist-drop-hint" type="button" :aria-label="t('picker.label')" aria-controls="add-music-picker-menu" :aria-expanded="open" aria-haspopup="menu" @click="open = !open">
      <span class="drop-icon" aria-hidden="true">＋</span>
      <strong>{{ t('picker.title') }}</strong>
      <small>{{ t('picker.hint') }}</small>
    </button>
    <div v-if="open" :id="menuId" class="picker-popover" role="menu" :aria-label="t('picker.menu')">
      <button type="button" role="menuitem" @click="close(); emit('select', false)">{{ t('picker.files') }}</button>
      <button type="button" role="menuitem" @click="close(); emit('select', true)">{{ t('picker.folder') }}</button>
    </div>
  </div>
</template>
