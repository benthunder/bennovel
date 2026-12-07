import { useEffect, useRef, useState } from 'react';
import { ask } from '@tauri-apps/plugin-dialog';
import { DICTIONARY, DICT_SUGGEST, TRANSLATE_STYLES } from '../data/mock';
import { CONTENT_LANG_INFO, CONTENT_LANGS, type ContentLang, type ContentLangInfo, type DictEntry, type GlossaryTerm, type ReplaceRule, type TranslateStyle } from '../data/types';
import { useI18n } from '../i18n';
import { DEFAULT_READER_PREFS, READER_FONTS, READER_THEMES, useApp, type ReaderFont, type ReaderPrefs } from '../store/AppStore';
import { AiPrefsFields } from './AiPrefsFields';
import { LowEndSwitch } from './LowEndSwitch';
import { BookIcon, SparklesIcon, XIcon } from './Icons';
import { DEFAULT_STYLE, getAiPrefs, setAiPrefs, type AiPrefs } from '../lib/ai';
import { Checkbox, Segmented, Spinner } from './ui';
import { mix } from '../lib/colorMix';
import { useLayout } from '../lib/useLayout';

export type ToolsTab = 'reading' | 'replace' | 'ai';
export interface Translation { lang: ContentLang; style: TranslateStyle; dict: boolean }

const FONT_MIN = 14, FONT_MAX = 26;
/** How much of the page width the text takes at each margin. */
const MARGIN_TEXT = { narrow: 95, normal: 90, wide: 80 };

/**
 * Reading settings and the (simulated) AI dictionary / translator.
 * Phone: bottom sheet over the chapter. Tablet and desktop: a side panel the chapter makes room for.
 */
export function ReaderTools({ glossary, lang, rulesLang, rules, onRulesChange, onClose, onTranslate, onTranslateFrom, aiLangs, aiHint, aiBook, picked, onPicked, initialTab = 'reading' }: {
  glossary: Record<string, GlossaryTerm>;
  /** Language of the text on screen; replace rules are kept per language. */
  lang: ContentLang;
  /** The language of the replace rules shown: the one read (a translation's), else the book's. */
  rulesLang?: ContentLang;
  rules: ReplaceRule[];
  onRulesChange: (rules: ReplaceRule[]) => void;
  onClose: () => void;
  onTranslate: (t: Translation) => void;
  /** Queue AI translation from this chapter to the last one; no button when left out. */
  onTranslateFrom?: (t: Translation) => Promise<void>;
  /** Target languages offered (default: every reading language). */
  aiLangs?: ContentLangInfo[];
  /** A line under the translator's title. */
  aiHint?: string;
  /** The library book: its genre and instructions for the AI are shown and kept with it. */
  aiBook?: { user: string; novelId: number };
  /**
   * The text selected in the chapter, for "translate / rewrite the selection" (its
   * whole paragraphs): null while nothing is; no such action when left out.
   */
  picked?: { text: string; paras: number } | null;
  onPicked?: () => void;
  initialTab?: ToolsTab;
}) {
  const { t } = useI18n();
  const lay = useLayout();
  const [tab, setTab] = useState<ToolsTab>(initialTab);

  return (
    <div style={{
      position: 'absolute', top: 0, right: 0, bottom: 0, left: lay.wide ? 'auto' : 0, width: lay.wide ? lay.toolsW : 'auto',
      zIndex: 50, display: 'flex', flexDirection: 'column', justifyContent: 'flex-end', color: 'var(--color-text)'
    }}>
      {lay.isPhone && <div className="scrim" onClick={onClose} />}
      <div className={`sheet${lay.wide ? ' sheet--side' : ''}`} role="dialog" aria-modal={lay.isPhone} aria-label={t('reader.tools')}>
        <div style={{ padding: `${lay.v('10px', 'calc(env(safe-area-inset-top, 0px) + 42px)', '22px')} 20px 0` }}>
          {lay.isPhone && <div className="sheet__grip" />}
          <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 14 }}>
            <Segmented value={tab} onChange={setTab} style={{ flex: 1 }} optStyle={{ padding: 10 }}
              options={[{ label: t('tools.reading'), value: 'reading' }, { label: t('tools.replace'), value: 'replace' }, { label: t('tools.ai'), value: 'ai' }]} />
            <button className="btn btn-icon btn-secondary" style={{ width: 40, height: 40 }} aria-label={t('common.close')} onClick={onClose}><XIcon size={16} /></button>
          </div>
        </div>
        <div className="nx-scroll" style={{ overflowY: 'auto', padding: '0 20px calc(env(safe-area-inset-bottom) + 30px)', display: 'flex', flexDirection: 'column', gap: 18 }}>
          {tab === 'reading' && <ReadingTab />}
          {tab === 'replace' && <ReplaceTab lang={rulesLang ?? lang} rules={rules} onChange={onRulesChange} />}
          {tab === 'ai' && <AiTab glossary={glossary} currentLang={lang} onTranslate={onTranslate} onTranslateFrom={onTranslateFrom} langs={aiLangs} hint={aiHint} book={aiBook} picked={picked} onPicked={onPicked} />}
        </div>
      </div>
    </div>
  );
}

