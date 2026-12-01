import { useState } from 'react';
import { Spinner } from './ui';
import { useI18n } from '../i18n';
import { entryWikiPassages, type RetranslateContext, type WikiEntry } from '../lib/wiki';

/**
 * A smart merge card's evidence: where each entry stands in the book, the original
 * beside its translation, loaded when the user opens it.
 */
export function MergePassages({ user, novelId, entries, label }: {
  user: string; novelId: number; entries: WikiEntry[]; label: (e: WikiEntry) => string;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [found, setFound] = useState<Record<string, RetranslateContext[]> | null>(null);
  const [failed, setFailed] = useState('');
  const toggle = async () => {
    setOpen(o => !o);
    if (found || open) return;
    try {
      const all = await Promise.all(entries.map(async e => [e.uid, await entryWikiPassages(user, novelId, e.uid)] as const));
      setFound(Object.fromEntries(all));
    } catch (e) {
      setFailed(String(e));
    }
  };
  return (
    <div data-merge-passages style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
      <button type="button" className="btn btn-ghost" data-merge-passages-toggle style={{ height: 30, padding: '0 10px', fontSize: 12, alignSelf: 'flex-start' }} onClick={toggle}>
        {t(open ? 'wiki.passagesHide' : 'wiki.passages')}
      </button>
      {open && !found && !failed && <Spinner size={14} />}
      {open && failed && <span role="alert" style={{ fontSize: 12 }}>{failed}</span>}
      {open && found && entries.map(e => (
        <div key={e.uid} data-merge-passage-entry style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
          <b style={{ fontSize: 12, overflowWrap: 'anywhere' }}>{label(e)}</b>
          {(found[e.uid] ?? []).length === 0 && <span className="muted" style={{ fontSize: 12 }}>{t('wiki.passagesNone')}</span>}
          {(found[e.uid] ?? []).map((p, i) => (
            <div key={i} data-merge-passage style={{ fontSize: 12, display: 'flex', flexDirection: 'column', gap: 2, paddingLeft: 8, borderLeft: '2px solid var(--line, rgba(127,127,127,.3))', overflowWrap: 'anywhere' }}>
              <span className="muted">{t('wiki.passageChapter', { n: p.chapter })}</span>
              {p.raw && <span><span className="muted">{t('wiki.passageRaw')}: </span>{p.raw}</span>}
              {p.translated && <span><span className="muted">{t('wiki.passageTranslated')}: </span>{p.translated}</span>}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}
