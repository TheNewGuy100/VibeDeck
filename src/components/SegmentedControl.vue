<script setup lang="ts" generic="T extends string | boolean">
/** One choice among a few, side by side. Plain buttons, so the keyboard and a TV remote walk them as before. */
defineProps<{
  modelValue: T;
  options: readonly { value: T; label: string }[];
  /** What is being chosen, for who does not see the row's title. */
  label: string;
}>();
defineEmits<{ 'update:modelValue': [value: T] }>();
</script>

<template>
  <span class="segmented" role="group" :aria-label="label">
    <button v-for="option in options" :key="String(option.value)" type="button" :class="{ selected: option.value === modelValue }" :aria-pressed="option.value === modelValue" @click="$emit('update:modelValue', option.value)">{{ option.label }}</button>
  </span>
</template>

<style>
.segmented { display: flex; padding: 3px; border-radius: 7px; background: var(--segment-track); }
.segmented button { padding: 7px 9px; border-radius: 5px; color: var(--segment-text); background: transparent; font-size: 10px; }
.segmented button.selected { color: var(--segment-on-text); background: var(--segment-on-bg); box-shadow: var(--segment-on-shadow); }
</style>
