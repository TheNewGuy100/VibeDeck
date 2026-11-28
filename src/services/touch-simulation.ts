/**
 * "Simulate touch": a development tool to try the mobile layout with the mouse (see src-tauri/src/touch_emulation.rs).
 * It is separate from the two other questions the app asks: where it runs (isAndroidDevice) and which layout it
 * shows. The simulation never changes either of them.
 */
import { invoke } from '@tauri-apps/api/core';

const STORAGE_KEY = 'vibedeck:simulate-touch';

export interface TouchSimulationState {
  /** The build has the tool: a Windows debug build. */
  available: boolean;
  /** Running on a real Android device, where touch is real. */
  android: boolean;
  /** The layout the user picked. "auto" does not count: a narrow window must not change the mouse on its own. */
  layoutMode: string;
  /** The option in the developer settings. */
  wanted: boolean;
}

export function shouldSimulateTouch({ available, android, layoutMode, wanted }: TouchSimulationState): boolean {
  return available && !android && layoutMode === 'mobile' && wanted;
}

export function loadSimulateTouch(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

export function saveSimulateTouch(wanted: boolean): void {
  try {
    localStorage.setItem(STORAGE_KEY, wanted ? '1' : '0');
  } catch {
    // Without storage the choice lasts until the app closes.
  }
}

/** The window takes a phone's shape, or gets its own back (see src-tauri/src/phone_window.rs). */
export const setPhoneWindow = (enabled: boolean) => invoke<void>('set_phone_window', { enabled });
export const touchSimulationAvailable = () => invoke<boolean>('touch_emulation_available');
export const setTouchSimulation = (enabled: boolean) => invoke<void>('set_touch_emulation', { enabled });