const Label = ({ children, right }: { children: React.ReactNode; right?: React.ReactNode }) => (
  <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 13, fontWeight: 700, marginBottom: 8 }}>
    <span>{children}</span>{right !== undefined && <span className="muted">{right}</span>}
  </div>
);

function ReadingTab() {
  const { t } = useI18n();
  const app = useApp();
  const p = app.readerPrefs;
  const set = (patch: Partial<ReaderPrefs>) => app.setReaderPrefs(prev => ({ ...prev, ...patch }));
  const clampFont = (n: number) => Math.min(FONT_MAX, Math.max(FONT_MIN, n));

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 18 }}>
      <div>
        <Label right={`${p.fontSize}px`}>{t('tools.fontSize')}</Label>
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <button className="btn btn-secondary btn-icon" style={{ width: 40, height: 40, fontSize: 13, flex: 'none' }} onClick={() => set({ fontSize: clampFont(p.fontSize - 1) })}>A−</button>
          <input type="range" min={FONT_MIN} max={FONT_MAX} step={1} value={p.fontSize} aria-label={t('tools.fontSize')} onChange={e => set({ fontSize: +e.target.value })} />
          <button className="btn btn-secondary btn-icon" style={{ width: 40, height: 40, fontSize: 18, flex: 'none' }} onClick={() => set({ fontSize: clampFont(p.fontSize + 1) })}>A+</button>
        </div>
      </div>
      <div>
        <Label>{t('tools.font')}</Label>
        <div role="radiogroup" aria-label={t('tools.font')} style={{ display: 'grid', gridTemplateColumns: 'repeat(4, minmax(0, 1fr))', gap: 8 }}>
          {(['theme', 'sans', 'serif', 'mono'] as ReaderFont[]).map(f => (
            <button key={f} role="radio" aria-checked={p.font === f} data-reader-font={f} onClick={() => set({ font: f })}
              style={{
                display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 2, minWidth: 0, padding: '8px 4px', borderRadius: 14, cursor: 'pointer',
                border: `2px solid ${p.font === f ? 'var(--color-accent)' : `var(--color-border, ${mix('var(--color-text)', 14)})`}`,
                background: p.font === f ? mix('var(--color-accent)', 12) : 'none', color: 'var(--color-text)'
              }}>
              <span style={{ fontFamily: f === 'theme' ? READER_THEMES[p.theme].font ?? READER_FONTS.sans : READER_FONTS[f], fontSize: 20, lineHeight: 1.2 }}>Aă</span>
              <span style={{ fontSize: 11, fontWeight: 600 }}>{t(`font.${f}`)}</span>
            </button>
          ))}
        </div>
      </div>
      <div>
        <Label>{t('tools.background')}</Label>
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(5, minmax(0, 1fr))', gap: 8, justifyItems: 'center' }}>
          {(Object.keys(READER_THEMES) as (keyof typeof READER_THEMES)[]).map(k => (
            <button key={k} aria-pressed={p.theme === k} onClick={() => set({ theme: k })}
              style={{ display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 6, border: 'none', background: 'none', cursor: 'pointer', font: 'inherit', fontSize: 11, color: 'var(--color-text)' }}>
              <span className="display" style={{ width: 50, height: 50, borderRadius: '50%', background: READER_THEMES[k].bg, color: READER_THEMES[k].fg, display: 'grid', placeItems: 'center', fontSize: 17, boxShadow: `0 0 0 ${p.theme === k ? 3 : 0}px var(--color-accent), var(--shadow-sm)` }}>Aa</span>
              {t(`theme.${k}`)}
            </button>
          ))}
        </div>
      </div>
      <div>
        <Label right={p.lineH}>{t('tools.lineSpacing')}</Label>
        <input type="range" min={1.3} max={2.3} step={0.05} value={p.lineH} aria-label={t('tools.lineSpacing')} onChange={e => set({ lineH: +(+e.target.value).toFixed(2) })} />
      </div>
      <div>
        <Label>{t('tools.gap')}</Label>
        <Segmented value={p.gap} onChange={gap => set({ gap })} options={(['tight', 'normal', 'airy'] as const).map(v => ({ label: t(`gap.${v}`), value: v }))} />
      </div>
      <div>
        <Label>{t('tools.margins')}</Label>
        <Segmented value={p.margin} onChange={margin => set({ margin })} options={(['narrow', 'normal', 'wide'] as const).map(v => ({ label: `${t(`margin.${v}`)} · ${MARGIN_TEXT[v]}%`, value: v }))} />
      </div>
      <div>
        <Label>{t('tools.alignment')}</Label>
        <Segmented value={p.align} onChange={align => set({ align })} options={(['left', 'justify'] as const).map(v => ({ label: t(`align.${v}`), value: v }))} />
      </div>
      <LowEndSwitch />
      <button className="btn btn-ghost" style={{ alignSelf: 'flex-start' }} onClick={() => app.setReaderPrefs(DEFAULT_READER_PREFS)}>{t('tools.reset')}</button>
    </div>
  );
}

