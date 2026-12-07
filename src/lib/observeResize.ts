/**
 * Calls `onResize` whenever `el` changes size; returns the cleanup.
 * Falls back to window resizes where ResizeObserver is missing (iOS 12 WebView).
 */
export function observeResize(el: Element, onResize: () => void): () => void {
  if (typeof ResizeObserver !== 'undefined') {
    const ro = new ResizeObserver(() => onResize());
    ro.observe(el);
    return () => ro.disconnect();
  }
  onResize();
  window.addEventListener('resize', onResize);
  return () => window.removeEventListener('resize', onResize);
}
