<script setup lang="ts">
import { computed } from 'vue';
import { CloudOff, WifiOff } from '@lucide/vue';
import '../connectivity.css';
import { connectivityLabel, netState, useConnectivity } from '../services/connectivity';

useConnectivity();
const label = computed(() => connectivityLabel(netState.value));
</script>

<template>
  <!-- Always present for assistive technology, so a change is announced; empty while online. -->
  <span class="connectivity-slot" role="status" aria-live="polite">
    <span v-if="label" :class="['connectivity-badge', netState]" :title="label.long">
      <WifiOff v-if="netState === 'offline'" :size="14" :stroke-width="2" aria-hidden="true" />
      <CloudOff v-else :size="14" :stroke-width="2" aria-hidden="true" />
      <span class="connectivity-text">{{ label.short }}</span>
      <span class="sr-only">. {{ label.long }}</span>
    </span>
  </span>
</template>
