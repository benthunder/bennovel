import { useEffect, useState } from 'react';
import { BookIcon, CloudIcon, GlobeIcon, LanguagesIcon, LogOutIcon, SlidersIcon, SparklesIcon } from '../components/Icons';
import { LowEndSwitch } from '../components/LowEndSwitch';
import { Modal } from '../components/Modal';
import { GlobalWikiDialog } from '../components/GlobalWikiDialog';
import { listGlobalWiki } from '../lib/globalWiki';
import { NovelCover, type Cover } from '../components/NovelCover';
import { UiLangDialog, uiLangLabel } from '../components/UiLangDialog';
import { Spinner } from '../components/ui';
import { CONTENT_LANG_INFO } from '../data/types';
import { relativeTime, useI18n } from '../i18n';
import { AiFailure, LLM_PROVIDERS, aiErrorDetail, getAiParallel, getLlmSettings, setAiParallel, setLlmConfig, type AiParallel, type LlmConfig, type LlmSettings } from '../lib/ai';
import { useAsync } from '../lib/useAsync';
import { createBackup, restoreBackup } from '../lib/backup';
import { save } from '../lib/storage';
import { useApp } from '../store/AppStore';
import { useLayout } from '../lib/useLayout';
import { canOpenLocalBooks, libraryCoverUrl, listLibrary, localCover, openLibraryBook, type LibraryBook } from '../lib/localBook';

