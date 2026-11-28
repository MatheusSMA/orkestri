// draw.io's own js/PostConfig.js (its self-hosted defaults, Apache-2.0), served in its place by the package's program,
// then Orkestri's line: the editor handed to the card's page (the parent frame, same origin) through draw.io's plugin
// entry point, so the agents' ops change the diagram with draw.io's own graph calls.
window.ICONSEARCH_PATH = null;
window.ICON_SERVICE_PATH = null;
App.initPluginCallback();
Draw.loadPlugin(function (ui) { window.orkestriUi = ui; });
