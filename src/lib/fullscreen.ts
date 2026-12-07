import { invoke, isTauri } from '@tauri-apps/api/core';

export const isTauriApp = () => isTauri();
import { load, save } from './storage';

const KEY = 'reader.fullscreen';

/** Whether the reader was left full screen: it opens that way again. */
export const fullscreenWanted = () => load<boolean>(KEY, false);
export const rememberFullscreen = (on: boolean) => save(KEY, on || null);

/**
 * Full-screen reading. In the app: on Android the status and navigation bars hide (a swipe
 * from the edge shows them for a moment), on desktop the window fills the screen, on iOS
 * nothing changes natively. In a browser, the page's own full-screen mode.
 */
export async function setFullscreen(on: boolean) {
  try {
    if (isTauri()) await invoke('set_fullscreen', { on });
    else if (on) await document.documentElement.requestFullscreen?.();
    else if (document.fullscreenElement) await document.exitFullscreen();
  } catch (e) {
    console.warn('full screen', e);
  }
}
