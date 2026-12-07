import { expect, test, type Page } from '@playwright/test';

// The next chapter comes in while the reader scrolls down. It used to lay out all of its
// paragraphs (300 here) in one frame: on a 4x slower CPU that frame took ~110-160 ms and
// the scroll stopped for it. Now it comes in a few paragraphs at a time, between frames
// (~30-40 ms at worst), and only once the reader is nearly through the chapter before.

async function openLongBook(page: Page, { paras = 300, start = 0 } = {}) {
  await page.addInitScript(({ paras, start }) => {
    localStorage.setItem('bennovel.onboarded', 'true');
    localStorage.setItem('bennovel.uiLang', JSON.stringify('en'));
    Object.defineProperty(Navigator.prototype, 'onLine', { get: () => false });
    const sections = Array.from({ length: 40 }, (_, s) => ({ label: null, pages: [s * 10 + 1, s * 10 + 10] }));
    const imported = {
      novelId: 1, title: 'Long Book', author: null, description: '', lang: 'en', format: 'pdf', sourceName: 'long.pdf', chapterCount: sections.length,
      createdAt: '2026-10-01T00:00:00.000Z', lastRead: { index: start, progress: 0, lastReadAt: new Date().toISOString() }
    };
    const book = { id: 7, format: 'pdf', title: 'Long Book', sections, pageImages: true };
    const sentence = 'The rain kept falling over the old harbour while the lanterns swung in the wind and nobody spoke. ';
    const w = window as unknown as Record<string, unknown>;
    w.isTauri = true;
    w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };
    let next = 1;
    const calls: unknown[] = [];
    w.__fullscreenCalls = calls;
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => next++,
      unregisterCallback: () => undefined,
      convertFileSrc: (p: string, proto: string) => `${proto}://localhost/${p}`,
      invoke: async (cmd: string, args: Record<string, unknown>) => {
        switch (cmd) {
          case 'take_opened_files': return [];
          case 'library_list': return [imported];
          case 'library_detail': return { book: imported, sections };
          case 'library_open': return { book, novelId: 1, lang: 'en', index: start, progress: 0 };
          case 'book_section':
            return { index: args.index, paragraphs: Array.from({ length: paras }, (_, i) => `${i + 1}. ${sentence.repeat(4)}`) };
          case 'replace_rules_get': return [{ from: 'harbour', to: 'harbor' }, { from: 'lanterns', to: 'lamps' }];
          case 'plugin:event|listen': return 1;
          case 'set_fullscreen': calls.push(args.on); return null;
          default: return null;
        }
      }
    };
  }, { paras, start });
  await page.goto('/');
  await page.getByText('Long Book').filter({ visible: true }).first().click();
  await page.getByRole('button', { name: /Continue/ }).filter({ visible: true }).first().click();
  await expect(page.locator(`[data-part="${start}"] p`).first()).toBeVisible();

}

test('the next chapter comes in without stopping the scroll', async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'one device is enough');
  await openLongBook(page);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  const r = await page.evaluate(async () => {
    const el = document.querySelector<HTMLElement>('.nx-scroll')!;
    const start = el.scrollHeight;
    const frames: number[] = [];
    let last = performance.now();
    // Down to the end of the first chapter and into the next one.
    while (el.scrollTop < start + 2000 && frames.length < 3000) {
      el.scrollTop += 120;
      await new Promise(r => requestAnimationFrame(r));
      const now = performance.now();
      frames.push(now - last);
      last = now;
    }
    return { worst: Math.round(Math.max(...frames)), parts: document.querySelectorAll('[data-part][data-ready]').length };
  });
  console.log('next chapter', JSON.stringify(r));
  expect(r.worst).toBeLessThan(90);
  // It lays out between frames, so it may still be coming in when the scroll stops.
  await expect(page.locator('[data-part="1"][data-ready]')).toBeAttached();
});

test('the full-screen button hides the bars and the header, and gives them back', async ({ page }) => {
  await openLongBook(page);
  const calls = () => page.evaluate(() => (window as unknown as { __fullscreenCalls: boolean[] }).__fullscreenCalls.slice());
  const chrome = page.getByTestId('reader-chrome');
  const showHeader = async () => {
    // At the top of the book the header always shows.
    await page.evaluate(() => { document.querySelector('.nx-scroll')!.scrollTop = 0; });
    await page.waitForTimeout(100);
    // Already there: a tap on the text.
    if (await chrome.getAttribute('data-hidden') === 'true') await page.locator('[data-part="0"] p').first().dispatchEvent('click');
    await expect(chrome).toHaveAttribute('data-hidden', 'false');
  };
  await showHeader();
  await page.getByLabel('Full screen', { exact: true }).click();
  await expect(chrome).toHaveAttribute('data-hidden', 'true');
  await expect.poll(calls).toContain(true);
  // A tap on the text brings the header back, with the button to leave.
  await page.locator('[data-part="0"] p').first().dispatchEvent('click');
  await expect(chrome).toHaveAttribute('data-hidden', 'false');
  await page.getByLabel('Exit full screen').click();
  await expect.poll(async () => (await calls()).at(-1)).toBe(false);
  await expect(page.getByLabel('Full screen', { exact: true })).toBeVisible();

  // Remembered: the next time the reader opens full screen, and leaving it gives the bars back.
  await showHeader();
  await page.getByLabel('Full screen', { exact: true }).click();
  await showHeader();
  await chrome.getByLabel('Back').click();
  await expect.poll(async () => (await calls()).at(-1)).toBe(false);
  await page.getByRole('button', { name: /Continue/ }).filter({ visible: true }).first().click();
  await expect.poll(async () => (await calls()).at(-1)).toBe(true);
});