export function ProfileScreen() {
  const { t, uiLang } = useI18n();
  const app = useApp();
  const lay = useLayout();
  const [llmOpen, setLlmOpen] = useState(false);
  const [llmRev, setLlmRev] = useState(0);
  const llmQ = useAsync(() => (canOpenLocalBooks() ? getLlmSettings(app.libKey) : Promise.resolve(null)), [app.libKey, llmRev]);
  const llm = llmQ.status === 'ready' ? llmQ.data : null;
  const [advOpen, setAdvOpen] = useState(false);
  const [advRev, setAdvRev] = useState(0);
  const parQ = useAsync(() => (canOpenLocalBooks() ? getAiParallel(app.libKey) : Promise.resolve(null)), [app.libKey, advRev]);
  const parallel = parQ.status === 'ready' ? parQ.data : null;
  const [uiLangOpen, setUiLangOpen] = useState(false);
  const [gwOpen, setGwOpen] = useState(false);
  const [gwRev, setGwRev] = useState(0);
  const gwQ = useAsync(() => (canOpenLocalBooks() ? listGlobalWiki(app.libKey) : Promise.resolve(null)), [app.libKey, gwRev]);
  const gwCount = gwQ.status === 'ready' && gwQ.data ? gwQ.data.length : null;
  const [offlineAsk, setOfflineAsk] = useState(false);
  const langLabel = CONTENT_LANG_INFO.find(l => l.code === app.contentLang)?.native ?? t('lang.askEach');
  const rows = useHistoryRows();

  return (
    <div className="screen screen--tabbed" style={{ paddingTop: lay.topPlus, paddingLeft: lay.px, paddingRight: lay.px }}>
      <div style={{
        display: 'grid', gridTemplateColumns: lay.profCols, gap: lay.wide ? '18px 32px' : 18, alignItems: 'start',
        gridTemplateAreas: lay.wide ? '"card content" "settings content" ". content"' : '"card" "content" "settings"',
        gridTemplateRows: lay.wide ? 'auto auto 1fr' : 'auto'
      }}>
        <div style={{ gridArea: 'card', display: 'flex', flexDirection: 'column', gap: 12 }}>
          <AccountCard />
          {canOpenLocalBooks() && <BackupCard />}
        </div>

        <div style={{ gridArea: 'content', minWidth: 0 }}>
          <h3 style={{ margin: '0 0 10px', fontSize: 18 }}>{t('profile.history')}</h3>
          <div style={{ display: 'grid', gridTemplateColumns: lay.histCols, gap: '4px 12px' }}>
            {rows.map(r => (
              <button key={r.key} className="novel-row" style={{ alignItems: 'center', padding: 8, borderRadius: 22, minWidth: 0 }} onClick={r.open}>
                <NovelCover novel={r.cover} w={52} h={74} fs={9} />
                <span style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 5 }}>
                  <span style={{ fontWeight: 700, fontSize: 14 }}>{r.title}</span>
                  <span className="muted" style={{ fontSize: 12 }}>{r.place} · {relativeTime(t, r.at)}</span>
                  <span style={{ height: 6, borderRadius: 999, background: 'var(--color-neutral-300)', overflow: 'hidden' }}>
                    <span style={{ display: 'block', height: '100%', width: `${Math.max(4, Math.min(100, Math.round(r.pct * 100)))}%`, borderRadius: 999, background: 'var(--color-accent-2)' }} />
                  </span>
                </span>
                <span className="tag tag-accent">{t('profile.resume')}</span>
              </button>
            ))}
            {rows.length === 0 && <div className="muted" style={{ fontSize: 13 }}>{t('profile.noHistory')}</div>}
          </div>
        </div>

        <div style={{ gridArea: 'settings', borderRadius: 28, background: 'var(--frost)', padding: 6 }}>
          <button className="menu-row" onClick={app.openLangDialog}>
            <LanguagesIcon style={{ color: 'var(--color-accent-2-700)' }} />
            <span style={{ flex: 1, fontSize: 14, fontWeight: 600 }}>{t('profile.defaultLang')}</span>
            <span className="muted" style={{ fontSize: 13 }}>{langLabel} ›</span>
          </button>
          <button className="menu-row" onClick={() => setUiLangOpen(true)}>
            <GlobeIcon style={{ color: 'var(--color-accent-2-700)' }} />
            <span style={{ flex: 1, fontSize: 14, fontWeight: 600 }}>{t('uiLang.label')}</span>
            <span className="muted" style={{ fontSize: 13 }}>{uiLangLabel(uiLang)} ›</span>
          </button>
          {canOpenLocalBooks() && (
            <button className="menu-row" onClick={() => setLlmOpen(true)}>
              <SparklesIcon style={{ color: 'var(--color-accent-2-700)' }} />
              <span style={{ flex: 1, fontSize: 14, fontWeight: 600 }}>{t('ai.settings')}</span>
              <span className="muted" style={{ fontSize: 13, maxWidth: '45%', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{llm ? llm.model : t('ai.notSet')} ›</span>
            </button>
          )}
          {canOpenLocalBooks() && (
            <button className="menu-row" onClick={() => setAdvOpen(true)}>
              <SlidersIcon style={{ color: 'var(--color-accent-2-700)' }} />
              <span style={{ flex: 1, fontSize: 14, fontWeight: 600 }}>{t('adv.title')}</span>
              <span className="muted" style={{ fontSize: 13 }}>{parallel ? t('adv.threadsShort', { n: parallel.value }) : ''} ›</span>
            </button>
          )}
          {canOpenLocalBooks() && (
            <button className="menu-row" data-setting-global-wiki onClick={() => setGwOpen(true)}>
              <BookIcon style={{ color: 'var(--color-accent-2-700)' }} />
              <span style={{ flex: 1, fontSize: 14, fontWeight: 600 }}>{t('gw.title')}</span>
              <span className="muted" style={{ fontSize: 13 }}>{gwCount !== null ? t('gw.rowHint', { n: gwCount }) : ''} ›</span>
            </button>
          )}
          {canOpenLocalBooks() && (
            <button className="menu-row" role="switch" aria-checked={app.wikiUnknownRels} data-setting-wiki-unknown-rels onClick={() => app.setWikiUnknownRels(v => !v)}>
              <BookIcon style={{ color: 'var(--color-accent-2-700)' }} />
              <span style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 2 }}>
                <span style={{ fontSize: 14, fontWeight: 600 }}>{t('wiki.unknownRels')}</span>
                <span className="muted" style={{ fontSize: 12 }}>{t('wiki.unknownRelsHint')}</span>
              </span>
              <span className={`switch${app.wikiUnknownRels ? ' switch--on' : ''}`} aria-hidden="true"><span className="switch__knob" /></span>
            </button>
          )}
          <LowEndSwitch />
          <button className="menu-row" role="switch" aria-checked={app.online} onClick={() => (app.online ? setOfflineAsk(true) : app.goOnline())}>
            <CloudIcon style={{ color: 'var(--color-accent-2-700)' }} />
            <span style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 2 }}>
              <span style={{ fontSize: 14, fontWeight: 600 }}>{t('mode.online')}</span>
              <span className="muted" style={{ fontSize: 12, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                {app.user ? t('mode.onlineOn', { email: app.user.email }) : t('mode.onlineOff')}
              </span>
            </span>
            <span className={`switch${app.online ? ' switch--on' : ''}`} aria-hidden="true"><span className="switch__knob" /></span>
          </button>
          {app.user && (
            <button className="menu-row menu-row--danger" onClick={app.logout}>
              <LogOutIcon />
              <span style={{ flex: 1, fontSize: 14, fontWeight: 700 }}>{t('profile.logout')}</span>
            </button>
          )}
        </div>
      </div>
      {uiLangOpen && <UiLangDialog onClose={() => setUiLangOpen(false)} />}
      {gwOpen && <GlobalWikiDialog onClose={() => setGwOpen(false)} onChanged={() => setGwRev(n => n + 1)} />}
      {offlineAsk && (
        <Modal onClose={() => setOfflineAsk(false)}>
          <div className="dialog dialog--sheet" role="dialog" aria-modal="true" aria-label={t('mode.offTitle')} onClick={e => e.stopPropagation()}>
            <div className="dialog-title" style={{ fontSize: 22 }}>{t('mode.offTitle')}</div>
            <div className="dialog-body">{t('mode.offBody')}</div>
            <div className="dialog-actions">
              <button className="btn btn-ghost" onClick={() => setOfflineAsk(false)}>{t('common.cancel')}</button>
              <button className="btn btn-primary" onClick={() => { setOfflineAsk(false); app.goOffline(); }}>{t('mode.offConfirm')}</button>
            </div>
          </div>
        </Modal>
      )}
      {advOpen && parallel && <AdvancedDialog saved={parallel} onClose={() => setAdvOpen(false)} onSaved={() => setAdvRev(n => n + 1)} />}
      {llmOpen && <LlmDialog saved={llm} onClose={() => setLlmOpen(false)} onSaved={() => setLlmRev(n => n + 1)} />}
    </div>
  );
}

