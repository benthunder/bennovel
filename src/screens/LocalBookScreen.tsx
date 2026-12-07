import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { ChapterSheet, useSectionName } from '../components/ChapterSheet';
import { BookOpenIcon, ChevronLeftIcon, DownloadIcon, ListIcon, MaximizeIcon, MinimizeIcon, SlidersIcon, SparklesIcon } from '../components/Icons';
import { ReaderChrome, ReaderStatusBar, useImmersive, useReadPct } from '../components/ReaderChrome';
import { ReaderTools, type ToolsTab, type Translation } from '../components/ReaderTools';
import { Spinner } from '../components/ui';
import { WikiPopup, markWikiTerms, wikiTerms, type WikiTerms } from '../components/WikiPopup';
import { applyReplaceRules, getBookRules, saveBookRules } from '../data/repository';
import { CONTENT_LANGS, type ContentLang, type ReplaceRule } from '../data/types';
import { useI18n } from '../i18n';
import {
  AI_LANGS, DEFAULT_STYLE, AiFailure, aiErrorDetail, aiTranslateBook, aiTranslateChapter, aiTranslatePassage, aiViewKey, getAiChapter, getAiDraft, getAiMarks, getAiStatus,
  onAiMoved, onWatchLive, readingLangOf, styleOf,
  type AiChoice, type AiLang, type AiMark, type AiView, type LiveWatch
} from '../lib/ai';
import {
  bookImageUrl, closeLocalBook, getLocalSection, imageKey, importBookPath, openLibraryBook, saveLibraryProgress, trackImport, useImportStatus,
  type LibraryPlace, type LocalBook, type LocalSectionMeta
} from '../lib/localBook';
import { mix, withRgbVars } from '../lib/colorMix';
import { fullscreenWanted, isTauriApp, rememberFullscreen, setFullscreen } from '../lib/fullscreen';
import { observeResize } from '../lib/observeResize';
import { runOcr } from '../lib/ocr';
import { load, save as store } from '../lib/storage';
import { useAsync } from '../lib/useAsync';
import { useLayout } from '../lib/useLayout';
import { getWiki, type Wiki, type WikiEntry } from '../lib/wiki';
import { READER_FONTS, READER_THEMES, useApp } from '../store/AppStore';

const GAP_PX = { tight: 6, normal: 16, airy: 28 };
/** Each side margin, as a share of the page width: the text takes 95%, 90% or 80% of it. */
const MARGIN_PCT = { narrow: 2.5, normal: 5, wide: 10 };

const NO_GLOSSARY = {};
const NO_RULES: ReplaceRule[] = [];

/** Parts kept on screen at once; the reader adds the next one as you near the end. */
const MAX_PARTS = 6;
/** Low-end mode: the part read and the ones before and after it. */
const MAX_PARTS_LOW_END = 3;
/**
 * The next part is added only once the reader is nearly through the last one: its end
 * within this many screen heights of the view (the previous part, the same at the top).
 * Watched by an IntersectionObserver on a marker at each end, never on each scroll event.
 * Scrolled past it before it is in, the reader sees a loader in its place.
 */
const NEAR_END = 1;
/**
 * Paragraphs a part lays out per step when it comes in. A whole chapter at once (hundreds
 * of paragraphs) took one long frame (~130 ms on a mid-range phone) and the scroll froze.
 * The steps run when the browser is idle between frames, so they don't hold up the scroll.
 */
const CHUNK = 20;

/** A function that keeps its identity across renders and always calls the latest `fn`. */
function useStable<A extends unknown[], R>(fn: (...a: A) => R): (...a: A) => R {
  const latest = useRef(fn);
  latest.current = fn;
  return useCallback((...a: A) => latest.current(...a), []);
}

/** Runs `fn` when the browser is idle (or soon, where it can't tell); returns a cancel. */
function whenIdle(fn: () => void): () => void {
  const w = window as Window & { requestIdleCallback?: (cb: () => void, o?: { timeout: number }) => number; cancelIdleCallback?: (id: number) => void };
  if (w.requestIdleCallback && w.cancelIdleCallback) {
    const id = w.requestIdleCallback(fn, { timeout: 120 });
    return () => w.cancelIdleCallback!(id);
  }
  const id = window.setTimeout(fn, 16);
  return () => window.clearTimeout(id);
}

/**
 * Reads a book file opened from the device, or a book from the on-device library
 * (`place` set: it resumes where it was left and saves the position as you read).
 * The reader for an imported book; the replace list is kept on the device.
 * A file opened without saving (`path` set) can be imported from here; the reader then
 * switches to the library copy at the same place.
 */
/** Where a library book's last AI choice (language, style) is remembered: the version shown when a chapter has several. */
const LANG_NATIVE: Record<string, string> = { en: 'English', vi: 'Tiếng Việt', zh: '中文', ko: '한국어' };
const langLabel = (code: string) => `${code.toUpperCase()} · ${LANG_NATIVE[code] ?? code}`;

export { aiViewKey };

