/**
 * Flex `gap` emulated with child margins on engines without it (iOS 12 WebView,
 * Safari < 14.1). Only elements whose CSS rule or inline style sets a gap are touched.
 */

type Side = 'marginTop' | 'marginLeft' | 'marginBottom';

// What this file set on each child, so it never overrides a margin set elsewhere.
const ours = new WeakMap<HTMLElement, Partial<Record<Side, string>>>();

export function supportsFlexGap(): boolean {
  const el = document.createElement('div');
  el.style.cssText = 'display:flex;flex-direction:column;row-gap:1px;position:absolute;visibility:hidden';
  el.append(document.createElement('div'), document.createElement('div'));
  document.body.append(el);
  const ok = el.scrollHeight === 1;
  el.remove();
  return ok;
}

function gapSelector(): string {
  const found = new Set<string>(['[style*="gap"]']);
  const walk = (rules: CSSRuleList) => {
    for (const r of Array.from(rules)) {
      if (r instanceof CSSStyleRule && (r.style.rowGap || r.style.columnGap)) found.add(r.selectorText);
      else if ('cssRules' in r) walk((r as CSSGroupingRule).cssRules);
    }
  };
  for (const sheet of Array.from(document.styleSheets)) {
    try { walk(sheet.cssRules); } catch { /* cross-origin sheet */ }
  }
  return [...found].join(', ');
}

function setMargin(child: HTMLElement, side: Side, value: string) {
  const mine = ours.get(child) ?? {};
  const current = child.style[side];
  if (current && current !== mine[side]) return;
  if (!current && value && getComputedStyle(child)[side] !== '0px') return;
  if (current === value) return;
  child.style[side] = value;
  mine[side] = value;
  ours.set(child, mine);
}

function applyGap(el: HTMLElement) {
  const cs = getComputedStyle(el);
  if (!cs.display.endsWith('flex')) return;
  const row = parseFloat(cs.rowGap) || 0;
  const col = parseFloat(cs.columnGap) || 0;
  if (!row && !col) return;
  const column = cs.flexDirection.startsWith('column');
  const wrap = cs.flexWrap !== 'nowrap';
  let first = true;
  for (const child of Array.from(el.children) as HTMLElement[]) {
    const ccs = getComputedStyle(child);
    if (ccs.display === 'none' || ccs.position === 'absolute' || ccs.position === 'fixed') continue;
    if (column) setMargin(child, 'marginTop', first ? '' : `${row}px`);
    else {
      setMargin(child, 'marginLeft', first ? '' : `${col}px`);
      if (wrap) setMargin(child, 'marginBottom', `${row}px`);
    }
    first = false;
  }
}

/** Keeps gaps emulated under `root` as React adds and restyles elements. */
export function startFlexGapPolyfill(root: HTMLElement): void {
  if (supportsFlexGap()) return;
  const selector = gapSelector();
  const pending = new Set<HTMLElement>();
  let frame = 0;
  const queue = (el: Element | null) => {
    if (el instanceof HTMLElement && el.matches(selector)) pending.add(el);
  };
  const flush = () => {
    frame = 0;
    pending.forEach(applyGap);
    pending.clear();
  };
  new MutationObserver(records => {
    for (const r of records) {
      queue(r.target as Element);
      if (r.type === 'attributes') queue((r.target as Element).parentElement);
      r.addedNodes.forEach(n => {
        if (!(n instanceof HTMLElement)) return;
        queue(n);
        n.querySelectorAll(selector).forEach(queue);
      });
    }
    if (pending.size && !frame) frame = requestAnimationFrame(flush);
  }).observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ['style', 'class'] });
  root.querySelectorAll(selector).forEach(queue);
  flush();
}
