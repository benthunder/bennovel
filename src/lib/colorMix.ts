/**
 * color-mix() with a fallback for engines without it (iOS 12 WebView, Safari < 16.2).
 * The string helpers are pure so the build's PostCSS step reuses them for CSS files.
 */

const HEX = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i;
const VAR = /^var\(\s*(--[\w-]+)\s*\)$/;
const MIX = /color-mix\(\s*in srgb\s*,\s*(var\([^)]*\)|[^,\s]+)\s+([\d.]+)%\s*,\s*(var\([^)]*\)|[^,)\s]+)\s*\)/g;
// What an unknown colour (currentColor, a missing -rgb var) falls back to.
const NEUTRAL_RGB = '127, 127, 127';

function hexRgb(hex: string): [number, number, number] | null {
  const m = HEX.exec(hex.trim());
  if (!m) return null;
  const h = m[1].length === 3 ? [...m[1]].map(c => c + c).join('') : m[1];
  return [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16)) as [number, number, number];
}

/** The `r, g, b` value a `--name-rgb` companion of `--name: value` gets, or null. */
export function rgbVarValue(value: string): string | null {
  const rgb = hexRgb(value);
  if (rgb) return rgb.join(', ');
  const v = VAR.exec(value.trim());
  return v ? `var(${v[1]}-rgb, ${NEUTRAL_RGB})` : null;
}

function withAlpha(color: string, alpha: number): string {
  const rgb = hexRgb(color);
  if (rgb) return `rgba(${rgb.join(', ')}, ${alpha})`;
  const v = VAR.exec(color);
  return `rgba(${v ? `var(${v[1]}-rgb, ${NEUTRAL_RGB})` : NEUTRAL_RGB}, ${alpha})`;
}

function mixOne(a: string, pct: number, b: string): string {
  if (b === 'transparent') return withAlpha(a, pct / 100);
  const ra = hexRgb(a), rb = hexRgb(b);
  if (ra && rb) return `rgb(${ra.map((c, i) => Math.round(c * pct / 100 + rb[i] * (1 - pct / 100))).join(', ')})`;
  // Theme colours: a minor tint becomes translucent over whatever is behind.
  return pct >= 50 ? a : withAlpha(a, pct / 100);
}

/** `value` with every `color-mix(in srgb, …)` replaced by an approximation Safari 12 reads. */
export function colorMixFallback(value: string): string {
  return value.replace(MIX, (_, a: string, pct: string, b: string) => mixOne(a.trim(), Number(pct), b.trim()));
}

const SUPPORTED = typeof CSS !== 'undefined' && CSS.supports('color', 'color-mix(in srgb, red 50%, blue)');

/** `color` at `pct`% over `base`, for inline styles. */
export function mix(color: string, pct: number, base = 'transparent'): string {
  const value = `color-mix(in srgb, ${color} ${pct}%, ${base})`;
  return SUPPORTED ? value : colorMixFallback(value);
}

/** Inline CSS variables plus the `-rgb` companions the fallbacks read. */
export function withRgbVars(vars: Record<string, string> | undefined): Record<string, string> | undefined {
  if (!vars || SUPPORTED) return vars;
  const out = { ...vars };
  for (const [k, v] of Object.entries(vars)) {
    const rgb = rgbVarValue(v);
    if (rgb) out[`${k}-rgb`] = rgb;
  }
  return out;
}

/** Marks the page so the build's scoped fallbacks for colour variables apply. */
export function markColorMixSupport(root: HTMLElement): void {
  if (!SUPPORTED) root.classList.add('no-color-mix');
}
