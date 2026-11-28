-- Orkestri: this card's WezTerm. Its font size follows the canvas zoom: Orkestri writes it into orkestri.json beside
-- this file, which WezTerm watches (the config reloads when it changes).
local wezterm = require 'wezterm'
local config = wezterm.config_builder()

config.check_for_updates = false
config.adjust_window_size_when_changing_font_size = false
config.hide_tab_bar_if_only_one_tab = true
config.window_close_confirmation = 'NeverPrompt'
-- No system backdrop: Windows would paint it over the whole window, outside the part of it the card shows.
config.win32_system_backdrop = 'Disable'

local sizes = wezterm.config_dir .. '/orkestri.json'
wezterm.add_to_config_reload_watch_list(sizes)
local file = io.open(sizes, 'r')
if file then
  local ok, read = pcall(wezterm.json_parse, file:read('*a'))
  file:close()
  if ok and type(read) == 'table' and type(read.font_size) == 'number' then
    config.font_size = read.font_size
  end
end

-- An Orkestri terminal (BUGS #97): its shell finds the `orkestri` command. WezTerm builds the PATH of what it starts
-- from the registry, not from its own environment, so the folder Orkestri names (ORKESTRI_CLI) goes first again.
local cli = os.getenv('ORKESTRI_CLI') or ''
config.set_environment_variables = { PATH = cli:gsub('[^/\\]+$', '') .. ';' .. (os.getenv('PATH') or '') }

return config