test('the next chapter is added only once the reader is nearly through the current one', async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'one device is enough');
  await openLongBook(page);
  const parts = () => page.evaluate(() => [...document.querySelectorAll<HTMLElement>('[data-part]')].map(p => Number(p.dataset.part)));
  const scrollToEnd = (screensLeft: number) => page.evaluate(n => {
    const el = document.querySelector<HTMLElement>('.nx-scroll')!;
    const part = document.querySelector<HTMLElement>('[data-part="0"]')!;
    el.scrollTop = part.offsetTop + part.offsetHeight - el.clientHeight * (1 + n);
  }, screensLeft);
  await page.waitForTimeout(300);
  // Reading through the chapter: scrolling alone adds nothing.
  await scrollToEnd(4);
  await page.waitForTimeout(300);
  expect(await parts()).toEqual([0]);
  await expect(page.locator('[data-next-loading]')).toBeAttached();
  // Nearly through it: the next one comes in after it.
  await scrollToEnd(0.5);
  await expect.poll(parts).toEqual([0, 1]);
  await expect(page.locator('[data-part="1"][data-ready]')).toBeAttached();
});

test('the next chapter comes even when the scroll stops right at the edge where it is asked for', async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'one device is enough');
  // Short chapters, scrolled down steadily: the end marker can land exactly one screen
  // below the view. The observer said "in", the measure said "not yet", and the loader spun.
  await openLongBook(page, { paras: 40 });
  await page.waitForTimeout(300);
  await page.evaluate(async () => {
    const el = document.querySelector<HTMLElement>('.nx-scroll')!;
    const part = document.querySelector<HTMLElement>('[data-part="0"]')!;
    el.scrollTop = part.offsetTop + part.offsetHeight - el.clientHeight * 2.3;
    await new Promise(r => setTimeout(r, 200));
    // Down to the very end, then a pause there.
    while (el.scrollTop + el.clientHeight < el.scrollHeight - 1 && !document.querySelector('[data-part="1"]')) {
      el.scrollTop += 61;
      await new Promise(r => requestAnimationFrame(r));
    }
  });
  await expect(page.locator('[data-part="1"][data-ready]')).toBeAttached();
});

test('scrolling up into a chapter still coming in, the text on screen stays put', async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'one device is enough');
  await openLongBook(page, { paras: 120, start: 5 });
  await page.waitForTimeout(300);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  const jumps = await page.evaluate(async () => {
    const el = document.querySelector<HTMLElement>('.nx-scroll')!;
    const out: string[] = [];
    for (let k = 0; k < 260; k++) {
      const shown = [...el.querySelectorAll<HTMLElement>('p[data-i]')].filter(p => {
        const b = p.getBoundingClientRect();
        return b.bottom > 100 && b.top < el.clientHeight;
      });
      const before = shown.map(p => p.getBoundingClientRect().top);
      const was = el.scrollTop;
      el.scrollTop -= 400;
      const moved = el.scrollTop - was;
      await new Promise(r => requestAnimationFrame(r));
      await new Promise(r => setTimeout(r, 0));
      shown.forEach((p, n) => {
        const off = Math.round(p.getBoundingClientRect().top - (before[n] - moved));
        if (p.isConnected && Math.abs(off) > 1) out.push(`${k}: ${off}px in part ${p.closest('[data-part]')?.getAttribute('data-part')}`);
      });
    }
    return out;
  });
  // It went up through a few chapters that came in above it.
  await expect(page.locator('[data-part="3"][data-ready]')).toBeAttached();
  expect(jumps).toEqual([]);
});

test('low-end mode keeps three chapters, and the text stays put as they come and go', async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'one device is enough');
  await page.addInitScript(() => localStorage.setItem('bennovel.lowEnd', 'true'));
  await openLongBook(page, { paras: 40 });
  await expect(page.locator('html')).toHaveAttribute('data-lite', '');
  await page.waitForTimeout(300);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  // Down through several chapters, then back up to the first; every visible paragraph is
  // checked to move only by the scroll itself.
  const run = (dir: number, frames: number) => page.evaluate(async ({ dir, frames }) => {
    const el = document.querySelector<HTMLElement>('.nx-scroll')!;
    const jumps: string[] = [];
    let most = 0;
    for (let k = 0; k < frames; k++) {
      const shown = [...el.querySelectorAll<HTMLElement>('p[data-i]')].filter(p => {
        const b = p.getBoundingClientRect();
        return b.bottom > 100 && b.top < el.clientHeight;
      });
      const before = shown.map(p => p.getBoundingClientRect().top);
      const was = el.scrollTop;
      el.scrollTop += dir * 300;
      const moved = el.scrollTop - was;
      await new Promise(r => requestAnimationFrame(r));
      await new Promise(r => setTimeout(r, 0));
      shown.forEach((p, n) => {
        const off = Math.round(p.getBoundingClientRect().top - (before[n] - moved));
        if (p.isConnected && Math.abs(off) > 1) jumps.push(`${k}: ${off}px in part ${p.closest('[data-part]')?.getAttribute('data-part')}`);
      });
      most = Math.max(most, el.querySelectorAll('[data-part]').length);
    }
    const parts = [...el.querySelectorAll<HTMLElement>('[data-part]')].map(p => Number(p.dataset.part));
    return { jumps, most, parts };
  }, { dir, frames });
  const down = await run(1, 400);
  expect(down.most).toBeLessThanOrEqual(3);
  expect(down.parts[0]).toBeGreaterThan(2);
  expect(down.jumps).toEqual([]);
  const up = await run(-1, 600);
  expect(up.most).toBeLessThanOrEqual(3);
  expect(up.jumps).toEqual([]);
  await expect(page.locator('[data-part="0"][data-ready]')).toBeAttached();
});
