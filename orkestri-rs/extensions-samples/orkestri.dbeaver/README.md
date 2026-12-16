# DBeaver

[DBeaver Community](https://github.com/dbeaver/dbeaver) (Apache-2.0), the open-source database tool, inside an
Orkestri card as its own window. Not made or endorsed by DBeaver Corp.

- **Installing it** downloads the portable DBeaver CE for Windows x64 named in `orkestri-extension.json` from DBeaver's
  GitHub release (a zip, no installer), checks its size and sha256, and unpacks it into
  `<profile>\apps\dbeaver\<version>` (`strip` drops the zip's `dbeaver\` folder). The zip carries its own Java runtime
  (`jre\`), which `dbeaver.exe` loads in its own process: one process per card, nothing else to install. This package
  holds no DBeaver file.
- **One DBeaver per card:** each card has its own workspace (`-data`, `instances\<card>\workspace` in the extension's
  data folder): its connections, scripts and settings. Two cards cannot share one (DBeaver locks its workspace), so a
  new card starts with no connections. Shared by the cards, in the extension's data folder: Eclipse's configuration
  area (`-configuration`, `configuration\<version>`, a new one per DBeaver version so an update never meets the old
  one's cache) and DBeaver's drivers and secure storage (`DBEAVER_DATA`, `DBeaverData\`). It never touches a DBeaver
  of the person's own.
- **Started with** `-nosplash` (no splash window outside the card) and `-Dproduct.config.disable=true` (no first-run
  "Product Configuration" wizard: it opens before the main window, and cancelling it quits DBeaver).
  `--launcher.appendVmargs` keeps the `-vmargs` of `dbeaver.ini`.
- Closing the card, disabling the extension or closing Orkestri ends DBeaver and everything it started (its WebView2
  helper included).
- No agent ops and no canvas zoom: DBeaver offers no way in from outside and no live UI zoom.
- Measured (26.3.0, a fresh data folder, off screen): main window shown 9 to 21 s after the start, one `dbeaver.exe`
  (about 380 MB working set) plus one `msedgewebview2.exe`; two cards ran side by side.
