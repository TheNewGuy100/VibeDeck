/**
 * What the interface knows about the account's subscription. The backend decides and refuses
 * (`youtube_plan.rs`); this only shows the notice. Only a confirmed free account is told anything.
 */
import { LOCALES, translate } from '../i18n';
import { invoke } from './native';
import { listen } from '@tauri-apps/api/event';
import { computed, ref } from 'vue';

export type YouTubePlan = 'subscriber' | 'free' | 'unconfirmed';
export const isYouTubePlan = (value: unknown): value is YouTubePlan => value === 'subscriber' || value === 'free' || value === 'unconfirmed';

/** The backend's refusal, as the code or as the sentence some commands answer with. */
export const isPlanRefusal = (message: string) => message.includes('youtube_subscription_required') || message.includes('native.plan.refused')
  // The sentence, translated on its way in: in whichever language the app was then.
  || LOCALES.some((locale) => message.includes(translate(locale, 'native.plan.refused')));

export interface PlanBridge {
  invoke(command: string): Promise<unknown>;
  listen(event: string, handler: (payload: unknown) => void): Promise<unknown>;
}

export function createYouTubePlanStore(bridge: PlanBridge) {
  const plan = ref<YouTubePlan>('unconfirmed');
  const dismissed = ref(false);
  const checking = ref(false);
  /** The last "check again" could not reach the service. */
  const failed = ref(false);
  let started: Promise<void> | undefined;

  function apply(next: unknown) {
    // Anything else is not an answer: what is shown stays.
    if (!isYouTubePlan(next)) return;
    if (next !== plan.value) dismissed.value = false;
    plan.value = next;
  }

  async function check() {
    if (checking.value) return;
    checking.value = true;
    failed.value = false;
    try {
      apply(await bridge.invoke('check_youtube_plan'));
    } catch {
      failed.value = true;
    } finally {
      checking.value = false;
    }
  }

  return {
    plan,
    checking,
    failed,
    notice: computed(() => plan.value === 'free' && !dismissed.value),
    start() {
      started ??= (async () => {
        try {
          // Listen first: an event that arrives while the plan is being read is the newer one.
          let heard = false;
          await bridge.listen('youtube-plan', (payload) => { heard = true; apply(payload); });
          await bridge.listen('youtube-plan-refused', () => { dismissed.value = false; failed.value = false; });
          const now = await bridge.invoke('get_youtube_plan');
          if (!heard) apply(now);
        } catch {
          // No backend (the browser preview): nothing to say.
        }
      })();
      return started;
    },
    check,
    /** `true` when there was a notice to close (the back button asks). */
    dismiss() {
      if (plan.value !== 'free' || dismissed.value) return false;
      dismissed.value = true;
      return true;
    },
  };
}

export const youtubePlan = createYouTubePlanStore({
  invoke: (command) => invoke(command),
  listen: (event, handler) => listen(event, (received) => handler(received.payload)),
});
