import { useState } from 'react';
import { Modal } from './Modal';
import { Spinner } from './ui';
import { useT } from '../i18n';
import { useApp } from '../store/AppStore';
import { addLibraryChapter, isChapterNumber, pickChapterFile } from '../lib/localBook';

/** Adds a file to a library book as one chapter: its number ("12", "1.2"), a title and the file. */
export function AddChapterDialog({ novelId, taken, onAdded, onClose }: {
  novelId: number;
  /** Numbers the book already shows, refused here before asking the app. */
  taken: string[];
  onAdded: () => void;
  onClose: () => void;
}) {
  const t = useT();
  const app = useApp();
  const [number, setNumber] = useState('');
  const [title, setTitle] = useState('');
  const [path, setPath] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const n = number.trim();
  const error = !n ? null : !isChapterNumber(n) ? t('addChapter.badNumber') : taken.includes(n) ? t('addChapter.taken', { n }) : null;
  const pick = async () => {
    const picked = await pickChapterFile();
    if (picked) setPath(picked);
  };
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!n || error || !path || saving) return;
    setSaving(true);
    try {
      await addLibraryChapter(app.libKey, novelId, n, title, path);
      app.showToast(t('addChapter.added', { n }));
      onAdded();
    } catch (err) {
      console.error(err);
      const msg = String(err);
      app.showToast(msg.includes('chapter-number-taken') ? t('addChapter.taken', { n }) : `${t('addChapter.failed')} ${msg}`);
      setSaving(false);
    }
  };
  const fileName = path?.split(/[\\/]/).pop();
  return (
    <Modal onClose={onClose}>
      <form className="dialog dialog--sheet" role="dialog" aria-modal="true" aria-label={t('addChapter.title')} onClick={e => e.stopPropagation()} onSubmit={submit}>
        <div className="dialog-title" style={{ fontSize: 22 }}>{t('addChapter.title')}</div>
        <div className="field">
          <label htmlFor="chapter-number">{t('addChapter.number')}</label>
          <input id="chapter-number" className="input" style={{ height: 44 }} inputMode="decimal" value={number} placeholder="1.2"
            onChange={e => setNumber(e.target.value)} required autoFocus aria-invalid={!!error} />
          <span className={error ? undefined : 'muted'} role={error ? 'alert' : undefined} style={{ fontSize: 12, color: error ? 'var(--color-danger, #c62828)' : undefined }}>
            {error ?? t('addChapter.numberHint')}
          </span>
        </div>
        <div className="field">
          <label htmlFor="chapter-title">{t('addChapter.name')}</label>
          <input id="chapter-title" className="input" style={{ height: 44 }} value={title} placeholder={t('addChapter.nameEmpty')} onChange={e => setTitle(e.target.value)} />
        </div>
        <div className="field">
          <label>{t('addChapter.file')}</label>
          <button type="button" className="btn btn-secondary" style={{ height: 44, justifyContent: 'flex-start', minWidth: 0 }} onClick={pick}>
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{fileName ?? t('addChapter.pick')}</span>
          </button>
        </div>
        <div className="dialog-actions">
          <button type="button" className="btn btn-secondary" style={{ height: 44, padding: '0 18px' }} onClick={onClose}>{t('common.cancel')}</button>
          <button type="submit" className="btn btn-primary" style={{ height: 44, padding: '0 22px' }} disabled={saving || !n || !!error || !path}>
            {saving ? <Spinner size={14} /> : t('addChapter.save')}
          </button>
        </div>
      </form>
    </Modal>
  );
}
