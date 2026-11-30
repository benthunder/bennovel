import { invoke } from '@tauri-apps/api/core';
import type { TranslateStyle, UiLang } from '../data/types';
import type { MessageKey } from '../i18n/en';
import { load } from './storage';

/*
 * AI translation of books on this device with the user's own LLM: any chat API in the
 * OpenAI format. The native app does the work (src-tauri/src/library/llm.rs,
 * translate.rs, queue.rs); the settings and key stay in the library file on this
 * device and are left out of every sync.
 */

/** Target languages offered for books on the device. */
export const AI_LANGS = [
  { code: 'en', name: 'English', native: 'English' },
  { code: 'vi', name: 'Vietnamese', native: 'Tiếng Việt' }
] as const;
export type AiLang = (typeof AI_LANGS)[number]['code'];

/** Ready-made providers; `custom` takes any base URL (a local Ollama, LM Studio…). */
export const LLM_PROVIDERS = [
  { id: 'openai', name: 'OpenAI', baseUrl: 'https://api.openai.com/v1', model: 'gpt-4o-mini' },
  { id: 'gemini', name: 'Gemini', baseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai', model: 'gemini-2.5-flash' },
  { id: 'deepseek', name: 'DeepSeek', baseUrl: 'https://api.deepseek.com/v1', model: 'deepseek-chat' },
  { id: 'openrouter', name: 'OpenRouter', baseUrl: 'https://openrouter.ai/api/v1', model: 'deepseek/deepseek-chat' },
  { id: 'anthropic', name: 'Claude', baseUrl: 'https://api.anthropic.com/v1', model: 'claude-haiku-4-5' },
  { id: 'custom', name: 'Custom', baseUrl: '', model: '' }
] as const;
export type LlmProvider = (typeof LLM_PROVIDERS)[number]['id'];

/** The saved LLM, as shown: no key. */
export interface LlmSettings { provider: string; baseUrl: string; model: string; hasKey: boolean }
/** LLM settings to save; an empty key keeps the saved one. */
export interface LlmConfig { provider: string; baseUrl: string; model: string; apiKey: string }

/** Genres a book can be set to; forms of address in its translation follow them. */
export const AI_GENRES = ['wuxia', 'xianxia', 'supernatural', 'romance', 'politics', 'nonfiction'] as const;
export type AiGenre = (typeof AI_GENRES)[number];
/** How a book is translated besides language and style: its genre ('' for none) and the user's own instructions. */
export interface AiPrefs { genre: AiGenre | ''; instructions: string }
export const getAiPrefs = (user: string, novelId: number) => invoke<AiPrefs>('ai_prefs_get', { user, novelId });
export const setAiPrefs = (user: string, novelId: number, prefs: AiPrefs) => invoke<void>('ai_prefs_set', { user, novelId, prefs });

export interface AiChapter { title: string; paragraphs: string[]; mode: 'translate' | 'rewrite'; model: string | null }
export interface AiVersion { lang: AiLang; style: string; chapters: number }
/** A book's background translation per language and style. `paused` chapters wait for the user, or for the LLM when `error` says why. */
export interface AiProgress {
  novelId: number; lang: AiLang; style: string; total: number; done: number; failed: number; queued: number; running: number;
  paused: number; error: string | null;
}

/** The style a book is translated in until the user picks another. */
export const DEFAULT_STYLE: TranslateStyle = 'Literary';
/** A request as the app keeps it; the native side takes the style in lower case. */
export interface AiChoice { lang: AiLang; style: TranslateStyle; dict: boolean }
const styleArg = (s: TranslateStyle) => s.toLowerCase();
/** `natural` back to `Natural`. */
export const styleOf = (s: string) => (s.charAt(0).toUpperCase() + s.slice(1)) as TranslateStyle;

/**
 * What a library book is read in, remembered per book: `view` is the reading language,
 * `raw` (the text as imported) or one of `AI_LANGS`; the rest is the last AI request.
 */
export type AiView = AiChoice & { view?: string };
export const aiViewKey = (user: string, novelId: number) => `aiView.${user}:${novelId}`;
/** The reading language of a remembered choice; `raw` when nothing (or something unknown) was picked. */
export function readingLangOf(v: AiView | null): string {
  const l = v?.view ?? v?.lang;
  return l && AI_LANGS.some(x => x.code === l) ? l : 'raw';
}
export const getReadingLang = (user: string, novelId: number) => readingLangOf(load<AiView | null>(aiViewKey(user, novelId), null));

export const getLlmSettings = (user: string) => invoke<LlmSettings | null>('llm_config_get', { user });

/** How many requests of a chapter go to the LLM at the same time, with its range. */
export interface AiParallel { value: number; default: number; min: number; max: number }
export const getAiParallel = (user: string) => invoke<AiParallel>('ai_parallel_get', { user });
/** Saves it (brought into its range by the app); the next chapter translated uses it. */
export const setAiParallel = (user: string, value: number) => invoke<AiParallel>('ai_parallel_set', { user, value });

/** Saves the LLM once it answered a test request; null forgets it. */
export async function setLlmConfig(user: string, config: LlmConfig | null) {
  try {
    await invoke('llm_config_set', { user, config });
  } catch (e) {
    throw new AiFailure(e);
  }
}

/** Translates (or rewrites, in the book's own language) one chapter now. */
export async function aiTranslateChapter(user: string, novelId: number, index: number, c: AiChoice, again = false) {
  try {
    return await invoke<AiChapter>('ai_translate_chapter', { user, novelId, index, lang: c.lang, style: styleArg(c.style), glossary: c.dict, again });
  } catch (e) {
    throw new AiFailure(e);
  }
}

/** Paragraphs selected in the reader, translated at once: in the order sent, and whether they replaced the chapter's AI text. */
export interface AiPassage { positions: number[]; paragraphs: string[]; saved: boolean }

/**
 * Translates whole paragraphs of chapter `index` right away from the original. `shown`:
 * their places in the list the reader shows, the AI text's (`fromAi`) or the raw text's.
 */
export async function aiTranslatePassage(user: string, novelId: number, index: number, c: AiChoice, shown: number[], fromAi: boolean) {
  try {
    return await invoke<AiPassage>('ai_translate_passage', { user, novelId, index, lang: c.lang, style: styleArg(c.style), glossary: c.dict, shown, fromAi });
  } catch (e) {
    throw new AiFailure(e);
  }
}

/** How far a chapter translated now is: parts back from the LLM of all its parts. */
export interface AiChapterProgress { novelId: number; index: number; done: number; total: number }

/** Listens to `aiTranslateChapter`'s progress; returns the way to stop listening. */
export async function onAiChapterProgress(cb: (p: AiChapterProgress) => void): Promise<() => void> {
  try {
    const { listen } = await import('@tauri-apps/api/event');
    return await listen<AiChapterProgress>('ai-chapter-progress', e => cb(e.payload));
  } catch (e) {
    console.warn(e);
    return () => {};
  }
}

export const getAiChapter = (user: string, novelId: number, index: number, lang: AiLang, style: TranslateStyle) =>
  invoke<AiChapter | null>('ai_chapter', { user, novelId, index, lang, style: styleArg(style) });

/** One AI version of a chapter: `index` in reading order. A chapter can have several, newest first. */
export interface AiMark { index: number; lang: AiLang; style: string; model: string | null }
export const getAiMarks = (user: string, novelId: number) => invoke<AiMark[]>('ai_marks', { user, novelId });

export const getAiVersions = (user: string, novelId: number) => invoke<AiVersion[]>('ai_versions', { user, novelId });

/** Queues chapters `fromIndex`… for the background translation. */
export async function aiTranslateBook(user: string, novelId: number, fromIndex: number, c: AiChoice, uiLang: UiLang) {
  void askNotifyPermission();
  try {
    return await invoke<{ queued: number; mode: 'translate' | 'rewrite' }>('ai_translate_book', {
      user, novelId, fromIndex, lang: c.lang, style: styleArg(c.style), glossary: c.dict, uiLang
    });
  } catch (e) {
    throw new AiFailure(e);
  }
}

export const getAiProgress = (user: string, novelId: number) => invoke<AiProgress[]>('ai_progress', { user, novelId });
/** A node of the translation graph (translate.rs), in the order a chapter goes through them. */
export const AI_STAGES = ['detect', 'recall', 'translate', 'rewrite', 'save', 'learn'] as const;
export type AiStage = (typeof AI_STAGES)[number];
/** The chapter the background queue is on: `index` in reading order, its node, parts back from the LLM. */
export interface AiLive { novelId: number; lang: AiLang; style: string; index: number; stage: AiStage; partsDone: number; partsTotal: number }
export const getAiLive = (user: string) => invoke<AiLive | null>('ai_live', { user });

/** Listens to the queue's `ai-live` (null once it stops); returns the way to stop listening. */
export async function onAiLive(user: string, cb: (l: AiLive | null) => void): Promise<() => void> {
  try {
    const { listen } = await import('@tauri-apps/api/event');
    return await listen<{ user: string; live: AiLive | null }>('ai-live', e => { if (e.payload.user === user) cb(e.payload.live); });
  } catch (e) {
    console.warn(e);
    return () => {};
  }
}

/** A book's request in the queue that still has chapters to do, paused or failed. */
export interface AiBookProgress extends AiProgress { title: string }
/** A chapter translated now from the reader: running, or ended with `error` (kept until tried again or cleared). */
export interface AiManual extends AiLive { title: string; glossary: boolean; error: string | null; stopped: boolean }
/** Everything the pipeline panel shows, for every book. */
export interface AiStatus { books: AiBookProgress[]; live: AiLive | null; chapters: AiManual[] }
export const getAiStatus = (user: string) => invoke<AiStatus>('ai_status', { user });
/** Stops a chapter translated from the reader, or takes a failed one off the panel. */
export const stopAiChapter = (user: string, novelId: number, index: number) => invoke<boolean>('ai_chapter_stop', { user, novelId, index });
/** Takes a chapter translated from the reader off the panel, stopping it if it runs; its parts are kept for the next try. */
export const removeAiChapter = (user: string, novelId: number, index: number) => invoke<boolean>('ai_chapter_remove', { user, novelId, index });
/** Takes a book's request out of the queue altogether; chapters translated so far stay. */
export const clearAiTranslation = (user: string, novelId: number) => invoke<number>('ai_clear', { user, novelId });
/** A chapter to read in the reader as it is translated: its parts replace the raw text as they come. */
export interface LiveWatch { index: number; lang: string; style: string }
const LIVE_EVENT = 'bennovel:watch-live';
/**
 * Asks the reader open on `novelId` to show chapter `w` live; false when no reader of
 * that book is open (then the caller opens one).
 */
export function watchLive(novelId: number, w: LiveWatch): boolean {
  const detail = { novelId, watch: w, taken: false };
  window.dispatchEvent(new CustomEvent(LIVE_EVENT, { detail }));
  return detail.taken;
}
/** The reader of `novelId` takes "watch live" asks for its book. */
export function onWatchLive(novelId: number, cb: (w: LiveWatch) => void): () => void {
  const on = (e: Event) => {
    const d = (e as CustomEvent<{ novelId: number; watch: LiveWatch; taken: boolean }>).detail;
    if (d.novelId !== novelId) return;
    d.taken = true;
    cb(d.watch);
  };
  window.addEventListener(LIVE_EVENT, on);
  return () => window.removeEventListener(LIVE_EVENT, on);
}
/** A chapter's parts back so far: each paragraph with the position of the raw block it translates. */
export interface AiDraft { title: string; paragraphs: string[]; positions: number[] }
/** What a chapter being translated has so far (null before its first part is back). `style` as the native side keeps it. */
export const getAiDraft = (user: string, novelId: number, index: number, lang: string, style: string) =>
  invoke<AiDraft | null>('ai_chapter_draft', { user, novelId, index, lang, style: style.toLowerCase() });

/** Calls `cb` (at most every `ms`) whenever a translation anywhere moves; returns the way to stop listening. */
export function onAiMoved(cb: () => void, ms = 400): () => void {
  let gone = false;
  let timer: ReturnType<typeof setTimeout> | null = null;
  const stops: (() => void)[] = [];
  const fire = () => {
    if (timer || gone) return;
    timer = setTimeout(() => { timer = null; if (!gone) cb(); }, ms);
  };
  void import('@tauri-apps/api/event').then(async ({ listen }) => {
    const all = await Promise.all(
      ['ai-status', 'ai-live', 'ai-progress', 'ai-paused', 'ai-stopped', 'ai-done', 'ai-chapter-progress'].map(name => listen(name, fire))
    );
    if (gone) all.forEach(f => f());
    else stops.push(...all);
  }).catch(e => console.warn(e));
  return () => { gone = true; if (timer) clearTimeout(timer); stops.forEach(f => f()); };
}

export const cancelAiTranslation = (user: string, novelId: number) => invoke<number>('ai_cancel', { user, novelId });
/** Pauses a book's queue; the chapter being translated keeps the parts it has. */
export const pauseAiTranslation = (user: string, novelId: number) => invoke<number>('ai_pause', { user, novelId });
/** Carries on a book's paused chapters and, with `failed`, tries the failed ones again from the parts they have. */
export const resumeAiTranslation = (user: string, novelId: number, failed: boolean, uiLang: UiLang) =>
  invoke<number>('ai_resume_book', { user, novelId, failed, uiLang });
export const resumeAiQueue = (user: string, uiLang: UiLang) => invoke<void>('ai_resume', { user, uiLang });

/** Lets the "translation done" notification show (Android 13+ and macOS ask once). */
async function askNotifyPermission() {
  try {
    const n = await import('@tauri-apps/plugin-notification');
    if (!(await n.isPermissionGranted())) await n.requestPermission();
  } catch (e) {
    console.warn(e);
  }
}

/** An error from the native side, with the message to show. */
export class AiFailure extends Error {
  readonly key: MessageKey;
  constructor(readonly cause: unknown) {
    const text = String((cause as { message?: string } | null)?.message ?? cause);
    super(text);
    this.key = aiErrorKey(text);
  }
}

export function aiErrorKey(text: string): MessageKey {
  if (text.startsWith('llm-not-set')) return 'ai.err.notSet';
  if (text.startsWith('llm-auth')) return 'ai.err.auth';
  if (text.startsWith('llm-timeout')) return 'ai.err.timeout';
  if (text.startsWith('llm-network')) return 'ai.err.network';
  if (/^llm-http 404/.test(text)) return 'ai.err.model';
  if (/^llm-http 429/.test(text)) return 'ai.err.limit';
  if (text.startsWith('llm-http')) return 'ai.err.http';
  if (text.startsWith('llm-empty')) return 'ai.err.empty';
  if (text.startsWith('llm-stopped')) return 'ai.err.stopped';
  if (text.startsWith('llm-rewrite-vi-only')) return 'ai.err.rewriteViOnly';
  return 'ai.err.generic';
}

/** The API's own words after the code ("llm-http 400: model not found" → "model not found"). */
export const aiErrorDetail = (text: string) => text.replace(/^llm-[\w-]+(?: \d+)?:?\s*/, '').slice(0, 200);
