# drawDB

[drawDB](https://github.com/drawdb-io/drawdb) (AGPL-3.0), the database diagram editor, inside an Orkestri card.

- **A page app** (`"page"` in the manifest, BUGS #396): `page/index.html` of this package opens in a portal card as a
  local page (WebView2 maps the package's folder to an https name of its own), so there is no server, no program and
  no browser. Nothing is downloaded: Monaco and the icon fonts (Bootstrap Icons 1.11.1, Font Awesome Free 6.5.2) are
  bundled instead of taken from CDNs, and Vercel analytics is removed.
- **Built from source**: drawDB tag `v1.9.0`, commit `a249c7fb730c2de9b5c2ce6e863f2ea7344ac372`, with
  `page/orkestri.patch` applied (`git apply`, then `npm ci` and `npx vite build`; `page/` is the `dist/` output).
  The patch sets Vite `base: './'`, runs only the editor in a memory router, and adds `src/orkestri.jsx`
  (`window.ork`). Its licence is `page/LICENSE-drawdb` (AGPL-3.0); the source is the commit above plus the patch.
- **Each card keeps its own diagram** in drawDB's IndexedDB, as diagram `orkestri-<card id>` (`?card=` in its
  address). The editor stays on that diagram: drawDB's "open" and "new diagram" menu items do not switch it.
- **Agents** (`AGENTS.md`): `orkestri app "drawDB"` opens the card beside the agent; `orkestri portal eval "drawDB"
  "ork.sql(...)"` imports SQL DDL with drawDB's own importer, and `ork.addTable`, `addRelation`, `list`, `json`,
  `load`, `exportSql`, `clear` build, read and export it.
- It follows the system's light or dark theme when it opens. Sharing (gists) needs drawDB's backend and does not work.
