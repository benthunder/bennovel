import { useMemo, useState } from 'react';
import { Modal } from './Modal';
import { Spinner } from './ui';
import { useI18n } from '../i18n';
import { useApp } from '../store/AppStore';
import { useAsync } from '../lib/useAsync';
import {
  GLOBAL_DEST_LANGS, GLOBAL_SOURCE_LANGS, GLOBAL_TYPES, listGlobalWiki, removeGlobalWiki, saveGlobalWiki,
  type GlobalEntry, type GlobalInput
} from '../lib/globalWiki';

const blank = (): GlobalInput => ({ source: '', dest: '', langSource: 'zh', langDest: 'vi', type: 'term', extraInfo: '' });

/**
 * Profile → Global wiki: the user's own source → dest pairs for every book. A list to
 * search, and a form to add, edit or remove one.
 */
export function GlobalWikiDialog({ onClose, onChanged }: { onClose: () => void; onChanged: () => void }) {
  const { t } = useI18n();
  const app = useApp();
  const user = app.libKey;
  const [rev, setRev] = useState(0);
  const listQ = useAsync(() => listGlobalWiki(user), [user, rev]);
  const rows = listQ.status === 'ready' ? listQ.data : null;
  const [query, setQuery] = useState('');
  const [form, setForm] = useState<GlobalInput | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (rows ?? []).filter(r => !q || r.source.toLowerCase().includes(q) || r.dest.toLowerCase().includes(q));
  }, [rows, query]);

  const edit = (r: GlobalEntry) => {
    setError(null);
    setForm({ uid: r.uid, source: r.source, dest: r.dest, langSource: r.langSource, langDest: r.langDest, type: r.type, extraInfo: r.extraInfo });
  };
  const changed = () => { setRev(n => n + 1); onChanged(); };

  const save = async () => {
    if (!form) return;
    if (!form.source.trim() || !form.dest.trim()) { setError(t('gw.err.empty')); return; }
    setBusy(true);
    setError(null);
    try {
      await saveGlobalWiki(user, form);
      app.showToast(t('gw.saved'));
      setForm(null);
      changed();
    } catch (e) {
      const text = String((e as { message?: string } | null)?.message ?? e);
      setError(t(text.includes('global-wiki-taken') ? 'gw.err.taken' : text.includes('global-wiki-empty') ? 'gw.err.empty' : 'gw.err.generic'));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!form?.uid) return;
    setBusy(true);
    try {
      await removeGlobalWiki(user, form.uid);
      setForm(null);
      changed();
    } catch {
      setError(t('gw.err.generic'));
    } finally {
      setBusy(false);
    }
  };

  const set = <K extends keyof GlobalInput>(k: K, v: GlobalInput[K]) => setForm(f => (f ? { ...f, [k]: v } : f));

  return (
    <Modal onClose={busy ? undefined : onClose}>
      <div className="dialog dialog--sheet" role="dialog" aria-modal="true" aria-label={t('gw.title')} data-global-wiki onClick={e => e.stopPropagation()}>
        <div className="dialog-title" style={{ fontSize: 22 }}>{form ? t(form.uid ? 'gw.edit' : 'gw.add') : t('gw.title')}</div>
        {!form && (
          <>
            <div className="muted" style={{ fontSize: 13 }}>{t('gw.hint')}</div>
            <input className="input" type="search" aria-label={t('gw.search')} placeholder={t('gw.search')}
              value={query} onChange={e => setQuery(e.target.value)} />
            {!rows && <div style={{ display: 'flex', justifyContent: 'center', padding: 16 }}><Spinner /></div>}
            {rows && shown.length === 0 && <div className="muted" style={{ fontSize: 13, padding: '8px 2px' }}>{t('gw.empty')}</div>}
            {rows && shown.length > 0 && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 2, maxHeight: '45vh', overflowY: 'auto' }}>
                {shown.map(r => (
                  <button key={r.uid} type="button" className="menu-row" data-global-row={r.source} onClick={() => edit(r)}>
                    <span style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 2, textAlign: 'left' }}>
                      <span style={{ fontSize: 14, fontWeight: 600, overflowWrap: 'anywhere' }}>{r.source} → {r.dest}</span>
                      <span className="muted" style={{ fontSize: 12, overflowWrap: 'anywhere' }}>
                        {r.langSource.toUpperCase()} → {r.langDest.toUpperCase()} · {t(`wiki.kind.${r.type}`)}{r.extraInfo ? ` · ${r.extraInfo}` : ''}
                      </span>
                    </span>
                    <span className="muted">›</span>
                  </button>
                ))}
              </div>
            )}
            <div className="dialog-actions">
              <button type="button" className="btn btn-secondary" style={{ height: 44, padding: '0 18px' }} onClick={onClose}>{t('common.cancel')}</button>
              <button type="button" className="btn btn-primary" style={{ height: 44, padding: '0 22px' }} onClick={() => { setError(null); setForm(blank()); }}>{t('gw.add')}</button>
            </div>
          </>
        )}
        {form && (
          <form style={{ display: 'flex', flexDirection: 'column', gap: 12 }} onSubmit={e => { e.preventDefault(); void save(); }}>
            <div className="field">
              <label htmlFor="gw-source">{t('gw.source')}</label>
              <input id="gw-source" className="input" value={form.source} onChange={e => set('source', e.target.value)} autoFocus />
            </div>
            <div className="field">
              <label htmlFor="gw-dest">{t('gw.dest')}</label>
              <input id="gw-dest" className="input" value={form.dest} onChange={e => set('dest', e.target.value)} />
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(120px, 1fr))', gap: 10 }}>
              <div className="field">
                <label htmlFor="gw-lang-source">{t('gw.langSource')}</label>
                <select id="gw-lang-source" className="input" value={form.langSource} onChange={e => set('langSource', e.target.value)}>
                  {GLOBAL_SOURCE_LANGS.map(l => <option key={l} value={l}>{l.toUpperCase()}</option>)}
                </select>
              </div>
              <div className="field">
                <label htmlFor="gw-lang-dest">{t('gw.langDest')}</label>
                <select id="gw-lang-dest" className="input" value={form.langDest} onChange={e => set('langDest', e.target.value)}>
                  {GLOBAL_DEST_LANGS.map(l => <option key={l} value={l}>{l.toUpperCase()}</option>)}
                </select>
              </div>
              <div className="field">
                <label htmlFor="gw-type">{t('gw.type')}</label>
                <select id="gw-type" className="input" value={form.type} onChange={e => set('type', e.target.value as GlobalInput['type'])}>
                  {GLOBAL_TYPES.map(k => <option key={k} value={k}>{t(`wiki.kind.${k}`)}</option>)}
                </select>
              </div>
            </div>
            <div className="field">
              <label htmlFor="gw-extra">{t('gw.extra')}</label>
              <textarea id="gw-extra" className="input" rows={2} style={{ height: 'auto', paddingTop: 10, paddingBottom: 10 }}
                value={form.extraInfo} onChange={e => set('extraInfo', e.target.value)} />
            </div>
            {error && <div role="alert" style={{ fontSize: 13, color: 'var(--color-accent-700)' }}>{error}</div>}
            <div className="dialog-actions">
              {form.uid && (
                <button type="button" className="btn btn-ghost" style={{ marginRight: 'auto', color: 'var(--color-accent-700)' }} disabled={busy} onClick={() => void remove()}>{t('gw.remove')}</button>
              )}
              <button type="button" className="btn btn-secondary" style={{ height: 44, padding: '0 18px' }} disabled={busy} onClick={() => setForm(null)}>{t('common.cancel')}</button>
              <button type="submit" className="btn btn-primary" style={{ height: 44, padding: '0 22px' }} disabled={busy}>{t('common.save')}</button>
            </div>
          </form>
        )}
      </div>
    </Modal>
  );
}
