import { useState } from 'react';
import { Checkbox, Spinner } from './ui';
import { useI18n } from '../i18n';
import { removeWikiEntries, wikiMergeJunk, type JunkReason, type WikiEntry } from '../lib/wiki';
import { useApp } from '../store/AppStore';

/**
 * Smart merge's clean-up: entries that are not names (titles, common nouns) or that no
 * translated chapter mentions, for the user to pick and remove. Titles are ticked;
 * unmentioned ones wait for the user.
 */
export function WikiJunkSection({ novelId, label, onRemoved }: {
  novelId: number; label: (e: WikiEntry) => string; onRemoved: () => void;
}) {
  const { t } = useI18n();
  const app = useApp();
  const user = app.libKey;
  const [list, setList] = useState<{ entry: WikiEntry; reason: JunkReason }[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(() => new Set());
  const [busy, setBusy] = useState(false);
  const find = async () => {
    setBusy(true);
    try {
      const found = await wikiMergeJunk(user, novelId);
      setList(found);
      setPicked(new Set(found.filter(j => j.reason === 'common_noun').map(j => j.entry.uid)));
    } catch (e) {
      app.showToast(String(e));
    } finally {
      setBusy(false);
    }
  };
  const toggle = (uid: string) => setPicked(p => {
    const n = new Set(p);
    if (n.has(uid)) n.delete(uid); else n.add(uid);
    return n;
  });
  const remove = async () => {
    if (!picked.size || busy) return;
    setBusy(true);
    try {
      const n = await removeWikiEntries(user, [...picked]);
      setList(l => l?.filter(j => !picked.has(j.entry.uid)) ?? null);
      setPicked(new Set());
      app.showToast(t('wiki.junkRemoved', { n }));
      onRemoved();
    } catch (e) {
      app.showToast(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section data-wiki-junk style={{ display: 'flex', flexDirection: 'column', gap: 6, padding: '10px 12px', borderRadius: 16, background: 'var(--frost)' }}>
      <div style={{ fontSize: 13, fontWeight: 700 }}>{t('wiki.junk')}</div>
      <span className="muted" style={{ fontSize: 12 }}>{t('wiki.junkSub')}</span>
      {!list && (
        <button type="button" className="btn btn-secondary" data-wiki-junk-find style={{ height: 34, padding: '0 12px', alignSelf: 'flex-start' }} disabled={busy} onClick={find}>
          {busy ? <Spinner size={13} /> : t('wiki.junkFind')}
        </button>
      )}
      {list && list.length === 0 && <span className="muted" style={{ fontSize: 13 }}>{t('wiki.junkNone')}</span>}
      {list && list.length > 0 && (
        <>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4, maxHeight: '30vh', overflowY: 'auto' }}>
            {list.map(j => (
              <div key={j.entry.uid} data-wiki-junk-entry>
                <Checkbox checked={picked.has(j.entry.uid)} onChange={() => toggle(j.entry.uid)} size={20}>
                  <span style={{ display: 'flex', gap: 6, flexWrap: 'wrap', alignItems: 'baseline', fontSize: 13, minWidth: 0 }}>
                    <span style={{ overflowWrap: 'anywhere' }}>{label(j.entry)}</span>
                    <span className="tag tag-neutral" style={{ fontSize: 11 }}>{t(`wiki.kind.${j.entry.kind}`)}</span>
                    <span className={`tag ${j.reason === 'common_noun' ? 'tag-accent-2' : 'tag-neutral'}`} style={{ fontSize: 11 }}>{t(`wiki.junk.${j.reason}`)}</span>
                  </span>
                </Checkbox>
              </div>
            ))}
          </div>
          <button type="button" className="btn btn-secondary" data-wiki-junk-remove style={{ height: 34, padding: '0 12px', alignSelf: 'flex-start' }} disabled={busy || !picked.size} onClick={remove}>
            {busy ? <Spinner size={13} /> : t('wiki.junkRemove', { n: picked.size })}
          </button>
        </>
      )}
    </section>
  );
}
