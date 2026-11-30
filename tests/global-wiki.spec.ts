import { expect, test, type Page } from '@playwright/test';

// Profile → Global wiki: the user's own source → dest pairs for every book. The native
// side is stood in for with a list kept in the page; nothing reaches a server.

async function nativeApp(page: Page) {
  await page.addInitScript(() => {
    localStorage.setItem('bennovel.onboarded', 'true');
    localStorage.setItem('bennovel.uiLang', JSON.stringify('en'));
    Object.defineProperty(Navigator.prototype, 'onLine', { get: () => false });
    const w = window as unknown as Record<string, unknown>;
    let next = 1;
    type Row = { uid: string; source: string; dest: string; langSource: string; langDest: string; type: string; extraInfo: string; updatedAt: number };
    const rows: Row[] = [
      { uid: 'g1', source: '武当派', dest: 'Võ Đang phái', langSource: 'zh', langDest: 'vi', type: 'faction', extraInfo: '', updatedAt: 1 }
    ];
    w.__rows = rows;
    w.isTauri = true;
    w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => next++,
      unregisterCallback: () => undefined,
      convertFileSrc: (p: string, proto: string) => `${proto}://localhost/${p}`,
      invoke: async (cmd: string, args: Record<string, unknown>) => {
        switch (cmd) {
          case 'take_opened_files': return [];
          case 'library_list': return [];
          case 'llm_config_get': return { provider: 'openai', baseUrl: 'https://api.openai.com/v1', model: 'gpt-4o-mini', hasKey: true };
          case 'ai_parallel_get': return { value: 3, default: 3, min: 1, max: 10 };
          case 'global_wiki_list': return rows.map(r => ({ ...r }));
          case 'global_wiki_save': {
            const e = args.entry as Omit<Row, 'uid' | 'updatedAt'> & { uid?: string };
            const taken = rows.find(r => r.uid !== e.uid && r.source === e.source && r.langSource === e.langSource && r.langDest === e.langDest);
            if (taken) throw 'global-wiki-taken';
            const row = { ...e, uid: e.uid ?? `g${rows.length + 1}`, updatedAt: Date.now() } as Row;
            const at = rows.findIndex(r => r.uid === row.uid);
            if (at >= 0) rows[at] = row; else rows.push(row);
            return row;
          }
          case 'global_wiki_remove': {
            const at = rows.findIndex(r => r.uid === args.uid);
            if (at >= 0) rows.splice(at, 1);
            return null;
          }
          default: return null;
        }
      }
    };
  });
}

const rows = (page: Page) => page.evaluate(() => (window as unknown as { __rows: { source: string; dest: string; langSource: string }[] }).__rows.map(r => `${r.source}|${r.dest}|${r.langSource}`));

test('global wiki entries are added, kept one per source and languages, and removed', async ({ page }) => {
  await nativeApp(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Profile' }).filter({ visible: true }).first().click();
  const row = page.locator('[data-setting-global-wiki]');
  await expect(row).toContainText('1 entries');
  await row.click();
  const dialog = page.getByRole('dialog', { name: 'Global wiki' });
  await expect(dialog.locator('[data-global-row]')).toHaveCount(1);

  // Add one.
  await dialog.getByRole('button', { name: 'Add entry' }).click();
  const form = page.getByRole('dialog', { name: 'Global wiki' });
  await form.getByLabel('Source', { exact: true }).fill('Baek Ho');
  await form.getByLabel('Dest', { exact: true }).fill('Bạch Hổ');
  await form.getByLabel('Source language').selectOption('ko');
  await form.getByRole('button', { name: 'Save' }).click();
  await expect(dialog.locator('[data-global-row]')).toHaveCount(2);
  await expect(row).toContainText('2 entries');

  // The same source and languages again is refused.
  await dialog.getByRole('button', { name: 'Add entry' }).click();
  await form.getByLabel('Source', { exact: true }).fill('Baek Ho');
  await form.getByLabel('Dest', { exact: true }).fill('Bạch Hồ');
  await form.getByLabel('Source language').selectOption('ko');
  await form.getByRole('button', { name: 'Save' }).click();
  await expect(form.getByRole('alert')).toHaveText('This source already has an entry for these languages.');
  await form.getByRole('button', { name: 'Cancel' }).click();

  // Search, then remove.
  await dialog.getByRole('searchbox', { name: 'Search the global wiki' }).fill('bạch');
  await expect(dialog.locator('[data-global-row]')).toHaveCount(1);
  await dialog.locator('[data-global-row="Baek Ho"]').click();
  await form.getByRole('button', { name: 'Remove' }).click();
  await expect(dialog.locator('[data-global-row]')).toHaveCount(0);
  expect(await rows(page)).toEqual(['武当派|Võ Đang phái|zh']);
});
