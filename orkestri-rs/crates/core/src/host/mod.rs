//! The desktop's side of the core (desktop/core-host/*): supervisor, facade and the local management routes.
pub mod facade;
pub mod management;
pub mod supervisor;

use serde_json::Value;

/// What the stores and terminals of the desktop give the core host. The desktop crate implements it.
/// `workspaces()` rows are `{ generation, workspace, readOnly? }` with `workspace` the stored document.
pub trait Desktop: Send + Sync {
    fn workspaces(&self) -> Vec<Value>;
    fn workspace(&self, id: &str) -> Option<Value> { self.workspaces().into_iter().find(|w| w["workspace"]["id"] == id) }
    /// One change of a workspace against `generation`; `Err("stale")` when it moved on, nothing changed then.
    fn mutate(&self, workspace_id: &str, generation: &Value, apply: &mut dyn FnMut(&mut Value)) -> Result<(), String>;
    fn preferences(&self) -> Value;
    fn set_preferences(&self, patch: Value);
    fn read_note(&self, workspace_id: &str, file_name: &str) -> Option<String>;
    fn write_note(&self, workspace_id: &str, file_name: &str, text: &str) -> Result<(), String>;
    fn is_running(&self, terminal_id: &str) -> bool;
    /// The terminal's process is being made now (it will be running in a moment).
    fn is_starting(&self, _terminal_id: &str) -> bool { false }
    /// Own (owner report 51/52): one action of an agent on a portal's page (`orkestri portal <op>`, and `see`); its short answer.
    fn portal_op(&self, _workspace_id: &str, _node_id: &str, _op: &str, _args: &[Value]) -> Result<String, String> { Err("portal pages are not available here".into()) }
    /// Own (BUGS #66): one action of an agent on the program of an app card (`orkestri code`); own (BUGS #94): answered by
    /// the card's package (its controller or its program's bridge), `cwd` the folder the agent asked from.
    fn code_op(&self, _workspace_id: &str, _node_id: &str, _op: &str, _args: &[Value], _cwd: &str) -> Result<String, String> { Err("app cards are not available here".into()) }
    /// Own (BUGS #75): an agent runs a notebook cell (`op` "run") or its pipeline ("pipeline") and waits; the outputs, short.
    fn cell_op(&self, _workspace_id: &str, _node_id: &str, _op: &str) -> Result<String, String> { Err("notebook cells are not available here".into()) }
    /// Own (BUGS #86): whether notebook cells exist now (an installed, enabled extension unlocks them: orkestri.jupyter).
    fn cells_on(&self) -> bool { false }
    /// A picture (PNG file path) of that part of the canvas [x, y, width, height], as the window shows it.
    fn canvas_picture(&self, _workspace_id: &str, _area: [f64; 4]) -> Result<String, String> { Err("not available here".into()) }
    /// Own (BUGS #116): a drawing board's SVG checked and rasterised on white paper: a PNG file path, or why it is no SVG.
    fn svg_picture(&self, _svg: &str) -> Result<String, String> { Err("drawing boards are not available here".into()) }
    /// The file an attached-file card shows (its copy or the original it points at).
    fn attached_path(&self, _workspace_id: &str, _node_id: &str) -> Option<String> { None }
    /// Own (BUGS #115): a card made as the page makes one (`node.create`, the node in the page's shape), which stores a
    /// file card as a person's drop is stored.
    fn create_node(&self, _workspace_id: &str, _node: &Value) -> Result<(), String> { Err("cards cannot be made here".into()) }
    /// Own (BUGS #115): a picture of the whole screen, saved as a PNG in the workspace's media folder: its path.
    fn screen_picture(&self, _workspace_id: &str) -> Result<String, String> { Err("screen pictures are not available here".into()) }
    /// Own (owner request 2026-12-28, BUGS #669): a terminal in manual mode wants to open or replace a terminal (`what`:
    /// name, command, preset, role, dir, replace): the person is asked and waited for. `Err`: why not, for the terminal.
    fn allow_recruit(&self, _workspace_id: &str, _terminal: &Value, _what: &Value) -> Result<(), String> { Err("This terminal is in manual mode and nobody can be asked here. Nothing was opened.".into()) }
    /// The last `lines` lines of the terminal's screen as plain text.
    fn visible_text(&self, terminal_id: &str, lines: usize) -> String;
    /// Own (owner request 2026-11-20): ms since the terminal last wrote to its screen; `None` when it does not run or the
    /// desktop cannot tell. An agent working keeps its spinner moving, so its silence says its turn ended.
    fn quiet_ms(&self, _terminal_id: &str) -> Option<u64> { None }
    fn bracketed_paste(&self, terminal_id: &str) -> bool;
    /// Whether a message may be typed into the terminal now: its program shows it takes input (an agent's prompt turns
    /// bracketed paste on). Own (owner request 2026-11-20, BUGS #97): an extension's terminal, which shows no such sign,
    /// says so its own way (its window there and its shell given time to start).
    fn takes_input(&self, terminal_id: &str) -> bool { self.bracketed_paste(terminal_id) }
    fn write(&self, terminal_id: &str, data: &str);
    /// Starts the terminal of a new card; resolves once it exists.
    fn start_terminal(&self, workspace_id: &str, fields: &Value) -> Result<(), String>;
    /// The terminal service's stop, which ends only what it can confirm; its report.
    fn stop_terminal(&self, terminal_id: &str) -> Result<Value, String>;
    /// A core event passed on to the page (`core.transferActive`, `note.onChanged`, ...).
    fn emit(&self, _event: &str, _payload: Value) {}
    /// The page is told that the document of that workspace was changed here.
    fn changed(&self, _workspace_id: &str) {}
    fn log(&self, _line: &str) {}
    /// Chat of a terminal (desktop/chat.cjs): `None` when this app has no chat.
    fn chat_say(&self, _workspace_id: &str, _terminal_id: &str, _text: &str, _progress: bool, _thread: Option<&str>) -> Option<Result<String, String>> { None }
    fn chat_recall(&self, _workspace_id: &str, _terminal_id: &str, _thread: &str, _turns: f64) -> Option<Result<Vec<Value>, String>> { None }
    /// Whether a role service (roles.cjs) exists; without one roles are refused.
    fn has_roles(&self) -> bool { false }
    /// Gives a terminal a role; the fields it changed. `Err("stale")` when the workspace moved on.
    fn assign_role(&self, _generation: &Value, _terminal_id: &str, _role_id: &str) -> Result<Value, String> { Err("roles are not available".into()) }
}