export function LocalBookScreen({ book, place, path, live: liveStart }: { book: LocalBook; place?: LibraryPlace; path?: string; live?: LiveWatch }) {
  const { t, uiLang } = useI18n();
  const app = useApp();
  const lay = useLayout();
  const p = app.readerPrefs;
  const night = p.theme === 'night';
  const theme = READER_THEMES[p.theme];
  const line = night ? 'var(--color-neutral-700)' : mix('currentColor', 14);
  const scrollRef = useRef<HTMLDivElement>(null);

  // The book reads as one long scroll: `span` holds the parts on screen, `index` the
  // one at the top of the view (shown in the header, saved as the reading place).
  const start = place?.index ?? 0;
  const [span, setSpan] = useState<[number, number]>([start, start]);
  const spanRef = useRef(span);
  spanRef.current = span;
  const [index, setIndex] = useState(start);
  // Bumped on a jump so every part remounts and the target part scrolls into place.
  const [gen, setGen] = useState(0);
  const [tools, setTools] = useState<ToolsTab | null>(null);
  const [toc, setToc] = useState(false);
  const sectionName = useSectionName();
  // The bar's percent: set on each scroll frame without re-rendering the reader.
  const readPct = useReadPct();
  const [chromeH, setChromeH] = useState(0);
  const immersive = useImmersive(!!tools || toc);
  // Full screen: the system bars (or the window frame) go away and so does the header; a
  // tap or a scroll up brings the header back, with the button to leave. Remembered, so the
  // next book opens full screen too; leaving the reader always gives the bars back.
  const [full, setFull] = useState(fullscreenWanted);
  const toggleFull = () => {
    const on = !full;
    setFull(on);
    rememberFullscreen(on);
    void setFullscreen(on);
    if (on) immersive.hide();
  };
  useEffect(() => {
    if (!full) return;
    void setFullscreen(true);
    // Android shows the bars again when the app comes back from the background.
    const back = () => { if (document.visibilityState === 'visible') void setFullscreen(true); };
    // A browser leaves its full-screen mode on Esc by itself; the app's window does on Esc here.
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape' && !document.fullscreenElement) { setFull(false); rememberFullscreen(false); } };
    const left = () => { if (!document.fullscreenElement && !isTauriApp()) { setFull(false); rememberFullscreen(false); } };
    document.addEventListener('visibilitychange', back);
    document.addEventListener('keydown', esc);
    document.addEventListener('fullscreenchange', left);
    return () => {
      document.removeEventListener('visibilitychange', back);
      document.removeEventListener('keydown', esc);
      document.removeEventListener('fullscreenchange', left);
      void setFullscreen(false);
    };
  }, [full]);
  // Library books know their language; a file opened once falls back to the reading language.
  const known = CONTENT_LANGS.find(l => l === place?.lang);
  const lang: ContentLang = known ?? app.contentLang ?? 'vi';
  // AI versions are marked per chapter: a chapter with one shows it (the last language
  // and style chosen when it has several), the others their original. Each chapter can
  // be switched back to the original on its own.
  const viewKey = place ? aiViewKey(place.user, place.novelId) : null;
  // `view`: the language the chapters are read in (the language button): `raw`, the text
  // as imported (the first time, always), or an AI language. A chapter without a version
  // in it shows the raw text with a button to translate it; so does one whose raw text
  // already is in that language, without the button.
  const [ai, setAiState] = useState<AiView | null>(() => (viewKey ? load<AiView | null>(viewKey, null) : null));
  const setAi = (v: AiView) => {
    setAiState(v);
    if (viewKey) store(viewKey, v);
  };
  const viewLang = readingLangOf(ai);
  // The replace rules of the language read: a book read in its Vietnamese translation
  // uses the Vietnamese list; read raw, the book's own.
  const rulesLang: ContentLang = CONTENT_LANGS.find(l => l === viewLang) ?? lang;
  const rulesKey = `localRules.${place ? `${place.user}:${place.novelId}` : `file:${book.title ?? ''}`}.${rulesLang}`;
  // Library books keep their list in the library file (synced); a file opened once, on the device.
  const rulesQ = useAsync(
    () => (place ? getBookRules(place.user, place.novelId, rulesLang, rulesKey) : Promise.resolve(load<ReplaceRule[]>(rulesKey, []))),
    [rulesKey]
  );
  // Edits made here win over what was loaded until the book or language changes.
  const [edited, setEdited] = useState<{ key: string; rules: ReplaceRule[] } | null>(null);
  const rules = edited?.key === rulesKey ? edited.rules : rulesQ.status === 'ready' ? rulesQ.data : NO_RULES;
  const changeRules = (next: ReplaceRule[]) => {
    setEdited({ key: rulesKey, rules: next });
    if (place) saveBookRules(place.user, place.novelId, rulesLang, next).catch(() => app.showToast(t('replace.saveFailed')));
    else store(rulesKey, next.length ? next : null);
  };
  // Kept the same while the rules are, so the parts on screen don't lay out their text again.
  const fix = useCallback((text: string) => applyReplaceRules(text, rules), [rules]);

  const [langMenu, setLangMenu] = useState<DOMRect | null>(null);
  const viewLangs = ['raw', ...AI_LANGS.map(l => l.code as string)];
  const pickView = (l: string) => {
    setLangMenu(null);
    const aiLang = AI_LANGS.find(x => x.code === l)?.code;
    setAi({ lang: aiLang ?? ai?.lang ?? (lang === 'vi' ? 'en' : 'vi'), style: ai?.style ?? DEFAULT_STYLE, dict: ai?.dict ?? true, view: l });
    setOriginal(new Set());
  };
  /**
   * Reading Raw, so nothing needs an AI version. A language is always an AI version, even
   * the raw text's own: then the AI rewrites its bad sentences.
   */
  const rawIsView = viewLang === 'raw';
  const [marksRev, setMarksRev] = useState(0);
  const marksQ = useAsync(
    () => (place ? getAiMarks(place.user, place.novelId) : Promise.resolve([] as AiMark[])),
    [place?.user, place?.novelId, marksRev, app.aiRev]
  );
  // Keep the last marks while they reload, so the chapters on screen don't flicker.
  const [marks, setMarks] = useState<Map<number, AiMark[]> | null>(place ? null : new Map());
  const [marksData, setMarksData] = useState<AiMark[] | null | undefined>(undefined);
  if (marksQ.status === 'ready' && marksQ.data !== marksData) {
    setMarksData(marksQ.data);
    const m = new Map<number, AiMark[]>();
    for (const mark of marksQ.data ?? []) m.set(mark.index, [...(m.get(mark.index) ?? []), mark]);
    setMarks(m);
  }
  if (marksQ.status === 'failed' && !marks) setMarks(new Map());
  const [original, setOriginal] = useState<ReadonlySet<number>>(new Set());
  // The book's wiki, loaded once for every part (it used to be loaded by each part): its
  // names are marked in the text. `undefined` until it is in; the last one is kept while it
  // reloads so the text doesn't lay out again without the marks.
  const wikiQ = useAsync(() => (place ? getWiki(place.user, place.novelId) : Promise.resolve(null)), [place?.user, place?.novelId, app.aiRev]);
  const [wiki, setWiki] = useState<Wiki | null | undefined>(place ? undefined : null);
  const wikiNow = wikiQ.status === 'ready' ? wikiQ.data : wikiQ.status === 'failed' ? null : wiki;
  if (wikiNow !== wiki) setWiki(wikiNow);
  // The names to find, made once per language read (the regex over every name is costly).
  const termsFor = useMemo(() => {
    const byLang = new Map<string, WikiTerms>();
    return (l: string) => {
      let terms = byLang.get(l);
      if (!terms) byLang.set(l, (terms = wikiTerms(wiki ?? null, l)));
      return terms;
    };
  }, [wiki]);
  /** The wiki entry tapped in a chapter, with that chapter's view of the wiki. */
  const [wikiPop, setWikiPop] = useState<{ wiki: Wiki; entry: WikiEntry; lang: string; at: number; word?: string } | null>(null);
  const showOriginal = (i: number, on: boolean) => setOriginal(o => {
    const next = new Set(o);
    if (on) next.add(i); else next.delete(i);
    return next;
  });
  /** The AI version chapter `i` shows: one in the reading language (the chosen style first), else none. */
  const versionOf = (i: number): AiMark | null => {
    const list = marks?.get(i)?.filter(m => m.lang === viewLang);
    if (!list?.length) return null;
    return list.find(m => ai && styleOf(m.style) === ai.style) ?? list[0];
  };
  /**
   * This book's chapters being translated now (the queue's and the reader's), by index.
   * One being translated into the reading language shows its raw text with each
   * paragraph replaced by its translation as the part it is in comes back.
   */
  const [running, setRunning] = useState<ReadonlyMap<number, LiveWatch>>(new Map());
  const aiRunning = useRef(false);
  /** Bumped per chapter each time it gets a new AI text, so its part loads it again. */
  const [aiRev, setAiRev] = useState<Record<number, number>>({});
  // The wiki changed the translated text (a merge, an edited name): each part loads it again.
  const textRev = useRef(app.textRev);
  useEffect(() => {
    if (textRev.current === app.textRev) return;
    textRev.current = app.textRev;
    setAiRev(r => { const o = { ...r }; book.sections.forEach((_, i) => { o[i] = (o[i] ?? 0) + 1; }); return o; });
  }, [app.textRev, book.sections]);
  const aiLangName = (l: string) => AI_LANGS.find(x => x.code === l)?.native ?? l;
  const aiFail = (e: unknown) => {
    console.error(e);
    if (e instanceof AiFailure) {
      const detail = e.key === 'ai.err.http' || e.key === 'ai.err.generic' ? ` ${aiErrorDetail(e.message)}` : '';
      app.showToast(t(e.key) + detail);
    } else app.showToast(`${t('ai.err.generic')} ${String(e)}`);
  };
  const asChoice = (tr: Translation): AiChoice | null =>
    AI_LANGS.some(l => l.code === tr.lang) ? { lang: tr.lang as AiLang, style: tr.style, dict: tr.dict } : null;
  /** What "translate this chapter" in a chapter uses: into the reading language, in the last style. */
  const lastChoice = (): AiChoice => {
    const into = AI_LANGS.find(x => x.code === viewLang)?.code ?? ai?.lang ?? (lang === 'vi' ? 'en' : 'vi');
    return { lang: into, style: ai?.style ?? DEFAULT_STYLE, dict: ai?.dict ?? true };
  };

  /** One chapter now, made fresh even when it had this version: a loader over the text, then the AI version in its place. */
  const translateChapter = async (tr: Translation, at = index) => {
    const c = asChoice(tr);
    if (!c) return;
    if (!place) { app.showToast(t('ai.needsImport')); return; }
    if (aiRunning.current) { app.showToast(t('ai.busyChapter')); return; }
    aiRunning.current = true;
    if (lay.isPhone) setTools(null);
    // Its progress shows on the pipeline button; the paragraphs come in place as they are translated.
    const novelId = place.novelId;
    try {
      await aiTranslateChapter(place.user, novelId, at, c, true);
      setAi({ ...c, view: c.lang });
      showOriginal(at, false);
      setMarksRev(n => n + 1);
      setAiRev(r => ({ ...r, [at]: (r[at] ?? 0) + 1 }));
      // The reader went on meanwhile: the new version shows in place, without moving the page.
      app.showToast(t('ai.chapterReady', { name: sectionName(book.sections[at], at, book.sections.length) }));
    } catch (e) {
      aiFail(e);
    } finally {
      aiRunning.current = false;
    }
  };

  /** This chapter and the ones after it, in the background queue. */
  const translateFrom = async (tr: Translation) => {
    const c = asChoice(tr);
    if (!c) return;
    if (!place) { app.showToast(t('ai.needsImport')); return; }
    try {
      const r = await aiTranslateBook(place.user, place.novelId, index, c, uiLang);
      const vars = { n: r.queued, lang: aiLangName(c.lang), style: t(`tr.style.${c.style}`) };
      app.showToast(t(r.queued === 0 ? 'ai.nothing' : r.mode === 'rewrite' ? 'ai.queuedRewrite' : 'ai.queued', vars));
      setAi({ ...c, view: viewLang });
    } catch (e) {
      aiFail(e);
    }
  };
  /**
   * Paragraphs selected in a chapter and translated at once, by chapter: each one's
   * place in the list the chapter shows, with its translation (null while it comes).
   * Kept for the version the chapter showed (`tag`) and its text (`rev`): another
   * version, or a new text for the chapter, drops them.
   */
  const [passages, setPassages] = useState<Record<number, { tag: string; rev: number; at: ReadonlyMap<number, string | null> }>>({});
  /** What chapter `i` shows: its AI version (the one sent to) or the raw text. */
  const shownOf = (i: number) => {
    const v = versionOf(i);
    return v && !original.has(i) && !liveOf(i) ? v : null;
  };
  const passageTag = (i: number) => {
    const v = shownOf(i);
    return v ? `${v.lang}.${styleOf(v.style)}` : 'raw';
  };
  const editPassage = (i: number, tag: string, rev: number, edit: (at: Map<number, string | null>) => void) => setPassages(s => {
    const was = s[i];
    const at = new Map(was && was.tag === tag && was.rev === rev ? was.at : []);
    edit(at);
    return { ...s, [i]: { tag, rev, at } };
  });
  /**
   * Translates paragraphs `shown` of chapter `i` (their places in what it shows) right
   * away, whole, from the original: into the version shown, else the reading language
   * in the last style. Each shows in place as soon as it is back; a chapter with that
   * AI version keeps them, one without only shows them.
   */
  const translatePassage = async (i: number, shown: number[]) => {
    if (!place || !shown.length) return;
    const v = shownOf(i);
    const c: AiChoice = v ? { lang: v.lang, style: styleOf(v.style), dict: ai?.dict ?? true } : lastChoice();
    const tag = passageTag(i);
    const rev = aiRev[i] ?? 0;
    // Already on its way.
    const busy = passages[i];
    if (busy && busy.tag === tag && busy.rev === rev && shown.every(k => busy.at.has(k) && busy.at.get(k) === null)) return;
    editPassage(i, tag, rev, at => shown.forEach(k => at.set(k, null)));
    try {
      const r = await aiTranslatePassage(place.user, place.novelId, i, c, shown, !!v);
      editPassage(i, tag, rev, at => shown.forEach((k, n) => {
        const text = r.paragraphs[n];
        if (text?.trim()) at.set(k, text); else at.delete(k);
      }));
      if (!r.saved) app.showToast(t('reader.passageTemp', { lang: aiLangName(c.lang) }));
    } catch (e) {
      editPassage(i, tag, rev, at => shown.forEach(k => { if (at.get(k) === null) at.delete(k); }));
      aiFail(e);
    }
  };
  const total = book.sections.length;
  const meta = book.sections[index];
  // Leaving the reader frees the file and every cached section.
  useEffect(() => () => { closeLocalBook(book.id).catch(console.error); }, [book.id]);

  // Where to land once part `target` has rendered: `progress` through it (library books
  // resume where they were left; a jump starts at the top).
  const landing = useRef<{ target: number; progress: number } | null>({ target: start, progress: place?.progress ?? 0 });

  // What the reader is looking at: the element (paragraph, picture, heading) at the top of
  // the view in part `i`, and where it was. Whatever changes size above it (a part added,
  // a part loading its text, a picture, a new font size), the page is moved by the same
  // amount so that element stays put; only the reader's own scrolling moves the text.
  // `frac` (how far into the part) is the fallback when the part's text was replaced.
  const anchor = useRef<{ i: number; node: HTMLElement; top: number; frac: number } | null>(null);
  // The scroll position the reader set itself, so its own scroll events aren't taken for the reader's.
  const selfTop = useRef(-1);
  // Heights of the parts dropped above the view: a spacer of that height takes their place,
  // so dropping them never moves the page (and the browser never has to clamp it).
  const dropped = useRef(new Map<number, number>());
  // Parts added above the one read: they lay out from their end up (see BookPart `fromEnd`).
  const above = useRef(new Set<number>());
  const partEl = (i: number) => scrollRef.current?.querySelector<HTMLElement>(`[data-part="${i}"]`) ?? null;

  /**
   * The part under the header and how far through it, as the bar shows it. Only parts
   * whose text is in count: a chapter still loading above the one being read (scrolled
   * up to its top quickly) is a placeholder, and taking it for the place read would
   * anchor the page to it and, once its text came in, land at its start instead of
   * staying where the reader was (and save that chapter as the reading place).
   */
  const measure = () => {
    const el = scrollRef.current;
    if (!el) return null;
    const parts = el.querySelectorAll<HTMLElement>('[data-part][data-ready]');
    let part: HTMLElement | undefined;
    for (const p of parts) {
      if (!part || p.offsetTop <= el.scrollTop + chromeH + 1) part = p;
      else break;
    }
    if (!part) return null;
    const top = part.offsetTop, h = part.offsetHeight;
    const progress = Math.min(1, Math.max(0, (el.scrollTop - top) / Math.max(1, h - el.clientHeight)));
    return { i: Number(part.dataset.part), el: part, top, h, progress };
  };

  /** Remembers the element at the top of the view as the one to keep in place. */
  const reAnchor = () => {
    const el = scrollRef.current, m = measure();
    if (!el || !m) return;
    const y = el.scrollTop + chromeH;
    // The part's children are in order; the first one not yet scrolled past.
    const kids = m.el.children;
    let lo = 0, hi = kids.length - 1, node: HTMLElement | null = null;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1, k = kids[mid] as HTMLElement;
      if (k.offsetTop + k.offsetHeight > y) { node = k; hi = mid - 1; } else lo = mid + 1;
    }
    // Past its last line (its bottom margin): the part itself.
    node ??= m.el;
    anchor.current = { i: m.i, node, top: node.offsetTop, frac: (el.scrollTop - m.top) / Math.max(1, m.h) };
  };

  const scrollTo = (el: HTMLElement, top: number) => {
    el.scrollTop = top;
    selfTop.current = el.scrollTop;
  };

  /**
   * Moves the page by however much the anchored element moved since it was remembered.
   * `scrolled`: the reader scrolled meanwhile, which a replaced text must not undo.
   */
  const keep = (scrolled = false) => {
    const el = scrollRef.current, a = anchor.current;
    const part = a && partEl(a.i);
    if (!el || !a || !part) return;
    if (a.node.isConnected && (a.node === part || a.node.parentElement === part)) {
      const moved = a.node.offsetTop - a.top;
      if (moved !== 0) scrollTo(el, el.scrollTop + moved);
      a.top = a.node.offsetTop;
      return;
    }
    if (scrolled) return;
    // The part's text was replaced (loading, another version): the same share of it.
    const top = part.offsetTop + a.frac * part.offsetHeight;
    if (Math.abs(el.scrollTop - top) > 1) scrollTo(el, top);
    if (part.dataset.ready) reAnchor();
  };

  /** Adds the next part when the reader is nearly through the last one, the previous one near the top. */
  const grow = () => {
    const el = scrollRef.current;
    if (!el || landing.current) return;
    const [a, b] = spanRef.current;
    let next: [number, number] | null = null;
    const first = partEl(a);
    const most = app.lowEnd ? MAX_PARTS_LOW_END : MAX_PARTS;
    if (b < total - 1 && partEl(b)?.dataset.ready && nearEnd.current.bottom) {
      next = [Math.max(a, b + 2 - most), b + 1];
      // The parts dropped above leave their height behind.
      for (let i = a; i < next[0]; i++) {
        const cur = partEl(i), after = partEl(i + 1);
        if (cur && after) dropped.current.set(i, after.offsetTop - cur.offsetTop);
      }
    } else if (a > 0 && first?.dataset.ready && nearEnd.current.top) {
      next = [a - 1, Math.min(b, a - 2 + most)];
      above.current.add(a - 1);
    }
    if (next) {
      spanRef.current = next;
      setSpan(next);
    }
  };

  const onPartReady = useStable((i: number) => {
    const el = scrollRef.current, l = landing.current, part = partEl(i);
    if (el && l && l.target === i && part) {
      landing.current = null;
      scrollTo(el, part.offsetTop + l.progress * Math.max(0, part.offsetHeight - el.clientHeight));
      reAnchor();
      readPct.set(l.progress);
      save(i, l.progress);
    }
    grow();
  });

  /** Opens part `i` on its own, at its top (chapter list). */
  const jump = (i: number) => {
    landing.current = { target: i, progress: 0 };
    anchor.current = null;
    dropped.current.clear();
    above.current.clear();
    spanRef.current = [i, i];
    setSpan([i, i]);
    setIndex(i);
    setGen(g => g + 1);
  };

  /** Goes to chapter `w` being translated, read in its language (the pipeline panel's "open in the reader"). */
  const goToLive = (w: LiveWatch) => {
    const into = AI_LANGS.find(x => x.code === w.lang)?.code;
    if (into && viewLang !== into) setAi({ lang: into, style: styleOf(w.style), dict: ai?.dict ?? true, view: into });
    if (w.index !== index) jump(w.index);
  };
  const goToLiveRef = useRef(goToLive);
  goToLiveRef.current = goToLive;
  useEffect(() => (place ? onWatchLive(place.novelId, w => goToLiveRef.current(w)) : undefined), [place?.novelId]);
  // Opened from the pipeline panel on a chapter being translated.
  useEffect(() => { if (liveStart) goToLive(liveStart); }, []); // eslint-disable-line react-hooks/exhaustive-deps

  // Which chapters are being translated, read again each time a translation moves; one
  // that is done shows its saved version in place of the parts.
  const runningRef = useRef(running);
  useEffect(() => {
    if (!place) return;
    let gone = false;
    const load = () => {
      getAiStatus(place.user).then(s => {
        if (gone || !s) return;
        const next = new Map<number, LiveWatch>();
        const add = (c: { novelId: number; index: number; lang: string; style: string }) => {
          if (c.novelId === place.novelId) next.set(c.index, { index: c.index, lang: c.lang, style: c.style });
        };
        if (s.live) add(s.live);
        s.chapters.filter(c => !c.error && !c.stopped).forEach(add);
        const prev = runningRef.current;
        const over = [...prev.keys()].filter(i => !next.has(i));
        const same = over.length === 0 && next.size === prev.size
          && [...next].every(([i, w]) => prev.get(i)?.lang === w.lang && prev.get(i)?.style === w.style);
        if (same) return;
        runningRef.current = next;
        setRunning(next);
        if (over.length) {
          setMarksRev(n => n + 1);
          setAiRev(r => { const o = { ...r }; for (const i of over) o[i] = (o[i] ?? 0) + 1; return o; });
        }
      }).catch(e => console.warn(e));
    };
    load();
    const stop = onAiMoved(load, 600);
    return () => { gone = true; stop(); };
  }, [place?.user, place?.novelId]);
  /** The chapter `i` read as it is translated into the reading language, when it is and has no version in it yet. */
  const liveOf = (i: number) => {
    const w = running.get(i);
    return w && place && w.lang === viewLang && !versionOf(i) ? { user: place.user, novelId: place.novelId, watch: w } : null;
  };

  // Every change to the parts on screen is made up for before it is painted.
  const onLayout = useRef(() => {});
  onLayout.current = () => { if (!landing.current) keep(); };
  const partLayout = useCallback(() => onLayout.current(), []);
  useLayoutEffect(() => onLayout.current());

  // Watches the content's height once; the callback reads the latest render's helpers.
  const contentRef = useRef<HTMLDivElement>(null);
  /**
   * The text last selected in a chapter: the part and the whole paragraphs it touches.
   * Nothing is done with it until "Translate / rewrite the selection" in the AI tab
   * (`translatePassage`). It outlives the selection itself (a tap on a button clears that
   * first) and goes when a new selection starts in the chapter, or once it is used.
   * Library books only.
   */
  const [picked, setPicked] = useState<{ text: string; at: number; paras: number[] } | null>(null);
  useEffect(() => {
    if (!place) return;
    /** The part and the paragraphs (their `data-i`) the selection touches, within the part it starts in. */
    const read = () => {
      const sel = window.getSelection();
      const text = sel?.toString().replace(/\s+/g, ' ').trim() ?? '';
      if (!sel || sel.isCollapsed || !text || !sel.rangeCount) return null;
      const node = sel.anchorNode instanceof Element ? sel.anchorNode : sel.anchorNode?.parentElement;
      const part = node?.closest<HTMLElement>('[data-part]');
      if (!part || !contentRef.current?.contains(part)) return null;
      const range = sel.getRangeAt(0);
      const paras = [...part.querySelectorAll<HTMLElement>('p[data-i]')]
        .filter(p => range.intersectsNode(p))
        .map(p => Number(p.dataset.i));
      return paras.length ? { text, paras, at: Number(part.getAttribute('data-part')) } : null;
    };
    const onSel = () => {
      const r = read();
      if (r) setPicked(p => p && p.at === r.at && p.text === r.text && p.paras.join() === r.paras.join() ? p : r);
    };
    // A press on the text with nothing selected: a new selection (or none) starts.
    const onDown = (e: Event) => {
      if (window.getSelection()?.toString()) return;
      if (e.target instanceof Node && contentRef.current?.contains(e.target)) setPicked(null);
    };
    document.addEventListener('selectionchange', onSel);
    document.addEventListener('pointerdown', onDown, true);
    return () => {
      document.removeEventListener('selectionchange', onSel);
      document.removeEventListener('pointerdown', onDown, true);
    };
  }, [place?.novelId]);
  /** Translates (or, for a book already in that language, rewrites) the paragraphs picked. */
  const translatePicked = () => {
    if (!picked) return;
    const { at, paras } = picked;
    setPicked(null);
    window.getSelection()?.removeAllRanges();
    // On a phone the sheet would hide the paragraphs coming back.
    if (lay.isPhone) setTools(null);
    void translatePassage(at, paras);
  };
  // The markers before the first part and after the last: crossing into NEAR_END screens of
  // the view asks for the next part. A part that comes in moves its marker, and `onPartReady`
  // checks again, so a reader at the end of a short part still gets the one after.
  // What the observer last said about each marker. Measuring again in `grow` could disagree
  // with it at the edge (exactly NEAR_END away), and the observer doesn't call again while
  // the marker stays in: the next part never came and the loader spun for good.
  const nearEnd = useRef({ top: false, bottom: false });
  const topEnd = useRef<HTMLDivElement>(null);
  const bottomEnd = useRef<HTMLDivElement>(null);
  const growRef = useRef(() => {});
  growRef.current = () => grow();
  useEffect(() => {
    const root = scrollRef.current;
    if (!root || !topEnd.current || !bottomEnd.current) return;
    const io = new IntersectionObserver(es => {
      for (const e of es) nearEnd.current[e.target === topEnd.current ? 'top' : 'bottom'] = e.isIntersecting;
      if (es.some(e => e.isIntersecting)) growRef.current();
    },
      { root, rootMargin: `${NEAR_END * 100}% 0px ${NEAR_END * 100}% 0px` });
    io.observe(topEnd.current);
    io.observe(bottomEnd.current);
    return () => io.disconnect();
  }, []);
  const onResize = useRef(() => {});
  onResize.current = () => { if (!landing.current) keep(); grow(); };
  useEffect(() => {
    const content = contentRef.current;
    if (!content) return;
    return observeResize(content, () => onResize.current());
  }, []);


  // Library books remember the part and how far into it you scrolled. Saves are
  // batched while scrolling and flushed when you leave.
  const pending = useRef<{ index: number; progress: number } | null>(null);
  const saveTimer = useRef<number | undefined>(undefined);
  const flush = () => {
    window.clearTimeout(saveTimer.current);
    const p = pending.current;
    pending.current = null;
    if (place && p) {
      saveLibraryProgress(place.user, place.novelId, p.index, p.progress).catch(console.error);
      markRead(p.index);
    }
  };
  const save = (index: number, progress: number) => {
    if (!place) return;
    pending.current = { index, progress };
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(flush, 600);
  };
  // Continue (bottom bar / sidebar) reopens the library book read last. It re-renders the
  // whole app, so it is told when the book opens and then with the saved place (once the
  // scroll stops), not on each chapter change while scrolling.
  const marked = useRef(-1);
  const markRead = (i: number) => {
    if (!place || marked.current === i) return;
    marked.current = i;
    app.markLocalRead({ user: place.user, novelId: place.novelId, title: book.title ?? t('book.untitled'), index: i, total });
  };
  useEffect(() => markRead(start), []); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => flush(), []);

  // The bar shows how far into the part at the top. Scroll events come faster than
  // frames on phones, and each one used to re-render the reader with every paragraph
  // on screen (a long PDF part holds hundreds); now the reading is taken once a frame.
  const scrollFrame = useRef(0);
  const onScrollFrame = useRef(() => {});
  onScrollFrame.current = () => {
    scrollFrame.current = 0;
    const el = scrollRef.current;
    if (!el || landing.current) return;
    // Whether the reader scrolled, or only the reader's own corrections moved the page.
    const scrolled = el.scrollTop !== selfTop.current;
    keep(scrolled);
    if (scrolled || !anchor.current) reAnchor();
    const m = measure();
    if (!m) return;
    if (m.i !== index) setIndex(m.i);
    // Only the bar and the saved place follow the scroll; the reader re-renders when the
    // chapter at the top changes. New parts come from the end markers (`grow`).
    readPct.set(m.progress);
    save(m.i, m.progress);
  };
  const onScroll = (e: React.UIEvent<HTMLDivElement>) => {
    immersive.onScroll(e.currentTarget);
    if (!scrollFrame.current) scrollFrame.current = requestAnimationFrame(() => onScrollFrame.current());
  };
  useEffect(() => () => cancelAnimationFrame(scrollFrame.current), []);
  const importing = useImportStatus();
  const importHere = async () => {
    if (!path || importing) return;
    try {
      const user = app.libKey;
      const saved = await trackImport(onProgress => importBookPath(user, path, onProgress));
      if (!saved) return;
      runOcr(user);
      // Chapters are the file's sections, so the place carries over as is.
      const m = measure();
      await saveLibraryProgress(user, saved.novelId, m?.i ?? index, m?.progress ?? 0);
      const opened = await openLibraryBook(user, saved.novelId);
      app.showToast(t('library.imported', { title: saved.title }));
      app.back();
      app.push({ s: 'book', book: opened.book, place: opened.place });
    } catch (e) {
      console.error(e);
      app.showToast(`${t('library.importFailed')} ${String(e)}`);
    }
  };


  const name = sectionName(meta, index, total);
  const accent = night ? 'var(--color-accent-400)' : 'var(--color-accent-700)';
  // Kept the same across renders, so a part re-renders only when what it shows changes
  // (not when the chapter in the header does, or another part comes in).
  const onShowOriginalAt = useStable(showOriginal);
  const onWikiAt = useStable((i: number, wiki: Wiki, entry: WikiEntry, l: string, word: string) => setWikiPop({ wiki, entry, lang: l, at: i, word }));
  const onTranslateAt = useStable((i: number) => {
    const v = versionOf(i);
    const c = v && !original.has(i) ? { lang: v.lang, style: styleOf(v.style), dict: ai?.dict ?? true } : lastChoice();
    void translateChapter(c, i);
  });
  const partStyle = useMemo<PartStyle>(() => ({
    accent, headingSize: lay.readerH, gap: GAP_PX[p.gap], fontSize: p.fontSize, lineH: p.lineH, align: p.align,
  }), [accent, lay.readerH, p.gap, p.fontSize, p.lineH, p.align]);

  return (
    <div className="screen" style={{ overflow: 'hidden', background: theme.bg, color: theme.fg, ...withRgbVars(theme.vars) }}>
      {/* On wide screens the open tools panel sits beside the text instead of over it. */}
      <div style={{ position: 'absolute', top: 0, bottom: 0, left: 0, right: lay.wide && tools ? lay.toolsW : 0, display: 'flex', flexDirection: 'column', transition: 'right .28s ease' }}>
      <ReaderChrome hidden={immersive.hidden} theme={app.lowEnd ? { ...theme, still: true } : theme} readPct={readPct} line={line} onHeight={setChromeH}>
        <button className="icon-btn icon-btn--plain" aria-label={t('common.back')} onClick={app.back}><ChevronLeftIcon size={22} /></button>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontSize: 11, fontWeight: 700, letterSpacing: '.06em', textTransform: 'uppercase', opacity: .65, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>{book.title ?? t('book.untitled')}</div>
          <div className="display" style={{ fontSize: 16, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
            {name}{meta?.number != null && !lay.isPhone && <span style={{ opacity: .55, fontSize: 13 }}> · {index + 1}/{total}</span>}
          </div>
        </div>
        {path && !place && (
          <button onClick={importHere} disabled={!!importing} aria-label={t('book.importAria')} title={t('book.importAria')}
            style={{ height: 38, padding: '0 14px', display: 'inline-flex', alignItems: 'center', gap: 6, borderRadius: 999, border: 'none', background: 'var(--color-accent)', color: 'var(--color-bg)', font: 'inherit', fontSize: 12, fontWeight: 700, cursor: importing ? 'default' : 'pointer', flex: '0 0 auto', whiteSpace: 'nowrap' }}>
            {importing ? <Spinner size={13} /> : <DownloadIcon size={15} />}
            {importing?.total ? `${importing.done}/${importing.total}` : t('book.import')}
          </button>
        )}
        {known && place && (
          <button onClick={e => setLangMenu(e.currentTarget.getBoundingClientRect())} aria-haspopup="menu" aria-expanded={!!langMenu}
            aria-label={t('reader.viewLang')} title={t('reader.viewLang')}
            style={{ height: 34, padding: '0 12px', borderRadius: 999, border: `2px solid ${line}`, background: 'none', color: theme.fg, font: 'inherit', fontSize: 12, fontWeight: 700, cursor: 'pointer' }}>
            {viewLang === 'raw' ? t('reader.raw').toUpperCase() : viewLang.toUpperCase()}
          </button>
        )}
        {place && (
          <button className="icon-btn icon-btn--plain" aria-label={t('reader.wiki')} title={t('reader.wiki')}
            onClick={() => app.push({ s: 'bookWiki', novelId: place.novelId, title: book.title ?? t('book.untitled'), lang: viewLang })}>
            <BookOpenIcon size={21} />
          </button>
        )}
        {total > 1 && (
          <button className="icon-btn icon-btn--plain" aria-label={t('book.tocAria')} title={t('book.tocAria')} onClick={() => setToc(true)}><ListIcon size={22} /></button>
        )}
        <button className="icon-btn icon-btn--plain" aria-pressed={full} aria-label={t(full ? 'reader.exitFullscreen' : 'reader.fullscreen')}
          title={t(full ? 'reader.exitFullscreen' : 'reader.fullscreen')} onClick={toggleFull}>
          {full ? <MinimizeIcon size={20} /> : <MaximizeIcon size={20} />}
        </button>
        <button className="icon-btn icon-btn--accent" aria-label={t('reader.tools')} onClick={() => setTools(o => (lay.wide && o ? null : 'reading'))}><SlidersIcon /></button>
      </ReaderChrome>

      <div ref={scrollRef} className="nx-scroll" onScroll={onScroll} onClick={immersive.onTap}
        style={{ position: 'relative', flex: 1, overflowY: 'auto', overflowAnchor: 'none', padding: `${chromeH + lay.readerPadTop}px ${MARGIN_PCT[p.margin]}% 40px`, fontFamily: p.font === 'theme' ? theme.font : READER_FONTS[p.font] }}>
        <div ref={contentRef} style={{ maxWidth: lay.readerMax, margin: '0 auto' }}>
          {/* Stands in for the parts dropped above, at their height. */}
          <DroppedParts height={[...dropped.current].reduce((sum, [i, h]) => (i < span[0] ? sum + h : sum), 0)} />
          <div ref={topEnd} aria-hidden data-end="top" />
          {Array.from({ length: span[1] - span[0] + 1 }, (_, k) => span[0] + k).map(i => (
            <BookPart key={`${gen}-${i}`} bookId={book.id} index={i} meta={book.sections[i]} name={sectionName(book.sections[i], i, total)}
              fix={fix} st={partStyle} color={theme.fg} onReady={onPartReady} onLayout={partLayout} lastH={dropped.current.get(i)}
              marksReady={!!marks} lang={lang} rev={aiRev[i] ?? 0} viewLang={viewLang}
              ai={(() => {
                const v = versionOf(i);
                return v && place ? { user: place.user, novelId: place.novelId, lang: v.lang, style: styleOf(v.style), others: (marks?.get(i)?.length ?? 1) - 1 } : null;
              })()}
              original={original.has(i)} onShowOriginal={onShowOriginalAt}
              passage={(() => {
                const p = passages[i];
                return p && p.tag === passageTag(i) && p.rev === (aiRev[i] ?? 0) && p.at.size ? p.at : undefined;
              })()}
              live={liveOf(i)}
              wiki={wiki} termsFor={termsFor} eager={landing.current?.target === i} fromEnd={above.current.has(i)}
              onWiki={onWikiAt}
              onTranslate={place && (versionOf(i) || !rawIsView) ? onTranslateAt : undefined} />
          ))}
          <div ref={bottomEnd} aria-hidden data-end="bottom" />
          {/* Scrolled past the last part before the next one is in: a loader where it goes. */}
          {span[1] < total - 1 && (
            <div role="status" data-next-loading style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 10, padding: '24px 0', opacity: .6 }}><Spinner size={16} /></div>
          )}
        </div>
      </div>
      <ReaderStatusBar theme={theme}>
      </ReaderStatusBar>

      </div>

      {langMenu && (
        <div onClick={() => setLangMenu(null)} style={{ position: 'fixed', top: 0, right: 0, bottom: 0, left: 0, zIndex: 40 }}>
          <div role="menu" aria-label={t('reader.viewLang')} onClick={e => e.stopPropagation()} className="glass"
            style={{ position: 'fixed', top: langMenu.bottom + 6, right: Math.max(8, window.innerWidth - langMenu.right), minWidth: 190, padding: 6, borderRadius: 16, background: 'var(--glass-bg-strong)', border: '1px solid var(--glass-edge)', color: 'var(--color-text)', boxShadow: 'var(--glass-shadow)' }}>
            {viewLangs.map(l => (
              <button key={l} role="menuitemradio" aria-checked={l === viewLang} onClick={() => pickView(l)}
                style={{ display: 'flex', width: '100%', alignItems: 'center', justifyContent: 'space-between', gap: 12, padding: '10px 12px', border: 'none', borderRadius: 10, background: l === viewLang ? mix('var(--color-accent)', 16) : 'none', color: 'inherit', font: 'inherit', fontSize: 14, fontWeight: l === viewLang ? 700 : 500, cursor: 'pointer', textAlign: 'left' }}>
                <span>{l === 'raw' ? t('reader.raw') : langLabel(l)}</span>
                <span style={{ fontSize: 11, opacity: .6 }}>{l === 'raw' ? t('reader.rawSub') : t('reader.viewAi')}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {wikiPop && place && (
        <WikiPopup key={wikiPop.entry.uid} wiki={wikiPop.wiki} entry={wikiPop.entry} lang={wikiPop.lang}
          word={wikiPop.word}
          onPick={e => setWikiPop(w => w && { ...w, entry: e, word: undefined })} onClose={() => setWikiPop(null)}
          novelId={place.novelId} onMerged={() => {
            // The merge wrote the kept name into the translated chapters: each part loads its text again.
            app.reloadText();
            app.reloadAi();
          }}
          onOpenWiki={() => { setWikiPop(null); app.push({ s: 'bookWiki', novelId: place.novelId, title: book.title ?? t('book.untitled'), lang: wikiPop.lang }); }} />
      )}

      {toc && <ChapterSheet sections={book.sections} current={index} marks={marks ?? undefined} onPick={jump} onClose={() => setToc(false)} />}

      {tools && (
        <ReaderTools key={tools} initialTab={tools} glossary={NO_GLOSSARY} lang={lang} rulesLang={rulesLang} rules={rules} onRulesChange={changeRules}
          onClose={() => setTools(null)} onTranslate={tr => void translateChapter(tr)}
          onTranslateFrom={place ? translateFrom : undefined} aiLangs={[...AI_LANGS]} aiHint={t('ai.hint')}
          aiBook={place ? { user: place.user, novelId: place.novelId } : undefined}
          picked={place ? (picked ? { text: picked.text, paras: picked.paras.length } : null) : undefined} onPicked={translatePicked} />
      )}
    </div>
  );
}

/**
 * Stands in for the parts dropped above, at their height. Scrolled into before the part
 * there comes back, it shows a loader in the middle of the screen.
 */
function DroppedParts({ height }: { height: number }) {
  return (
    <div aria-hidden style={{ height }}>
      {height > 0 && <div data-dropped-loading className="is-sticky" style={{ top: '50%', display: 'flex', justifyContent: 'center', opacity: .6 }}><Spinner size={16} /></div>}
    </div>
  );
}

/**
 * Whether a chapter's first line only repeats the heading shown above it (its title or
 * name, as is). Nothing is guessed from the words: no "Chương 12" patterns.
 */
function repeatsHeading(line: string, names: (string | null | undefined)[]) {
  const norm = (x: string) => x.normalize('NFC').trim().replace(/\s+/g, ' ').toLocaleLowerCase();
  const l = norm(line);
  return !!l && names.some(n => !!n && norm(n) === l);
}

type PartStyle = {
  accent: string; headingSize: number | string; gap: number; fontSize: number; lineH: number;
  align: CSSProperties['textAlign'];
};

/**
 * One part of the book in the long scroll: its heading, then its text. Marked `data-ready` once its content is in, so the reader knows the
 * height is real before adding the next part.
 */
const BookPart = memo(BookPartView, (a, b) => {
  for (const k of Object.keys(b) as (keyof PartProps)[]) {
    if (a[k] === b[k]) continue;
    // Made fresh on each render of the reader; equal by what they hold.
    if ((k === 'ai' || k === 'live') && JSON.stringify(a[k]) === JSON.stringify(b[k])) continue;
    return false;
  }
  return true;
});

type PartProps = Parameters<typeof BookPartView>[0];

function BookPartView({ bookId, index, meta, name, fix, st, color, onReady, onLayout, lastH, marksReady, lang, rev, viewLang, ai, original, onShowOriginal, onTranslate, wiki, termsFor, eager, fromEnd, onWiki, live, passage }: {
  bookId: number; index: number; meta: LocalSectionMeta | undefined; name: string;
  fix: (s: string) => string; st: PartStyle; color: string;
  onReady: (index: number) => void;
  /** Called after each change to the part is laid out, before it is painted. */
  onLayout: () => void;
  /** Its height when it was last on screen: kept while its text loads again. */
  lastH: number | undefined;
  /** Whether the AI marks are in: until then the part waits, so it doesn't show the original first. */
  marksReady: boolean;
  /** The book's language: a version in it is a rewrite. */
  lang: string;
  /** Goes up when this chapter got a new AI text. */
  rev: number;
  /** The language picked to read in; a chapter without a version in it offers to translate. */
  viewLang: string;
  /** This chapter's AI version to show (`others`: how many more it has); null when it has none. */
  ai: { user: string; novelId: number; lang: AiLang; style: AiChoice['style']; others: number } | null;
  /** The reader asked for the original of this chapter. */
  original: boolean;
  onShowOriginal: (index: number, on: boolean) => void;
  /** Translates this chapter (again, when it has a version); library books only. */
  onTranslate?: (index: number) => void;
  /** The book's wiki, whose names are marked in the text; null when none, undefined while it loads. */
  wiki: Wiki | null | undefined;
  /** The wiki's names to find, in the language the text is in. */
  termsFor: (lang: string) => WikiTerms;
  /** Lay out the whole text at once: the part the reader opens at, to land in it right away. */
  eager: boolean;
  /**
   * Added above the part being read: lay out its last paragraphs first, then the ones before.
   * The page is kept still on the part below, so laid out top-down every new batch pushed
   * the text already shown up the screen (scrolled up into it, the text jumped).
   */
  fromEnd: boolean;
  /** `word`: the word tapped in the text, as it is written there. */
  onWiki: (index: number, wiki: Wiki, entry: WikiEntry, lang: string, word: string) => void;
  /** This chapter is read live while it is translated (`watch`): the raw text, each paragraph replaced as its part comes back. */
  live: { user: string; novelId: number; watch: LiveWatch } | null;
  /** Paragraphs selected and translated at once, by their place in the list shown: the translation, or null while it comes. */
  passage?: ReadonlyMap<number, string | null>;
}) {
  const { t } = useI18n();
  const showAi = !!ai && !original && !live;
  const aiKey = live ? 'live' : showAi ? `${ai.lang}.${ai.style}` : '';
  const draft = useLiveDraft(live);
  // Goes up when the reader asks to load a failed part again.
  const [retry, setRetry] = useState(0);
  const q = useAsync(async () => {
    if (!marksReady) return new Promise<never>(() => {});
    const own = showAi ? await getAiChapter(ai.user, ai.novelId, index, ai.lang, ai.style) : null;
    if (own) return { paragraphs: own.paragraphs, title: own.title || null, isAi: true };
    return { ...(await getLocalSection(bookId, index)), title: null, isAi: false };
  }, [bookId, index, aiKey, marksReady, rev, retry]);
  // "Chương 12" above the chapter's own title; a chapter without one shows "Chương 12" once.
  const heading = (q.status === 'ready' && q.data.title) || (meta?.label ?? name);
  // The text waits for the wiki too, so it is laid out once, with the names marked.
  const loaded = q.status === 'ready' && wiki !== undefined ? q.data : null;
  // How many paragraphs are laid out: a part coming in starts empty and adds CHUNK at a
  // time while the browser is idle (below the view, or above it where the reader keeps the
  // page still), so no single frame lays out a whole chapter. Once all are in, later changes (another version, a live translation) show at once.
  const [shown, setShown] = useState(eager ? Infinity : 0);
  const count = loaded?.paragraphs.length ?? 0;
  const full = shown >= count;
  useEffect(() => {
    if (!loaded) return;
    if (full) { if (shown !== Infinity) setShown(Infinity); return; }
    return whenIdle(() => setShown(n => (n + CHUNK >= count ? Infinity : n + CHUNK)));
  }, [loaded, full, shown, count]);
  // Ready (its height is real) once every paragraph is laid out, or it failed.
  const ready = q.status === 'failed' || (!!loaded && full);
  useEffect(() => { if (ready) onReady(index); }, [ready]);
  useLayoutEffect(() => onLayout());
  // The text loaded can still be the last version's while a switch to another one loads.
  const isAi = q.status === 'ready' && q.data.isAi && !!ai;
  // The whole wiki, later chapters included: spoilers are fine, the links are what count.
  const wikiAt = wiki ?? null;
  // Names are found as the text shows them; the card speaks the reading language.
  const termsLang = isAi ? ai!.lang : 'raw';
  const cardLang = isAi ? ai!.lang : AI_LANGS.some(l => l.code === viewLang) ? viewLang : 'raw';
  const terms = useMemo(() => termsFor(termsLang), [termsFor, termsLang]);
  const langName = (l: string) => LANG_NATIVE[l] ?? l;
  // Read in a language (the raw text's own too), and this chapter has no AI version in it.
  const missing = !ai && viewLang !== 'raw';
  // The paragraphs are made again only when what they show changes, not each time the
  // reader re-renders (scrolling, the bar, an AI job's progress…).
  const onWikiRef = useRef(onWiki);
  onWikiRef.current = onWiki;
  // Read live: each paragraph back from the AI in place of the raw one; the rest stay raw, dimmed.
  const data = useMemo(() => (loaded && draft
    ? { ...loaded, paragraphs: loaded.paragraphs.map((p, i) => draft.get(i) ?? p) }
    : loaded), [loaded, draft]);
  const rawLeft = useMemo(() => {
    if (!loaded || !draft) return null;
    const left = new Set<number>();
    loaded.paragraphs.forEach((p, i) => { if (!draft.has(i) && imageKey(p) === null) left.add(i); });
    return left;
  }, [loaded, draft]);
  // Each paragraph is made once (replace rules, wiki names) and kept while more come in;
  // all are made again when what they show changes.
  const made = useMemo<ReactNode[]>(() => [], [data, rawLeft, heading, name, bookId, st.gap, st.fontSize, st.lineH, st.align, wikiAt, terms, cardLang, fix, passage, t]);
  const n = data?.paragraphs.length ?? 0;
  const from = fromEnd ? Math.max(0, n - shown) : 0;
  const upTo = fromEnd ? n : Math.min(shown, n);
  for (let i = from; i < upTo; i++) {
    if (i in made) continue;
    const para = data!.paragraphs[i];
    const key = imageKey(para);
    const over = passage?.get(i);
    const waiting = over === null;
    const text = over ?? para;
    // The chapter's own first line repeating the heading shown above.
    made[i] = (i === 0 && repeatsHeading(para, [heading, name]) ? null : key !== null ? (
      // A picture the book can't provide just disappears.
      <img key={i} src={bookImageUrl(bookId, key)} alt="" loading="lazy" decoding="async"
        onError={e => { e.currentTarget.style.display = 'none'; }}
        style={{ display: 'block', maxWidth: '100%', height: 'auto', margin: `0 auto ${st.gap}px`, borderRadius: 4 }} />
    ) : (
      <p key={i} data-i={i} data-live={rawLeft ? (rawLeft.has(i) ? 'raw' : 'done') : undefined}
        data-passage={over === undefined ? undefined : waiting ? 'waiting' : 'done'} aria-busy={waiting || undefined}
        title={waiting ? t('reader.passageBusy') : undefined}
        style={{ margin: `0 0 ${st.gap}px`, fontSize: st.fontSize, lineHeight: st.lineH, textAlign: st.align, textWrap: 'pretty', opacity: rawLeft?.has(i) || waiting ? .45 : undefined, transition: 'opacity .3s ease', animation: waiting ? 'nxpulse 1.2s ease-in-out infinite' : undefined }}>
        {wikiAt ? markWikiTerms(fix(text), terms, (e, word) => onWikiRef.current(index, wikiAt, e, cardLang, word)) : fix(text)}
      </p>
    ));
  }
  const body = useMemo(() => made.slice(from, upTo), [made, from, upTo]);
  const link: CSSProperties = { border: 'none', background: 'none', font: 'inherit', fontSize: 12, fontWeight: 700, textDecoration: 'underline', cursor: 'pointer', color: 'inherit', padding: 0 };

  return (
    // Coming back above the view at its old height: its text sits at the bottom of that
    // height while it lays out from its end up, so what shows doesn't move down.
    <section data-part={index} data-ready={ready ? 'true' : undefined}
      style={{ paddingBottom: 28, minHeight: ready ? undefined : lastH, ...(!ready && lastH && fromEnd ? { display: 'flex', flexDirection: 'column', justifyContent: 'flex-end' } : null) }}>
      {heading !== name && (
        <div style={{ fontSize: 11, fontWeight: 700, letterSpacing: '.1em', textTransform: 'uppercase', color: st.accent }}>{name}</div>
      )}
      <h2 style={{ margin: '4px 0 18px', fontSize: st.headingSize, color }}>{fix(heading)}</h2>
      {q.status !== 'failed' && !loaded && (
        <div role="status" style={{ display: 'flex', alignItems: 'center', gap: 10, opacity: .75 }}><Spinner size={16} />{t('book.loading')}</div>
      )}
      {/* The reason goes to the console; the page never shows an error string in place of the text. */}
      {q.status === 'failed' && (
        <div role="alert" style={{ display: 'flex', alignItems: 'center', gap: 12, flexWrap: 'wrap', opacity: .8 }}>
          <span>{t('book.loadFailed')}</span>
          <button onClick={() => setRetry(n => n + 1)}
            style={{ border: 'none', background: 'none', padding: 0, font: 'inherit', fontWeight: 700, textDecoration: 'underline', color: 'inherit', cursor: 'pointer' }}>
            {t('load.retry')}
          </button>
        </div>
      )}
      {loaded && !live && (onTranslate || ai) && (
        <div data-ai-mark={isAi ? `${ai!.lang}.${ai!.style}` : 'original'}
          style={{ display: 'flex', alignItems: 'center', gap: '6px 12px', flexWrap: 'wrap', fontSize: 12, marginBottom: 14 }}>
          <span style={{
            display: 'inline-flex', alignItems: 'center', gap: 5, padding: '4px 10px', borderRadius: 999, fontWeight: 700,
            background: isAi ? mix('var(--color-accent)', 18) : mix('currentColor', 8),
            color: isAi ? st.accent : 'inherit', opacity: isAi ? 1 : .75
          }}>
            {isAi && <SparklesIcon size={12} />}
            {isAi
              ? t('ai.markAi', { lang: ai!.lang === lang ? `${langName(ai!.lang)} (${t('ai.markRewrite')})` : langName(ai!.lang), style: t(`tr.style.${ai!.style}`) })
              : missing ? t('ai.missingLang', { lang: langName(viewLang) }) : t(ai || viewLang === 'raw' ? 'ai.markOriginal' : 'ai.markNone')}
          </span>
          {isAi && <button style={link} onClick={() => onShowOriginal(index, true)}>{t('ai.showOriginal')}</button>}
          {!isAi && ai && <button style={link} onClick={() => onShowOriginal(index, false)}>{t('ai.showAi')}</button>}
          {onTranslate && missing && !(viewLang === lang && lang !== 'vi') && (
            <button onClick={() => onTranslate(index)}
              style={{ display: 'inline-flex', alignItems: 'center', gap: 6, height: 30, padding: '0 12px', borderRadius: 999, border: 'none', background: st.accent, color: 'var(--color-bg)', font: 'inherit', fontSize: 12, fontWeight: 700, cursor: 'pointer' }}>
              <SparklesIcon size={13} />{t(viewLang === lang ? 'ai.rewriteInto' : 'ai.translateInto', { lang: langName(viewLang) })}
            </button>
          )}
          {onTranslate && !missing && <button style={link} onClick={() => onTranslate(index)}>{t(isAi ? 'ai.again' : 'ai.translateHere')}</button>}
        </div>
      )}
      {loaded && loaded.paragraphs.length === 0 && <p style={{ opacity: .7 }}>{t('book.empty')}</p>}
      {body}
    </section>
  );
}

/**
 * The parts of a chapter back so far while it is translated, by the position of the raw
 * block each translates; read again each time the pipeline moves. Null when not live.
 */
function useLiveDraft(live: { user: string; novelId: number; watch: LiveWatch } | null): Map<number, string> | null {
  const [draft, setDraft] = useState<Map<number, string> | null>(null);
  useEffect(() => {
    if (!live) { setDraft(null); return; }
    let gone = false;
    const w = live.watch;
    const load = async () => {
      try {
        const d = await getAiDraft(live.user, live.novelId, w.index, w.lang, w.style);
        if (gone) return;
        const m = new Map<number, string>();
        d?.positions.forEach((at, k) => { const p = d.paragraphs[k]; if (p?.trim()) m.set(at, p); });
        setDraft(m);
      } catch (e) {
        console.warn(e);
      }
    };
    void load();
    const stop = onAiMoved(() => { void load(); }, 600);
    return () => { gone = true; stop(); };
  }, [live?.user, live?.novelId, live?.watch.index, live?.watch.lang, live?.watch.style]);
  return draft;
}
