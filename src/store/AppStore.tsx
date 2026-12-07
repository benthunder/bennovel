import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { load, save } from '../lib/storage';
import type { ContentLang, User } from '../data/types';
import { useI18n, useT } from '../i18n';
import type { MessageKey } from '../i18n/en';
import { aiErrorKey, resumeAiQueue, type AiProgress, type LiveWatch } from '../lib/ai';
import { canOpenLocalBooks, libraryUser, type LibraryPlace, type LocalBook } from '../lib/localBook';
import { runOcr } from '../lib/ocr';
import { appMode, setAppMode, type AppMode } from '../lib/mode';
import { currentUser, finishWebSignIn, getPlan, listenForSignInLinks, onAccountChange, signOut, type Plan } from '../lib/auth';

export type Tab = 'library' | 'profile';

export type Route =
  | { s: 'login' }
  | { s: 'library' }
  | { s: 'profile' }
  /** A book in the on-device library. */
  | { s: 'bookDetail'; novelId: number }
  /** The wiki of a book in the on-device library. */
  | { s: 'bookWiki'; novelId: number; title: string; lang?: string }
  /** `path`: a file opened without saving, which can still be imported from the reader. */
  | { s: 'book'; book: LocalBook; place?: LibraryPlace; path?: string; live?: LiveWatch };

export type ReaderTheme = 'cream' | 'paper' | 'sage' | 'night' | 'eink';
export interface ReaderPrefs {
  fontSize: number;
  theme: ReaderTheme;
  lineH: number;
  gap: 'tight' | 'normal' | 'airy';
  /** Side margins, as a share of the page: the text takes 95%, 90% or 80% of its width. */
  margin: 'narrow' | 'normal' | 'wide';
  align: 'left' | 'justify';
  /** The chapter's face: 'theme' keeps the background's own (serif on e-ink, else sans). */
  font: ReaderFont;
}
export type ReaderFont = 'theme' | 'sans' | 'serif' | 'mono';
/** Font stacks for the reader's faces; the bundled ones carry Vietnamese diacritics. */
export const READER_FONTS: Record<Exclude<ReaderFont, 'theme'>, string> = {
  sans: "'Be Vietnam Pro', system-ui, sans-serif",
  serif: "'Noto Serif', Literata, Georgia, 'Times New Roman', serif",
  mono: "'JetBrains Mono', ui-monospace, 'Roboto Mono', 'Noto Sans Mono', Menlo, Consolas, monospace"
};
export interface ReaderThemeStyle {
  /** CSS background (may include a texture). */
  bg: string;
  fg: string;
  /** Text face for the chapter, when the theme has its own. */
  font?: string;
  /** Design tokens overridden inside the reader (the e-ink theme drops the colour accent). */
  vars?: Record<string, string>;
  /** No motion: e-ink screens don't animate. */
  still?: boolean;
}

/** Faint grain so the e-ink page reads as paper rather than a flat grey. */
const PAPER_GRAIN = `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='180' height='180'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='.85' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 .09 0 0 0 0'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E")`;

export const READER_THEMES: Record<ReaderTheme, ReaderThemeStyle> = {
  // Blue and white only. The keys stay as they were so saved settings still apply:
  // 'cream' is now plain white and 'sage' a pale blue.
  cream: { bg: '#ffffff', fg: '#0e1d42' },
  paper: { bg: 'var(--color-neutral-100)', fg: 'var(--color-text)' },
  sage: { bg: '#e3eeff', fg: '#0f2752' },
  night: { bg: 'var(--color-neutral-900)', fg: 'var(--color-neutral-200)' },
  eink: {
    bg: `${PAPER_GRAIN} #ecebe6`,
    fg: '#1c1c1c',
    font: "Literata, Georgia, 'Noto Serif', 'Times New Roman', serif",
    still: true,
    vars: {
      '--color-accent': '#2a2a2a', '--color-accent-600': '#3a3a3a', '--color-accent-700': '#3a3a3a', '--color-accent-800': '#1c1c1c',
      '--color-accent-400': '#6b6b6b', '--color-accent-200': '#d4d2cb', '--color-accent-100': '#e0dfd9'
    }
  }
};