/** Who is signed in and their plan (online mode). */
function AccountCard() {
  const { t, uiLang } = useI18n();
  const app = useApp();
  const lay = useLayout();
  const user = app.user;
  // Offline has no account; online without one is on the login screen instead.
  if (!user) return null;
  const initials = user.name.split(' ').map(w => w[0]).slice(0, 2).join('').toUpperCase();
  const plan = app.plan;
  const until = plan?.expiresAt ? new Date(plan.expiresAt * 1000).toLocaleDateString(uiLang) : null;
  return (
    <div style={{ borderRadius: 34, background: 'var(--frost)', padding: 22, display: 'flex', flexDirection: lay.wide ? 'column' : 'row', gap: 16, alignItems: lay.wide ? 'flex-start' : 'center' }}>
      <span className="display" style={{ width: 72, height: 72, flex: 'none', borderRadius: '50%', background: 'var(--color-accent-2-300)', color: 'var(--color-accent-2-900)', display: 'grid', placeItems: 'center', fontSize: 26 }}>{initials}</span>
      <div style={{ minWidth: 0, display: 'flex', flexDirection: 'column', gap: 4, alignItems: 'flex-start' }}>
        <div className="display" style={{ fontSize: 22, lineHeight: 1.1 }}>{user.name}</div>
        <div className="muted" style={{ fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', maxWidth: '100%' }}>{user.email}</div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginTop: 2 }}>
          <span className="tag tag-accent-2">{t('profile.signedInWith', { p: user.provider === 'email' ? t('auth.email') : user.provider })}</span>
          {plan && <span className="tag tag-accent">{until ? t('profile.planUntil', { name: plan.name, date: until }) : t('profile.plan', { name: plan.name })}</span>}
        </div>
      </div>
    </div>
  );
}

type BackupJob = 'backup' | 'restore';

/**
 * A backup of the whole library in a file the user keeps (books with their AI
 * translations, history, replace rules, glossaries), and bringing one back.
 */
function BackupCard() {
  const { t } = useI18n();
  const app = useApp();
  const user = app.libKey;
  const [busy, setBusy] = useState<BackupJob | null>(null);
  const run = async (job: BackupJob) => {
    setBusy(job);
    try {
      if (job === 'backup') {
        if (await createBackup(user)) app.showToast(t('backup.done'));
      } else {
        if (await restoreBackup(user, t('backup.replaceAsk'))) {
          // The whole library changed (and maybe the language and reader settings,
          // read at start): start again with it.
          save('restoredNotice', true);
          window.location.reload();
        }
      }
    } catch (e) {
      console.error(e);
      app.showToast(`${t(job === 'backup' ? 'backup.failed' : 'backup.restoreFailed')} ${String(e)}`);
    } finally {
      setBusy(null);
    }
  };
  const button = (job: BackupJob, label: string) => (
    <button className="btn btn-ghost" style={{ fontSize: 12, padding: '0 6px', gap: 6 }} disabled={!!busy} onClick={() => void run(job)}>
      {busy === job && <Spinner size={12} />}{label}
    </button>
  );

  return (
    <div style={{ borderRadius: 28, background: 'var(--frost)', padding: '14px 12px 10px 18px', display: 'flex', flexDirection: 'column', gap: 6 }}>
      <div style={{ fontSize: 14, fontWeight: 700 }}>{t('backup.title')}</div>
      <div className="muted" style={{ fontSize: 12 }}>{t('backup.hint')}</div>
      <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, borderTop: '1px solid var(--color-neutral-200)', paddingTop: 6 }}>
        {button('backup', t('backup.create'))}
        {button('restore', t('backup.restore'))}
      </div>
    </div>
  );
}

