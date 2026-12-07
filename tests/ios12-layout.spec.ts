import { expect, test, type Page } from '@playwright/test';

// The iPad mini 2 runs iOS 12, whose WebView (Safari 12) drops CSS it does not know.
// Chromium stands in for it here: the rules and values Safari 12 ignores are removed
// from the page's stylesheets, then the app must still fill the screen and show its UI.

test.use({ viewport: { width: 768, height: 1024 }, deviceScaleFactor: 1 });

// Selectors and values Safari 12 does not parse; a rule or declaration using one is dropped.
async function emulateSafari12Css(page: Page) {
  await page.evaluate(() => {
    const badSelector = /:(has|is|where)\(|:focus-visible/;
    const badValue = /\d(dvh|svh|lvh|dvw|svw|lvw)\b|clamp\(/;
    const badProps = ['aspect-ratio', 'accent-color', 'text-wrap', 'translate', 'scale', 'rotate'];
    const strip = (parent: CSSStyleSheet | CSSGroupingRule) => {
      for (let i = parent.cssRules.length - 1; i >= 0; i--) {
        const rule = parent.cssRules[i];
        if (rule instanceof CSSSupportsRule) {
          // Safari 12 answers false for features it lacks, so `not (...)` blocks apply there.
          const cond = rule.conditionText;
          const lacks = badValue.test(cond) || badSelector.test(cond) || badProps.some(p => cond.includes(`${p}:`));
          if (lacks && /^not\b/.test(cond.trim())) {
            const inner = Array.from(rule.cssRules, r => r.cssText);
            parent.deleteRule(i);
            inner.reverse().forEach(text => parent.insertRule(text, i));
          } else if (lacks) parent.deleteRule(i);
          else strip(rule);
        } else if (rule instanceof CSSGroupingRule) {
          strip(rule);
        } else if (rule instanceof CSSStyleRule) {
          if (badSelector.test(rule.selectorText)) { parent.deleteRule(i); continue; }
          for (const prop of Array.from(rule.style)) {
            if (badProps.includes(prop) || badValue.test(rule.style.getPropertyValue(prop))) rule.style.removeProperty(prop);
          }
        }
      }
    };
    for (const sheet of Array.from(document.styleSheets)) {
      try { strip(sheet); } catch { /* cross-origin sheet */ }
    }
    // Inline styles React wrote.
    for (const el of Array.from(document.querySelectorAll<HTMLElement>('[style]'))) {
      for (const prop of Array.from(el.style)) {
        if (badProps.includes(prop) || badValue.test(el.style.getPropertyValue(prop))) el.style.removeProperty(prop);
      }
    }
  });
}

const book = (novelId: number, title: string) => ({
  novelId, title, author: null, description: '', lang: 'vi', format: 'txt', sourceName: `${title}.txt`, chapterCount: 3,
  createdAt: '2026-10-01T00:00:00.000Z', lastRead: { index: 0, progress: 0, lastReadAt: '2026-12-01T00:00:00.000Z' }
});
const books = [book(1, 'Võ Động Càn Khôn'), book(2, 'Đấu Phá Thương Khung')];

// The native side, stood in for with two books on the device; nothing reaches a server.
async function openApp(page: Page) {
  await page.addInitScript(({ books }) => {
    localStorage.setItem('bennovel.onboarded', 'true');
    localStorage.setItem('bennovel.uiLang', JSON.stringify('vi'));
    Object.defineProperty(Navigator.prototype, 'onLine', { get: () => false });
    const w = window as unknown as Record<string, unknown>;
    let next = 1;
    w.isTauri = true;
    w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => next++,
      unregisterCallback: () => undefined,
      convertFileSrc: (p: string, proto: string) => `${proto}://localhost/${p}`,
      invoke: async (cmd: string, args: { novelId?: number }) => {
        switch (cmd) {
          case 'take_opened_files': return [];
          case 'library_list': return books;
          case 'library_detail': {
            const b = books.find(x => x.novelId === args?.novelId) ?? books[0];
            return { book: b, sections: [1, 2, 3].map(i => ({ label: `Chương ${i}`, pages: null })) };
          }
          case 'ai_marks': return [];
          case 'ai_progress': return [];
          default: return null;
        }
      }
    };
  }, { books });
  await page.goto('/');
  await expect(page.locator('.app')).toBeAttached();
  await emulateSafari12Css(page);
}

/** Texts drawn inside the window, so a screen pushed off it or collapsed shows none. */
const visibleTexts = (page: Page) => page.evaluate(() => {
  const walker = document.createTreeWalker(document.querySelector('.app')!, NodeFilter.SHOW_TEXT);
  let n = 0;
  for (let t = walker.nextNode(); t; t = walker.nextNode()) {
    if (!t.textContent?.trim()) continue;
    const r = (t.parentElement as Element).getBoundingClientRect();
    if (r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < innerHeight) n++;
  }
  return n;
});

const shot = (page: Page, name: string) => page.screenshot({ path: `test-results/ios12/${name}.png` });

test.beforeEach(({}, info) => {
  test.skip(info.project.name !== 'desktop', 'one iPad viewport is enough');
});

test('the app shell fills the iPad screen without dvh', async ({ page }) => {
  await openApp(page);
  expect(await page.locator('.app').boundingBox()).toEqual({ x: 0, y: 0, width: 768, height: 1024 });
});

test('the library shows its books on screen, covers at their 0.7 ratio', async ({ page }) => {
  await openApp(page);
  await page.getByText('Võ Động Càn Khôn').first().waitFor();
  await emulateSafari12Css(page);
  await page.waitForTimeout(500); // let the screen's slide-in finish
  const screen = (await page.locator('.screen').first().boundingBox())!;
  expect(screen.y).toBe(0);
  expect(screen.height).toBe(1024);
  expect(await visibleTexts(page)).toBeGreaterThan(5);
  const covers = page.locator('.cover--ratio');
  expect(await covers.count()).toBeGreaterThan(0);
  for (const cover of await covers.all()) {
    const b = (await cover.boundingBox())!;
    expect(b.height).toBeCloseTo(b.width / 0.7, 0);
    await expect(cover).toBeInViewport();
  }
  await shot(page, 'library');
});

test('a book page opens with its cover and chapters on screen', async ({ page }) => {
  await openApp(page);
  await page.getByText('Võ Động Càn Khôn').first().click();
  await page.getByText('Chương 1').first().waitFor();
  await page.waitForTimeout(500);
  await emulateSafari12Css(page);
  await expect(page.getByText('Chương 1').first()).toBeInViewport();
  expect(await visibleTexts(page)).toBeGreaterThan(5);
  const cover = page.locator('.cover--ratio').first();
  const b = (await cover.boundingBox())!;
  expect(b.height).toBeCloseTo(b.width / 0.7, 0);
  await shot(page, 'book');
});

test('the Profile screen fits the iPad width', async ({ page }) => {
  await openApp(page);
  await page.getByText('Cá nhân').first().click();
  await page.waitForTimeout(500);
  await emulateSafari12Css(page);
  expect(await visibleTexts(page)).toBeGreaterThan(10);
  const overflow = await page.locator('.screen').last().evaluate(el => el.scrollWidth - el.clientWidth);
  expect(overflow).toBeLessThanOrEqual(0);
  await shot(page, 'profile');
});
