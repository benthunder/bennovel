import type { AtRule, Declaration, Plugin, Rule } from 'postcss';
import { colorMixFallback, rgbVarValue } from '../src/lib/colorMix';

const SCOPE = '.no-color-mix';

// `:root { … }` → `:root.no-color-mix { … }`, anything else → `.no-color-mix x { … }`.
function scoped(selector: string): string {
  return selector.split(',').map(s => s.trim()).map(s =>
    s.startsWith(':root') ? `:root${SCOPE}${s.slice(5)}` : `${SCOPE} ${s}`
  ).join(', ');
}

/**
 * Fallbacks for color-mix(), which the iOS 12 WebView lacks. Each one goes in a copy
 * of its rule scoped to `.no-color-mix` (set on <html> at startup): a fallback placed
 * before the original would not work for custom properties (the last one always wins)
 * and the minifier drops it for some properties. Hex colour variables also get an
 * `-rgb` companion the fallbacks read.
 */
export function legacyColors(): Plugin {
  const scopedRules = new WeakMap<Rule, Rule>();
  return {
    postcssPlugin: 'legacy-colors',
    Declaration(decl: Declaration) {
      if (decl.prop.startsWith('--') && !decl.prop.endsWith('-rgb')) {
        const rgb = rgbVarValue(decl.value);
        if (rgb) decl.cloneAfter({ prop: `${decl.prop}-rgb`, value: rgb });
      }
      if (!decl.value.includes('color-mix(')) return;
      const fallback = colorMixFallback(decl.value);
      const rule = decl.parent;
      const inKeyframes = rule?.parent?.type === 'atrule' && /keyframes$/.test((rule.parent as AtRule).name);
      if (rule?.type !== 'rule' || inKeyframes) {
        decl.cloneBefore({ value: fallback });
        return;
      }
      let legacy = scopedRules.get(rule as Rule);
      if (!legacy) {
        legacy = (rule as Rule).clone({ selector: scoped((rule as Rule).selector), nodes: [] });
        rule.after(legacy);
        scopedRules.set(rule as Rule, legacy);
      }
      legacy.append({ prop: decl.prop, value: fallback, important: decl.important });
    }
  };
}
