// Small add-on plugin for the Summoners War Exporter.
// The exporter does not know the command "BattleDimensionHoleDungeonResult_v2" (Dimension Hole).
// This plugin writes runes/artifacts dropped there (and upgraded runes, also many at once) as live files to <Files Path>/live,
// in the same format as the LiveSync plugin, so the SW Run-Planer can read them.
// Requires LiveSync to be enabled in the exporter (reads its "Enabled" checkbox).
const fs = require('fs');
const path = require('path');

module.exports = {
  defaultConfig: { enabled: true },
  defaultConfigDetails: { enabled: { label: 'Report Dimension Hole drops', type: 'checkbox' } },
  pluginName: 'DimensionHoleLive',
  pluginDescription: 'Reports Dimension Hole runes live to the Run-Planer (adds to LiveSync).',
  init(proxy, config) {
    proxy.on('apiCommand', (req, resp) => {
      try {
        const cfg = config.Config.Plugins;
        if (!cfg[this.pluginName].enabled) return;
        if (cfg.LiveSync && !cfg.LiveSync.enabled) return;
        if (!req) return;
        const cmd = String(req.command).toLowerCase();
        if (cmd === 'battledimensionholedungeonresult_v2') { this.handle(proxy, config, req, resp); return; }
        // Aufwerten von Runen (einzeln oder viele auf einmal): jede geänderte Rune als upgrade_rune melden
        if (cmd.indexOf('upgrade') >= 0 && cmd.indexOf('rune') >= 0) this.handleUpgrade(proxy, config, req, resp);
      } catch (e) {
        proxy.log({ type: 'error', source: 'plugin', name: this.pluginName, message: String(e && e.message || e) });
      }
    });
  },
  handleUpgrade(proxy, config, req, resp) {
    const found = [], seen = {};
    const scan = (o, depth) => {
      if (!o || typeof o !== 'object' || depth > 6) return;
      if (Array.isArray(o)) { o.forEach((x) => scan(x, depth + 1)); return; }
      if (o.rune_id != null && o.upgrade_curr != null && o.sec_eff) { if (!seen[o.rune_id]) { seen[o.rune_id] = 1; found.push(o); } return; }
      Object.keys(o).forEach((k) => scan(o[k], depth + 1));
    };
    scan(resp, 0);
    if (!found.length) return;
    const dir = path.join(config.Config.App.filesPath, 'live');
    fs.mkdirSync(dir, { recursive: true });
    found.forEach((rune, i) => {
      const o = { wizard_id: req.wizard_id, timestamp: resp.tvalue, action: 'upgrade_rune', type: 'raw', rune };
      const name = `${req.wizard_id}-live-${resp.tvalue}-up${i}.json`;
      fs.writeFileSync(path.join(dir, name), JSON.stringify(o, null, 2));
    });
    proxy.log({ type: 'success', source: 'plugin', name: this.pluginName, message: `Aufwertung ${req.command}: ${found.length} Rune(n) gemeldet.` });
  },
  handle(proxy, config, req, resp) {
    if (!resp || resp.win_lose !== 1) return;
    const list = resp.changed_item_list || [];
    const dir = path.join(config.Config.App.filesPath, 'live');
    fs.mkdirSync(dir, { recursive: true });
    let i = 0;
    list.forEach((it) => {
      let action = null, content = null;
      if (it.type === 8) { action = 'new_rune'; content = { rune: it.info }; }
      else if (it.type === 73) { action = 'new_artifact'; content = { artifact: it.info }; }
      if (!action) return;
      const o = Object.assign({ wizard_id: req.wizard_id, timestamp: resp.tvalue, action, type: 'raw' }, content);
      const name = `${req.wizard_id}-live-${resp.tvalue}-dh${i++}.json`;
      fs.writeFileSync(path.join(dir, name), JSON.stringify(o, null, 2));
      proxy.log({ type: 'success', source: 'plugin', name: this.pluginName, message: `File ${name} created.` });
    });
  },
};