export const DEFAULT_READER_PREFS: ReaderPrefs = { fontSize: 18, theme: 'paper', lineH: 1.75, gap: 'normal', margin: 'normal', align: 'left', font: 'theme' };

/** The imported book read last, so Continue can reopen it. */
export interface LocalLast {
  user: string;
  novelId: number;
  title: string;
  index: number;
  total: number;
  /** Epoch ms of the last read. */
  at: number;
}

/** Search fires at most once per this window while typing. */
export const SEARCH_THROTTLE_MS = 400;

const tabRoot = (t: Tab): Route => ({ s: t });

function useStored<T>(key: string, init: T | (() => T)) {
  const [v, setV] = useState<T>(() => load(key, typeof init === 'function' ? (init as () => T)() : init));
  useEffect(() => save(key, v), [key, v]);
  return [v, setV] as const;
}

/**
 * The background AI translation of library books (lib/ai.ts): picks up a queue left
 * by the last run, tells when a book is done or the queue paused, and returns a
 * counter bumped on every change so screens reload their progress.
 */
function useAiQueue(user: string, showToast: (msg: string) => void) {
  const { t, uiLang } = useI18n();
  const [rev, setRev] = useState(0);
  const tRef = useRef(t);
  tRef.current = t;
  useEffect(() => {
    if (!canOpenLocalBooks()) return;
    resumeAiQueue(user, uiLang).catch(console.error);
  }, [user, uiLang]);
  useEffect(() => {
    if (!canOpenLocalBooks()) return;
    let gone = false;
    const stops: (() => void)[] = [];
    void import('@tauri-apps/api/event').then(async ({ listen }) => {
      const mine = (p: { user: string }) => p.user === user;
      const all = await Promise.all([
        listen<AiProgress & { user: string }>('ai-progress', e => { if (mine(e.payload)) setRev(n => n + 1); }),
        // The wiki queue read a book's kept facts in.
        listen<{ user: string }>('wiki-updated', e => { if (mine(e.payload)) setRev(n => n + 1); }),
        // A chapter paused or stopped half way.
        listen<{ user: string }>('ai-stopped', e => { if (mine(e.payload)) setRev(n => n + 1); }),
        listen<AiProgress & { user: string; title: string }>('ai-done', e => {
          if (mine(e.payload)) showToast(tRef.current('ai.done', { title: e.payload.title, n: e.payload.done }));
        }),
        listen<{ user: string; error: string }>('ai-paused', e => {
          if (!mine(e.payload)) return;
          setRev(n => n + 1);
          showToast(tRef.current('ai.paused', { reason: tRef.current(aiErrorKey(e.payload.error)) }));
        })
      ]);
      if (gone) all.forEach(stop => stop());
      else stops.push(...all);
    });
    return () => { gone = true; stops.forEach(stop => stop()); };
  }, [user, showToast]);
  const reload = useCallback(() => setRev(n => n + 1), []);
  return [rev, reload] as const;
}

/**
 * The mode (offline / online), the signed-in account and its plan. Offline has no
 * account and makes no API calls; online needs an account, so losing it (log out, a
 * revoked session) brings the login screen back. Signing in or out leaves the library
 * alone: books stay the device's.
 */
