/* Zleap 品牌层 HTML 运行时；规范版本由 brand.manifest.js 提供。
 * 职责：把 brand.css 里生成的 --b-* 令牌暴露成 window.BRAND，并提供色值校验器。
 * 本文件只读运行时样式，不复制任何令牌值 —— 唯一真源仍是 brand.tokens.json。
 */
window.BRAND = (function () {
  'use strict';

  var vars = {};
  function collect() {
    // 原地清空再填（不能 vars = {} 换新对象 —— API.vars 会指向旧的空对象）
    for (var stale in vars) { if (Object.prototype.hasOwnProperty.call(vars, stale)) delete vars[stale]; }
    // 路径 1：枚举样式表规则（http(s) 下可用；file:// 下外部样式表抛 SecurityError）
    for (var s = 0; s < document.styleSheets.length; s++) {
      var sheet = document.styleSheets[s];
      var rules;
      try { rules = sheet.cssRules; } catch (e) { continue; }
      if (!rules) continue;
      for (var i = 0; i < rules.length; i++) {
        var r = rules[i];
        if (!r.selectorText || r.selectorText.indexOf(':root') === -1 || !r.style) continue;
        for (var k = 0; k < r.style.length; k++) {
          var prop = r.style[k];
          if (prop.indexOf('--b-') === 0) vars[prop] = r.style.getPropertyValue(prop).trim();
        }
      }
    }
    // 路径 2：回退 —— 用生成的令牌名单（brand.manifest.js，只有名字没有值）
    // 逐个从 getComputedStyle 读值。值的唯一来源仍是 brand.css。
    if (Object.keys(vars).length === 0 && window.__BRAND_MANIFEST && window.__BRAND_MANIFEST.length) {
      var cs = getComputedStyle(document.documentElement);
      window.__BRAND_MANIFEST.forEach(function (name) {
        var val = cs.getPropertyValue(name);
        if (val) vars[name] = val.trim();
      });
    }
    return vars;
  }

  /* 任意 CSS 颜色串 → "r,g,b"（展开 3/4 位 hex、解析 rgb/rgba）。解析失败返回 null */
  function toRGB(str) {
    if (typeof str !== 'string') return null;
    var s = str.trim().toLowerCase();
    var m;
    if ((m = s.match(/^#([0-9a-f]{3,8})$/))) {
      var h = m[1];
      if (h.length === 3 || h.length === 4) h = h.slice(0, 3).split('').map(function (c) { return c + c; }).join('');
      if (h.length === 8) h = h.slice(0, 6);
      if (h.length !== 6) return null;
      return parseInt(h.slice(0, 2), 16) + ',' + parseInt(h.slice(2, 4), 16) + ',' + parseInt(h.slice(4, 6), 16);
    }
    m = s.match(/^rgba?\(([^)]+)\)$/);
    if (m) {
      var p = m[1].split(/[,\s\/]+/).filter(Boolean);
      if (p.length < 3) return null;
      return Math.round(parseFloat(p[0])) + ',' + Math.round(parseFloat(p[1])) + ',' + Math.round(parseFloat(p[2]));
    }
    return null;
  }

  function boardRGB() {
    var out = {}, name = {};
    collect();
    Object.keys(vars).forEach(function (k) {
      var rgb = toRGB(vars[k]);
      if (rgb && k.indexOf('--b-') === 0 && !/^(--b-bg|--b-layer|--b-text|--b-accent|--b-note|--b-gold-text|--b-text-2|--b-line|--b-dots|--b-r-|--b-space-|--b-font|--b-logo)/.test(k)) {
        out[rgb] = k; name[k] = vars[k];
      }
    });
    return { map: out, hex: name };
  }

  var API = {
    version: window.__BRAND_VERSION || 'unknown',
    vars: vars,
    refresh: collect,
    toRGB: toRGB,
    isBoardColor: function (colorStr) {
      var rgb = toRGB(colorStr);
      if (rgb === null) return { ok: false, reason: 'unparsed' };
      var b = boardRGB();
      if (b.map[rgb]) return { ok: true, token: b.map[rgb] };
      return { ok: false, reason: 'off-board' };
    },
    board: function () { return boardRGB().hex; }
  };
  collect();
  return API;
})();
