# Release notes

What each release brings, newest first, written for the people who use Orkestri. `tools/release.ps1` takes the section
of the version it packs: it is signed into the update, shown in the app's "O que há de novo" panel and on the GitHub
release page. The app carries this file too, so the panel (Settings › Atualizações › O que há de novo) also shows the
notes of the versions before it. Each section has its Portuguese twin in `RELEASE_NOTES.pt-BR.md`, shown while the
app is in Portuguese (BUGS #158).

A section is a heading `## <version> (<yyyy-mm-dd>)` (the date may be left out) and up to three parts, each a `###`
heading over a bullet list, shown apart in the panel:

- `### New`: what the release brings.
- `### Fixes`: what it repairs.
- `### Extensions`: the store's packages and themes that came with it, one bullet each written `- <id>: <one line>`,
  where `<id>` is the package's id (`orkestri.zed`) and the line starts with its name. The panel shows each with the
  store's icon and name (the line alone while the store has not read the package yet) and opens it in the store when
  pressed.

A part with nothing to say is left out. A section with a plain bullet list and no `###` heading (the older ones) still
works: all of it counts as New. `tools/release.ps1` refuses a section that is neither: another `###` heading, text
outside a bullet list, or an extension bullet without its id.

## 0.1.198 (2026-12-29)

### New
- The Lead sees every terminal of this computer and of your other connected ones, without typing in any of them and without opening their workspaces. Ask it how things are going, or to send messages, open terminals, turn them on or off and divide work between computers. The other computers need this version, connected with full control.
- 24/7, in the Lead's panel and on the phone: it notes what you asked it to follow and wakes by itself when a terminal finishes, stops or asks something, and every 20 minutes. By itself it writes only to terminals in automatic mode; for one in manual mode, or to open one or turn one on or off, it asks you first. It works while Orkestri is open on this computer, wakes at most 12 times an hour, and with nothing noted it spends nothing.
- Pick the Lead's AI: Claude Code or Codex, with your subscription or an API key; Hermes, with the account you set in it; a model on your computer (Ollama, LM Studio) or any OpenAI-compatible server. Keys are kept encrypted for your user.
- Responsibilities and their panels (mods) go from one of your computers to another and stay there, ready to use. Settings › Agents › Responsibilities: "Send to…" on a responsibility, or on the chosen mod. The buttons at the top show what each connected computer has: bring one to this computer, or pick from here the mod its terminals show there. When the other computer has one of the same name with other contents, Orkestri asks before replacing it. Both computers need this version, and full control of the other one.
- In a terminal of another computer, the list of responsibilities (its edit window and the `@` menu) shows the ones of that computer, then the ones only this one has. Choosing one of yours takes it there and gives it to the terminal.

## 0.1.197 (2026-12-29)

### Fixes
- A workspace of another computer opens where you left it, even after Orkestri was closed. The first time, it opens where its owner is looking. It could open in an empty corner, far from the terminals.

## 0.1.196 (2026-12-29)

### Fixes
- A terminal of another computer no longer jumps while you type in it. The computer that owns the terminal, left with it selected, took its size back at every key. The fix works once the computer that owns the terminal is updated.

## 0.1.195 (2026-12-29)

### New
- Every terminal you make starts in automatic mode. Only one opened by another terminal starts in manual mode, and it asks you before it opens more. The terminals you already had follow the same rule: the first time this version opens, yours turn automatic and the ones opened by others stay as they were. After that, what you choose stays.
- Orkestri's skills tell the agents which mode each terminal starts in.

## 0.1.194 (2026-12-29)

### New
- Notes have shortcuts for whole lines. Alt+↑ and Alt+↓ move the line, or all the lines selected, with what is under them. Shift+Alt+↑ and Shift+Alt+↓ duplicate them, and so does Ctrl+D. Ctrl+Shift+K deletes them.
- The terminals that another terminal opens, and the ones called from the `@` menu, line up in the shape you choose: a column going down, a row, a grid or a circle. They go past what is already on the canvas and take again the place of one that left. A new option gives them all the default size of terminals. Settings › General › Canvas › Item defaults › Terminals.
- The panels agents keep over their terminals (`orkestri mod`, such as DevOps Review's) now show on the phone, with their colours, charts and animations: in the terminal, with a button to go to the conversation and back, and in its card on the canvas.
- Another computer's workspaces show a moon while they rest, and their menu puts them to rest and wakes them from here. In "Show Terminals", a terminal that is off has the moon too: press it to turn it on.
- On the phone you can turn terminals and whole workspaces on and off. Hold the terminal or the workspace, or press the terminal's name inside the conversation. The same menu renames the terminal.
- In the phone's list, recruited terminals are folded inside the one that called them, with how many are working and how many have a question.
- Every terminal can open others now; the Maestro is gone. There are two modes instead. In manual mode the terminal asks, and a notice shows the command with Open, Refuse or Open and stay automatic. In automatic mode it opens them on its own. The ones that were Maestros stay automatic and the others are manual. Switch it in the terminal's menu, when editing it, or from the phone.
- The request to open a terminal also reaches the phone and the other computer that has the workspace open, and can be answered from there.

### Fixes
- A numbered list in a note keeps its numbers in order when an item is moved to the top.

## 0.1.193 (2026-12-28)

### Fixes
- Photos sent from the phone to a terminal arrive. They were refused with "only text segments are delivered in this version"; other files already worked.
- When a message from the phone cannot be sent, its attachments stay in the field for another try.
- Away from home, a computer is found again after a connection to it fails. It could announce a wrong address, and the other computers and the phone then looked for it in the wrong place. Update the computer that others connect to.

## 0.1.192 (2026-12-26)

### Fixes
- On Linux, Claude Code conversations come back when Orkestri is opened again. Closing it forgot them. This applies from the first time you close this version: the update itself still closes with the old one.

## 0.1.191 (2026-12-26)

### Fixes
- Computers connected to each other (coop) find each other from any network: away from home, on mobile data, on another Wi-Fi. Before, the first try over the internet stopped the connection until Orkestri was opened again. Update every computer.
- A computer connected before comes back by itself, with the same connection: no need to pair it again when it returns to the network. The list says who is connected and who is connecting again.
- The access from away recovers by itself after a long internet outage, and works on networks whose DNS does not find the address.

## 0.1.190 (2026-12-24)

### New
- Orkestri Wire on the phone opens the workspaces of other computers connected to your PC: canvas, terminals, notes and portals, without changing what the PC shows. Each has the name of its computer.

### Fixes
- With Link ends set to Where dropped, a connection stays where you drop it in a shared workspace too, and on cards of a group. The line no longer passes behind the card it ends on.

## 0.1.189 (2026-12-24)

### Fixes
- Moving the canvas on a trackpad no longer stops or slides away when a terminal or another card passes under the pointer.

## 0.1.188 (2026-12-24)

### Fixes
- A shared workspace shows the terminals' role tags and their mods on the other computer too. Both computers need this version.

## 0.1.187 (2026-12-23)

### New
- Mods have a default size of their own, apart from the terminals': right-click a mod, Defaults for New Items, Use This Size for Mods; or Settings, Item defaults, Terminals.

### Fixes
- Right-clicking a terminal opens its menu again after you leave a workspace whose portal stays open in the background.

## 0.1.186 (2026-12-23)

### New
- Extensions now update themselves when Orkestri opens. One that is in use waits for the next start, and one that asks for a new permission still waits for your yes in the store.
- OpenRouter, GitLab, Airflow and Stripe now fit the card: stacked when it is narrow, side by side when it is wide.

### Fixes
- In focus mode and full window, the X now only leaves the mode. In the simple view it closes only the pane, or goes back to the canvas when there is just one. It no longer deletes the terminal.

### Extensions
- orkestri.openrouter: OpenRouter 1.2 shows what you spent today and what is left in one look, then where it went.
- orkestri.gitlab: GitLab 1.2 opens on the newest pipeline, and when it fails one button shows why.
- orkestri.airflow: Airflow 1.2 has a simpler list, and when a run fails one button opens the log of the task that broke.
- orkestri.stripe: Stripe is new: today's sales, the balance, subscriptions and the latest payments in one card. It only reads.

## 0.1.185 (2026-12-23)

### New
- Computers: a new screen shows which computer opens whose workspaces, and finds other Orkestris on the same network. Open it on both, check that the number is the same and confirm: no link needed.
- Shared workspaces: every time the box opens there is a new link, with a button to make another.

### Fixes
- Shared workspaces: a link that was already used, or a computer that does not answer, is now told on screen. Each link lets one computer in.
- An update no longer gets stuck on "Installing" while a program of the version before is still running.

## 0.1.184 (2026-12-23)

### Fixes
- Shared workspaces: a link works from a computer whose port 7787 is taken or set aside by Windows; Orkestri uses another one by itself.
- Shared workspaces: when no port opens, the invite box says so instead of giving a link nobody can use.

## 0.1.183 (2026-12-23)

### New
- Shared workspaces: right-click a computer in the sidebar to give it a name of your own.

### Fixes
- Shared workspaces: two computers with the same name are no longer joined into one in the sidebar.
- Shared workspaces: the simple view lists the ones you have not opened yet too, with "Open".

## 0.1.182 (2026-12-22)

### New
- The canvas moves and zooms smoothly on a trackpad; on Linux it also glides on after you lift your fingers.
- The sidebar puts the workspaces of each connected computer under its name; click the name to fold them away.
- Drop files from the file manager on the canvas, a terminal or a note.

### Fixes
- Shared workspace: in the simple view terminals fit their pane, and the view is remembered when you reopen Orkestri. Update both computers.
- Shared workspace: selecting text in a terminal copies it to your computer, in Claude Code and Codex too.
- Shared workspace: pictures and files go to the other computer from the right-click Paste, notes and checklists, and a note's pictures show on both.
- Shared workspace: a terminal is no longer cut at the right on the other computer.
- Shared workspace: `@` in a terminal lists its connections. Update both computers.
- Linux: pinching on the trackpad zooms the canvas.

## 0.1.181 (2026-12-22)

### New
- Notes are now written in blocks: the first line is a large title and no Markdown signs show.
- Type `/` in a note to pick a block: title, list, task, toggle, quote, callout, code, divider, picture or file.
- Select text for a bar with bold, italic, underline, strikethrough, code, link and colours.
- Beside each block, `+` makes a new one and the grip moves it by dragging or opens its options. Tab nests a block.
- A new note is ready to type in, without a click.
- Portals show in a shared workspace: a new "Portals" permission lets someone see and use the pages, even while you are in another workspace or minimised. Update both computers.
- The question before deleting a card has "Don't ask again".

### Fixes
- Shared workspace: pictures and files pasted from your computer reach the other one (terminal, chat and canvas), and copy, cut and paste work in its portals. Update both computers.
- Linux: Claude's usage shows again beside Codex's.
- Linux: the question before quitting can be turned off in the question itself.
- Deleting a note of a binder no longer asks when the confirmation is off.
- Linux: the plain terminal is called "Terminal" instead of "Shell".

## 0.1.180 (2026-12-21)

### Fixes
- Orkestri opens on a freshly installed Windows: it no longer asks for VCRUNTIME140.dll (the Visual C++ runtime now comes inside the app).

## 0.1.179 (2026-12-20)

### New
- Coop: open on another computer a workspace that runs on this one, beside the workspaces of that computer. Terminals, agents, notebooks, files and pages keep running here; there you see them live, type and work. Settings › Wire › Coop pairs another computer of yours; right-click a workspace › Share invites someone.
- You choose what each person may do, per workspace: only see, pick (canvas, terminals, notebooks, files) or full control. Change it or disconnect them at any time.
- Each person's pointer shows on the canvas with their name.

### Fixes
- A program attached to a checklist opens its folder; it is no longer run by a click.

## 0.1.178 (2026-12-18)

### Fixes

- Notebook: a table written with `print` (aligned columns, a pandas DataFrame printed) shows as a table too, not only one shown with `display(df)`.

## 0.1.177 (2026-12-18)

### Fixes

- Notebook: in the `@` menu, → opens the notebook's cells and ← folds them (only a click on the arrow did).

## 0.1.176 (2026-12-18)

### New

- Archive: cards put away fly into the box, which pops; the archive is a small panel of floating capsules with the outline of their cards. Drag one out and it pops to full size under the pointer; click one and it comes back in the middle of the view.
- Notebook: what the cells computed survives closing Orkestri: after each run the kernel's variables are saved and a new kernel loads them back (modules, connections and the cells' functions are not kept: those cells run again). Restarting the kernel or deleting the notebook deletes them.
- Roles: the size you give a role's terminal is kept, and the next one recruited with that role (and its panel) opens at it.

### Fixes

- Agents come back with their conversation again after Claude Code updated itself while Orkestri was open (it renames its running file, and Orkestri took the agent for gone and forgot its conversation).
- Claude Code and Codex conversations come back after Windows is shut down with Orkestri open.
- An agent closed before you wrote anything opens again as the agent, no longer as a bare terminal. When a conversation cannot be identified the agent opens in a new one and the card says so.
- The list of shells, monitors and sub-agents beside the terminal (and on the phone) shows only what is running.
- Codex no longer updates itself when a terminal opens it, which left the terminal without its agent. Run `codex update` when you want to update it.

## 0.1.175 (2026-12-17)

### New

- OpenRouter 1.1: today's spend against the key's limit at a glance: a ring that turns yellow and red, what is left, when it resets (OpenRouter's day starts at midnight UTC, 21:00 in Brasília) and what the day closes at at this pace; tiles for the week, credits (how many days they last at your pace) and free requests; with a management key, a bar a day for the last 30 days. Keys, models and pinned models fold away.
- Airflow 1.1: totals on top that filter (active, running, failed, paused), the DAGs that need a look first, each with its last runs as coloured bars and the last and next run as "5 min ago", "in 2 h"; a DAG shows its success rate, mean duration and next run over the grid. Not connected yet, it shows how to start a test Airflow with Docker.
- GitLab 1.1: a project's health on top: how many of its last pipelines passed, a bar each, and the newest one's state.
- Extension cards wear Orkestri's theme: the OpenRouter, Airflow and GitLab pages take its colours and follow a change of theme. Airflow's and draw.io's cards open without the address bar, at the size of the other extension cards.

## 0.1.174 (2026-12-17)

### New

- Notebook: a running cell shows it: energy in the theme's colour runs round its edge until it is done; the arrow into the next cell carries the run once as it passes on.
- Notebook: in a custom notebook the cells stay wherever you put them (the arrows follow, with right-angle turns); the columns button lays them out again.
- Notebook: the expand button of a cell opens it large over the canvas (Esc puts it back); a click on a picture of its results shows it large.
- Notebook: a table in a result (a pandas DataFrame shown with `display(df)` or as the cell's last line) is drawn as a table.
- Notebook: a picture in a cell's results fits the cell and shows from its top (it was cut).
- Notebook: in the large picture the wheel zooms and a drag moves it; ← → (or the side arrows) go through every picture of the notebook.
- Notebook: a pen and a laser over the large picture, in four colours: the pen stays (with undo and clear, while Orkestri is open), the laser glows and fades away.
- Notebook: a connection dropped anywhere on a notebook (between its cells, on its bar) links the whole notebook.
- `@` menu: the Notebook row has an arrow that lists its cells under it, to mention one; the Notebook alone still names them all.

## 0.1.173 (2026-12-17)

### Fixes

- Chat mode: the new looks follow the theme's colours again, and each has a message bar of its own: a floating pill with a round send (Messages), a field outlined in the accent with a square send (Focus), an underlined field with a sparkle and a pill send (Minimal), a `❯` prompt in monospace (Terminal).

## 0.1.172 (2026-12-17)

### New

- Chat mode: the looks are now five and each its own: Bubbles, Messages (light, named cards), Focus (lavender, the answer in a wide panel), Minimal (cream, small pills) and Terminal; the light ones bring their own paper, message field included. Pick one in the terminal's Edit › Appearance.
- Notebooks: Python code in colour (keywords, strings, comments, numbers), and completion from the kernel itself, with the variables your cells made: Ctrl+Space, Tab after a word, or a dot opens the list (arrows, Enter). Completion needs the Jupyter extension 1.3.0.
- Notebooks: the @ of a terminal names the notebook once ("Notebook"), not each of its cells; the agent reads it whole with `orkestri see "Notebook"`.

### Fixes

- Chat mode: zooming the canvas scales the chat with its card, as every card, instead of the messages growing inside it.
- Phone app: Claude Code's notices about itself ("Auto-update failed… claude doctor") no longer show as messages in the chat.
- Orkestri Wire: a computer without cloudflared no longer stays home-only; Settings › Wire offers to install it with one button, and the phone app then reaches the PC away from home.

## 0.1.171 (2026-12-17)

### New

- Notebooks: the notebook's bar hides the code of every cell (results only); an eye on each cell shows or hides its own.
- Notebooks: a perfect grid (every cell the same size) with a padlock (locked, resizing one resizes all; open, resizing one makes it custom); every border of the notebook resizes it; loose cells can join their notebook again; more room between cells and rows, the arrows in the middle, a + beside the last cell adds one, a link to any cell links the whole notebook, and the one into the running cell moves like a message on a link.
- Resting: a workspace, terminal, page or app window that rests shows its own background darker with "Resting" in the theme's accent, and switches off and on like an old TV.

### Fixes

- Notebooks: each cell keeps its own size; resizing one moves only the cells after it in its row, never crosses another, and no longer makes the layout flicker.

## 0.1.170 (2026-12-16)

### Fixes

- Notebooks: dragging a cell moves the whole notebook, its cells kept in place; a cell inside can be resized again; dynamic cells no longer flicker between two heights.

## 0.1.169 (2026-12-16)

### Fixes

- Notebooks: the lower right corner resizes every cell both ways; bigger arrows that stay put while a cell is dragged; selecting the notebook shows its bar (run all, text size, dynamic, columns, export, separate, delete).

## 0.1.168 (2026-12-16)

### Fixes

- Notebooks: pulling the right edge follows the pointer with any number of columns; the whole edge can be pulled; the empty part of the frame moves it; the bar stays usable zoomed out.
- Notebooks: thicker arrows, and the one into the running cell lights up and carries a moving light.

## 0.1.167 (2026-12-16)

### New

- Agents' panels have a view library: rows and columns laid out as in CSS, text, icons, progress bars and rings, charts, gradients, shadows and animations (`orkestri mod help`).
- Settings › Agents › Roles shows each role's panels as small previews: click one to choose it, the x deletes it.
- An agent can read and rewrite its own role's prompt with `orkestri prompt`; the role's AGENTS.md and CLAUDE.md follow.

## 0.1.166 (2026-12-16)

### New

- Agents' panels are kept on their role: Settings › Agents › Roles picks which one a role's terminals show, or deletes one.

### Fixes

- Codex: selecting text works (the drag goes to Codex, which selects; Shift+drag selects in Orkestri).
- Drawings: Ctrl+C and Ctrl+V duplicate them and Ctrl+Z / Ctrl+Shift+Z undo and redo every change; a text grows with its font size.

## 0.1.165 (2026-12-16)

### New

- Notebooks: one link from a terminal to a notebook, not one per cell; pressing its bar selects it, dragging moves it, and its right edge widens it, all as you drag; "Separate cards" (and "Show as a notebook" in a cell's menu) chooses whether linked cells form a notebook; a new notebook takes the columns you chose last.

### Fixes

- A dynamic cell inside a notebook no longer flickers.
- An update waiting to be installed goes in even when a program keeps Orkestri's folder open.

## 0.1.164 (2026-12-16)

### Fixes

- Updates no longer stop at "Installing": a program Orkestri had opened (Handy, the dictation) kept its install folder in use.

## 0.1.163 (2026-12-16)

### New

- Notebooks: the cells of a pipeline sit in one notebook, in order, with an arrow from each to the next; its bar runs them all, sets how many columns it has and moves it, and its right edge makes the cells wider. Resizing a cell lays the others out as you drag.
- Agents' panels: an agent shows what matters for its job (checks that passed or failed, progress, a verdict) in a panel over its terminal with `orkestri mod`; the terminal's toolbar switches between the panel and the screen.
- Chat view: four looks (Bubbles, Cards, Compact, Terminal), chosen in the terminal's Edit.
- Dynamic or fixed is kept for every card of the same kind until you change it.

### Fixes

- Notes: while you write, bold, italic, struck text and headings show formatted, their marks only on the line you are on.
- Portals made without a choice (a pasted address, an extension's page) use the engine chosen in Settings › Data (Servo).
- Chat view: the canvas zoom no longer changes the size of its text.

### Extensions

- orkestri.gitlab: GitLab, a project's pipelines live and its merge requests.
- orkestri.airflow: Airflow, DAGs, runs, trigger, pause and logs.
- orkestri.openrouter: OpenRouter, your keys' limits and usage and usage by model.
- orkestri.dbeaver: DBeaver Community in a card.

## 0.1.162 (2026-12-16)

### Fixes

- Jupyter works right after it is installed: with Warp installed, the cells said "Jupyter is not ready" and ran nothing.

### New

- "Import notebook (.ipynb)" left the canvas's Add menu: it is a button on Jupyter's entry in the store.

## 0.1.161 (2026-12-16)

### Fixes

- The app no longer closes when an agent writes a very long reply in a narrow chat view (or a very tall picture is shown).

## 0.1.160 (2026-12-14)

### New

- Chat view: the agent's messages open with the terminal's icon beside them and its name on top.

### Fixes

- Chat view: Claude Code's questions show their dots again (moving between questions works) and "Type something else" opens the field to type the answer.

## 0.1.159 (2026-12-14)

### Fixes

- The chat view no longer shrinks its text when the canvas is zoomed out: it stays readable, with fewer words a line.

## 0.1.158 (2026-12-14)

### New

- Agents can make their own Image flow card: `orkestri card create imageFlow "Name"` puts one beside them, linked.

## 0.1.157 (2026-12-14)

### New

- Chat mode: a terminal's chat text size is set in its Edit › Appearance › Chat (the size in Settings until changed).
- Settings › Data › Portals: "Engine of new portals" (Chromium or Servo), while the Servo extension is on.

### Fixes

- Chat mode: an agent's message with formatting (inline code, bold) now ends its bubble with its words, as the plain ones do.

## 0.1.156 (2026-12-11)

### New

- Music player: the progress bar can be pressed or dragged to seek, and a volume slider sits beside it (Spotify: the device's volume; what plays on the PC: that app's volume; YouTube Music: the player's).

### Fixes

- A dropdown left open when its field went away (the portal form's Engine as the Servo extension was removed) no longer keeps every other dropdown from opening.

## 0.1.155 (2026-12-11)

### Fixes

- Orkestri Wire: up to 4 devices at once (it was 2): a tablet no longer takes the phone's place.
- Orkestri Wire (phone app): a device paired once stays paired: it keeps its own key, so a PC restart, a new tunnel address or a new access code no longer asks for the QR code again (only Desconectar does).

## 0.1.154 (2026-12-10)

### New

- With nothing playing, the music pill stays in the corner as a note: a press grows it into the pill and the player rises in.

### Fixes

- Orkestri Wire (phone app): when the PC does not answer, the screen says why for each address (the network's DNS does not find the name, no answer, refused, HTTP status), and points to Private DNS when the carrier's DNS is the cause.
- Orkestri Wire: after the PC restarts, the phone away from home finds it again: the PC's new address is posted until it goes through (it was tried once, right at start, and lost when the network was not up yet).
- Orkestri Wire: a card dragged on the phone stays exactly where the finger let it go (the finger's last slide as it lifts no longer nudges it up), and it no longer shrinks back into place as it is let go.

### Extensions

- orkestri.figcraft: FigCraft 0.20.0 (colour emoji, graphics cards without D3D12 again); its control port takes only the card's own agents, by a token.

## 0.1.153 (2026-12-09)

### New

- Orkestri Wire: add a photo to a checklist from the phone (the picture button beside +); the checklist's pictures show on the phone, a tap opens one whole.
- Orkestri Wire: a terminal's card on the phone's canvas shows its conversation as the PC's chat mode does, the agent's answers as bubbles with code and bold.
- Orkestri Wire: each workspace's canvas opens as you left it (zoom and place), in the workspace and tab you were on.
- Orkestri Wire: a terminal's sub-agents and background shells sit in one robot chip (how many, how many running); a tap opens the list.
- Orkestri Wire: when neither the home network nor the tunnel answers, the phone app also tries the PC's NetBird (or Tailscale) address, if the phone has it on.

### Fixes

- Orkestri Wire: going from 5G to Wi-Fi (or back) no longer leaves the phone app stuck on the pairing screen or on "the PC did not answer": the app stays the same paired device on every address of the PC, tries again by itself every few seconds, and looks again when you open it.
- Orkestri Wire: the tunnel for away from home starts again by itself when it drops, and the phone finds its new address.
- Ticking a checklist from the phone keeps the item's pictures on the PC.
- Orkestri Wire chat: Claude Code's "Brewed for 4m 13s" shows small under the answer, its recap no longer shows, and a running tool no longer flickers into your own message.

## 0.1.152 (2026-12-09)

### New

- The list a workspace's terminal count opens shows the working terminals on top, then those waiting for you, and the stopped ones at the bottom.
- A terminal's Custom theme works: pick any background colour, and a picture, animation or video behind its text.
- Servo, a web engine that is not Chromium, for the portals: install the Servo extension from the store and choose Engine: Servo in a portal's Edit. You and the agents use the page as in any portal.

## 0.1.151 (2026-12-08)

### New

- Settings > Data > Portals > Browser of new portals: pick how sites see a new portal's browser (Firefox, Chrome, Edge...); portals an agent opens follow it too.

### Fixes

- An agent's answer to an async message now reaches the terminal that asked: the DevOps review loop goes on round after round until it approves, without you passing messages along.
- A portal an agent opens keeps the profile's login choice and browser instead of the plain default.

## 0.1.150 (2026-12-08)

### New

- Chat text size: Settings > General > Chat text makes the conversations in chat mode bigger or smaller.

### Fixes

- A terminal's shells, sub-agents and monitors leave its Tasks tab as running once they end, also when they end while the agent is busy.
- The Tasks tab's stop button stops a shell, sub-agent or monitor the way Claude Code's own /tasks does, without sending the agent a message.
- The chat mode no longer slows the app down with several terminals open: a long conversation is laid out once, not on every frame.
- A Claude Code installed inside WSL is now followed too: its Tasks tab, chat and token meter work as they do on Windows.

## 0.1.149 (2026-12-08)

### New

- The `@` menu lists your responsibilities: pick one, then the agent to run it, and a terminal with that responsibility opens beside you, linked and mentioned.
- The easy mode shows the agent's model and effort at the foot of the chat; with Claude Code, click it to switch either one, and with Codex it opens Codex's own model picker.

### Fixes

- The pills that start an agent from a terminal's chat have their name aligned with the logo, and "Continue in PowerShell" opens the shell cleared.
- Agents drive portals again: reading and clicking a page answered nothing since 0.1.124, and a portal off screen comes into view when an agent uses it.
- The custom zoom step also applies to Ctrl and the mouse wheel.
- A long message to Codex no longer stays in its box as "[Pasted Content]" without being sent.
- An agent can swap the picture of an image card linked to it, one it opened or one you pasted, instead of opening a new card each time; pin a picture card and every new picture of its agents goes into it.
- An album's pictures have an X to take one out.

## 0.1.148 (2026-12-08)

### Fixes

- A /clear typed in the terminal now also clears its chat: the simple view no longer shows the old conversation.

## 0.1.147 (2026-12-08)

### New

- A terminal's chat at its shell offers a pill per agent you have (Claude, Codex...), with its logo, to start it there, and one to go on in PowerShell.

## 0.1.146 (2026-12-07)

### Fixes

- A terminal's shells, sub-agents and monitors leave the running list when they end, stop or expire.
- A dynamic Checklist grows with the new item's text instead of drawing it over its header.
- Zooming no longer shrinks dynamic cards (Checklist, note, notebook cell, tasks) and grows them back at each step.

## 0.1.145 (2026-12-07)

### New

- In the chat view, a run of tool calls is one row that opens to its calls, its tools counted, in a bigger font.
- The chat view says when its terminal runs no agent, only the shell: a message sent there runs as a command.
- A picture you send in the chat view shows as the picture, not its path; a click opens it big.

### Fixes

- Esc in the bar under a terminal stops the agent, as in its own input box; the bar no longer stays stuck after it.
- Pinching a trackpad zooms the canvas smoothly, over the cards too, and no longer gets stuck at 100%.

## 0.1.144 (2026-12-04)

### Fixes

- Links in Settings and on the canvas cards open in your browser again, such as a GitHub @ in Acknowledgements.

## 0.1.143 (2026-12-04)

### New

- Settings › About › Acknowledgements: each person now has their avatar and their GitHub @, which opens the profile.
- Kanban: drag a column by its head to move it, and click its dot to change its colour.

## 0.1.142 (2026-12-04)

### Fixes

- Chat view: the row of Claude Code's questions marks the right one and its arrows and dots move between them (it was stuck on the final check).

## 0.1.141 (2026-12-04)

### New

- A terminal with a role shows it in its header: a pill with the role's icon and colour beside the name. Click it to see the role's instructions and edit them.

### Fixes

- Long instructions in New Role (and in the other text boxes of Settings, Partituras and routines) no longer spill over the form: the box scrolls.

## 0.1.140 (2026-12-03)

### New

- Image flow: the creative direction is optional (a box beside its title turns it off). An agent with its own prompt reads the card's size and settings, makes the images and hands them to the card, which puts them on the canvas: no message back and forth.

## 0.1.139 (2026-12-03)

### Fixes

- Agents run the Image flow card through their connection (its Generate), instead of clicking it with the mouse.

## 0.1.138 (2026-12-03)

### New

- Pressing a sub-agent in a terminal's tasks tab shows its whole conversation (what it was asked, what it said, the tools it ran); press it again to go back to the terminal.

### Fixes

- A message from one agent to another no longer stays in the target's field unsent: the Enter now waits until the target has taken in the whole text (long messages to Codex were left there).

### Extensions

- orkestri.figcraft: agents open and export files in any folder (they were confined to the card's folder).
- orkestri.photocraft: agents open and export files in any folder (they were confined to the card's folder).

## 0.1.137 (2026-12-02)

### New

- After /handoff or /pickup the message bar lists the saved handoffs, in the chat view too.

## 0.1.136 (2026-12-02)

### New

- Notes and notebook cells have the dynamic mode too: the card grows with the text, the code and the outputs.

### Fixes

- A terminal's tasks tab lists the sub-agents Claude Code runs in the background, and those of an agent started by hand in a plain terminal.

## 0.1.135 (2026-12-02)

### New

- Kanban and checklist cards have a dynamic mode (the card grows and shrinks with its content) and a fixed one (the content scrolls), switched in their tool bar.

## 0.1.134 (2026-12-02)

### Fixes

- On the phone, sub-agents and background shells also show under the screen (Tela), and a running one can be stopped.

## 0.1.133 (2026-12-02)

### Fixes

- On the phone, the conversation no longer freezes on what it showed before the PC restarted.
- The phone lists an agent's sub-agents and background shells under the conversation; tap one to see its last lines.
- Import and Open in the Craft apps (FigCraft and the others) open on your own folders instead of failing.
- On the phone, a message you send stays in the conversation until the terminal shows it, even while the agent is still busy.

## 0.1.132 (2026-12-02)

### New

- An archive beside the simple view's switch: cards dragged onto its box are put away together, resting (their terminals stop); the box lists what was put away, and one dragged onto the canvas comes back there, awake.

## 0.1.131 (2026-12-02)

### New

- A shell, sub-agent or monitor pressed in the tasks tab shows what it wrote in the terminal's own place, as much as fits; a click anywhere closes it.
- A new portal starts with the user agent and the login sharing of the last portal you made.
- A click on a group's name opens its colours above it; one click paints the group.
- In the chat view, Claude Code's questions asked several at once show as dots that fill as each one is answered; a dot or the arrows beside them go to that question.

### Fixes

- The user agent's info says that a portal always runs on Edge's engine: Firefox or Safari change only how the site sees it.
- "Type something." in a question of the chat view opens a field for your answer, instead of freezing and losing the question.
- The chat view of a terminal shows what you wrote in the terminal view before switching to it.
- When the agent of a chat stops with an error or its terminal ends, the chat stops showing it as working and shows the last lines the agent left on its screen.
- The task board grows with its tasks, so the columns' background stays under every card, and a task moved to another column glides there, tilting on the way, as on the site's video.
- A workspace where a terminal was linked to a Fichário lost every link: agents could not ask each other or read their notes and portals. The links work again, and a link to a Fichário reaches the notes in it.

## 0.1.130 (2026-12-02)

### Fixes

- A slash command (like /clear) sent from a Maestro terminal's composer runs again instead of reaching the agent as text, and the composer's `/` menu also lists Claude Code's own commands (clear, compact, model, resume, code-review…).

## 0.1.129 (2026-12-02)

### New

- Settings › About › Acknowledgements now thanks Humphry Torres, Daniel Fernandes and Marcos Gabriel.

### Fixes

- A sign-in window a portal opens ("Continue with Google" and the like) now comes up in front of Orkestri instead of opening hidden behind it.

## 0.1.128 (2026-12-01)

### Fixes

- An icon you pick for an agent's terminal shows again instead of the agent's logo (a terminal left as it was keeps the Claude, Codex or Antigravity logo).

## 0.1.127 (2026-12-01)

### New

- The tasks panel beside a terminal has a square to stop a task and an X to take it off the list.

## 0.1.126 (2026-12-01)

### New

- In the tasks panel beside a terminal, click a background shell or monitor to see its output live (and open its file), or a sub-agent to read its answer.

### Fixes

- The drawing bar has its arrow again, beside the line (key A).

## 0.1.125 (2026-12-01)

### New

- Type / in an agent's quick prompt bar to pick one of its skills, as Claude Code lists them (Codex's too, typed the way Codex runs them).
- A link can have its own colour: click it and pick one under its cards.
- A tab on the right edge of an agent's terminal counts the sub-agents, background shells and monitors it has running; press it to see them in a panel beside the card.

### Fixes

- The quick prompt bar grows as soon as a long line wraps, not only after Enter.
- Clicking the dots in the middle of a link's pill removes the link, as the scissors do.
- Ctrl+V with a terminal selected pastes into the terminal instead of making a note (after Windows+V's clipboard history too).
- The canvas zoom stops at exactly 100 % when the wheel passes it, and goes farther out (5 %) and closer in (1000 %).

## 0.1.124 (2026-12-01)

### Fixes

- An agent's script of several awaited calls to a page (drawDB and the others) runs instead of failing.
- The drawing bar groups its shapes under one button and its pencils (pen, smart drawing, brush, highlighter) under another, in place of the three dots; the hand and the arrow tools are gone.
- Simple mode: a card an agent or an extension opens (drawDB, draw.io, an app) comes up beside the pane you are in, so the agent can use it.
- Simple mode's sidebar lists the cards linked to a terminal under it, folded behind its arrow.

## 0.1.123 (2026-12-01)

### Fixes

- Shutting Windows down or signing out with Orkestri open keeps your conversations: Windows shows "Orkestri está salvando as conversas…" while Orkestri ends as when you close it.
- Simple mode's sidebar lists notes, pages, checklists and the other cards of every workspace, not only the agents.
- A note's text size (− 14px +) changes the text again, pasted notes too.
- The workspace box's rainbow swatch opens a picker of any colour.
- "Move to workspace" on selected cards lets you pick a workspace you have or make a new one; it no longer makes a copy-named workspace every time.
- Excalidraw left the store; the built-in Sketch card stays.

## 0.1.122 (2026-12-01)

### Fixes

- A resting workspace rests whole, its canvas too: opening it shows one rest screen with Wake workspace, not every card resting on its own.
- A press beside the card leaves focus mode again (0.1.120 had taken it away by mistake).
- Backspace no longer deletes the selected card: only Delete does.

## 0.1.121 (2026-12-01)

### Fixes

- Orkestri opened by Windows at sign-in, or again after an update, started in an empty home: no skills, no CLAUDE.md, no resumed conversations. It now keeps the home of your last start.

## 0.1.120 (2026-11-30)

### New

- DeckCraft, SoundCraft, AniCraft and ReaCut follow the canvas zoom too, so their windows always fit the card.
- Simple mode without the row of tabs: the sidebar lists every card of the open workspace, gathered by the groups made on the canvas (a press on a group's name folds it); press a card to show it, or drag it onto a pane.
- The phone app stays connected when the phone changes networks (5G, Wi-Fi); it asks for the QR again only when disconnected on the PC or its data is cleared.

### Fixes

- Focus mode no longer ends with a press beside the card (Escape twice, the key or a double press on the title bar end it).
- In simple mode a group in Codex's white had its name in white too: it shows now.
- The site on a phone: the videos below Git show whole.

### Extensions

- orkestri.anicraft: follows the canvas zoom (needs Orkestri 0.1.120).
- orkestri.deckcraft: follows the canvas zoom (needs Orkestri 0.1.120).
- orkestri.soundcraft: follows the canvas zoom (needs Orkestri 0.1.120).
- orkestri.reacut: follows the canvas zoom (needs Orkestri 0.1.120).
- orkestri.print3d: Só ver, for a model only to look at: no bed, no overhang marks, no print tabs.

## 0.1.119 (2026-11-30)

### New

- The tabs of a binder of notes show each note's name.
- Hold a note over another for a moment to put both in a binder.

## 0.1.118 (2026-11-30)

### New

- Rest a whole workspace (its menu in the sidebar): its terminals, pages and apps stop and use almost no memory; a moon marks it in the sidebar, and Wake brings it back.
- A note's font size goes up and down a point at a time (− and +) instead of a row of fixed sizes.

### Extensions

- orkestri.print3d: no agent column in the card (the agent is the terminal linked to it); every OrcaSlicer setting is the agent's to change.

## 0.1.117 (2026-11-30)

### New

- FigCraft, PhotoCraft, FilmCraft, VectorCraft and GridCraft follow the canvas zoom like WordCraft, so their window always fits its card (Craft packages 1.2.5).
- Pencil: its colour, width, line, fill, corners and text size sit in a thin column at the left of the canvas, as in Excalidraw; the ⋮ at the end of its bar has the brush, smart drawing, highlighter and the other shapes. Corners at 0 draw sharp edges.

## 0.1.116 (2026-11-30)

### New

- The pencil now works like Excalidraw: its bar (lock, hand, select, rectangle, diamond, ellipse, arrow, line, draw, text, eraser) with its keys, shapes drawn by hand with round corners, back to select after each shape unless locked; the pen, brush, smart drawing and arrows tied to cards stay. The separate Sketch button left the bar.

### Fixes

- Claude Code in WSL comes back after a restart also when the distro runs the Windows Claude.
- Terminal programs that use the mouse (htop, lazygit, menus) get your clicks; dragging still selects text to copy, and Shift+click stays the terminal's.

### Extensions

- orkestri.wordcraft: its window follows the canvas zoom, so it always fits its card (Craft packages 1.2.4).

## 0.1.115 (2026-11-30)

### New

- Several selected cards: "Move to a new workspace" in their menu takes them, with the links between them, to a new workspace and opens it.
- The terminal's @ menu lists your installed apps ("Use WordCraft" opens it beside the terminal, linked). Long sections fold into one row until you type.
- Design is FigCraft from the store: once installed it shows as Design in the tool bar and in Add. The old built-in Design card is gone.

### Fixes

- Extension apps no longer pile up on disk: once an app is updated, its download and its older versions are deleted (they kept everything, gigabytes after a few updates).

### Extensions

- orkestri.wordcraft: agents can drive it again (its commands were refused), and "only the result" shows just the page (Craft packages 1.2.3).

## 0.1.114 (2026-11-30)

### New

- Sketch: an Excalidraw-style whiteboard drawn by Orkestri itself (no web page). Rectangle, ellipse, diamond, arrow, line, freehand, text, colours and fill, move, resize, undo, import and export `.excalidraw`; agents draw on it with `orkestri card write`.
- Store: "Update all" updates every extension and theme at once, with no question; Uninstall now asks first.

## 0.1.113 (2026-11-30)

### Fixes

- A WSL terminal whose folder is the workspace's (".") starts again: it stayed black on the PC and empty on the phone.

## 0.1.112 (2026-11-29)

### New

- Wire: "Open with the computer" in Settings › Wire opens Orkestri when you sign in, and the phone app finds the PC away from home after a restart (the PC posts its new address, sealed with your access code).

## 0.1.111 (2026-11-29)

### New

- 3D printing: the Impressão 3D card has a chat with the agent of its linked terminal, a Fatiar tab (layer, infill, walls, supports, filament) that slices with OrcaSlicer's engine without opening its window, and an Imprimir button for the K1C.

### Fixes

- A terminal an agent opens in a WSL workspace with a Linux folder (`/home/...`) starts there; the folder was turned into a broken Windows path and the terminal stayed black.

### Extensions

- orkestri.print3d: 1.3.0 with the chat, the Fatiar tab and the Imprimir button.

## 0.1.110 (2026-11-29)

### New

- Calendar: the new-event box has the calendars as tags to choose from, and an opened event can move to another calendar by its tag.

### Fixes

- The new-event box of the calendar closes when you click outside it.
- An agent with a role (Claude Code) starts in the project's folder, not in `.orkestri/roles/...`; the role's instructions still reach it.
- Claude Code in a WSL terminal comes back to its conversation when Orkestri opens again.
- A terminal that runs in WSL no longer offers the Windows shells: it says it uses the distro's default shell.

### Extensions

- orkestri.lucid-volcano: Lucid Volcano with the author's updated colours (both themes navy, pink selection).

## 0.1.109 (2026-11-29)

### New

- The result-only eye is in the app card's header. Apps an agent opens start showing only the result; you switch it in the card, and agents can switch it too.
- Excalidraw, Impressão 3D and drawDB cards look like Orkestri's own: the app's icon and name, no address bar or web tools.
- With the token meter on, clicking a connection shows how many calls went through it and the tokens and cost they spent.

### Extensions

- orkestri.reacut: result-only view (just the video player; "waiting for a project" until it has clips).
- orkestri.print3d: every version the agent saves is a step you can click back to or replay.
- orkestri.figcraft: agents open the document first and start in the result-only view.
- orkestri.photocraft: agents open the document first and start in the result-only view.
- orkestri.filmcraft: agents open the project first and start in the result-only view.
- orkestri.vectorcraft: agents open the document first and start in the result-only view.
- orkestri.gridcraft: agents open the sheet first and start in the result-only view.
- orkestri.wordcraft: agents open the document first and start in the result-only view.
- orkestri.deckcraft: agents open the deck first and start in the result-only view.

## 0.1.108 (2026-11-29)

### New

- Apps in a card can show only their result: the eye in the card's bar hides the tools (the video's monitor, the slide show, the drawing), the wrench brings them back.

### Extensions

- orkestri.figcraft: the result-only view (the interface without the editor's panels).
- orkestri.photocraft: the result-only view (the image full size).
- orkestri.filmcraft: the result-only view (the video's monitor).
- orkestri.vectorcraft: the result-only view (the artwork).
- orkestri.gridcraft: the result-only view (the sheet without ribbon and formula bar).
- orkestri.wordcraft: the result-only view (read mode).
- orkestri.deckcraft: the result-only view (the slide show).

## 0.1.107 (2026-11-29)

### New

- Ctrl+P on the canvas: search everything you can add (cards, terminals, extension apps) by name and press Enter to make it.
- With more than five extension apps, Adicionar keeps them in one Extensões submenu.
- n8n blocks have a face: an icon and colour per node, a line saying what it does, and an animation while it runs, succeeds or fails; the fields show when the block is selected.

### Fixes

- Programs that draw their own title bar (OrcaSlicer) now open inside their card instead of loose on the screen.

### Extensions

- orkestri.uptime: the Uptime card is now an extension (install it in the store to keep using it).
- orkestri.print3d: OrcaSlicer in a card beside the viewer, the one installed on the computer or downloaded with the extension.
- orkestri.reacut: ReaCut in Orkestri's colours.

## 0.1.106 (2026-11-29)

### New

- Design is FigCraft: the Design tool opens FigCraft in a card (interface design and prototyping, opens .fig, Penpot and Sketch files); the first time Orkestri fetches it on its own, and it no longer shows in the store.

## 0.1.105 (2026-11-29)

### New

- Page apps can read the workspace's folder: the files an agent writes there (a 3D model, a G-code) show in the card as they change.

### Extensions

- orkestri.print3d: Impressão 3D, the model a linked agent writes shown live with its overhangs in red, size and fit, a G-code's layers one by one, and a Klipper printer (Creality K1C) with its camera.
- orkestri.drawdb: drawDB, database diagrams in a card; linked agents import SQL and add tables and relationships while you watch, and export SQL.

## 0.1.104 (2026-11-29)

### New

- Uptime card (Adicionar › Uptime): paste the address of an Uptime Kuma status page and see each monitor up or down, its 24 h uptime, ping and last beats, read from outside every minute; a monitor that goes down is told, and linked agents read it.

## 0.1.103 (2026-11-29)

### Fixes

- Craft apps: no update offer of their own (the store updates them); PhotoCraft and FigCraft save and take pictures in the workspace's folder; `orkestri app` starts an app card again after Orkestri restarts.

### Extensions

- orkestri.figcraft: FigCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.photocraft: PhotoCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.anicraft: AniCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.filmcraft: FilmCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.vectorcraft: VectorCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.gridcraft: GridCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.wordcraft: WordCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.deckcraft: DeckCraft 1.1.0, no update offer of its own, files in the workspace's folder.
- orkestri.soundcraft: SoundCraft 1.1.0, no update offer of its own, files in the workspace's folder.

## 0.1.102 (2026-11-29)

### New

- Page apps in the store: a web tool that comes inside its extension opens in a card as part of Orkestri, no address bar, no server, no browser; agents open it beside them with `orkestri app` and work in it.
- `orkestri portal` takes `--file` for a long argument (a script for `eval`).

### Fixes

- A web page of this computer (a pasted .html) opens in its portal again instead of "only http:// or https://".

### Extensions

- orkestri.excalidraw: Excalidraw, the hand-drawn whiteboard, in a card; agents draw shapes, text and arrows in it while you watch.

## 0.1.101 (2026-11-29)

### New

- Token meter: with the extension on, each agent terminal wears a small pill with its conversation's tokens, cost and the context in use (Claude Code and Codex).

### Extensions

- orkestri.token-meter: Medidor de tokens, the tokens, cost and context pill over each agent terminal.

## 0.1.100 (2026-11-29)

### New

- Agents work in your apps in front of you: with an app extension installed, a terminal opens it beside itself (`orkestri app`) and does the work there step by step, each change shown at once, inside Orkestri as its own window.
- Where a Maestro's new terminals go (Settings › Terminals): near in free space, one over the other, or following a shape (row, column, grid, circle).

### Extensions

- orkestri.figcraft: FigCraft, interface design and prototyping, by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.photocraft: PhotoCraft, photo editing, by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.anicraft: AniCraft, 2D animation, by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.filmcraft: FilmCraft, video editing, by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.vectorcraft: VectorCraft, vector art, by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.gridcraft: GridCraft, spreadsheets, by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.wordcraft: WordCraft, documents (docx), by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.deckcraft: DeckCraft, slides (pptx), by ArtCraft, as its own window in a card; agents open and drive it while you watch.
- orkestri.soundcraft: SoundCraft, audio and music, by ArtCraft, as its own window in a card; agents open and drive it while you watch.

## 0.1.99 (2026-11-29)

### New

- Calendar: Day, Week, Month and Year views, the calendars (Home, Work, Family, Personal) to show or hide, a small month at the left and search with its results at the right. Events may have an end time, several days and a place; linked agents read and write all of it and can open a view and day for you.

### Fixes

- Summary mode: pictures pasted in the message now go with the text instead of staying in the field.

## 0.1.98 (2026-11-28)

### Fixes

- Music: signing in with Google notices on its own when you are already signed in in the portals; no Pronto press needed.
- Summary mode: messages no longer vanish when the agent compacts or resumes its conversation.
- Summary mode (computer and phone): scrolled up, the chat no longer jumps to its end; a "Nova resposta ↓" button takes you down.
- Maestro terminals wear their crown in the header and in the workspace's list.

## 0.1.97 (2026-11-28)

### New

- Music: the card has a + to add providers, each saying what it can and cannot do. YouTube Music now plays right inside Orkestri with nothing else open (search, next, back, seek on the bar; sign in with Google to see your playlists). Mídia do PC shows and controls whatever plays in any app of the computer, with its cover. Spotify stays.
- The music pill shows the cover of what plays, wherever it comes from.

### Extensions

- orkestri.music: 1.2.0, providers YouTube Music (plays here), Spotify and Mídia do PC.

## 0.1.96 (2026-11-28)

### Fixes

- Terminal chat view: text can be selected and copied, and a clicked link opens a portal beside the terminal, connected to it.

## 0.1.95 (2026-11-28)

### New

- Workspace count list: what is connected to a terminal sits under it, opened and closed by the arrow on the right; the row still takes you to the card, and a note shows its icon in its own colour.
- Phone: Ajustes › Tema, the PC's theme or one of the phone's own.

### Fixes

- Music: Spotify playlists and search show in seconds (the covers used to download one at a time), the search runs once you stop typing and a listing that failed is tried again.

### Extensions

- orkestri.neon-sunset: 1.0.0, the Neon Sunset theme in the GTA VI palette with an animated canvas backdrop (it goes away with the theme).

## 0.1.94 (2026-11-27)

### New

- Phone: a portal opens showing its page as it is on the PC, refreshed every few seconds, with reload on the PC.
- Phone canvas: terminals show their conversation, simplified, and scroll once chosen.
- Phone canvas: the drawings show, and the pencil draws on the canvas (colours, undo).

## 0.1.93 (2026-11-27)

### New

- Music card (Adicionar › Música): Spotify with your account (what plays, buttons, search, your playlists, which device plays it; Premium) or YouTube Music (search and play from the card). The corner pill opens the whole player, also in the UI mode, and a linked terminal controls it.

### Extensions

- orkestri.music: 1.1.0, the music card.

## 0.1.92 (2026-11-27)

### New

- Phone canvas: the chosen card is resized by pulling its edges and corners (handles on it); two fingers zoom the canvas again.
- Bigger icons on the terminal card.

### Fixes

- Wire: "Disconnect" on a device in Settings now holds (a new code is made, so the phone app does not pair itself again).
- The pet no longer covers the music pill in the corner.

## 0.1.91 (2026-11-27)

### New

- Linux: portals show their pages inside Orkestri (WebKitGTK), with their logins kept, the music players and the agents' portal commands too. The AppImage needs WebKitGTK 4.1 from the system and says how to install it when it is missing.

## 0.1.90 (2026-11-27)

### New

- Music from the store: the Música extension adds Adicionar › Música › Spotify or YouTube Music, a player with your login that plays on in the background, a pill in the canvas corner with the track and back, play/pause and next, and agents of linked terminals can play, pause, skip or say what plays.
- Pasting a web address on the canvas opens a portal at it.

## 0.1.89 (2026-11-27)

### Fixes

- Portals white on every page, even after restarting: an earlier Orkestri had left its web browser running (it had stopped drawing), and the new Orkestri's portals joined it. Orkestri now ends such a leftover browser of its own before opening portals.

## 0.1.88 (2026-11-27)

### New

- A web page (.html) pasted or attached on the canvas opens in a portal, read from its folder on this computer (served to that portal alone, under a name of its own).

### Fixes

- Linux: a portal no longer shows a white page: it says the page opens in the browser, with a button that opens it there.

## 0.1.87 (2026-11-27)

### New

- Wire: up to 2 devices, each with its own key. Settings › Wire lists them, each with Desconectar; a third device is told to free a place. The access code only pairs new devices (a new code no longer disconnects the ones in), and wrong codes now lock out only the address that sent them. The Android app's notifications use the device's own key: install this version's app.
- Phone canvas: two fingers on the chosen card change its size; a finger on its body (a terminal's lines) moves the canvas, the window staying put, and its title row moves it.

## 0.1.86 (2026-11-27)

### New

- New terminals start in their agent's colour: Claude Code orange, Codex white, Antigravity blue (a preset with its own colour keeps it).

### Fixes

- The colour wheel of a terminal's colours opens a picker of any colour; it did nothing before, only the ready-made colours worked.

## 0.1.85 (2026-11-27)

### New

- Phone app: its terminal groups are the canvas's groups (Agrupar on the PC). A group made, renamed or emptied on the phone changes on the PC too, and what the PC groups shows on the phone. The phone's earlier groups, kept only on the phone, are not carried over.

### Fixes

- A band can be dragged again, by its top row (its name and the terminal's strip).

## 0.1.84 (2026-11-27)

### New

- Whisper for dictation: Settings › Geral › Voz › Modelo do ditado › Whisper Turbo (downloaded once, about 560 MB) takes Portuguese with English terms (deploy, branch, commit, merge) better than Parakeet, on the PC and from the phone. Long dictations are heard in pieces of up to 28 s, cut where you pause. The phone's dictation also gets your English words list.

## 0.1.83 (2026-11-27)

### Fixes

- Phone app and Linux: the agents show the same logos as on Windows everywhere (Claude Code's pixel mascot, Codex, Antigravity), including the presets of a new terminal on the phone, read the same way the desktop reads them.

## 0.1.82 (2026-11-27)

### New

- Handy on Linux too: the store's Handy extension (1.1.0) downloads Handy's Linux build into Orkestri's own folder, so dictation by Handy works on both systems without installing Handy first.

## 0.1.81 (2026-11-27)

### New

- Handy from the store: the Handy extension downloads Handy into Orkestri's own folder (nothing installed on the computer) and adds it to Settings › Geral › Voz › Ditado; without it, that row points to the store.

## 0.1.80 (2026-11-27)

### New

- Dictation by Handy: Settings › Geral › Voz › Ditado can hand the microphone to the Handy app (handy.computer, free), which records with Whisper or Parakeet and pastes the text into the terminal's field.
- English words in Portuguese dictation: Settings › Geral › Voz › Palavras em inglês opens a list (deploy, commit, or `comite = commit`); a word heard almost the same becomes the listed one.

### Fixes

- The speaker pressed again stops reading the reply right away, instead of at its end.
- Linux: the "close to tray" option is gone (there is no tray yet), and the window's edges no longer resize it in full screen.

## 0.1.79 (2026-11-27)

### New

- Chat mode shows the agent's tool calls as the phone does: each one (`Bash(cargo test)`) opens to what it printed, and a run of the same tool folds into one row ("Bash ×3") that opens to its calls.
- Claude Code shows its pixel mascot instead of the asterisk, and the Terminais menu (canvas and simple mode) and the new terminal's quick start show each agent's logo.

### Fixes

- Simple mode: a long pasted message no longer shows twice (the second copy wrapped in `<pasted_content>` tags).

## 0.1.78 (2026-11-27)

### New

- Orkestri for Linux: an AppImage (`Orkestri-x86_64.AppImage` on the release page), one file to download, mark executable and run, with signed updates like Windows. Canvas, terminals, agents, notes, the `orkestri` command, Wire, dictation and spoken replies work; web portals open in the system browser for now. What it needs from the system is in docs/linux.md.

## 0.1.77 (2026-11-27)

### Fixes

- Android app: the canvas could freeze after zooming far in or out, until a zoom button was pressed. The fingers the canvas tracks now always match the ones the phone reports, the zoom limit's tap no longer interrupts the pinch, and the app's own WebView zoom is off. If it still freezes, pressing a zoom button sends the last touches to the PC (wire/diag.log) so the cause can be read.

## 0.1.76 (2026-11-27)

### New

- Wire: photos, files and recordings sent from the phone are cleared on their own: anything older than 7 days, and the oldest once the folder passes 300 MB.

### Fixes

- Phone canvas: dragging and pinching work on phones whose WebView took those gestures for itself (the canvas neither moved nor zoomed while taps worked): the canvas now reads the fingers as touches and keeps them from the browser.

## 0.1.75 (2026-11-27)

### New

- Phone canvas: links hang as ropes with the PC's own physics, swinging when a card moves and settling; Ajustes › "Conexões como corda" turns them back into straight lines.
- Tablet: the top bar lines up with the centred column under it.

## 0.1.74 (2026-11-27)

### New

- Android app: touches are felt with the phone's own effects, by what they do: connecting two cards, switching tabs, dropping a card, deleting, sending, recording, an answer heard, the zoom's limit.
- Phone: a question's "Type something." choice opens the field for your words; sending answers the question with them.
- Android app: clearer warnings, only when they matter: "Claude Code pergunta" with the workspace, the question and its choices as buttons; "terminou" only for an agent that worked 20 s or more, with what it last said and how long it took. They go away once the app is opened or the terminal works again.

### Fixes

- Phone canvas: zoomed in, dragging over a note's or a checklist's text moves the canvas again (the phone took it as the text's own scroll).
- Phone: Codex' conversation shows each line apart (rows it pads to the edge were glued together), a quote in its answer is no longer taken for your message, and its footer is left out; Claude Code's input box no longer shows as a "─────❯" message.

## 0.1.73 (2026-11-27)

### New

- Android app: Orkestri's own icon. Its first screen looks like the phone page: "Ler QR code" rises a card with the camera in a rounded square, the frame the code fits in and a sweeping line; or paste the QR code's link, or type the access code alone (the app finds the PC on the home network). Settings › Wire on the PC copies the QR code's link.
- Claude Code, Codex and Antigravity show their real logos, in the terminal's colour: on the card, in `@`, in links and on the phone.
- Lead: `@` opens a tree, on the PC and on the phone: each workspace, its terminals and, unfolded with → (← folds), what each terminal is connected to; a note chosen there goes to the Lead with its text. The how-to text closes for good with its ×, and the list of terminals at the top starts folded.

### Fixes

- Lead: the `@` menu was drawn under the panel's text.

## 0.1.72 (2026-11-27)

### New

- Orkestri Wire for Android: a real app (OrkestriWire.apk, on the release page and in the phone page's Ajustes). Read the QR code of Configurações › Wire with its camera once; it uses the home network when home and the tunnel when away, and finds the tunnel's new address by itself after Orkestri restarts.
- Android app: warns while closed when an agent asks (the question's choices are buttons on the notification, answered on the PC) or finishes; records the microphone at home too; vibrates; the back button goes back inside the app.

## 0.1.71 (2026-11-27)

### New

- Phone app: create a terminal as Claude Code, Codex or the shell (the presets of the desktop's dialog); each terminal shows its agent's icon.
- Phone app: attach a photo (taken now or from the gallery) or any file to a message, and record audio that the PC's own dictation turns into text; `@` mentions what is linked to the terminal, as on the desktop.
- Phone app: groups of terminals in Terminais (hold a terminal to put it in one), kept on the PC; the canvas is not changed.
- Phone app: tap a link on the canvas to disconnect it; the workspaces can be switched from the canvas too; the tab bar's mark flows from one tab to the next like a drop of liquid.
- Phone app: the same tool run several times in a row (Bash ×4) is one row in a conversation; open it for each call, and each call for its output.

### Fixes

- Phone app: a checklist or note on the canvas shows its whole text, scrolled with a finger once the card is chosen.
- Phone app: zoomed in, dragging over a card moves the canvas (only the chosen card moves); a big canvas no longer stalls the PC on each refresh.
- Phone app: Claude Code's suggestion in its input box, its "Press up to edit queued messages" hint and Codex' "Worked for" lines no longer show as messages.

## 0.1.70 (2026-11-27)

### New

- The phone app (Wire) is new: your canvas drawn on the phone itself, so moving, creating and connecting cards answer at once and reach the PC a moment later; every kind of card can be created there; notes and checklists open and edit, also from the items linked to a terminal; pinch to zoom, smooth transitions and vibration. It is served by Orkestri itself, so it is always the same version as the app.
- Docker and SSH are cards Orkestri draws itself (with their store extensions, 2.0.0): Docker lists your containers by project with their state, ports, CPU and memory, starts, stops, restarts and shows logs in the card; SSH connects to any computer by its address (or a host of your SSH config), shows its state and opens a terminal already logged in. Linked terminals use both.

## 0.1.69 (2026-11-26)

### Fixes

- The Lead is now a conversation: it answers you itself and sends nothing to the terminals on its own. Marking a terminal with @ only makes it look at that terminal closely; it sends a message only when you ask ("send to Codex: run the tests"), and says to whom.
- Wire no longer has an "access away from home" switch: with Wire on, the QR code works at home and away.

## 0.1.68 (2026-11-26)

### Fixes

- A terminal in chat mode now shows what its agent is asking: Claude Code's and Codex's permission questions, menus and pickers appear at the foot of the chat as buttons, and a tap answers them. The phone (Wire) shows the same buttons.

## 0.1.67 (2026-11-26)

### Fixes

- Portals showed a black page on some Intel graphics (as the UHD 630) with hardware acceleration on: there their pages are now drawn another way, and the app keeps its acceleration.

## 0.1.66 (2026-11-26)

### New

- Links with fixed ends: drag either end of a link along its card's border to put it exactly where you want; it snaps to the corners, the middles and the quarters of each side. The circuit routing follows those places too.

## 0.1.65 (2026-11-26)

### New

- App window: a window taken into a card can be muted, put to rest (hidden and quiet; one click on the card brings it back) or swapped for another open window, from the card's bar.

## 0.1.64 (2026-11-26)

### New

- Lead: it sees every terminal of every workspace (Maestros with a crown) and speaks only to who you mark: a terminal with @Name, every Maestro with @allMaestro, every terminal with @all. Nobody marked, the Lead's own AI answers, knowing the terminals and the Maestros' screens.
- Lead: a bigger panel, groups folded at first; a click on a terminal shows its screen right there (no AI, no tokens), its arrow goes to it.
- Settings › General › Lead: the pet (on or off) and its motion (still, or hopping while a Maestro works). The Lead itself can be turned off in Modules.
- A click on a terminal's notification opens Orkestri on that terminal, ready to type.
- The floors view always shows the whole canvas, whatever the zoom; closing it puts the camera back.

### Fixes

- WSL: conversations of agents running in WSL are resumed again when Orkestri reopens.
- Checklist: the "Add a goal" box and an item being edited grow with the text.
- A card's popover opener (pages of a note stack, a band's edit box, colours) closes it when pressed again.
- A big cleanup: about 2,100 lines of code nothing used anymore are gone.

## 0.1.63 (2026-11-26)

### New

- The Lead's pet is optional (Settings › General › Appearance): off, the Lead is a plain crown button that never animates.

### Fixes

- Faster terminals: screens full of lines and frames (Claude Code's) draw in about 40% less time.
- Secrets (Google, bots, Figma) are no longer unsealed every frame while a calendar or Settings is shown.
- Slow frames name finer parts in the log (Settings sections, the calendar), to find the next slowness.

## 0.1.62 (2026-11-26)

### New

- Wire: one QR code for home and away (turning Wire on turns access from away on too).
- Wire: a terminal on the phone reads as a conversation: what the agent says in bubbles, what you asked on the right, "pensando…" while it works, and its commands, code and outputs folded until tapped. "Tela" shows the raw screen.

## 0.1.61 (2026-11-26)

### New

- Wire: point the phone's camera at a QR code in Settings › Wire and it is in. On the home Wi-Fi it connects straight; turn on "Access away from home" for a second QR code that works from anywhere (a secure Cloudflare address, no account, while Orkestri is open). The phone page shows how it is connected and how fast, and can be added to the home screen as an app.

### Fixes

- Wire with its port taken (another Orkestri open with Wire on) says so in Settings instead of trying again every frame.

## 0.1.60 (2026-11-26)

### New

- Orkestri Wire: Orkestri on your phone, at home or away, through your Tailscale or NetBird network. Turn it on in Settings › Wire, open the address shown there on the phone and type the access code once: the terminals (read and write to each), the Lead (mark Maestros, see the joined answer) and the canvas (a live picture: a tap clicks there, text goes to what has the keyboard).

## 0.1.59 (2026-11-26)

### New

- Lead: the Maestros grouped by workspace, each group folding with a click on its name. The @ of a Maestro marks it and, pressed again, unmarks it; @todos lights every one.

## 0.1.58 (2026-11-26)

### New

- Lead: the Maestros are one row each, down the panel (scrolling past five), instead of pills growing off its side.
- Lead's AI: every known AI is listed (the ones not installed greyed), a custom command of your own (Custom…, the input on its stdin), and any model typed by hand (Custom… in the model menu).

## 0.1.57 (2026-11-26)

### New

- App window: any program already open can live in a card. Code › App window, pick the window: it leaves its place and the taskbar and shows in the card; "Let the window go" or closing the card (or Orkestri) puts it back as it was.

## 0.1.56 (2026-11-26)

### New

- The Lead has its own AI: once the Maestros you spoke to answer, it joins their answers into one. Pick the AI (Claude Code, Codex, Antigravity, OpenCode or Gemini CLI, the ones installed), its model and effort at the top of the Lead panel.

## 0.1.55 (2026-11-26)

### New

- Lead: mark who hears you with @. Type @ for the list, or use the @ on each Maestro's pill; @todos at the top sends to everyone.

## 0.1.54 (2026-11-26)

### Fixes

- Clicking a portal's address bar no longer freezes the whole app.

## 0.1.53 (2026-11-26)

### New

- The Lead sees the Maestros of every workspace. Each one is a pill: click it to go to that terminal, hover it to see the last lines of its screen.

## 0.1.52 (2026-11-26)

### New

- The Lead is now a pet: Orkestri's little face in the canvas corner hops while a Maestro works and shows how many wait for you.

### Fixes

- Slow frames are logged with the part that took the time, to find the slowness while typing.

## 0.1.51 (2026-11-25)

### New

- Resting phone: after 10 minutes with no change on its screen and no touch, the emulator shuts down keeping its state and the card shows its last picture; a click wakes it in seconds.

## 0.1.50 (2026-11-25)

### New

- Lead mode: the crown in the canvas corner opens a chat with every Maestro of the workspace at once, no link needed.
- Clearer terminal states: working, waiting for you, not used yet, idle or stopped.
- Settings > General > Notifications: switch Windows' notifications on and off.

### Fixes

- The app no longer freezes when a field is clicked while a heavy page (such as ClickUp) has the keyboard.
- A click beside the card in focus mode leaves focus mode.

## 0.1.49 (2026-11-25)

### Fixes

- Terminals brought from Maestri (in WSL too) can recruit: orkestri recruit no longer takes them for remote because of empty settings.

## 0.1.48 (2026-11-25)

### New

- Album: the pictures a terminal makes one after another (Codex, Gemini) go together into an album card, in a grid; a click shows one large, with arrows to the others and Ctrl+C to copy it.
- Settings > General > Link ends: automatic, or fixed at the border points the link left from and was dropped on.

## 0.1.47 (2026-11-25)

### Fixes

- A Maestro in WSL makes new terminals with orkestri recruit, in the same distro, instead of trying to open them by driving the computer.
- The agent of a Maestro terminal is told it is the Maestro in the message bar's messages.

## 0.1.46 (2026-11-25)

### New

- Ctrl+C on a selected picture on the canvas copies the picture to the clipboard.
- Pictures and files on the canvas link to a terminal by their edge dot or their bar; the agent reads the file.

## 0.1.45 (2026-11-25)

### New

- Checklist attachments: paste (Ctrl+V) or drop pictures and files; they sit in the text where they were pasted, as in the message bar. A click opens one, a right click removes it.
- Pasting a text of several lines in the checklist makes an item per line.
- Settings > General > Appearance: the font of the whole app and its size (90% to 175%).
- A workspace's terminal count opens the list of its cards, with each terminal's state; a click takes the canvas to the card.
- Hold Space and drag to move the canvas.
- Focus mode keeps the top bar, with a margin and an animation; a button gives it the whole window.
- Calendar: text size in the card's bar.

### Fixes

- The calendar's Google sign-in is kept in the profile and works for any calendar card.
- WSL terminals brought from Maestri now get the orkestri command and Orkestri's skills inside WSL.
- The checklist's box follows big text.

## 0.1.44 (2026-11-25)

### New

- "Join meeting" on a calendar event opens the meeting in a portal beside the calendar.

### Fixes

- The phone emulator in the card is smooth: the screen and touches go straight through the emulator (as in Android Studio), and a drag scrolls live.
- The app no longer closes when terminal text is selected from the right edge of a line.

## 0.1.43 (2026-11-25)

### New

- Agents can create a checklist, tasks, calendar or API client card linked to them, and rename cards (`card create`, `card rename`).
- Agents can put files of the computer into a page's file field (`portal upload`).

### Fixes

- The phone emulator started by the card runs on the computer's GPU (it drew on the CPU before, slow and heavy), and its screen and touches are faster. Restart an emulator already running.

## 0.1.42 (2026-11-25)

### New

- Text size is always in the bar, "− 14px +": step it, drag the number sideways or click it and type. In the checklist, notes, texts, notebooks and Settings.
- The checklist's colours are dots in its bar.
- The simple view no longer shows the canvas's texts (titles) as tabs.
- A freeze of the window is written to the log, with the part of the app it was in.

### Fixes

- A portal opened hidden (another workspace) could leave trails of old frames on the canvas until it was reopened.
- The API client's method colours follow the theme.

## 0.1.41 (2026-11-25)

### New

- Git card in a folder without Git: "Iniciar Git aqui" or "Escolher pasta" (another folder with a repository, kept on the card).
- Git card shows the lines added and removed: per file and in total.

## 0.1.40 (2026-11-25)

### New

- Calendar reminders: 10 minutes before an event, a Windows notification and one in Orkestri.
- The calendar's boxes open where you clicked; + Novo opens right under the button.

## 0.1.39 (2026-11-25)

### New

- Calendar: click an event to see it (time, place, notes, the meeting link, open in Google Calendar); "+N more" shows the whole day.

## 0.1.38 (2026-11-25)

### Fixes

- Calendar: Entrar com Google opens Google's sign-in page right away; nothing to paste.

## 0.1.37 (2026-11-25)

### New

- An agent linked to the API client sends its requests through the card and reads the answer.
- An agent linked to the phone card sees a picture of its screen.
- The image flow links the images it makes to the agents linked to it.
- Calendar signed in with Google: an event added on the card (or by an agent) is saved in Google too. Sign in again to allow it.

## 0.1.36 (2026-11-25)

### Fixes

- Agents linked to the new cards can use them: the Git card tells its repository and changes, the image flow can be set with `orkestri card`.
- Agents in the terminals know Orkestri's commands (some reached for Maestri's).
- The phone card picks up the emulator or phone by itself, so an agent can start an emulator and use it in the card.

## 0.1.35 (2026-11-25)

### New

- Checklist: edit an item with a double click, text size and colour on its bar, lines that wrap, a progress bar that grows animated, all in the theme's colours.
- Tasks (kanban): the card follows the pointer when dragged; add, rename and delete columns.
- One Git card (Diff inside it) with Pull, Push, Fetch, Commit and the diff with line numbers.
- API client like Postman: Params, Auth (Bearer, Basic, API Key), Headers, Body, Variables; Postman's auth and variables imported.
- Calendar: sign in with Google (your own Google Cloud app), repeating events included.
- Notes: Ctrl+V pastes a copied picture or files; a picture in a note is resized from its corner.
- Right-click › Adicionar has the module cards (Checklist one click away); the Bot moved into Código.
- @ and @@: "Criar Desenho" makes a board the agent draws on; linked cards show the tool bar's icons.
- The portal's bar searches Google for anything that is not a site; new portals share the profile's logins (Configurações › Dados).
- Orkestri's own voice speaks Brazilian Portuguese (press Baixar again in Configurações › Geral › Voz).
- The image flow takes Antigravity (and Gemini CLI with nanobanana) as well as Codex.

### Fixes

- The Usar computador switch in Configurações › Agentes works (it said Indisponível).
- OpenAI and ElevenLabs voices: only a real key is kept, the provider's refusal is shown, OpenAI's voice plays.
- WhatsApp installs nothing before you allow it on the card.
- The checklist's X no longer blinks; the portal's bar no longer takes the focus back.
- The browser pencil no longer resizes the page.
- The new cards follow the theme's colours.

## 0.1.34 (2026-11-24)

### New

- The `@` gained "Create and link": Tasks, Checklist, Calendar, Phone, Git, Diff, API client, Image flow, Bot and Design appear beside the terminal, linked and mentioned in the message.

### Fixes

- The new cards show by their name in the connections (no longer as "Item").

## 0.1.33 (2026-11-24)

### Fixes

- An unloaded terminal does not try to bring back its conversation when loaded again; a new conversation opened in a terminal that had gone back to its shell is brought back as usual.

## 0.1.32 (2026-11-24)

### Fixes

- A terminal whose agent was already closed (back at its shell) no longer tries to bring back the old conversation when Orkestri opens again.

## 0.1.31 (2026-11-24)

### New

- Orkestri opens again by itself when it closes on an error, and resumes the agents' conversations; each start writes a log to the profile's `logs` (and a diagnostic file on a crash).
- Voice: Settings › General › Voice picks who speaks (Orkestri on this computer, Windows voices, OpenAI or ElevenLabs), the voice and how much is read; dictation shows it records, stops after a 4 s pause and records while Ctrl+Space is held.
- With the docked bar, Claude Code's and Codex's own input box is hidden (the permission line and the model stay).
- Notes: font sizes from 10 to 32 and pictures inside the note.
- The bar groups Tasks, Checklist and Calendar under "Tasks and calendar"; the phone is under Code. The voice pack shows in the Store with its size and Remove.

### Fixes

- Replies read aloud work in terminal mode and read only the last reply.
- ClickUp opens on the page you were on (no longer the sign-in page); the right button opens ClickUp's menu or the card's.
- Edit Portal takes clicks and typing.
- Pasted pictures, videos and PDFs move from anywhere on their card.
- Resuming conversations is on by default and an empty session is not resumed.

## 0.1.30 (2026-11-24)

### New

- New cards, each a module you can switch off: Tasks (kanban), Checklist, Calendar (with your Google Calendar), Mobile device (Android), Code (Git, Diff, API client), Image flow, Bot (Telegram, Slack, WhatsApp) and Design.
- A new note: colours, fonts, Markdown bar, files and PDF export.
- Portals open empty, test responsiveness on phone and tablet sizes, pick an element of the page, open DevTools and pause the agent.
- The chat bar can sit docked in the terminal; a dot on a terminal's sides pulls a connection; a double click on the canvas opens New Terminal.
- Dictation and voice: speak to the terminal and hear the answer, in Portuguese.
- Agents drive the computer with `orkestri computer`, and a pink "Orkestri" pointer shows while they do.
- Conversations of Claude Code, Codex and Antigravity come back when Orkestri opens again, even after a crash.
- New Terminal offers the commands to pick, including each agent without permission prompts.
- Settings › Canvas: close cards with the X, the trash or both; every card has an X.

### Fixes

- Pages in portals are much lighter (ClickUp) and stay open across workspaces when kept in the background.
- A page's own right-click menu works; the card's menu opens only where the page has none.
- The window resizes from its edges.
- Links open in your own browser profile (Firefox no longer opens an empty one).
- Opening Orkestri while it is in the tray shows its window.
- Focus no longer jumps to the terminal under a bar; arrows work with the docked bar; selecting copies in every terminal.
- Switching off one of the new modules no longer switches off another one.

### Extensions

- orkestri.warp-oss: Warp (open-source build) 1.2.2 shows its tab bar only on hover.

## 0.1.29 (2026-11-24)

### New

- Ctrl+Z brings back cards you deleted, with their links (a terminal starts its command again); Ctrl+Shift+Z deletes them again.

### Fixes

- Ctrl+V pastes text in terminals (an address did nothing in Claude Code).
- The chat view shows the agent's current conversation and starts over after /clear or /new (Claude Code, Codex; /clear from the chat's bar for any agent).
- In the chat view, three dots pulse while the agent works, and your messages are readable in the main theme.

## 0.1.28 (2026-11-24)

### Fixes

- A portal's page no longer rearranges or trembles while you zoom the canvas: it is drawn with its card and keeps its layout; Ctrl+wheel and Ctrl+plus and minus on the page zoom the page itself, and its card remembers that zoom.
- Terminals no longer jump while you pan the canvas (Claude Code redrew itself on some cards).
- Ctrl+V of a copied file or video pastes its path in any terminal; a picture's path becomes [Image #n] in Claude Code.
- In a terminal's message bar, Shift+Enter starts a new line instead of sending.
- In the message bar, pasted files and long texts sit in the text where you pasted them, as pictures do, and keep a readable size when the canvas is zoomed out.

## 0.1.27 (2026-11-23)

### Fixes

- A terminal you select (also by resting the pointer on it, with "Focus on hover" on) takes the keyboard without a click.
- Win+V's clipboard history can be moved with the arrows while typing in a terminal.

## 0.1.26 (2026-11-23)

### Fixes

- Portals stay live while the canvas moves again. Settings › Data › Portals has "A picture of the page while the canvas moves" to switch to the picture instead.

## 0.1.25 (2026-11-23)

### Fixes

- Dragging and zooming the canvas with many terminals open is much smoother (about ten times less work a frame with 17 full terminals).

## 0.1.24 (2026-11-23)

### New

- The chat view draws math formulas, the HTML agents write (bold, keys, links, details…) and code in color.
- A portal an agent opens is connected to its terminal right away.

## 0.1.23 (2026-11-23)

### New

- The terminal's chat view shows what the agent writes the way it is meant to be seen: headings, lists and task boxes, tables, code with a copy button, diffs in color, Mermaid diagrams drawn, charts of a table's numbers and pictures, all in your theme's colors.
- The chat view opens with the conversation bar ready to type in.

### Fixes

- Ctrl+Enter (or Shift+Enter) starts a new line in Claude Code and Codex in the terminal.

## 0.1.22 (2026-11-23)

### Fixes

- Zooming the canvas over a portal no longer shows the page resizing itself: the picture stays until the page is ready at its new size.

## 0.1.21 (2026-11-23)

### Fixes

- Portals no longer lag behind the canvas: while you pan, zoom or move a portal, it shows a still picture of the page that moves with its card, and the live page comes back as soon as you stop.
- Signing in with Google (and other sign-in popups) inside a portal works: the popup opens in its own window and closes when done.
- Ctrl+V of an image in a terminal now reaches Claude Code and Codex.
- "Confirm before deleting" switched off also skips the question when deleting cards (Ctrl+W, Delete).
- Claude Code's spinner line no longer shakes sideways.

## 0.1.20 (2026-11-23)

### Fixes

- Portals of a workspace imported from Maestri keep their address (import it again to get them).

## 0.1.19 (2026-11-23)

### New

- A picture pasted, dropped or attached in the conversation bar goes into the text where the cursor is, as a thumbnail that grows in; a click shows it, and it is sent at that place among the words.
- Ctrl+click on a picture sent to a terminal (its path, or Claude Code's `[Image #n]`) shows it over the terminal.

### Fixes

- A big workspace (like one imported from Maestri) no longer slows the canvas: notes and text out of view are not drawn, and the dotted background is much lighter when zoomed out.

## 0.1.18 (2026-11-23)

### New

- The release notes in "O que há de novo" come in the app's language: Portuguese or English.

## 0.1.17 (2026-11-23)

### New

- The store has two tabs, Extensões and Temas: themes are listed apart from the extensions.
- An app you already have installed on the computer (Zed, VSCodium, WezTerm) is used as it is instead of being downloaded again.

### Fixes

- With a workspace or terminal running in WSL, Procurar... opens on the distribution's folders and fills in the Linux path.

## 0.1.16 (2026-11-23)

### New

- Importar Espaço de Trabalho… also opens a workspace exported by Maestri (`.maestri`), with its cards, connections and notes.

### Fixes

- The file box (attach, import, export) opens on your own Desktop, Documents and Downloads, no longer on a folder of Orkestri's profile that does not exist.
- The pulse of a connection is a little slower, with a longer trail.

## 0.1.15 (2026-11-23)

### New

- Connection animation: a message runs along the connection and back (Pulso, with a long fading tail), as a dot, or the whole line glows (Brilho); Normal keeps the solid line. Pick it in Settings or in the themes center; a theme can bring its own.
- The themes center has a Tela tab with previews of the grid, the background and the connection animation.

### Fixes

- Codex no longer sees the Maestri skill, only Orkestri's.
- The mouse wheel scrolls inside Codex's terminal.

## 0.1.14 (2026-11-22)

### New

- Terminals in WSL: a workspace or a single terminal can run in a WSL distro (Executa em), side by side with Windows terminals on the same canvas, and the `orkestri` command (ask, reply, notes, open, draw) works inside it.
- The installer lets you choose the folder (Alterar pasta…); an update stays where Orkestri is installed.
- A portable version: `Orkestri-<version>-portable.zip` beside the installer on each release. Unpack it anywhere and open `Orkestri\app\Orkestri.exe`; its data stays in the same folder.

### Fixes

- The simple view lists an agent started by hand in a terminal made on the canvas (`claude` typed in a shell).
- An agent's mark in the simple view turns only while its screen changes, not while it waits at its prompt or for a reply; the "finished working" notice follows the same rule.

## 0.1.13

### New

- Two more backdrops, smoke and fog: large soft smoke drifting slowly behind the canvas or a terminal, in the theme's colour, with no seam and no repeat you can see; both are light on the processor in the Econômico mode.
- A dotted canvas background: Settings › Geral › Tela › Fundo › Pontos draws a soft dot at each crossing of the grid instead of lines.

## 0.1.12

### New

- Orkestri has its own look: the new default theme takes the logo's colours (Escuro and Claro stay), and so do the introduction, the installer, the update window and the "O que há de novo" panel, which now splits what is new, the fixes and the new extensions.
- Backdrops: a picture, a GIF or a video behind the canvas and behind a terminal, or one of eight animated templates; the Econômico mode keeps CPU and memory low, and animations pause when the window is not in use.
- The simple view lists your agents in the sidebar, by workspace, with the program's icon, its state and the time since it last did anything; connected agents sit together.
- A terminal can open a file or a photo on the canvas (`orkestri open`, `orkestri shot`) and draw on a white board (`orkestri draw` with an SVG, read back with `orkestri see`).
- `@@` inside a terminal shows the whole `@` menu of the conversation bar.
- Portals keep your logins: session cookies last, the browser offers to save passwords, and each portal chooses where its login lives (its own, the workspace's or everyone's), with "Esquecer login".
- The workspace menu works: Mostrar Terminais, Fixar, Editar, Duplicar, Exportar, Importar and Descarregar.
- The usage meters show only the agents that are present, and Antigravity joins Claude and Codex; the text size of Jupyter cells can be changed.

### Fixes

- A web page that hangs, opens a dialog or asks for permission no longer freezes Orkestri: each shows in a strip on its card.
- Every send over a link lights it, and the browser pencil's selection reaches terminals from extensions such as Warp.
- Copy on select starts where you press, and Select all copies too.
- The window can be moved during the introduction and behind dialogs.
- Deleting a portal and clearing portal data really erase the login folder now.

### Extensions

- orkestri.drawio: draw.io in a card, built on by agents through `orkestri code`.
- orkestri.warp-oss: Warp opens in the workspace folder and follows the canvas zoom.
- orkestri.wezterm: WezTerm teaches agents `orkestri open` and `orkestri draw`.
- orkestri.alacritty: Alacritty teaches agents `orkestri open` and `orkestri draw`.

## 0.1.11 (2026-11-20)

### New

- A store in the sidebar: install extensions and themes; installing a package sets everything up at once.
- Chat mode reads what Claude Code and Codex say by itself: no skill and no `orkestri say` needed.
- The simple view: pages, splits, browser-like tabs, connected cards as tab groups, every card kind.
- Mention terminals, notes and links from inside a terminal with `@@` (Ctrl+Shift+2).
- `orkestri ask` of a `/command` waits for the agent's turn to end; `orkestri recruit --replace` exists, and `--raw "\n"` presses Enter.
- A theme center with live editing, a theme guide and more themes.
- The introduction follows the logo's colours, and the usual shortcuts work (Ctrl+W and the rest).

### Fixes

- Terminals, the ones from extensions too, share your Claude Code and Codex login: they start signed in to your subscriptions.
- Terminals open in the workspace folder.
- Warp follows the canvas zoom, and mentions work in its terminals.
- The browser pencil no longer shrinks the page.
- A link in use has its own colour (the `link_active` token).

### Extensions

- orkestri.vscodium: VS Code-style IDEs (VSCodium), each in its own window inside a card.
- orkestri.zed: Zed, the code editor, in its own window inside a card.
- orkestri.wezterm: WezTerm, the fast terminal, inside a card.
- orkestri.alacritty: Alacritty, the light terminal, inside a card.
- orkestri.warp-oss: Warp's open-source terminal inside a card, zooming with the canvas.
- orkestri.n8n: n8n workflows built from blocks on the canvas.
- orkestri.jupyter: Jupyter notebook cells, Python on a real kernel, linked into pipelines.
- orkestri.lucid-volcano: Lucid Volcano, a theme in greys or navy with a pink-red accent.
- orkestri.duck-mode: Duck Mode, a theme in near-black with purple and yellow, or slate with gold.

## 0.1.1 (2026-11-19)

- Agents read a portal's browser console (`orkestri portal logs`), and can drag, focus and clear fields in a page.
- Notes are read and edited by line number (`orkestri note read "N" 10 20`, `note edit --lines`), saving tokens on long notes.
- `orkestri check "Name" [lines]` chooses how much of a terminal's screen to read.

## 0.1.0 (2026-11-19)

- Orkestri is now one program written in Rust: no Electron, faster to open, lighter on memory.
- Updates for everyone: Orkestri checks the public releases, shows what is new, downloads the update, verifies its
  signature and installs it when it restarts. Your data stays where it is.
