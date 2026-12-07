import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { legacyColors } from './scripts/postcssLegacyColors';

// Tauri expects a fixed port and exposes TAURI_DEV_HOST when running on a mobile device.
const host = process.env.TAURI_DEV_HOST;

// iOS builds also run on iOS 12 (Safari 12 WebView), so their syntax is lowered further.
function buildTarget(platform: string | undefined): string {
  if (platform === 'windows') return 'chrome105';
  if (platform === 'ios') return 'safari12';
  return 'safari15';
}

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  css: { postcss: { plugins: [legacyColors()] } },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
    watch: { ignored: ['**/src-tauri/**'] }
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    target: buildTarget(process.env.TAURI_ENV_PLATFORM),
    minify: !process.env.TAURI_ENV_DEBUG ? 'oxc' : false,
    sourcemap: !!process.env.TAURI_ENV_DEBUG
  }
});