/**
 * Advanced settings for AI translation: how many requests of a chapter go to the LLM
 * at the same time. More is faster, but a provider with a low rate limit may turn
 * some down. Kept in the library file on this device.
 */
function AdvancedDialog({ saved, onClose, onSaved }: { saved: AiParallel; onClose: () => void; onSaved: () => void }) {
  const { t } = useI18n();
  const app = useApp();
  const [value, setValue] = useState(saved.value);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const set = (n: number) => setValue(Math.max(saved.min, Math.min(saved.max, Math.round(n) || saved.min)));

  const apply = async () => {
    setBusy(true);
    setError(null);
    try {
      await setAiParallel(app.libKey, value);
      app.showToast(t('adv.saved'));
      onSaved();
      onClose();
    } catch {
      setError(t('adv.saveFailed'));
    } finally {
      setBusy(false);
    }
  };

  const step = (d: number, label: string, sign: string) => (
    <button type="button" className="btn btn-secondary" style={{ width: 44, height: 44, padding: 0, fontSize: 22, fontWeight: 700 }}
      aria-label={label} disabled={busy || value + d < saved.min || value + d > saved.max} onClick={() => set(value + d)}>{sign}</button>
  );

  return (
    <Modal onClose={busy ? undefined : onClose}>
      <form className="dialog dialog--sheet" role="dialog" aria-modal="true" aria-label={t('adv.title')} onClick={e => e.stopPropagation()}
        onSubmit={e => { e.preventDefault(); void apply(); }}>
        <div className="dialog-title" style={{ fontSize: 22 }}>{t('adv.title')}</div>
        <div className="field">
          <label htmlFor="adv-threads">{t('adv.threads')}</label>
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            {step(-1, t('adv.less'), '−')}
            <input id="adv-threads" className="input" type="number" inputMode="numeric" min={saved.min} max={saved.max} step={1}
              style={{ height: 44, width: 72, textAlign: 'center', fontSize: 18, fontWeight: 700 }}
              value={value} onChange={e => set(+e.target.value)} />
            {step(1, t('adv.more'), '+')}
            <span className="muted" style={{ fontSize: 12, marginLeft: 'auto' }}>{t('adv.range', { min: saved.min, max: saved.max })}</span>
          </div>
          <input type="range" min={saved.min} max={saved.max} step={1} value={value} aria-label={t('adv.threads')}
            style={{ marginTop: 10 }} onChange={e => set(+e.target.value)} />
        </div>
        <div className="muted" style={{ fontSize: 12, marginTop: -6 }}>{t('adv.threadsHint', { n: saved.default })}</div>
        {error && <div role="alert" style={{ fontSize: 13, color: 'var(--color-accent-700)' }}>{error}</div>}
        <div className="dialog-actions">
          {value !== saved.default && (
            <button type="button" className="btn btn-ghost" style={{ marginRight: 'auto' }} disabled={busy} onClick={() => set(saved.default)}>{t('adv.reset')}</button>
          )}
          <button type="button" className="btn btn-secondary" style={{ height: 44, padding: '0 18px' }} disabled={busy} onClick={onClose}>{t('common.cancel')}</button>
          <button type="submit" className="btn btn-primary" style={{ height: 44, padding: '0 22px' }} disabled={busy}>{t('common.save')}</button>
        </div>
      </form>
    </Modal>
  );
}

