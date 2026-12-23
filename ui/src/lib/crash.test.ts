// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { defaultSettings } from './settings-defaults.ts';

const read = (p: string): string => readFileSync(new URL(p, import.meta.url), 'utf8');

test('crash reports are off by default, like the engine (B26)', () => {
  assert.equal(defaultSettings().crashReports, false);
  assert.match(read('../../../crates/engine/src/settings.rs'), /crash_reports: false,/);
});

test('window errors reach the shell by the registered command name', () => {
  const app = read('../../../crates/shell/src/app.rs');
  assert.match(app, /fn report_ui_error\(name: String, stack: String\)/);
  assert.match(app, /\n\s+report_ui_error,\n/);
  assert.match(read('./backend.ts'), /invoke<void>\('report_ui_error', \{ name, stack \}\)/);
  // Installed before the app mounts, so an error during start-up is caught too.
  const main = read('../main.ts');
  assert.ok(main.indexOf('installErrorReports();') < main.indexOf('mount(App'));
});

test('the Settings switch says what is sent and what is not', () => {
  const s = read('./strings.ts');
  for (const w of ['app version', 'Windows version', 'graphics card', 'never holds your name', 'file names', 'deletes reports']) {
    assert.ok(s.includes(w), w);
  }
});
