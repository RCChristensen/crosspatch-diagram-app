# Security

## Reporting a problem

Please report security problems privately, not in a public issue: on this repository's GitHub page, open the **Security and quality** tab
(called **Security** on some accounts) and choose **Report a vulnerability**. Only the maintainer sees the report.

It helps to include:

- the Crosspatch version (File > About) and your macOS version;
- what happens, and the steps or the file that make it happen;
- if a file is needed, a small one with made-up names and addresses. Please don't send drawings, configs or neighbor tables from a
  real network.

Crosspatch is a one-person project, so replies are best effort. A confirmed problem is fixed in the next release and listed in
`CHANGELOG.md` and `security-remediation/CHANGELOG.md`.

## Supported versions

Only the latest release gets fixes. Crosspatch is at 0.x: there are no long-term support versions.

## What protects you

- **No network.** The program contains no network code, and the installed app runs in the macOS App Sandbox without the network
  permission. Nothing you draw or paste leaves your Mac.
- **Only the files you choose.** The sandbox lets the app read and write only the files and folders you pick, plus its own folder.
- **Files from outside are handled with care.** Every reader of outside files (Visio, draw.io, pictures, spreadsheets, SQLite,
  stencil downloads) has size limits and turns a crash inside the reader into an error message. All of them are fuzzed (`fuzz/`).
- **Checked on every change.** `./check.sh` runs the tests, the dependency advisories (`cargo deny`) and the standing security checks
  in `audit.sh`.

The disk image is not yet signed by Apple: macOS asks you to right-click and choose Open the first time. Each release comes with a
manifest (`Crosspatch-<version>-manifest.txt`) that gives the SHA-256 of its disk image, so you can check the download.

## More detail

`security-remediation/` holds the audits (`AUDIT-*.md`), what data goes where (`DATA-FLOW.md`), how an audit is run
(`AUDIT-RUNBOOK.md`), and the open items (`REMAINING-ISSUES.md`).