/** The reader's own "find → replace" list for this novel in the language on screen. */
function ReplaceTab({ lang, rules, onChange }: { lang: ContentLang; rules: ReplaceRule[]; onChange: (rules: ReplaceRule[]) => void }) {
  const { t } = useI18n();
  const [find, setFind] = useState('');
  const [replace, setReplace] = useState('');
  const langName = CONTENT_LANG_INFO.find(l => l.code === lang)?.native ?? lang;
  const app = useApp();
  // Picking many rules to delete them at once.
  const [picking, setPicking] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(() => new Set());
  const allPicked = rules.length > 0 && rules.every(r => picked.has(r.find));
  const togglePick = (f: string) => setPicked(p => {
    const n = new Set(p);
    if (n.has(f)) n.delete(f); else n.add(f);
    return n;
  });
  const stopPicking = () => { setPicking(false); setPicked(new Set()); };
  const removePicked = async () => {
    const n = rules.filter(r => picked.has(r.find)).length;
    if (!n || !(await ask(t('replace.removeManyAsk', { n }), { kind: 'warning' }))) return;
    onChange(rules.filter(r => !picked.has(r.find)));
    app.showToast(t('replace.removedMany', { n }));
    stopPicking();
  };

  const add = () => {
    const f = find.trim();
    if (!f) return;
    // Adding a word that already has a rule changes that rule instead of stacking a second one.
    const i = rules.findIndex(r => r.find === f);
    onChange(i >= 0 ? rules.map((r, j) => (j === i ? { find: f, replace } : r)) : [...rules, { find: f, replace }]);
    setFind('');
    setReplace('');
  };

  return (
    <div style={panel}>
      <div>
        <div className="display" style={{ fontSize: 18 }}>{t('replace.title')}</div>
        <div className="muted" style={{ fontSize: 12, marginTop: 4 }}>{t('replace.sub', { lang: langName })}</div>
      </div>
      <form style={{ display: 'flex', flexDirection: 'column', gap: 8 }} onSubmit={e => { e.preventDefault(); add(); }}>
        <input className="input" style={{ height: 42, background: 'var(--color-bg)' }} aria-label={t('replace.find')} placeholder={t('replace.find')} value={find} onChange={e => setFind(e.target.value)} maxLength={200} />
        <input className="input" style={{ height: 42, background: 'var(--color-bg)' }} aria-label={t('replace.with')} placeholder={t('replace.with')} value={replace} onChange={e => setReplace(e.target.value)} maxLength={200} />
        <button type="submit" className="btn btn-primary" style={{ height: 42 }} disabled={!find.trim()}>{t('replace.add')}</button>
      </form>
      {rules.length > 0 && (
        <div data-replace-pick-bar role="toolbar" style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          {picking ? (
            <>
              <span style={{ flex: '1 1 auto', fontSize: 13, fontWeight: 700 }}>{t('common.picked', { n: picked.size })}</span>
              <button type="button" className="btn btn-secondary" data-replace-pick-all style={{ height: 34, padding: '0 12px' }}
                onClick={() => setPicked(allPicked ? new Set() : new Set(rules.map(r => r.find)))}>
                {t(allPicked ? 'common.unselectAll' : 'common.selectAll')}
              </button>
              <button type="button" className="btn btn-primary" data-replace-pick-remove style={{ height: 34, padding: '0 12px' }} disabled={!picked.size} onClick={removePicked}>
                {t('common.deleteN', { n: picked.size })}
              </button>
              <button type="button" className="btn btn-ghost" data-replace-pick-done style={{ height: 34, padding: '0 12px' }} onClick={stopPicking}>{t('common.done')}</button>
            </>
          ) : (
            <button type="button" className="btn btn-secondary" data-replace-pick style={{ height: 34, padding: '0 12px', marginLeft: 'auto' }} onClick={() => setPicking(true)}>
              {t('common.pickMany')}
            </button>
          )}
        </div>
      )}
      {rules.length === 0
        ? <div className="muted" style={{ fontSize: 12 }}>{t('replace.empty')}</div>
        : rules.map(r => {
          const text = (
            <span style={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>
              <span style={{ fontWeight: 700 }}>{r.find}</span> → {r.replace || <span className="muted">{t('replace.removed')}</span>}
            </span>
          );
          return picking ? (
            <Checkbox key={r.find} checked={picked.has(r.find)} onChange={() => togglePick(r.find)} size={22}
              style={{ display: 'flex', alignItems: 'center', gap: 10, fontSize: 13, padding: '8px 12px', borderRadius: 16, background: picked.has(r.find) ? mix('var(--color-accent)', 14, 'var(--color-bg)') : 'var(--color-bg)' }}>
              {text}
            </Checkbox>
          ) : (
            <div key={r.find} data-rule={r.find} style={{ display: 'flex', alignItems: 'center', gap: 10, fontSize: 13, padding: '8px 8px 8px 12px', borderRadius: 16, background: 'var(--color-bg)' }}>
              {text}
              <button className="btn btn-icon btn-secondary" style={{ width: 32, height: 32, flex: 'none' }} aria-label={t('replace.delete', { w: r.find })}
                onClick={() => onChange(rules.filter(x => x !== r))}><XIcon size={14} /></button>
            </div>
          );
        })}
    </div>
  );
}

const panel: React.CSSProperties = { borderRadius: 30, background: 'var(--frost)', padding: 16, display: 'flex', flexDirection: 'column', gap: 12 };
const panelIcon = (bg: string, fg: string): React.CSSProperties => ({ width: 34, height: 34, borderRadius: '50%', background: bg, color: fg, display: 'grid', placeItems: 'center' });

function AiTab({ glossary: terms, currentLang, onTranslate, onTranslateFrom, langs, hint, book, picked, onPicked }: {
  glossary: Record<string, GlossaryTerm>;
  currentLang: ContentLang;
  onTranslate: (t: Translation) => void;
  onTranslateFrom?: (t: Translation) => Promise<void>;
  langs?: ContentLangInfo[];
  hint?: string;
  book?: { user: string; novelId: number };
  picked?: { text: string; paras: number } | null;
  onPicked?: () => void;
}) {
  const { t } = useI18n();
  // The book's genre and instructions, the same ones "translate the whole book" uses.
  const [prefs, setPrefs] = useState<AiPrefs | null>(null);
  const dirty = useRef(false);
  useEffect(() => {
    if (!book) return;
    let gone = false;
    getAiPrefs(book.user, book.novelId).then(p => { if (!gone) setPrefs(p); }).catch(console.warn);
    return () => { gone = true; };
  }, [book?.user, book?.novelId]); // eslint-disable-line react-hooks/exhaustive-deps
  // Closing the panel keeps what was typed too.
  const latest = useRef({ book, prefs });
  latest.current = { book, prefs };
  useEffect(() => () => {
    const { book: b, prefs: p } = latest.current;
    if (b && p && dirty.current) void setAiPrefs(b.user, b.novelId, p).catch(console.warn);
  }, []);
  /** Keeps what was changed before a chapter is sent, so it goes with it. */
  const keepPrefs = async () => {
    if (!book || !prefs || !dirty.current) return;
    dirty.current = false;
    await setAiPrefs(book.user, book.novelId, prefs).catch(console.warn);
  };
  const changePrefs = (p: AiPrefs) => {
    dirty.current = true;
    setPrefs(p);
    // A new genre is kept at once; the instructions as the box loses focus or a chapter is sent.
    if (book && p.genre !== prefs?.genre) { dirty.current = false; void setAiPrefs(book.user, book.novelId, p).catch(console.warn); }
  };
  const [word, setWord] = useState('');
  const [result, setResult] = useState<(DictEntry & { word: string }) | null>(null);
  const [tr, setTr] = useState<Translation>(() => defaultTranslation(currentLang));
  const [queuing, setQueuing] = useState(false);
  const glossary = Object.entries(terms);

  // Simulated lookup until the dictionary API exists.
  const lookup = (w: string) => {
    const key = w.trim().toLowerCase();
    if (!key) return;
    setWord(key);
    setResult({ word: key, ...(DICTIONARY[key] ?? { pos: t('dict.aiPos'), def: t('dict.aiDef', { w: key }), ex: t('dict.aiTip') }) });
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      {picked !== undefined && onPicked && (
        <div style={panel} data-ai-picked={picked ? 'ready' : 'none'}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <span style={panelIcon('var(--color-accent-300)', 'var(--color-accent-900)')}><SparklesIcon size={17} /></span>
            <div className="display" style={{ fontSize: 18 }}>{t('tr.picked')}</div>
          </div>
          {picked ? (
            <div style={{ background: 'var(--color-bg)', borderRadius: 16, padding: '10px 12px', fontSize: 13, display: 'flex', flexDirection: 'column', gap: 4 }}>
              <span style={{ display: '-webkit-box', WebkitLineClamp: 3, WebkitBoxOrient: 'vertical', overflow: 'hidden' }}>“{picked.text}”</span>
              <span className="muted" style={{ fontSize: 11 }}>{t('tr.pickedParas', { n: picked.paras })}</span>
            </div>
          ) : (
            <div className="muted" style={{ fontSize: 12 }}>{t('tr.pickedNone')}</div>
          )}
          <button type="button" data-ai-picked-run className="btn btn-primary" style={{ height: 48, fontSize: 15, gap: 8 }} disabled={!picked}
            onMouseDown={e => e.preventDefault()} onClick={onPicked}>
            <SparklesIcon size={15} />{t('tr.pickedRun')}
          </button>
          <div className="muted" style={{ fontSize: 11, marginTop: -4 }}>{t('tr.pickedSub')}</div>
        </div>
      )}
      <div style={panel}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span style={panelIcon('var(--color-accent-2-300)', 'var(--color-accent-2-900)')}><BookIcon size={17} /></span>
          <div className="display" style={{ fontSize: 18 }}>{t('dict.title')}</div>
        </div>
        <form style={{ display: 'flex', gap: 8 }} onSubmit={e => { e.preventDefault(); lookup(word); }}>
          <input className="input" style={{ height: 42, background: 'var(--color-bg)' }} placeholder={t('dict.placeholder')} value={word} onChange={e => setWord(e.target.value)} />
          <button type="submit" className="btn btn-primary" style={{ height: 42, flex: 'none' }}>{t('dict.lookup')}</button>
        </form>
        <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
          {DICT_SUGGEST.map(w => (
            <button key={w} className="tag tag-neutral" style={{ border: 'none', cursor: 'pointer', font: 'inherit', fontSize: 12 }} onClick={() => lookup(w)}>{w}</button>
          ))}
        </div>
        {result && (
          <div style={{ background: 'var(--color-bg)', borderRadius: 22, padding: '12px 14px', display: 'flex', flexDirection: 'column', gap: 4 }}>
            <div style={{ display: 'flex', alignItems: 'baseline', gap: 8 }}>
              <span className="display" style={{ fontSize: 18 }}>{result.word}</span>
              <span style={{ fontSize: 12, fontStyle: 'italic', color: 'var(--color-accent-2-700)' }}>{result.pos}</span>
            </div>
            <div style={{ fontSize: 13 }}>{result.def}</div>
            <div className="muted" style={{ fontSize: 12, fontStyle: 'italic' }}>{result.ex}</div>
          </div>
        )}
        <div style={{ fontSize: 12, fontWeight: 700, marginTop: 4 }}>{t('dict.glossary')}</div>
        {glossary.map(([key, g]) => (
          <div key={key} style={{ display: 'flex', justifyContent: 'space-between', gap: 10, fontSize: 12, padding: '8px 12px', borderRadius: 16, background: 'var(--color-bg)' }}>
            <span style={{ fontWeight: 700 }}>{g.en ?? key}</span>
            <span className="muted">{CONTENT_LANGS.filter(l => l !== 'en').map(l => g[l]).filter(Boolean).join(' · ')}</span>
          </div>
        ))}
      </div>

      <div style={panel}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span style={panelIcon('var(--color-accent-300)', 'var(--color-accent-900)')}><SparklesIcon size={17} /></span>
          <div className="display" style={{ fontSize: 18 }}>{t('tr.title')}</div>
        </div>
        {hint && <div className="muted" style={{ fontSize: 12, marginTop: -4 }}>{hint}</div>}
        <TranslateFields value={tr} onChange={setTr} glossaryCount={glossary.length} langs={langs} />
        {book && prefs && <AiPrefsFields idPrefix="reader-ai" value={prefs} onChange={changePrefs} onBlur={() => void keepPrefs()} />}
        <button className="btn btn-primary" style={{ height: 48, fontSize: 15 }} onClick={() => { void keepPrefs().then(() => onTranslate(tr)); }}>{t('tr.run')}</button>
        {onTranslateFrom && (
          <button className="btn btn-secondary" style={{ height: 48, fontSize: 15, gap: 8 }} disabled={queuing}
            onClick={() => { setQueuing(true); keepPrefs().then(() => onTranslateFrom(tr)).finally(() => setQueuing(false)); }}>
            {queuing && <Spinner size={14} />}{t('tr.runFrom')}
          </button>
        )}
      </div>
    </div>
  );
}

/** AI translation only goes into Vietnamese or English. */
export const TRANSLATE_TO: readonly string[] = ['vi', 'en'];

/** First choice of target language: Vietnamese, or English when reading Vietnamese. */
export const defaultTranslation = (current: ContentLang | null): Translation =>
  ({ lang: current === 'vi' ? 'en' : 'vi', style: DEFAULT_STYLE, dict: true });

/** Target language, style and glossary switch for an AI translation. */
export function TranslateFields({ value, onChange, glossaryCount, langs = CONTENT_LANG_INFO }: {
  value: Translation;
  onChange: (t: Translation) => void;
  glossaryCount: number;
  langs?: ContentLangInfo[];
}) {
  const { t } = useI18n();
  return (
    <>
      <div>
        <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 6 }}>{t('tr.to')}</div>
        <Segmented value={value.lang} onChange={lang => onChange({ ...value, lang })} style={{ background: 'var(--color-bg)' }} options={langs.filter(l => TRANSLATE_TO.includes(l.code)).map(l => ({ label: l.native, value: l.code }))} />
      </div>
      <div>
        <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 6 }}>{t('tr.style')}</div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
          {TRANSLATE_STYLES.map(s => (
            <button key={s} className={`chip chip--outline${value.style === s ? ' chip--active' : ''}`} style={{ height: 38, background: value.style === s ? undefined : 'var(--color-surface)' }}
              aria-pressed={value.style === s} onClick={() => onChange({ ...value, style: s })}>{t(`tr.style.${s}`)}</button>
          ))}
        </div>
        <div className="muted" style={{ fontSize: 12, marginTop: 8 }}>{t(`tr.desc.${value.style}`)}</div>
      </div>
      <Checkbox checked={value.dict} onChange={() => onChange({ ...value, dict: !value.dict })} style={{ padding: '10px 12px', borderRadius: 20, background: 'var(--color-bg)' }}>
        <span style={{ flex: 1 }}>
          <span style={{ display: 'block', fontSize: 13, fontWeight: 700 }}>{t('tr.applyDict')}</span>
          <span className="muted" style={{ fontSize: 11 }}>{t('tr.applyDictSub', { n: glossaryCount })}</span>
        </span>
      </Checkbox>
    </>
  );
}