/**
 * The user's own LLM for AI translation of books on this device: a provider (or any
 * OpenAI-compatible base URL), the model name and the key. Saved only once the API
 * answered; kept on this device, never synced.
 */
function LlmDialog({ saved, onClose, onSaved }: { saved: LlmSettings | null; onClose: () => void; onSaved: () => void }) {
  const { t } = useI18n();
  const app = useApp();
  const user = app.libKey;
  const [form, setForm] = useState<LlmConfig>(() => ({
    provider: saved?.provider ?? 'openai',
    baseUrl: saved?.baseUrl ?? LLM_PROVIDERS[0].baseUrl,
    model: saved?.model ?? LLM_PROVIDERS[0].model,
    apiKey: ''
  }));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const custom = form.provider === 'custom';
  // The key stays if the provider is the same; another provider needs its own.
  const keepsKey = !!saved?.hasKey && saved.provider === form.provider && saved.baseUrl === form.baseUrl;

  const pick = (id: string) => {
    const p = LLM_PROVIDERS.find(x => x.id === id)!;
    setForm(f => ({
      ...f, provider: id,
      baseUrl: id === 'custom' ? (f.provider === 'custom' ? f.baseUrl : '') : p.baseUrl,
      model: id === saved?.provider ? saved.model : p.model
    }));
  };

  const apply = async (config: LlmConfig | null) => {
    setBusy(true);
    setError(null);
    try {
      await setLlmConfig(user, config);
      app.showToast(t(config ? 'ai.saved' : 'ai.removed'));
      onSaved();
      onClose();
    } catch (e) {
      const f = e instanceof AiFailure ? e : null;
      const detail = f && f.key !== 'ai.err.network' ? aiErrorDetail(f.message) : '';
      setError(`${t(f?.key ?? 'ai.err.generic')}${detail ? ` (${detail})` : ''}`);
    } finally {
      setBusy(false);
    }
  };

  const input = (key: keyof LlmConfig, label: string, props: React.InputHTMLAttributes<HTMLInputElement> = {}) => (
    <div className="field">
      <label htmlFor={`llm-${key}`}>{label}</label>
      <input id={`llm-${key}`} className="input" style={{ height: 40 }} value={form[key]} autoCapitalize="off" autoCorrect="off" spellCheck={false}
        onChange={e => setForm(f => ({ ...f, [key]: e.target.value }))} {...props} />
    </div>
  );

  return (
    <Modal onClose={busy ? undefined : onClose}>
      <form className="dialog dialog--sheet" role="dialog" aria-modal="true" aria-label={t('ai.title')} onClick={e => e.stopPropagation()}
        onSubmit={e => { e.preventDefault(); void apply(form); }}>
        <div className="dialog-title" style={{ fontSize: 22 }}>{t('ai.title')}</div>
        <div className="dialog-body" style={{ marginTop: -6 }}>{t('ai.body')}</div>
        <div>
          <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 6 }}>{t('ai.provider')}</div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 8 }}>
            {LLM_PROVIDERS.map(p => (
              <button key={p.id} type="button" className={`chip chip--outline${form.provider === p.id ? ' chip--active' : ''}`} style={{ height: 36 }}
                aria-pressed={form.provider === p.id} onClick={() => pick(p.id)}>{p.id === 'custom' ? t('ai.custom') : p.name}</button>
            ))}
          </div>
        </div>
        {custom
          ? input('baseUrl', t('ai.baseUrl'), { placeholder: 'http://localhost:11434/v1', inputMode: 'url', required: true })
          : <div className="muted" style={{ fontSize: 12, overflowWrap: 'anywhere' }}>{t('ai.baseUrl')}: {form.baseUrl}</div>}
        {custom && <div className="muted" style={{ fontSize: 11, marginTop: -8 }}>{t('ai.baseUrlHint')}</div>}
        {input('model', t('ai.model'), { required: true, placeholder: LLM_PROVIDERS.find(p => p.id === form.provider)?.model || 'llama3.1' })}
        {input('apiKey', t('ai.apiKey'), {
          type: 'password', autoComplete: 'new-password', required: !custom && !keepsKey,
          placeholder: keepsKey ? t('ai.keyKept') : custom ? t('ai.keyOptional') : undefined
        })}
        {error && <div role="alert" style={{ fontSize: 13, color: 'var(--color-accent-700)' }}>{error}</div>}
        <div className="dialog-actions">
          {saved && <button type="button" className="btn btn-ghost" style={{ marginRight: 'auto' }} disabled={busy} onClick={() => void apply(null)}>{t('ai.remove')}</button>}
          <button type="button" className="btn btn-secondary" style={{ height: 44, padding: '0 18px' }} disabled={busy} onClick={onClose}>{t('common.cancel')}</button>
          <button type="submit" className="btn btn-primary" style={{ height: 44, padding: '0 22px' }} disabled={busy}>
            {busy ? t('ai.checking') : t('common.save')}
          </button>
        </div>
      </form>
    </Modal>
  );
}

