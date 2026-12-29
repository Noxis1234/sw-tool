/* Mini-Laufzeit fuer das "Design Component"-Format (ersetzt die fehlende support.js).
   Unterstuetzt: {{pfad}}-Platzhalter, <template data-for> (sc-for), <template data-if> (sc-if),
   Ereignisse (onClick, onChange, onDrag...), setState mit neuem Zeichnen. */
(function () {
  function get(scope, path) {
    var p = String(path).trim().split('.');
    var v = scope;
    for (var i = 0; i < p.length; i++) { if (v == null) return undefined; v = v[p[i]]; }
    return v;
  }
  var WHOLE = /^\s*\{\{\s*([^}]+?)\s*\}\}\s*$/;
  var PART = /\{\{\s*([^}]+?)\s*\}\}/g;
  function interp(str, scope) { return str.replace(PART, function (_, p) { var v = get(scope, p); return v == null ? '' : String(v); }); }
  function child(scope, extra) { var o = Object.create(scope); for (var k in extra) o[k] = extra[k]; return o; }

  // Lange Listen: Setzt die App an der Liste `__keep = n`, sind die ersten n Einträge unverändert. Deren Elemente bleiben dann
  // unangetastet auf der Seite stehen (Platzhalter mit __keep im Neuaufbau), gebaut wird nur, was neu dazukommt.
  var LIVE = new WeakMap();
  function regLive(item, first) {
    var g = { nodes: [] };
    for (var n = first; n; n = n.nextSibling) { n.__grp = g; n.__gi = g.nodes.length; g.nodes.push(n); }
    LIVE.set(item, g);
  }
  function liveOf(item) {
    var g = LIVE.get(item); if (!g || !g.nodes.length) return null;
    for (var i = 0; i < g.nodes.length; i++) if (g.nodes[i].__grp !== g || !g.nodes[i].isConnected) return null;
    return g.nodes;
  }

  // Übersetzung beim Bauen (build/sprache.js). EN = false auf Deutsch, dann läuft alles wie ohne Sprachauswahl.
  // Vorlage: hint-nt = Inhalt nie übersetzen, hint-tx="…" = Kontext für mehrdeutige Wörter, hint-tx="val" = mitgelieferter Feldwert.
  var EN = false, GEN = 0, NT = 0, CTX = null, TXA = { title: 1, placeholder: 1, 'aria-label': 1, alt: 1, label: 1 };
  function txt(n) { // Textknoten der Vorlage
    var v = n.nodeValue, dyn = v.indexOf('{{') >= 0;
    if (!EN || NT) return dyn ? null : v;
    if (dyn) return null;
    if (n.__tg !== GEN || n.__tc !== CTX) { n.__tg = GEN; n.__tc = CTX; n.__tx = window.swTfix(v, CTX); }
    return n.__tx;
  }

  function build(node, scope, out) {
    for (var n = node.firstChild; n; n = n.nextSibling) {
      if (n.nodeType === 3) { var tv = txt(n); if (tv === null) { tv = interp(n.nodeValue, scope); if (EN && !NT) tv = window.swT(tv, CTX); } var tx = document.createTextNode(tv); tx.__t = n; out.appendChild(tx); continue; }
      if (n.nodeType !== 1) continue;
      if (n.tagName === 'TEMPLATE' && n.hasAttribute('data-for')) {
        var list = get(scope, n.getAttribute('data-for')) || [], as = n.getAttribute('data-as') || 'item';
        for (var i = 0; i < list.length; i++) {
          if (i < list.__keep && !window.SW_NO_MORPH) { var g = liveOf(list[i]); if (g) { var ph = document.createTextNode(''); ph.__keep = g; out.appendChild(ph); continue; } }
          var ex = {}; ex[as] = list[i]; ex.$index = i;
          var last = out.lastChild;
          build(n.content, child(scope, ex), out);
          if (list.__keep != null) regLive(list[i], last ? last.nextSibling : out.firstChild);
        }
        continue;
      }
      if (n.tagName === 'TEMPLATE' && n.hasAttribute('data-if')) {
        if (get(scope, n.getAttribute('data-if'))) build(n.content, scope, out);
        continue;
      }
      var el = n.namespaceURI === 'http://www.w3.org/2000/svg' ? document.createElementNS(n.namespaceURI, n.tagName) : document.createElement(n.tagName.toLowerCase()); // Symbole (SVG) brauchen ihren Namensraum
      el.__t = n; // Herkunft in der Vorlage: nur gleiche Stellen werden aufeinander abgeglichen
      var after = [], nt0 = NT, ctx0 = CTX;
      if (EN) { if (n.hasAttribute('hint-nt')) NT++; if (n.hasAttribute('hint-tx')) CTX = n.getAttribute('hint-tx'); }
      for (var a = 0; a < n.attributes.length; a++) {
        var name = n.attributes[a].name, val = n.attributes[a].value;
        if (name.indexOf('hint-') === 0) continue;
        var m = WHOLE.exec(val);
        var res = m ? get(scope, m[1]) : (val.indexOf('{{') >= 0 ? interp(val, scope) : val);
        if (EN && res != null && res !== true && res !== false) {
          if (TXA[name] === 1 && !NT) res = m || val.indexOf('{{') >= 0 ? window.swT(String(res), CTX === 'val' ? null : CTX) : window.swTfix(val, CTX === 'val' ? null : CTX);
          else if (name === 'value' && CTX === 'val') res = window.swT(String(res), 'val');
        }
        if (name.indexOf('ev-') === 0) { // onClick & Co. aus der Vorlage, siehe build.py
          if (typeof res === 'function') setEv(el, name.slice(3), res);
        } else if (name === 'value' || name === 'checked') {
          after.push([name, res]);
        } else if (res === false || res == null) {
          if (!m) el.setAttribute(name, ''); // Attribut ohne Platzhalter bleibt
        } else {
          el.setAttribute(name, res === true ? '' : String(res));
        }
      }
      build(n, scope, el);
      if (EN) {
        // <option> ohne value: der Wert bleibt das deutsche Wort, nur die Anzeige ist übersetzt
        if (n.tagName === 'OPTION' && !n.hasAttribute('value')) el.setAttribute('value', interp(n.textContent, scope).replace(/\s+/g, ' ').trim());
        NT = nt0; CTX = ctx0;
      }
      for (var j = 0; j < after.length; j++) {
        if (after[j][0] === 'checked') { el.checked = !!after[j][1]; el.__sc = true; }
        else if (after[j][1] != null) { el.value = String(after[j][1]); el.__sv = true; }
      }
      out.appendChild(el);
    }
  }

  // Ereignisse über einen festen Verteiler: beim Abgleich (morph) wird nur die Funktion getauscht
  function setEv(el, name, fn) {
    if (!el.__ev) el.__ev = {};
    if (!(name in el.__ev)) { if (!el.__evBorn) el.__evBorn = {}; el.__evBorn[name] = performance.now(); }
    if (!(name in el.__ev)) el.addEventListener(name, function (e) {
      if (!e.__swT0) e.__swT0 = performance.now();
      // Wurde dieser Knoten während desselben Klicks zu etwas anderem umgebaut (z. B. ein Fenster wird davor eingefügt),
      // darf die neue Funktion den Klick nicht mehr bekommen.
      if (el.__evSwap && el.__evSwap[name] >= e.__swT0) return;
      if (el.__evBorn && el.__evBorn[name] >= e.__swT0) return;
      var f = el.__ev[name]; if (f) return f.call(this, e);
    });
    var old = el.__ev[name];
    // auch wenn vorher keine Funktion (mehr) da war: sonst schließt der Klick, der ein Fenster öffnet, es gleich wieder
    if (fn && (!old || old.name !== fn.name)) { if (!el.__evSwap) el.__evSwap = {}; el.__evSwap[name] = performance.now(); }
    el.__ev[name] = fn;
  }
  // Abgleich: vorhandene Elemente behalten und nur Geändertes übernehmen (statt die ganze Seite neu einzusetzen).
  // Ergebnis ist dasselbe wie beim Neuaufbau, aber der Browser muss viel weniger neu zeichnen.
  function sameNode(a, b) { return a.__t === b.__t && a.nodeType === b.nodeType && (a.nodeType !== 1 || a.tagName === b.tagName); }
  function morphNode(a, b) {
    if (a.__grp || b.__grp) { a.__grp = b.__grp; a.__gi = b.__gi; if (b.__grp) b.__grp.nodes[b.__gi] = a; }
    if (a.nodeType === 3) { if (a.nodeValue !== b.nodeValue) a.nodeValue = b.nodeValue; return; }
    var i, at, ba = b.attributes, aa = a.attributes;
    for (i = aa.length - 1; i >= 0; i--) { at = aa[i]; if (!b.hasAttribute(at.name) && !(at.name === 'open' && a.tagName === 'DETAILS')) a.removeAttribute(at.name); }
    for (i = 0; i < ba.length; i++) { at = ba[i]; if (a.getAttribute(at.name) !== at.value) a.setAttribute(at.name, at.value); }
    var k;
    if (a.__ev) for (k in a.__ev) if (!b.__ev || !(k in b.__ev)) a.__ev[k] = null;
    if (b.__ev) for (k in b.__ev) setEv(a, k, b.__ev[k]);
    morphKids(a, b);
    if (b.__sv && a.value !== b.value) a.value = b.value;
    if (b.__sc && a.checked !== b.checked) a.checked = b.checked;
  }
  function morphKids(a, b) {
    var an = a.firstChild, bn = b.firstChild, next;
    while (bn) {
      next = bn.nextSibling;
      if (bn.__keep) {
        for (var q = 0; q < bn.__keep.length; q++) { var kn = bn.__keep[q]; if (kn === an) an = an.nextSibling; else a.insertBefore(kn, an); }
        bn = next; continue;
      }
      if (!an) { a.appendChild(bn); bn = next; continue; }
      if (sameNode(an, bn)) { morphNode(an, bn); an = an.nextSibling; bn = next; continue; }
      // ein altes Element fällt weg?
      var hit = an.nextSibling, look = 0;
      while (hit && look < 60 && !sameNode(hit, bn)) { hit = hit.nextSibling; look++; }
      if (hit && look < 60) { while (an !== hit) { var gone = an; an = an.nextSibling; a.removeChild(gone); } continue; }
      a.insertBefore(bn, an); bn = next;
    }
    while (an) { next = an.nextSibling; a.removeChild(an); an = next; }
  }

  function DCLogic() { this.props = {}; }
  DCLogic.prototype.setState = function (p) {
    var s = this.state;
    if (typeof p === 'function') p = p(s);
    for (var k in p) s[k] = p[k];
    this.__schedule();
  };
  DCLogic.prototype.__schedule = function () {
    var self = this;
    if (self.__pending) return;
    self.__pending = true;
    Promise.resolve().then(function () { self.__pending = false; self.__render(); });
  };
  function swShowErr(where, e) {
    try {
      var box = document.getElementById('sw-err');
      if (!box) {
        box = document.createElement('div'); box.id = 'sw-err';
        box.style.cssText = 'position:fixed;left:8px;right:8px;top:8px;z-index:99999;padding:10px 12px;border-radius:8px;background:#5a1616;border:2px solid #ff6b6b;color:#fff;font:13px/1.4 sans-serif;white-space:pre-wrap;max-height:40vh;overflow:auto';
        box.onclick = function () { box.remove(); };
        document.body.appendChild(box);
      }
      var msg = (e && (e.stack || e.message)) || String(e);
      box.textContent = (window.swT || String)('Fehler (' + where + '), bitte Screenshot an Claude schicken. Klick schließt.') + '\n' + String(msg).split('\n').slice(0, 6).join('\n');
    } catch (x) {}
  }
  window.addEventListener('error', function (ev) { swShowErr('Seite', ev.error || ev.message); });
  window.addEventListener('unhandledrejection', function (ev) { swShowErr('Ablauf', ev.reason); });
  DCLogic.prototype.__render = function () {
    try { this.__render0(); } catch (e) { swShowErr('Anzeige', e); }
  };
  DCLogic.prototype.__render0 = function () {
    var root = this.__root, tpl = this.__tpl;
    var ae = document.activeElement, focusIdx = -1, sel = null;
    var sel_q = 'input,select,button,textarea,summary';
    if (ae && root.contains(ae)) {
      focusIdx = Array.prototype.indexOf.call(root.querySelectorAll(sel_q), ae);
      try { if (ae.selectionStart != null) sel = [ae.selectionStart, ae.selectionEnd]; } catch (e) {}
    }
    var openIdx = [];
    Array.prototype.forEach.call(root.querySelectorAll('details'), function (d, i) { if (d.open) openIdx.push(i); });
    var sx = window.scrollX, sy = window.scrollY;
    var sk = {};
    Array.prototype.forEach.call(root.querySelectorAll('[data-sk]'), function (e) { sk[e.getAttribute('data-sk')] = [e.scrollTop, e.scrollLeft]; });
    var frag = document.createDocumentFragment();
    EN = !!window.swLang && window.swLang() === 'en';
    if (EN && this.langNames) window.swLangNames(this.langNames());
    NT = 0; CTX = null;
    var full = this.__lang !== undefined && this.__lang !== EN; // Sprache gewechselt: alles neu bauen, auch die lange stehenden Listen
    if (this.__lang !== EN) { this.__lang = EN; GEN++; }
    var nm0 = window.SW_NO_MORPH; if (full) window.SW_NO_MORPH = true;
    try { build(tpl.content, this.renderVals(), frag); } finally { window.SW_NO_MORPH = nm0; }
    var morph = !full && !window.SW_NO_MORPH && root.firstChild;
    if (morph) {
      morphKids(root, frag);
    } else {
      var ds = frag.querySelectorAll('details');
      openIdx.forEach(function (i) { if (ds[i]) ds[i].open = true; });
      root.replaceChildren(frag);
    }
    window.scrollTo(sx, sy);
    Array.prototype.forEach.call(root.querySelectorAll('[data-sk]'), function (e) { var v = sk[e.getAttribute('data-sk')]; if (v) { e.scrollTop = v[0]; e.scrollLeft = v[1]; } });
    if (this.persist) this.persist();
    if (focusIdx >= 0 && !(morph && document.activeElement === ae)) {
      var f = root.querySelectorAll(sel_q)[focusIdx];
      if (f) { f.focus({ preventScroll: true }); try { if (sel && f.setSelectionRange) f.setSelectionRange(sel[0], sel[1]); } catch (e) {} }
    }
  };
  DCLogic.mount = function (Cls, root, tpl, props) {
    var inst = new Cls();
    inst.props = props || {};
    inst.__root = root; inst.__tpl = tpl;
    if (inst.restore) inst.restore();
    inst.__render();
    return inst;
  };
  window.DCLogic = DCLogic;
})();
