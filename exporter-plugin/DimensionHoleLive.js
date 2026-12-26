// Small add-on plugin for the Summoners War Exporter.
// The exporter does not know the command "BattleDimensionHoleDungeonResult_v2" (Dimension Hole).
// This plugin writes runes/artifacts dropped there (and upgraded runes, also many at once) as live files to <Files Path>/live,
// in the same format as the LiveSync plugin, so the SW Run-Planer can read them.
// It also reports summons (scroll, amount, monsters) for the Summoning Tracker.
// Requires LiveSync to be enabled in the exporter (reads its "Enabled" checkbox).
const fs = require('fs');
const path = require('path');

module.exports = {
  defaultConfig: { enabled: true, summons: true },
  defaultConfigDetails: { enabled: { label: 'Report Dimension Hole drops and rune upgrades', type: 'checkbox' }, summons: { label: 'Report summons', type: 'checkbox' } },
  pluginName: 'DimensionHoleLive',
  pluginDescription: 'Reports Dimension Hole drops, rune upgrades and summons live to the SW Run-Planer.',
  init(proxy, config) {
    proxy.on('apiCommand', (req, resp) => {
      try {
        const cfg = config.Config.Plugins;
        if (!req) return;
        const cmd = String(req.command).toLowerCase();
        if (cmd.indexOf('summon') >= 0 && cfg[this.pluginName].summons !== false) this.handleSummon(proxy, config, req, resp, cmd);
        if (!cfg[this.pluginName].enabled) return;
        if (cfg.LiveSync && !cfg.LiveSync.enabled) return;
        if (cmd === 'battledimensionholedungeonresult_v2') { this.handle(proxy, config, req, resp); return; }
        // Rune upgrades (single or many at once): report every changed rune as upgrade_rune
        if (cmd.indexOf('upgrade') >= 0 && cmd.indexOf('rune') >= 0) this.handleUpgrade(proxy, config, req, resp);
      } catch (e) {
        proxy.log({ type: 'error', source: 'plugin', name: this.pluginName, message: String(e && e.message || e) });
      }
    });
  },
  // SummonUnit: 1 or 10 at once, unit_list = array of units. summonNormalScroll: many Unknown Scrolls, unit_list = { id: { quantity } }.
  // item_list holds the scroll (item_master_type 9) with the amount left.
  handleSummon(proxy, config, req, resp, cmd) {
    if (!resp || resp.ret_code) return;
    const item = (resp.item_list || []).find((x) => x && Number(x.item_master_type) === 9);
    const list = resp.unit_list || [];
    const units = (Array.isArray(list) ? list : Object.values(list))
      .filter((u) => u && u.unit_master_id != null)
      .map((u) => [u.unit_master_id, u.unit_id || 0, Math.max(1, Number(u.quantity) || 1)]);
    const total = units.reduce((a, u) => a + u[2], 0);
    let summon = null;
    if (item && (cmd === 'summonunit' || cmd === 'summonnormalscroll')) {
      const count = Number(req.summon_count || req.summoning_count) || total;
      summon = { scroll: Number(item.item_master_id), left: Number(item.item_quantity), count, units };
      // Summon with a choice: the chosen monster arrives with a later command
      this.pending = resp.summon_choices && resp.summon_choices.length ? summon.scroll : 0;
    } else if (this.pending && units.length && cmd.indexOf('pool') < 0) {
      summon = { scroll: this.pending, left: null, count: 0, units };
      this.pending = 0;
    }
    if (!summon) return;
    const dir = path.join(config.Config.App.filesPath, 'live');
    fs.mkdirSync(dir, { recursive: true });
    this.seq = ((this.seq || 0) + 1) % 1000;
    const o = { wizard_id: req.wizard_id, timestamp: resp.tvalue, action: 'summon', type: 'raw', summon };
    fs.writeFileSync(path.join(dir, `${req.wizard_id}-live-${resp.tvalue}-su${this.seq}.json`), JSON.stringify(o));
    proxy.log({ type: 'success', source: 'plugin', name: this.pluginName, message: `Summon reported: ${summon.count} (scroll ${summon.scroll}).` });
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
    proxy.log({ type: 'success', source: 'plugin', name: this.pluginName, message: `Upgrade ${req.command}: ${found.length} rune(s) reported.` });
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
