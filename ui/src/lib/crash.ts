// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

import { api } from './backend.ts';

/**
 * Hands uncaught errors and rejected promises of the window to the shell's crash reports (B26). Only `Error`s are
 * passed on (the app's own error codes are strings and are handled where they happen), as the class and the
 * stack; the shell drops the message and saves nothing unless the user turned crash reports on.
 */
export function installErrorReports(target: Pick<Window, 'addEventListener'> = window): void {
  const send = (err: unknown): void => {
    if (!(err instanceof Error)) return;
    try {
      void api.reportUiError(err.name, err.stack ?? '').catch(() => {});
    } catch {
      // The backend is not up yet: nothing to report to.
    }
  };
  target.addEventListener('error', (e) => send((e as ErrorEvent).error));
  target.addEventListener('unhandledrejection', (e) => send((e as PromiseRejectionEvent).reason));
}
