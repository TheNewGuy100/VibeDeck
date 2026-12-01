<script setup lang="ts">
/**
 * "This account has no subscription": YouTube Music stays off in VibeDeck, local music goes on. It uses the
 * app's dialog classes, so the TV remote and the back button treat it like the other dialogs.
 */
import { computed, nextTick, ref, watch } from 'vue';
import { translate, type Locale, type MessageKey } from '../i18n';
import '../library-manager.css';
import { youtubePlan } from '../services/youtube-plan';

const props = defineProps<{ locale: Locale }>();
const t = (key: MessageKey) => translate(props.locale, key);
const shown = youtubePlan.notice;
const checking = youtubePlan.checking;
const failed = youtubePlan.failed;
const ok = ref<HTMLButtonElement | null>(null);
/** "Checked again, still the same" is only said after a check made here. */
const checked = ref(false);
const stillFree = computed(() => checked.value && !checking.value && !failed.value);

let before: HTMLElement | null = null;
watch(shown, async (open, was) => {
  if (open && !was) { before = document.activeElement instanceof HTMLElement ? document.activeElement : null; checked.value = false; }
  await nextTick();
  if (open) ok.value?.focus();
  else if (was && before?.isConnected) before.focus();
}, { immediate: true });

async function again() {
  await youtubePlan.check();
  checked.value = true;
}
</script>

<template>
  <div v-if="shown" class="lib-overlay update-overlay" @keydown.esc="youtubePlan.dismiss()">
    <section class="lib-dialog update-dialog" role="dialog" aria-modal="true" aria-labelledby="plan-title">
      <h3 id="plan-title">{{ t('plan.title') }}</h3>
      <p>{{ t('plan.body') }}</p>
      <p>{{ t('plan.local') }}</p>
      <p v-if="failed" class="update-error" role="alert">{{ t('plan.checkFailed') }}</p>
      <p v-else-if="stillFree" role="status">{{ t('plan.stillFree') }}</p>
      <div class="lib-dialog-actions">
        <button type="button" class="lib-btn" :disabled="checking" @click="again">{{ t(checking ? 'plan.checking' : 'plan.checkAgain') }}</button>
        <button ref="ok" type="button" class="lib-btn primary" @click="youtubePlan.dismiss()">{{ t('plan.ok') }}</button>
      </div>
    </section>
  </div>
</template>
