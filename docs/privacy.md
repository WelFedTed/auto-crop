<!-- SPDX-License-Identifier: MIT OR Apache-2.0 -->
<!-- SPDX-FileCopyrightText: 2026 Auto Crop contributors -->

# Privacy

Auto Crop works on your computer. It has no account, sends no telemetry, and your pictures never
leave your machine. It makes no network request unless you turn on crash reports (below).

## What stays on your computer

- **Your pictures** are read and written only where you point the app.
- **Backups** of the originals that Auto Crop replaces are full copies, kept in
  `%LOCALAPPDATA%\AutoCrop\backups` for as long as Settings > Backups keep says.
- **Logs** hold no picture content, and file paths are replaced by a short hash.
- **Settings** are in `%LOCALAPPDATA%\AutoCrop\settings.toml`.

## Crash reports (off unless you turn them on)

**Settings > Privacy > Send crash reports** is off when you install Auto Crop. If you turn it on,
then whenever Auto Crop crashes, it saves a short report in `%LOCALAPPDATA%\AutoCrop\crash-reports`
and does nothing else at that moment. The next time Auto Crop starts, it sends the waiting reports
in the background to the project's crash server, `crashes.bashfulbuck.dev`. A report that was
received is deleted from your computer.

**A report holds:**

- the Auto Crop version, such as `0.0.10`;
- the Windows version and build, such as `Windows 11 (26300)`, and the processor type (`x64`);
- the graphics card and its driver version;
- the kind of error (a panic, an error class, or a Windows code such as `0xc0000005`) and whether
  the app stopped;
- where in Auto Crop's code it happened: a file and line of Auto Crop's own source code, or a
  program file name (such as `auto-crop.exe`) and a number inside it;
- how many seconds the app had been running, and up to 16 fixed words from the code saying what it
  was doing, such as `startup`, `open` or `save`;
- a random number made for that one report, so that a report sent twice counts once;
- an error message, but only when it is fixed text written in the code.

**A report never holds:** your name or user name, file or folder names, titles, picture or
document content, email or web addresses, IP addresses, passwords or tokens, log lines, or any id
of you or your computer. An error message with anything filled into it is left out.

When the server receives a report it necessarily sees the network address the request comes from,
as any web server does; the report itself does not contain it.

**Turning it off** deletes the reports that have not been sent yet. At most 10 reports wait at any
time. Development builds of Auto Crop never send reports.

The crash server is run by the Auto Crop maintainer and is used only to find and fix crashes.
