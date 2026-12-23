// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

export default defineConfig({
  base: './',
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: {
    target: 'es2022',
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    // Not minified: a crash report from the window (B26) then names real functions and lines of the
    // bundle. The bundle is compressed inside the executable anyway.
    minify: false,
    // The shell CSP allows no data: URLs, so fonts and images must stay files.
    assetsInlineLimit: 0,
  },
});