interface HistoryRow {
  key: string;
  title: string;
  cover: Cover;
  /** Chapter or part reached. */
  place: string;
  pct: number;
  at: number;
  open: () => void;
}

/** Reading history of books imported on this device, newest first. */
function useHistoryRows(): HistoryRow[] {
  const { t } = useI18n();
  const app = useApp();
  const user = app.libKey;
  const [books, setBooks] = useState<LibraryBook[]>([]);
  useEffect(() => {
    if (!canOpenLocalBooks()) return;
    let gone = false;
    listLibrary(user).then(b => { if (!gone) setBooks(b); }, console.error);
    return () => { gone = true; };
  }, [user, app.libraryRev]);

  return books.flatMap((b): HistoryRow[] => {
    if (!b.lastRead) return [];
    const open = async () => {
      try {
        const { book, place } = await openLibraryBook(user, b.novelId);
        app.push({ s: 'book', book, place });
      } catch (e) {
        console.error(e);
        app.showToast(`${t('book.openFailed')} ${String(e)}`);
      }
    };
    return [{
      key: `local:${b.novelId}`, title: b.title, cover: { title: b.title, cover: localCover(b.title), image: libraryCoverUrl(user, b) },
      place: t('book.part', { n: b.lastRead.index + 1, total: b.chapterCount }),
      pct: (b.lastRead.index + 1) / Math.max(b.chapterCount, 1), at: Date.parse(b.lastRead.lastReadAt) || 0, open
    }];
  }).sort((a, b) => b.at - a.at);
}