function useAccount(
  showToast: (msg: string) => void,
  setStack: (f: (s: Route[]) => Route[]) => void,
  setTab: (f: (t: Tab | null) => Tab | null) => void
) {
  const tr = useT();
  const [mode, setModeState] = useState<AppMode | null>(appMode);
  const [user, setUser] = useState<User | null>(currentUser);
  const [plan, setPlan] = useState<Plan | null>(null);
  useEffect(() => onAccountChange(setUser), []);

  const changeMode = useCallback((m: AppMode) => {
    setAppMode(m);
    setModeState(m);
  }, []);

  const refreshPlan = useCallback(() => {
    getPlan().then(setPlan, e => console.error(e));
  }, []);
  // Known plan, fetched again for each account; offline keeps the last one shown.
  useEffect(() => {
    if (user && mode === 'online') refreshPlan();
    else setPlan(null);
  }, [user?.id, mode, refreshPlan]);

  // Online without an account: the account is required, so only the login screen is left.
  useEffect(() => {
    if (mode !== 'online' || user) return;
    setStack(() => [{ s: 'login' }]);
    setTab(() => null);
  }, [mode, user, setStack, setTab]);

  /** After signing in: online, and back to where the reader was. */
  const signedIn = useCallback(async (u: User, welcome: string) => {
    setUser(u);
    changeMode('online');
    setStack(s => (s.length > 1 ? s.slice(0, -1) : [{ s: 'library' }]));
    setTab(t => t ?? 'library');
    showToast(welcome);
  }, [changeMode, setStack, setTab, showToast]);

  /** Log out while online: the login screen asks again (or offers offline). */
  const logout = useCallback(() => {
    void signOut();
    showToast(tr('auth.loggedOut'));
  }, [showToast, tr]);

  /** From the login screen: no account, no online features. */
  const chooseOffline = useCallback(() => {
    if (currentUser()) void signOut();
    changeMode('offline');
    setStack(s => (s.length > 1 ? s.slice(0, -1) : [{ s: 'library' }]));
    setTab(t => t ?? 'library');
  }, [changeMode, setStack, setTab]);

  /** Settings → "Use online": an account is needed first, the login screen turns it on. */
  const goOnline = useCallback(() => setStack(s => [...s, { s: 'login' }]), [setStack]);

  /** Settings → "Use online" off: signs out here and stops every API call. */
  const goOffline = useCallback(() => {
    changeMode('offline');
    void signOut();
    showToast(tr('mode.nowOffline'));
  }, [changeMode, showToast, tr]);

  // Google sends the reader back with a one-time code: a bennovel:// link in the
  // native app, the /auth/callback page on the web.
  const signedInRef = useRef(signedIn);
  signedInRef.current = signedIn;
  const trRef = useRef(tr);
  trRef.current = tr;
  useEffect(() => {
    const done = (u: User) => signedInRef.current(u, trRef.current('auth.welcome', { name: u.name.split(' ')[0] }));
    const failed = (key: MessageKey) => showToast(trRef.current(key));
    if (!canOpenLocalBooks()) {
      finishWebSignIn().then(u => u && done(u), e => failed(e?.key ?? 'auth.err.generic'));
      return;
    }
    let stop: (() => void) | undefined;
    let gone = false;
    listenForSignInLinks(done, failed).then(un => { if (gone) un(); else stop = un; }, console.error);
    return () => { gone = true; stop?.(); };
  }, [showToast]);

  return { mode, online: mode === 'online', user: mode === 'online' ? user : null, plan, refreshPlan, signedIn, logout, chooseOffline, goOnline, goOffline };
}

