import type { DialogFilter } from '@tauri-apps/plugin-dialog';

/*
 * Extension filters for the native open dialog. Android's picker greys out file types it
 * does not know, and on iOS before 14 the dialog plugin reads extensions as MIME types,
 * so every file is greyed out. There the picker shows all files instead.
 */
const filtersWork = (ua = navigator.userAgent): boolean => {
  if (/android/i.test(ua)) return false;
  const ios = /\bOS (\d+)_\d+(?:_\d+)? like Mac OS X/.exec(ua);
  return !ios || Number(ios[1]) >= 14;
};

export const pickerFilters = (name: string, extensions: string[], ua?: string): DialogFilter[] | undefined =>
  filtersWork(ua) ? [{ name, extensions }] : undefined;
