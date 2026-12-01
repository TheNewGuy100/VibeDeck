<script setup lang="ts">
/** Phone layout: shows which place is on screen (menu, section, playlist, queue). Tapping one goes there. */
import { FLOW_PLACES, type FlowAvailability, type FlowPlace } from '../services/gestures';

defineProps<{ current: FlowPlace; labels: Record<FlowPlace, string>; available: FlowAvailability }>();
const emit = defineEmits<{ (event: 'go', place: FlowPlace): void }>();
</script>

<template>
  <nav class="flow-indicator">
    <button v-for="place in FLOW_PLACES" :key="place" type="button" :class="{ current: current === place }" :disabled="!available[place]" :aria-current="current === place ? 'page' : undefined" :aria-label="labels[place]" @click="emit('go', place)"><i></i></button>
  </nav>
</template>

<style>
/* At the very bottom, in room the player keeps for it (see mobile.css), so it covers nothing. The buttons are
   larger than the marks so they can be tapped. */
.flow-indicator { position: fixed; bottom: env(safe-area-inset-bottom); left: 50%; z-index: var(--z-panel); display: flex; transform: translateX(-50%); }
.flow-indicator button { display: grid; place-items: center; width: 32px; height: 22px; padding: 0; border: 0; background: transparent; cursor: pointer; }
.flow-indicator i { display: block; width: 6px; height: 6px; border-radius: 999px; background: var(--idle-dot); transition: width .2s ease, background-color .2s ease; }
.flow-indicator button.current i { width: 20px; background: var(--accent); }
.flow-indicator button:disabled { opacity: .35; cursor: default; }
</style>