function useAppState() {
  const tr = useT();
  // No accounts: the library is the device's own. A library made while signed in to an
  // earlier version stays the one used, so its books don't disappear.
  const [libKey] = useState(() => libraryUser(load<User | null>('user', null)));
  /** Reading language saved on the device. null = ask on each new book. */
  const [contentLang, setContentLang] = useStored<ContentLang | null>('defaultLang', null);
  const [storedReaderPrefs, setReaderPrefs] = useStored<ReaderPrefs>('readerPrefs', DEFAULT_READER_PREFS);
  // Settings saved before a field existed take its default.
  const readerPrefs = useMemo(() => ({ ...DEFAULT_READER_PREFS, ...storedReaderPrefs }), [storedReaderPrefs]);
  const [localLast, setLocalLast] = useStored<LocalLast | null>('localLast', null);
  /** The wiki shows relations of no known type ("liên quan đến", the AI's own words) too. */
  const [wikiUnknownRels, setWikiUnknownRels] = useStored<boolean>('wikiUnknownRels', false);
  /** Low-end mode: the reader keeps fewer chapters laid out, and the app drops its see-through surfaces and motion. */
  const [lowEnd, setLowEnd] = useStored<boolean>('lowEnd', false);
  useEffect(() => {
    if (lowEnd) document.documentElement.dataset.lite = '';
    else delete document.documentElement.dataset.lite;
  }, [lowEnd]);

  // The app opens on the library (books on the device). The very first launch asks to
  // sign in or use offline, and online mode without an account asks to sign in again.
  const [stack, setStack] = useState<Route[]>(() => {
    const m = appMode();
    return [m === 'offline' || (m === 'online' && currentUser()) ? { s: 'library' } : { s: 'login' }];
  });
  const [tab, setTab] = useState<Tab | null>(() => (stack[0].s === 'library' ? 'library' : null));
  const [langDialogOpen, setLangDialogOpen] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const showToast = useCallback((msg: string) => {
    clearTimeout(toastTimer.current);
    setToast(msg);
    toastTimer.current = setTimeout(() => setToast(null), 2200);
  }, []);
  // Started again after a backup brought settings back (see ProfileScreen).
  useEffect(() => {
    if (!load('restoredNotice', false)) return;
    save('restoredNotice', null);
    showToast(tr('backup.restored'));
  }, [showToast, tr]);

  const push = useCallback((r: Route) => setStack(s => [...s, r]), []);
  const back = useCallback(() => setStack(s => (s.length > 1 ? s.slice(0, -1) : s)), []);
  const switchTab = useCallback((t: Tab) => { setTab(t); setStack([tabRoot(t)]); }, []);

  // Scanned pages left unread by an earlier run (the app was closed) are picked up again.
  useEffect(() => runOcr(libKey), [libKey]);

  /** Bumped after a restore, so screens list the library books again. */
  const [libraryRev, setLibraryRev] = useState(0);
  const [aiRev, reloadAi] = useAiQueue(libKey, showToast);
  /** Lists everything again after the library file changed (a backup brought back). */
  const reloadLibrary = useCallback(() => setLibraryRev(n => n + 1), []);
  /** Bumped when the wiki changed the translated text (a merge, an edited name), so the reader loads it again. */
  const [textRev, setTextRev] = useState(0);
  const reloadText = useCallback(() => setTextRev(n => n + 1), []);

  const account = useAccount(showToast, setStack, setTab);

  const markLocalRead = useCallback((e: Omit<LocalLast, 'at'>) => setLocalLast({ ...e, at: Date.now() }), [setLocalLast]);
  const forgetLocal = useCallback((novelId: number) => setLocalLast(l => (l?.novelId === novelId ? null : l)), [setLocalLast]);

  const lastLocal = localLast && localLast.user === libKey ? localLast : null;

  return {
    libKey, contentLang, readerPrefs, stack, tab, langDialogOpen, toast, lastLocal,
    top: stack[stack.length - 1], canBack: stack.length > 1,
    push, back, switchTab,
    setContentLang, openLangDialog: () => setLangDialogOpen(true), closeLangDialog: () => setLangDialogOpen(false), setReaderPrefs,
    showToast, markLocalRead, forgetLocal, ...account,
    libraryRev, aiRev, reloadAi, reloadLibrary, textRev, reloadText, wikiUnknownRels, setWikiUnknownRels, lowEnd, setLowEnd
  };
}

export type AppStore = ReturnType<typeof useAppState>;
const Ctx = createContext<AppStore | null>(null);

export function AppStoreProvider({ children }: { children: ReactNode }) {
  return <Ctx.Provider value={useAppState()}>{children}</Ctx.Provider>;
}

export function useApp() {
  const c = useContext(Ctx);
  if (!c) throw new Error('useApp must be used inside AppStoreProvider');
  return c;
}
