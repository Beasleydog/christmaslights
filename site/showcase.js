/* Holiday Lights: the "screenshots" below the fold.
   Three little desktops, each drawn live so they show what the app really does:
   the lights (with the app's real presets and pattern maths), the snow (falling,
   settling on windows, piling up around the taskbar) and the yard (sleigh, presents,
   critters you can pick up). Each one only runs while it's on screen. */
(() => {
  const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const TAU = Math.PI * 2;
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const lerp = (a, b, t) => a + (b - a) * t;
  const smooth = (x) => { x = clamp(x, 0, 1); return x * x * (3 - 2 * x); };
  const rand = (a, b) => a + Math.random() * (b - a);
  const hash = (a, b) => {
    let h = (Math.imul(a, 0x9E3779B1) ^ Math.imul(b, 0x85EBCA77)) >>> 0;
    h ^= h >>> 15; h = Math.imul(h, 0x2C1B3C6D) >>> 0; h ^= h >>> 12; h = Math.imul(h, 0x297A2D39) >>> 0; h ^= h >>> 15;
    return (h & 0xFFFFFF) / 16777216;
  };
  const rgb = (c, m = 1) => `rgb(${Math.round(c[0] * m)},${Math.round(c[1] * m)},${Math.round(c[2] * m)})`;
  const rgba = (c, a) => `rgba(${Math.round(c[0])},${Math.round(c[1])},${Math.round(c[2])},${a})`;

  /* =====================================================================
     A tiny desktop: wallpaper, a window or two, a taskbar with a tray
     ===================================================================== */
  // Windows 11 style taskbar glyphs (generic apps, no real logos)
  const ico = {
    start: '<svg viewBox="0 0 24 24"><rect x="3" y="3" width="8.6" height="8.6" rx=".9" fill="#5fc8ff"/><rect x="12.4" y="3" width="8.6" height="8.6" rx=".9" fill="#41b1f6"/><rect x="3" y="12.4" width="8.6" height="8.6" rx=".9" fill="#2c9ced"/><rect x="12.4" y="12.4" width="8.6" height="8.6" rx=".9" fill="#1488e0"/></svg>',
    search: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><circle cx="6.8" cy="6.8" r="4.6"/><path d="m10.3 10.3 3.6 3.6"/></svg>',
    tasks: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="13" height="10" rx="2" fill="none" stroke="#9aa3b5" stroke-width="1.5"/><rect x="8" y="9" width="13" height="10" rx="2" fill="#2b2e38" stroke="#e8ebf2" stroke-width="1.5"/></svg>',
    folder: '<svg viewBox="0 0 24 24"><path d="M2.5 6.5A1.5 1.5 0 0 1 4 5h5.2l2 2H20a1.5 1.5 0 0 1 1.5 1.5V9h-19z" fill="#e3a21a"/><rect x="2.5" y="8.2" width="19" height="11.3" rx="1.6" fill="#ffc83d"/><rect x="2.5" y="15.2" width="19" height="4.3" rx="1.2" fill="#1f7fd8"/></svg>',
    browser: '<svg viewBox="0 0 24 24"><defs><linearGradient id="bwg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#3ad0c3"/><stop offset="1" stop-color="#1767d6"/></linearGradient></defs><circle cx="12" cy="12" r="9.5" fill="url(#bwg)"/><path d="M4.5 13.5c1.5-4.5 9-6.5 13.5-2.5-1.8-.6-6.5-1-8.2 2.6-1 2.2.6 5.2 4.2 5.8-4.6 1.3-9.9-1.4-9.5-5.9z" fill="#fff" opacity=".9"/></svg>',
    notes: '<svg viewBox="0 0 24 24"><rect x="4" y="2.5" width="16" height="19" rx="2.2" fill="#f4f6fb"/><path d="M4 4.7A2.2 2.2 0 0 1 6.2 2.5h11.6A2.2 2.2 0 0 1 20 4.7V7H4z" fill="#ffb020"/><path d="M7.5 11h9M7.5 14h9M7.5 17h5.5" stroke="#9aa3b5" stroke-width="1.3" stroke-linecap="round"/></svg>',
    music: '<svg viewBox="0 0 24 24"><defs><linearGradient id="mug" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff8a5c"/><stop offset="1" stop-color="#e0306e"/></linearGradient></defs><rect x="2.5" y="2.5" width="19" height="19" rx="5" fill="url(#mug)"/><path d="M15 6.5v8.2a2.3 2.3 0 1 1-1.4-2.1V9l-4 1v5.7a2.3 2.3 0 1 1-1.4-2.1V8.4z" fill="#fff"/></svg>',
    mail: '<svg viewBox="0 0 24 24"><rect x="2.5" y="5" width="19" height="14" rx="2" fill="#1c6fd1"/><path d="M2.8 6.2 12 13l9.2-6.8" fill="none" stroke="#9fd1ff" stroke-width="1.6" stroke-linejoin="round"/></svg>',
    gear: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5" fill="#6f7686"/><circle cx="12" cy="12" r="8.5" fill="none" stroke="#a5acba" stroke-width="2.6" stroke-dasharray="2.7 1.75"/><circle cx="12" cy="12" r="3" fill="#2b2e38"/></svg>',
  };
  const tray = {
    chev: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><path d="m4 10 4-4 4 4"/></svg>',
    bulb: '<svg viewBox="0 0 16 16"><rect x="6.2" y="1" width="3.6" height="4" rx="1" fill="#3f7d4a"/><path d="M8 4.2c3 0 4.3 2.4 4.3 4.6 0 2.6-2.3 4.8-4.3 6.2-2-1.4-4.3-3.6-4.3-6.2C3.7 6.6 5 4.2 8 4.2z" fill="#ff5a3d"/><ellipse cx="6.4" cy="8" rx=".9" ry="1.8" fill="#fff" opacity=".7"/></svg>',
    wifi: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"><path d="M1.8 6.3a8.8 8.8 0 0 1 12.4 0M4.1 8.7a5.5 5.5 0 0 1 7.8 0M6.3 11a2.3 2.3 0 0 1 3.4 0"/><circle cx="8" cy="13.1" r=".7" fill="currentColor" stroke="none"/></svg>',
    vol: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" stroke-linecap="round"><path d="M2.3 6.1h2.4L8 3.3v9.4L4.7 9.9H2.3z"/><path d="M10.6 5.6a3.3 3.3 0 0 1 0 4.8M12.6 3.8a6 6 0 0 1 0 8.4"/></svg>',
    batt: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.1"><rect x="1.3" y="4.6" width="12" height="6.8" rx="1.6"/><path d="M14.6 7v2" stroke-linecap="round"/><rect x="2.8" y="6.1" width="6.6" height="3.8" rx=".7" fill="currentColor" stroke="none"/></svg>',
    bell: '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"><path d="M4 11.2V7.3a4 4 0 0 1 8 0v3.9l1 1.3H3z"/><path d="M6.6 13.6a1.5 1.5 0 0 0 2.8 0" stroke-linecap="round"/></svg>',
    snowcloud: '<svg viewBox="0 0 32 32"><path d="M9 20.5a5.5 5.5 0 0 1-.6-11 7.5 7.5 0 0 1 14.4 1.6A4.8 4.8 0 0 1 22.5 20.5z" fill="#dfe8f7"/><g fill="#fff"><circle cx="11" cy="24.5" r="1.3"/><circle cx="16" cy="26.5" r="1.3"/><circle cx="21" cy="24.5" r="1.3"/></g></svg>',
  };
  const notesWin = (style) => `<div class="win" style="${style}"><div class="tbar"><i style="--c:#f0b43c"></i><span>Cocoa · Notes</span><b class="min"></b><b class="max"></b><b class="cls"></b></div>
    <div class="wbody"><h4>Cocoa, the good kind</h4><ul><li class="done">2 cups whole milk</li><li class="done">Dark chocolate, chopped</li><li>A pinch of cinnamon</li><li>Marshmallows (lots)</li><li>Fuzzy socks</li></ul></div></div>`;
  const musicWin = (style) => `<div class="win dark" style="${style}"><div class="tbar"><i style="--c:#e2477c"></i><span>Music</span><b class="min"></b><b class="cls"></b></div>
    <div class="player"><div class="art"></div><div class="track"><b>Snowfall, slowly</b><span>Fireside Sessions</span><div class="bar"></div></div></div></div>`;

  const buildDesk = (shot, wall, wins) => {
    const tb = `<div class="taskbar">
      <div class="tb-wx">${tray.snowcloud}<div>31°F<span>Light snow</span></div></div>
      <div class="tb-mid">
        <div class="tb-i">${ico.start}</div>
        <div class="tb-search">${ico.search}Search</div>
        <div class="tb-i">${ico.tasks}</div>
        <div class="tb-i run">${ico.folder}</div>
        <div class="tb-i run">${ico.browser}</div>
        <div class="tb-i run act">${ico.notes}</div>
        <div class="tb-i run">${ico.music}</div>
        <div class="tb-i">${ico.mail}</div>
        <div class="tb-i">${ico.gear}</div>
      </div>
      <div class="tray"><div class="ti">${tray.chev}</div><div class="ti">${tray.bulb}</div><div class="tgrp">${tray.wifi}${tray.vol}${tray.batt}</div><div class="clock"><span class="tm"></span><br><span class="dt"></span></div><div class="ti">${tray.bell}</div></div>
    </div>`;
    const uid = shot.id;
    shot.insertAdjacentHTML("afterbegin", `<div class="wall ${wall}"></div>${wins}${tb}`.replace(/(bwg|mug)/g, "$1-" + uid));
    const tick = () => {
      const d = new Date();
      shot.querySelector(".tm").textContent = d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
      shot.querySelector(".dt").textContent = d.toLocaleDateString();
    };
    tick(); setInterval(tick, 30000);
  };

  /* =====================================================================
     Stages: a shot with canvases, sized to the element, ticking only
     while it's on screen
     ===================================================================== */
  const stages = [];
  const makeStage = (shot, layers, hooks) => {
    const st = { shot, W: 0, H: 0, k: 1, dpr: 1, visible: false, kickUntil: 0, t: 0, cv: {}, cx: {}, ...hooks };
    for (const name of layers) {
      const c = document.createElement("canvas");
      if (name === "glow") c.className = "glow";
      shot.appendChild(c);
      st.cv[name] = c; st.cx[name] = c.getContext("2d");
    }
    st.resize = () => {
      const W = shot.clientWidth, H = shot.clientHeight;
      if (!W || !H || (W === st.W && H === st.H)) return;
      const virt = W < 520 ? 760 : 1100;   // a laptop-sized desktop; narrow screens get a zoomed-in crop
      st.W = W; st.H = H; st.k = W / virt;
      shot.style.setProperty("--v", st.k + "px");
      st.dpr = Math.min(window.devicePixelRatio || 1, 2);
      st.layout && st.layout();
      // a stage can say its drawing only covers a band at the top: a smaller canvas is less to clear and composite
      st.CH = st.bandH ? Math.min(H, Math.ceil(st.bandH())) : H;
      for (const n in st.cv) {
        st.cv[n].width = Math.round(W * st.dpr); st.cv[n].height = Math.round(st.CH * st.dpr);
        st.cv[n].style.height = st.CH + "px";
      }
      st.layout2 && st.layout2();
      st.render(0);
    };
    st.rect = (el) => {   // element rect in shot coordinates
      const a = el.getBoundingClientRect(), b = shot.getBoundingClientRect();
      return { l: a.left - b.left, t: a.top - b.top, r: a.right - b.left, b: a.bottom - b.top };
    };
    st.render = (dt) => {
      for (const n in st.cx) { st.cx[n].setTransform(st.dpr, 0, 0, st.dpr, 0, 0); st.cx[n].clearRect(0, 0, st.W, st.CH); }
      st.step(dt);
    };
    st.kick = (s) => { st.kickUntil = Math.max(st.kickUntil, performance.now() + s * 1000); };
    new ResizeObserver(st.resize).observe(shot);
    new IntersectionObserver(([e]) => { st.visible = e.isIntersecting; }, { rootMargin: "60px" }).observe(shot);
    stages.push(st);   // the ResizeObserver's first callback does the first layout, once the caller is set up
    return st;
  };
  let last = performance.now();
  const loop = (now) => {
    requestAnimationFrame(loop);
    const dt = Math.min(0.05, (now - last) / 1000); last = now;
    for (const st of stages) {
      if (!st.visible) continue;
      if (reduce && now > st.kickUntil) continue;
      st.t += dt;
      try { st.render(dt); }
      catch (err) {   // one bad frame in one mockup must never freeze the others
        console.error(err);
        st.layout && st.layout();
      }
    }
  };
  requestAnimationFrame(loop);
  if (new URLSearchParams(location.search).has("debug")) window.__showcase = { stages, advance: (st, secs) => { for (let i = 0; i < secs * 60; i++) { st.t += 1 / 60; st.render(1 / 60); } } };

  // pointer position in shot coordinates, with a smoothed velocity
  const trackPointer = (st) => {
    const p = { x: -999, y: -999, vx: 0, vy: 0, lt: 0, inside: false };
    const move = (e) => {
      const r = st.shot.getBoundingClientRect();
      const x = e.clientX - r.left, y = e.clientY - r.top, now = performance.now();
      if (p.inside) {
        const dt = Math.max(0.008, (now - p.lt) / 1000);
        p.vx = lerp(p.vx, (x - p.x) / dt, 0.5); p.vy = lerp(p.vy, (y - p.y) / dt, 0.5);
      }
      p.x = x; p.y = y; p.lt = now; p.inside = true;
      st.kick(2.5);
    };
    st.shot.addEventListener("pointermove", move);
    st.shot.addEventListener("pointerdown", move);
    st.shot.addEventListener("pointerleave", () => { p.inside = false; p.x = p.y = -999; p.vx = p.vy = 0; });
    return p;
  };


  /* =====================================================================
     1. THE LIGHTS: the app's real presets, palettes and patterns
     ===================================================================== */
  const PAL = {
    Classic: [[255, 38, 28], [24, 214, 72], [36, 96, 255], [255, 168, 20], [255, 52, 170]],
    WarmWhite: [[255, 214, 150], [255, 200, 128], [255, 222, 168]],
    CandyCane: [[255, 30, 40], [255, 246, 240]],
    Rainbow: [[255, 32, 32], [255, 140, 0], [255, 230, 30], [30, 220, 60], [30, 120, 255], [170, 50, 255]],
    Frost: [[120, 200, 255], [235, 248, 255], [60, 140, 255], [150, 240, 255]],
    Hanukkah: [[255, 255, 255], [20, 100, 230], [90, 160, 255], [200, 222, 255]],
    Golden: [[255, 196, 60], [255, 160, 30], [255, 222, 120]],
    Pastel: [[255, 150, 190], [150, 230, 200], [170, 190, 255], [255, 225, 150], [215, 170, 255]],
  };
  const LIGHTS = [
    { name: "Cozy Classic", blurb: "Old-fashioned bulbs, slowly changing colors", pal: "Classic", pat: "ColorShift", style: "classic", size: 1, spacing: 44, sag: 26, swag: 260, wire: "green", glow: 1, speed: 1, flow: false, shuffle: false },
    { name: "Warm Glow", blurb: "Tiny warm-white lights that breathe", pal: "WarmWhite", pat: "Breathe", style: "mini", size: 0.9, spacing: 26, sag: 18, swag: 220, wire: "black", glow: 1.2, speed: 0.6, flow: false, shuffle: false },
    { name: "Candy Cane", blurb: "Red and white, chasing along", pal: "CandyCane", pat: "Chase", style: "globe", size: 0.9, spacing: 38, sag: 22, swag: 240, wire: "white", glow: 1, speed: 0.8, flow: false, shuffle: false },
    { name: "Winter Frost", blurb: "Icy blues with a little sparkle", pal: "Frost", pat: "Sparkle", style: "mini", size: 1, spacing: 30, sag: 20, swag: 200, wire: "white", glow: 1.1, speed: 1, flow: false, shuffle: true },
    { name: "Rainbow Party", blurb: "Every color, rolling in waves", pal: "Rainbow", pat: "Wave", style: "classic", size: 1, spacing: 40, sag: 30, swag: 280, wire: "black", glow: 1.1, speed: 1.2, flow: true, shuffle: false },
    { name: "Golden Hour", blurb: "Big amber globes, perfectly still", pal: "Golden", pat: "Steady", style: "globe", size: 1.2, spacing: 56, sag: 44, swag: 340, wire: "copper", glow: 1, speed: 1, flow: false, shuffle: true },
    { name: "Festival of Lights", blurb: "Blue and white, gently twinkling", pal: "Hanukkah", pat: "Twinkle", style: "globe", size: 0.95, spacing: 40, sag: 24, swag: 260, wire: "white", glow: 1, speed: 0.8, flow: false, shuffle: false },
    { name: "Pastel Dream", blurb: "Soft sherbet colors drifting by", pal: "Pastel", pat: "Breathe", style: "classic", size: 0.85, spacing: 36, sag: 28, swag: 260, wire: "white", glow: 0.9, speed: 0.7, flow: true, shuffle: false },
  ];
  const WIRES = {
    green: { a: "#1a381f", b: "#142c18", hi: "#4a7a52", sock: ["#0d1d10", "#3f6b45", "#23432a", "#1a381f", "#0b170d"] },
    black: { a: "#202126", b: "#121316", hi: "#5d606a", sock: ["#0b0b0d", "#50535c", "#26272c", "#1b1c20", "#08080a"] },
    white: { a: "#e3e7ef", b: "#c3c9d6", hi: "#ffffff", sock: ["#aab2c2", "#ffffff", "#e3e7ef", "#d0d6e1", "#8f98aa"] },
    copper: { a: "#9a5a2e", b: "#74401f", hi: "#e9a676", sock: ["#55300f", "#e3a571", "#b0703f", "#8e5228", "#45230c"] },
  };

  // brightness, straight from the app (anim.rs)
  const intensity = (pat, s, t, i, q) => {
    let v;
    switch (pat) {
      case "Twinkle": {
        const base = 0.8 + 0.2 * (0.6 * Math.sin(t * s * q.f1 + q.p1) + 0.4 * Math.sin(t * s * q.f2 * 1.7 + q.p2));
        const x = t * s * 0.32 + q.p3, slot = Math.floor(x), fr = x - slot;
        let dip = 1;
        if (hash(i, slot >>> 0) < 0.16) { const b = Math.sin(fr * Math.PI); dip = 1 - 0.8 * b * b; }
        v = base * dip; break;
      }
      case "Sparkle": {
        const x = t * s * 1.1 + q.p3, slot = Math.floor(x), fr = x - slot;
        const flash = hash(i, slot >>> 0) < 0.2 ? Math.min(fr * 18, 1) * Math.exp(-fr * 4.5) : 0;
        v = 0.42 + 0.58 * flash; break;
      }
      case "Chase": { const c = 0.5 + 0.5 * Math.cos(TAU * (i / 4 - t * s * 0.9)); v = 0.1 + 0.9 * c * c * c; break; }
      case "Wave": { const w = 0.5 + 0.5 * Math.sin(t * s * 2.2 - i * 0.42); v = 0.14 + 0.86 * w * w; break; }
      case "Breathe": { const w = 0.5 + 0.5 * Math.sin(t * s * 0.9 + i * 0.06); v = 0.22 + 0.78 * Math.pow(w, 1.5); break; }
      default: v = 1;
    }
    return clamp(v * q.vary, 0, 1);
  };
  const colorOf = (p, pal, t, i, q) => {
    const n = pal.length;
    let slot = i % n;
    if (p.shuffle) {
      const a = Math.floor(q.shuffle * n) % n, prev = Math.floor(hash((i - 1 + 7000) >>> 0, 7) * n) % n;
      slot = a === prev && n > 1 ? (a + 1) % n : a;
    }
    if (!(p.flow || p.pat === "ColorShift") || n === 1) return pal[slot];
    const pos = slot + t * p.speed * 0.3, k = Math.floor(pos), f = pos - k;
    const a = pal[((k % n) + n) % n], b = pal[(((k + 1) % n) + n) % n];
    const m = smooth((f - 0.55) / 0.45);
    return [lerp(a[0], b[0], m), lerp(a[1], b[1], m), lerp(a[2], b[2], m)];
  };

  // bulb glass outlines; origin is where the socket meets the wire, +y hangs down
  const bulbShape = (style, u) => {
    const P = new Path2D();
    let sl, sw, top = -1.2 * u, yc, r, ym;
    const outline = (y0, yt, hw) => {
      const R = [], L = [];
      for (let k = 0; k <= 40; k++) { const y = y0 + (yt - y0) * k / 40, w = hw(y); R.push([w, y]); L.push([-w, y]); }
      const pts = R.concat(L.reverse());
      P.moveTo(pts[0][0], pts[0][1]);
      for (const q of pts) P.lineTo(q[0], q[1]);
      P.closePath();
    };
    if (style === "classic") {
      sl = 10 * u; sw = 4 * u; r = 7 * u;
      const y0 = sl - 1.6 * u, yt = y0 + 22 * u, neck = 3.3 * u;
      ym = y0 + 7.4 * u; yc = y0 + 9 * u;
      outline(y0, yt, (y) => {
        if (y <= ym) { const dy = ym - y; return Math.max(Math.sqrt(Math.max(r * r - dy * dy, 0)), neck); }
        const t = (y - ym) / (yt - ym);
        return r * Math.pow(Math.max(1 - Math.pow(t, 1.7), 0), 0.62) * (1 - 0.32 * t);
      });
    } else if (style === "mini") {
      sl = 6.5 * u; sw = 2.5 * u; top = -0.8 * u; r = 3 * u;
      const y0 = sl - 1 * u, L = 13 * u;
      yc = y0 + 0.42 * L; ym = yc;
      outline(y0, y0 + L, (y) => { const t = (y - y0) / L; return r * Math.sqrt(Math.max(0, 1 - Math.pow((t - 0.42) / 0.58, 2))); });
    } else {
      sl = 8.5 * u; sw = 4.2 * u; r = 7.2 * u;
      yc = sl + r - 1.4 * u; ym = yc;
      P.arc(0, yc, r, 0, TAU);
    }
    return { P, sl, sw, top, yc, r, ym };
  };

  (() => {
    const shot = document.getElementById("shot-lights");
    if (!shot) return;
    buildDesk(shot, "dusk",
      notesWin("left:9%;top:24%;width:calc(470*var(--v));height:calc(290*var(--v))") +
      musicWin("right:9%;top:36%;width:calc(340*var(--v))"));
    let preset = LIGHTS[0], bulbs = [], wire = null, shape = null, grads = null, U = 1, t0 = -10, nextAuto = 8;
    const st = makeStage(shot, ["glow", "main"], {
      layout2() { build(); },
      // the deepest any preset reaches: wire sag + a big globe + its glow, with room to swing
      bandH: () => 215 * st.k * 1.25,
      step(dt) { draw(dt); },
    });
    const ptr = trackPointer(st);

    function build() {
      const { W, k } = st, p = preset, c = st.cx.main;
      if (!W) return;
      U = k * 1.25;
      const u = U * p.size;
      shape = bulbShape(p.style, u);
      const core = c.createRadialGradient(0, shape.yc, 0, 0, shape.yc, shape.r * 1.25);
      core.addColorStop(0, "rgba(255,250,240,.95)"); core.addColorStop(0.35, "rgba(255,246,230,.55)"); core.addColorStop(1, "rgba(255,255,255,0)");
      const rim = c.createRadialGradient(0, shape.yc, 0, 0, shape.yc, shape.r * 1.6);
      rim.addColorStop(0.55, "rgba(0,0,0,0)"); rim.addColorStop(1, "rgba(0,0,0,.38)");
      const spec = c.createRadialGradient(-0.42 * shape.r, shape.ym - 0.25 * shape.r, 0, -0.42 * shape.r, shape.ym - 0.25 * shape.r, shape.r * 0.5);
      spec.addColorStop(0, "rgba(255,255,255,.8)"); spec.addColorStop(1, "rgba(255,255,255,0)");
      const sock = c.createLinearGradient(-shape.sw, 0, shape.sw, 0);
      WIRES[p.wire].sock.forEach((col, j) => sock.addColorStop([0, 0.22, 0.34, 0.7, 1][j], col));
      grads = { core, rim, spec, sock };

      // the wire: catenary swags between pins, two twisted conductors
      const n = Math.max(1, Math.round(W / (p.swag * U))), sw = W / n, sag = p.sag * U * 0.85, pin = 4 * U, A = 1.25;
      const yAt = (x) => { const t = (((x % sw) + sw) % sw) / sw; return pin + sag * (Math.cosh(A) - Math.cosh(A * (2 * t - 1))) / (Math.cosh(A) - 1); };
      const strand = (sgn) => {
        const P = new Path2D();
        for (let x = -4; x <= W + 4; x += 2) {
          const y = yAt(x), dy = yAt(x + 0.5) - yAt(x - 0.5), nl = Math.hypot(1, dy), o = sgn * 0.9 * U * Math.sin(x / (3.2 * U));
          x === -4 ? P.moveTo(x - dy / nl * o, y + o / nl) : P.lineTo(x - dy / nl * o, y + o / nl);
        }
        return P;
      };
      wire = { a: strand(1), b: strand(-1) };

      const spacing = p.spacing * U, count = Math.max(1, Math.floor(W / spacing)), first = (W - (count - 1) * spacing) / 2;
      const old = bulbs;
      bulbs = [];
      for (let i = 0; i < count; i++) {
        const x = first + i * spacing, y = yAt(x), dy = yAt(x + 0.5) - yAt(x - 0.5);
        const q = { p1: hash(i, 1) * TAU, p2: hash(i, 2) * TAU, p3: hash(i, 3) * 10, f1: 0.6 + hash(i, 4), f2: 0.4 + hash(i, 5) * 0.8, vary: 0.88 + hash(i, 6) * 0.12, shuffle: hash(i, 9) };
        const rest = (hash(i, 8) - 0.5) * 0.3 + Math.atan(dy) * 0.45;
        const prev = old[i];
        bulbs.push({ x, y, i, q, rest, th: prev ? prev.th : rest, om: prev ? prev.om : 0 });
      }
    }

    function draw(dt) {
      if (!wire) return;
      const g = st.cx.glow, c = st.cx.main, p = preset, t = st.t, pal = PAL[p.pal], wc = WIRES[p.wire];
      // show off a different preset now and then (switch in place: this is already mid-frame)
      if (!reduce && st.visible && t > nextAuto) { nextAuto = t + 8; preset = LIGHTS[(LIGHTS.indexOf(preset) + 1) % LIGHTS.length]; t0 = t; build(); }

      c.lineCap = "round";
      c.strokeStyle = "rgba(0,0,0,.28)"; c.lineWidth = 3.4 * U; c.stroke(wire.a);
      c.strokeStyle = wc.a; c.lineWidth = 1.55 * U; c.stroke(wire.a);
      c.strokeStyle = wc.b; c.stroke(wire.b);
      c.globalAlpha = 0.55; c.strokeStyle = wc.hi; c.lineWidth = 0.55 * U; c.stroke(wire.a); c.globalAlpha = 1;

      g.globalCompositeOperation = "lighter";
      const n = bulbs.length, G = 36 * U * p.size * p.glow * (p.style === "mini" ? 0.75 : 1);
      const reach = 30 * U;
      for (const b of bulbs) {
        // swing: mouse swipes push the bulb, a damped pendulum brings it home
        const cxp = b.x - Math.sin(b.th) * shape.yc, cyp = b.y + Math.cos(b.th) * shape.yc;
        if (ptr.inside && dt > 0) {
          const d = Math.hypot(ptr.x - cxp, ptr.y - cyp);
          if (d < reach) { const f = Math.pow(1 - d / reach, 1.5); b.om += (-Math.sin(b.th) * ptr.vy - Math.cos(b.th) * ptr.vx) / shape.yc * f * 0.02; }
        }
        for (let s = 0, h = dt / 4; s < 4 && dt > 0; s++) {
          b.om += (-110 * Math.sin(b.th - b.rest) - 2.6 * b.om) * h;
          b.om = clamp(b.om, -30, 30); b.th += b.om * h;
        }
        const on = smooth((t - t0) * 2.6 - (b.i / n) * 1.3);
        const v = (reduce ? 1 : intensity(p.pat, p.speed, t, b.i, b.q)) * on;
        const col = colorOf(p, pal, reduce ? 0 : t, b.i, b.q);

        // glow
        const gx = b.x - Math.sin(b.th) * shape.yc, gy = b.y + Math.cos(b.th) * shape.yc;
        const a = Math.pow(v, 1.5) * 0.9;
        if (a > 0.01) {
          const spr = glowSprite(col, G), G2 = G * 2.6;
          g.globalAlpha = Math.min(1, a);
          g.drawImage(spr, gx - G2, gy - G2, G2 * 2, G2 * 2);
        }

        // bulb
        c.save();
        c.translate(b.x, b.y); c.rotate(b.th);
        c.fillStyle = rgb(col, 0.26 + 0.74 * Math.min(1, v)); c.fill(shape.P);
        c.globalAlpha = Math.min(1, v) * 0.85; c.fillStyle = grads.core; c.fill(shape.P);
        c.globalAlpha = 1; c.fillStyle = grads.rim; c.fill(shape.P);
        c.save(); c.clip(shape.P);
        c.fillStyle = grads.spec; c.beginPath(); c.ellipse(-0.42 * shape.r, shape.ym - 0.25 * shape.r, 0.2 * shape.r, 0.55 * shape.r, 0, 0, TAU); c.fill();
        c.restore();
        const sw = shape.sw, top = shape.top, sl = shape.sl, rr = 1.4 * U * p.size;
        c.fillStyle = grads.sock;
        c.beginPath();
        c.moveTo(-sw * 0.8, top + rr); c.quadraticCurveTo(-sw * 0.8, top, -sw * 0.8 + rr, top);
        c.lineTo(sw * 0.8 - rr, top); c.quadraticCurveTo(sw * 0.8, top, sw * 0.8, top + rr);
        c.lineTo(sw, sl); c.lineTo(-sw, sl); c.closePath(); c.fill();
        c.restore();
      }
      g.globalCompositeOperation = "source-over"; g.globalAlpha = 1;
    }

    // One bulb's halo + soft spill, drawn once per colour at full strength. Both gradients scale
    // linearly with brightness, so drawing the sprite at globalAlpha = brightness is the same picture.
    const sprites = new Map();
    let spriteG = 0;
    function glowSprite(col, G) {
      if (G !== spriteG || sprites.size > 400) { sprites.clear(); spriteG = G; }
      const q = (v) => Math.round(v / 4) * 4;   // 4/255 steps: far below what a soft glow can show
      const key = q(col[0]) * 1e6 + q(col[1]) * 1e3 + q(col[2]);   // q() can reach 256, so no bit packing
      let cv = sprites.get(key);
      if (cv) return cv;
      const c3 = [q(col[0]), q(col[1]), q(col[2])], G2 = G * 2.6, S = Math.ceil(G2 * 2 * st.dpr);
      cv = document.createElement("canvas"); cv.width = cv.height = S;
      const x = cv.getContext("2d"), m = S / 2, f = S / (G2 * 2);
      x.globalCompositeOperation = "lighter";
      const gr = x.createRadialGradient(m, m, 0, m, m, G * f);
      [[0, 0.95], [0.16, 0.55], [0.3, 0.26], [0.5, 0.1], [0.75, 0.02], [1, 0]].forEach(([o, al]) => gr.addColorStop(o, rgba(c3, al)));
      x.fillStyle = gr; x.fillRect(0, 0, S, S);
      const sp = x.createRadialGradient(m, m, 0, m, m, m);
      sp.addColorStop(0, rgba(c3, 0.07)); sp.addColorStop(1, rgba(c3, 0));
      x.fillStyle = sp; x.fillRect(0, 0, S, S);
      sprites.set(key, cv);
      return cv;
    }

    function select(p) {
      preset = p;
      t0 = st.t; build();
      st.render(0);
    }
    select(LIGHTS[0]);
    t0 = -10;
  })();

  /* =====================================================================
     Snow piles: columns of snow resting on open ground or on "cuts"
     (taskbar buttons, window tops) that the pile has to leave clear
     ===================================================================== */
  class Pile {
    constructor(st, cuts, maxOpen, maxCap, fill, groundY) {
      const { W, H, k } = st;
      this.k = k; this.H = H; this.W = W;
      const cw = this.cw = Math.max(2, 3 * k), n = this.n = Math.ceil(W / cw) + 1;
      this.ground = new Float32Array(n).fill(groundY ?? H);
      this.seg = new Int16Array(n);
      this.h = new Float32Array(n);
      this.max = new Float32Array(n).fill(maxOpen);
      cuts.forEach((r, j) => {
        for (let i = 0; i < n; i++) {
          const x = (i + 0.5) * cw;
          if (x >= r.l && x <= r.r) { this.ground[i] = r.t; this.seg[i] = j + 1; }
        }
      });
      // caps on the cuts are little domes
      for (let i = 0; i < n;) {
        let j = i; while (j < n && this.seg[j] === this.seg[i]) j++;
        if (this.seg[i] !== 0) for (let q = i; q < j; q++) this.max[q] = maxCap * Math.sqrt(Math.sin(Math.PI * (q - i + 0.5) / (j - i)));
        i = j;
      }
      for (let i = 0; i < n; i++) {
        const x = i * cw;
        this.h[i] = this.max[i] * clamp(fill * (1 + 0.07 * Math.sin(x / W * 9 + 1) + 0.04 * Math.sin(x * 0.045 / k)), 0, 1);
      }
      this.glints = Array.from({ length: 22 }, () => ({ i: Math.floor(Math.random() * n), ph: rand(0, TAU), sp: rand(0.6, 1.6) }));
    }
    col(x) { return clamp(Math.floor(x / this.cw), 0, this.n - 1); }
    surface(x) { const i = this.col(x); return this.ground[i] - this.h[i]; }
    deposit(x, area) {
      const i = this.col(x), s = this.seg[i];
      [[-1, 0.25], [0, 0.5], [1, 0.25]].forEach(([d, w]) => {
        const j = i + d;
        if (j >= 0 && j < this.n && this.seg[j] === s) this.h[j] = Math.min(this.max[j] * 1.02, this.h[j] + area * w / this.cw);
      });
    }
    dig(x, amt, rad) {
      const i = this.col(x), s = this.seg[i], R = Math.max(1, Math.round(rad / this.cw));
      let got = 0;
      for (let j = i - R; j <= i + R; j++) {
        if (j < 0 || j >= this.n || this.seg[j] !== s) continue;
        const d = Math.min(this.h[j], amt * (1 - Math.abs(j - i) / (R + 1)));
        this.h[j] -= d; got += d * this.cw;
      }
      return got;
    }
    step(dt, melt) {
      const h = this.h, seg = this.seg, lim = this.cw * 0.75;
      for (let pass = 0; pass < 2; pass++) {
        for (let i = 0; i < this.n - 1; i++) {
          if (seg[i] !== seg[i + 1]) continue;
          const d = h[i] - h[i + 1];
          if (d > lim) { const m = (d - lim) * 0.3; h[i] -= m; h[i + 1] += m; }
          else if (d < -lim) { const m = (-d - lim) * 0.3; h[i] += m; h[i + 1] -= m; }
        }
      }
      for (let i = 0; i < this.n; i++) h[i] = clamp(h[i] - melt * dt, 0, this.max[i]);
    }
    draw(c, t) {
      // the body of the pile changes slowly: redraw its bitmap now and then, blit it every frame
      const dpr = c.getTransform().a;
      if (!this.cache || (t - this.cachedAt > 1 / 12) || this.cacheDpr !== dpr) {
        let top = Infinity, bot = 0;
        for (let i = 0; i < this.n; i++) { top = Math.min(top, this.ground[i] - this.h[i]); bot = Math.max(bot, this.ground[i]); }
        top = Math.max(0, Math.floor(top - 12 * this.k)); bot = Math.min(this.H, Math.ceil(bot + 12 * this.k));
        const hh = Math.max(1, bot - top);
        if (!this.cache) this.cache = document.createElement("canvas");
        const cw = Math.ceil(this.W * dpr), ch = Math.ceil(hh * dpr);
        if (this.cache.width !== cw || this.cache.height !== ch) { this.cache.width = cw; this.cache.height = ch; }
        const x = this.cache.getContext("2d");
        x.setTransform(dpr, 0, 0, dpr, 0, -top * dpr);
        x.clearRect(0, top, this.W, hh);
        this.body(x);
        this.cacheTop = top; this.cacheH = hh; this.cachedAt = t ?? 0; this.cacheDpr = dpr;
      }
      c.drawImage(this.cache, 0, this.cacheTop, this.W, this.cacheH);
      this.glint(c, t);
    }
    body(c) {
      const { cw, n, h, ground, seg, k } = this;
      const g0 = this.ground[0], fill = c.createLinearGradient(0, g0 - 40 * k, 0, g0);
      fill.addColorStop(0, "#ffffff"); fill.addColorStop(0.6, "#f3f6ff"); fill.addColorStop(1, "#d8e1f6");
      c.save();
      c.shadowColor = "rgba(8,14,46,.32)"; c.shadowBlur = 6 * k; c.shadowOffsetY = 1.5 * k;
      const tops = [];
      for (let i = 0; i < n;) {
        let j = i; while (j < n && seg[j] === seg[i]) j++;
        let any = false; for (let q = i; q < j; q++) if (h[q] > 0.3) { any = true; break; }
        if (any) {
          const P = new Path2D(), T = new Path2D(), g = ground[i];
          const x0 = i * cw, x1 = Math.min(j * cw, this.W + cw);
          P.moveTo(x0, g); P.lineTo(x0, g - h[i]); T.moveTo(x0, g - h[i]);
          for (let q = i; q < j - 1; q++) {
            const mx = (q + 1) * cw, my = g - (h[q] + h[q + 1]) / 2;
            P.quadraticCurveTo((q + 0.5) * cw, g - h[q], mx, my); T.quadraticCurveTo((q + 0.5) * cw, g - h[q], mx, my);
          }
          P.lineTo(x1, g - h[j - 1]); T.lineTo(x1, g - h[j - 1]);
          P.lineTo(x1, g); P.closePath();
          c.fillStyle = fill; c.fill(P);
          tops.push(T);
        }
        i = j;
      }
      c.restore();
      c.lineWidth = Math.max(1, 1.1 * k); c.strokeStyle = "rgba(140,160,210,.55)";
      for (const T of tops) c.stroke(T);
    }
    glint(c, t) {
      const { cw, h, ground, k } = this;
      if (t !== undefined) {
        c.fillStyle = "#fff";
        for (const gl of this.glints) {
          if (h[gl.i] < 3 * k) continue;
          const a = Math.pow(Math.max(0, Math.sin(t * gl.sp + gl.ph)), 10);
          if (a < 0.05) continue;
          const x = (gl.i + 0.5) * cw, y = ground[gl.i] - h[gl.i] + 2.5 * k, r = 3.2 * k * a;
          c.globalAlpha = a;
          c.beginPath(); c.moveTo(x, y - r); c.lineTo(x + r * 0.22, y); c.lineTo(x, y + r); c.lineTo(x - r * 0.22, y); c.closePath(); c.fill();
          c.beginPath(); c.moveTo(x - r, y); c.lineTo(x, y + r * 0.22); c.lineTo(x + r, y); c.lineTo(x, y - r * 0.22); c.closePath(); c.fill();
        }
        c.globalAlpha = 1;
      }
    }
  }

  // crystal sprites, drawn once
  const crystals = (() => {
    const out = [];
    for (let d = 0; d < 4; d++) {
      const S = 64, cv = document.createElement("canvas"); cv.width = cv.height = S;
      const c = cv.getContext("2d");
      c.translate(S / 2, S / 2); c.strokeStyle = "#fff"; c.lineCap = "round";
      c.shadowColor = "rgba(200,225,255,.9)"; c.shadowBlur = 4;
      const L = 26, br = [0.35 + d * 0.06, 0.62 - d * 0.04], bl = [0.32 + (d % 2) * 0.1, 0.22 + (d % 3) * 0.06];
      for (let a = 0; a < 6; a++) {
        c.save(); c.rotate(a * Math.PI / 3);
        c.lineWidth = 2.6; c.beginPath(); c.moveTo(0, 0); c.lineTo(0, -L); c.stroke();
        c.lineWidth = 1.8;
        br.forEach((f, j) => { const y = -L * f, l = L * bl[j]; c.beginPath(); c.moveTo(0, y); c.lineTo(l * 0.8, y - l * 0.75); c.moveTo(0, y); c.lineTo(-l * 0.8, y - l * 0.75); c.stroke(); });
        c.restore();
      }
      c.fillStyle = "#fff"; c.beginPath(); c.arc(0, 0, 3.2, 0, TAU); c.fill();
      out.push(cv);
    }
    return out;
  })();

  /* =====================================================================
     2. THE SNOW: the app's snow presets, settling and piling up
     ===================================================================== */
  const SNOWS = [
    { name: "Flurries", blurb: "A few lazy flakes", amount: 16, size: 0.9, speed: 0.7, wind: 0.1, gusts: 0.3, sway: 0.7, crystals: 0.2, csize: 1, depth: 0.6, opacity: 0.85 },
    { name: "Gentle", blurb: "Soft and steady", amount: 60, size: 1, speed: 1, wind: 0.15, gusts: 0.35, sway: 0.5, crystals: 0.25, csize: 1, depth: 0.6, opacity: 0.9 },
    { name: "Snow day", blurb: "Properly coming down", amount: 150, size: 1.1, speed: 1.2, wind: 0.2, gusts: 0.4, sway: 0.4, crystals: 0.2, csize: 1, depth: 0.7, opacity: 0.9 },
    { name: "Blizzard", blurb: "Sideways and relentless", amount: 420, size: 0.8, speed: 2.4, wind: 0.85, gusts: 0.9, sway: 0.2, crystals: 0.05, csize: 0.9, depth: 0.9, opacity: 0.8 },
    { name: "Storybook", blurb: "Big, slow, perfect crystals", amount: 24, size: 1.3, speed: 0.55, wind: 0, gusts: 0.15, sway: 0.6, crystals: 0.9, csize: 1.7, depth: 0.5, opacity: 0.95 },
    { name: "Stardust", blurb: "Fine glittering powder", amount: 240, size: 0.5, speed: 0.6, wind: -0.1, gusts: 0.5, sway: 0.8, crystals: 0, csize: 1, depth: 1, opacity: 0.75 },
  ];

  // falling snow shared by the snow and yard shots
  const makeFlakes = (st, opts) => {
    const cur = { ...opts.preset };
    let target = opts.preset;
    const flakes = [];
    const spawn = (f, top) => {
      f.z = Math.random(); f.roll = Math.random(); f.design = Math.floor(Math.random() * crystals.length);
      f.ph = rand(0, TAU); f.sf = rand(0.5, 1.3); f.rot = rand(0, TAU); f.vr = rand(-0.8, 0.8); f.px = 0; f.py = 0; f.retire = false;
      const lead = cur.wind * st.H * 0.6;
      f.x = top ? rand(-0.1 * st.W - lead, 1.1 * st.W - lead) : rand(0, st.W);
      f.y = top ? rand(-30, -4) * st.k : rand(0, st.H);
      return f;
    };
    const wanted = () => Math.min(600, Math.round(cur.amount * (st.W * st.H) / (st.k * st.k) / (1500 * 844) * 1.4));
    const set = (p) => { target = p; };
    const step = (dt, c, ptr, pile, land) => {
      const k = st.k, t = st.t;
      for (const key in cur) if (typeof cur[key] === "number") cur[key] = lerp(cur[key], target[key], Math.min(1, dt * 2.5));
      cur.amount = target.amount;
      const want = wanted();
      while (flakes.length < want) flakes.push(spawn({}, flakes.length > 0 && dt > 0));
      let live = 0;
      for (const f of flakes) { if (!f.retire) live++; }
      for (let i = 0; live > want && i < flakes.length; i++) if (!flakes[i].retire) { flakes[i].retire = true; live--; }
      const gust = 0.6 * Math.sin(t * 0.45) + 0.4 * Math.sin(t * 1.3 + 2);
      const wind = (cur.wind * 110 * (1 + cur.gusts * 0.6 * gust) + cur.gusts * 26 * Math.sin(t * 0.8)) * k;
      const R = 70 * k, buckets = [];
      for (let i = flakes.length - 1; i >= 0; i--) {
        const f = flakes[i];
        const z = 1 - cur.depth * (1 - f.z);
        const isC = f.roll < cur.crystals;
        const r = isC ? (3.2 + 3.8 * z) * cur.csize * k : (0.8 + 1.9 * z) * cur.size * k;
        const vy = (34 + 56 * z) * cur.speed * k * (isC ? 0.8 : 1);
        if (dt > 0) {
          f.ph += dt * f.sf;
          if (ptr && ptr.inside) {
            const dx = f.x - ptr.x, dy = f.y - ptr.y, d = Math.hypot(dx, dy);
            if (d < R) {
              const w = 1 - d / R;
              f.px += (ptr.vx * w * 5 + dx / (d + 1) * 260 * k * w) * dt;
              f.py += (ptr.vy * w * 5 + dy / (d + 1) * 260 * k * w) * dt;
            }
          }
          f.px *= Math.exp(-dt * 1.8); f.py *= Math.exp(-dt * 1.8);
          f.x += (wind * (0.45 + 0.55 * z) + Math.cos(f.ph) * cur.sway * 26 * k * z + f.px) * dt;
          f.y += (vy + f.py) * dt;
          f.rot += f.vr * dt;
          let gone = f.y > st.H + 10;
          if (!gone && land && z > 0.45 && land(f.x, f.y, r * (isC ? 0.45 : 1) * (isC ? 0.45 : 1) * Math.PI)) gone = true;
          if (f.x > st.W + 40 * k) f.x -= st.W + 80 * k; else if (f.x < -40 * k) f.x += st.W + 80 * k;
          if (gone) {
            if (f.retire) { flakes.splice(i, 1); continue; }
            spawn(f, true);
          }
        }
        const a = cur.opacity * (0.35 + 0.65 * z);
        if (isC) {
          const img = crystals[f.design], s = r * 2;
          c.globalAlpha = a;
          c.save(); c.translate(f.x, f.y); c.rotate(f.rot); c.drawImage(img, -s / 2, -s / 2, s, s); c.restore();
        } else {
          // dots share one path per brightness step (1/40: finer than the eye can tell on a 2px dot)
          const bi = Math.round(a * 40);
          (buckets[bi] || (buckets[bi] = new Path2D())).moveTo(f.x + r, f.y);
          buckets[bi].arc(f.x, f.y, r, 0, TAU);
        }
      }
      for (let bi = 0; bi < buckets.length; bi++) {
        if (!buckets[bi]) continue;
        c.globalAlpha = bi / 40; c.fill(buckets[bi]); buckets[bi] = null;
      }
      c.globalAlpha = 1;
    };
    return { step, set, cur };
  };

  (() => {
    const shot = document.getElementById("shot-snow");
    if (!shot) return;
    buildDesk(shot, "frost",
      notesWin("left:8%;top:22%;width:calc(470*var(--v));height:calc(290*var(--v))") +
      musicWin("right:10%;top:30%;width:calc(340*var(--v))"));
    let pile = null, ledges = [], snow = null, puffs = [];
    const st = makeStage(shot, ["main"], {
      layout() {
        const k = st.k, tbH = 48 * k;
        pile = new Pile(st, [], 15 * k, 0, 0.75, st.H - tbH);
        const wins = [...shot.querySelectorAll(".win")].map((w) => st.rect(w));
        ledges = wins.map((r, wi) => {
          const cw = Math.max(2, 3 * k), n = Math.max(2, Math.floor((r.r - r.l) / cw));
          const L = { l: r.l, t: r.t, cw: (r.r - r.l) / n, n, h: new Float32Array(n), max: new Float32Array(n) };
          for (let i = 0; i < n; i++) {
            const x = r.l + (i + 0.5) * L.cw;
            const covered = wins.some((o, oi) => oi > wi && x >= o.l && x <= o.r && r.t >= o.t - 2 && r.t <= o.b);
            L.max[i] = covered ? 0 : 7 * k * Math.sqrt(Math.sin(Math.PI * (i + 0.5) / n));
            L.h[i] = L.max[i] * 0.55;
          }
          return L;
        });
      },
      step(dt) { draw(dt); },
    });
    const ptr = trackPointer(st);
    snow = makeFlakes(st, { preset: SNOWS[2] });

    const land = (x, y, area) => {
      const gain = 7;
      for (const L of ledges) {
        if (x < L.l || x >= L.l + L.n * L.cw) continue;
        const i = Math.floor((x - L.l) / L.cw);
        if (L.max[i] <= 0) continue;
        const top = L.t - L.h[i];
        if (y >= top && y <= L.t + 4 * st.k) {
          for (let d = -1; d <= 1; d++) { const j = i + d; if (j >= 0 && j < L.n) L.h[j] = Math.min(L.max[j], L.h[j] + area * gain * (d ? 0.25 : 0.5) / L.cw); }
          return true;
        }
      }
      if (y >= pile.surface(x)) { pile.deposit(x, area * gain); return true; }
      return false;
    };

    function draw(dt) {
      const c = st.cx.main, k = st.k;
      c.fillStyle = "#fff";
      snow.step(dt, c, ptr, pile, land);
      // kick snow up out of the pile when the cursor sweeps through it
      if (dt > 0 && ptr.inside) {
        const sp = Math.hypot(ptr.vx, ptr.vy);
        if (sp > 220 * k && ptr.y > pile.surface(ptr.x) - 4 * k) {
          const got = pile.dig(ptr.x, 22 * k * dt * (sp / (600 * k)), 8 * k);
          const count = Math.min(6, Math.round(got / (6 * k * k) + Math.random()));
          for (let q = 0; q < count; q++) puffs.push({ x: ptr.x + rand(-6, 6) * k, y: pile.surface(ptr.x) - 1, vx: ptr.vx * rand(0.15, 0.4) + rand(-40, 40) * k, vy: -rand(120, 280) * k, r: rand(1, 2.4) * k });
        }
      }
      for (let i = puffs.length - 1; i >= 0; i--) {
        const p = puffs[i];
        p.vy += 700 * k * dt; p.vx *= Math.exp(-dt * 1.5); p.x += p.vx * dt; p.y += p.vy * dt;
        if (p.vy > 0 && p.y >= pile.surface(p.x)) { pile.deposit(p.x, p.r * p.r * 9); puffs.splice(i, 1); continue; }
        if (p.x < -20 || p.x > st.W + 20) { puffs.splice(i, 1); continue; }
        c.globalAlpha = 0.95; c.beginPath(); c.arc(p.x, p.y, p.r, 0, TAU); c.fill();
      }
      c.globalAlpha = 1;
      if (dt > 0) {
        pile.step(dt, 0.12 * k);
        for (const L of ledges) for (let i = 0; i < L.n; i++) L.h[i] = Math.max(0, L.h[i] - 0.05 * k * dt);
      }
      // window ledges
      c.save();
      c.shadowColor = "rgba(8,14,46,.28)"; c.shadowBlur = 4 * k; c.shadowOffsetY = 1 * k;
      c.fillStyle = "#fbfcff";
      for (const L of ledges) {
        c.beginPath(); c.moveTo(L.l, L.t);
        for (let i = 0; i < L.n; i++) c.lineTo(L.l + (i + 0.5) * L.cw, L.t - L.h[i]);
        c.lineTo(L.l + L.n * L.cw, L.t); c.closePath(); c.fill();
      }
      c.restore();
      pile.draw(c, st.t);
    }

  })();

  /* =====================================================================
     3. THE YARD (a teaser): a sleigh goes over and leaves a present.
     What's inside stays a surprise for the real thing.
     ===================================================================== */
  const ell = (c, x, y, rx, ry, rot, fill) => { c.fillStyle = fill; c.beginPath(); c.ellipse(x, y, rx, ry, rot || 0, 0, TAU); c.fill(); };
  const ln = (c, x1, y1, x2, y2) => { c.beginPath(); c.moveTo(x1, y1); c.lineTo(x2, y2); c.stroke(); };
  const rr = (c, x, y, w, h, r, fill) => { c.fillStyle = fill; c.beginPath(); c.roundRect(x, y, w, h, r); c.fill(); };

  // a little reindeer in mid-gallop, facing +x, hooves at y = 0
  const drawDeer = (c, ph, red) => {
    const body = "#8d5b3b", dark = "#5e3a25", belly = "#c79a72";
    const leg = (hx, off, far) => {
      const a = Math.sin(ph * 2 + off) * 0.7;
      c.strokeStyle = far ? dark : "#74492f"; c.lineWidth = 3.2; c.lineCap = "round";
      const fx = hx - Math.sin(a) * 23, fy = -24 + Math.cos(a) * 23;
      ln(c, hx, -26, fx, fy); ell(c, fx + 0.6, fy, 2, 1.3, 0, "#2b1d14");
    };
    leg(-8, Math.PI, true); leg(13, 0, true);
    ell(c, -18.5, -34, 3.4, 2.4, -0.4, "#f4efe6");
    ell(c, 0, -30, 18, 9.5, 0, body); ell(c, 2, -25.5, 13, 4.5, 0, belly);
    leg(-12, 0, false); leg(10, Math.PI, false);
    c.strokeStyle = body; c.lineWidth = 7.5; ln(c, 11, -34, 19, -47);
    c.save(); c.translate(22, -50); c.rotate(-0.15);
    c.strokeStyle = "#e8d3a8"; c.lineWidth = 1.6;
    ln(c, -2, -4, -6, -17); ln(c, -4, -11, 1, -15); ln(c, -5, -14, -11, -17);
    ell(c, -4.5, -3.5, 3.6, 1.6, -0.6, dark);
    ell(c, 0, 0, 7.5, 5.2, 0, body); ell(c, 6, 1.6, 4.4, 3.4, 0, belly);
    c.fillStyle = "#1d130d"; c.beginPath(); c.arc(1.2, -1.6, 1.05, 0, TAU); c.fill();
    if (red) {
      c.save(); c.globalCompositeOperation = "lighter";
      const g = c.createRadialGradient(10, 1.2, 0, 10, 1.2, 12); g.addColorStop(0, "rgba(255,60,40,.7)"); g.addColorStop(1, "rgba(255,60,40,0)");
      c.fillStyle = g; c.fillRect(-2, -11, 24, 24); c.restore();
      ell(c, 10, 1.2, 2.6, 2.4, 0, "#ff2a1f");
    } else ell(c, 10, 1.2, 1.9, 1.6, 0, "#2b1d14");
    c.restore();
  };
  const drawSleigh = (c, t) => {
    c.strokeStyle = "rgba(60,30,20,.7)"; c.lineWidth = 0.8; ln(c, 18, -10, 44, -30); ln(c, 18, -10, 74, -30);
    [74, 44].forEach((x, i) => { c.save(); c.translate(x, -4 + Math.sin(t * 6 + i) * 2); c.scale(0.55, 0.55); drawDeer(c, t * 7 + i, i === 0); c.restore(); });
    c.strokeStyle = "#e0b64a"; c.lineWidth = 1.8; c.lineCap = "round";
    c.beginPath(); c.moveTo(-26, 3); c.lineTo(18, 3); c.quadraticCurveTo(25, 3, 24, -4); c.stroke();
    ln(c, -14, 3, -14, -2); ln(c, 8, 3, 8, -2);
    ell(c, -18, -15, 7, 7, 0, "#7a5230");
    c.fillStyle = "#c8202a"; c.beginPath(); c.moveTo(-24, -16); c.lineTo(-24, -2); c.lineTo(14, -2); c.quadraticCurveTo(22, -3, 21, -10); c.lineTo(14, -9); c.quadraticCurveTo(4, -9, 2, -14); c.lineTo(-24, -16); c.fill();
    c.strokeStyle = "#e0b64a"; c.lineWidth = 1; ln(c, -24, -5, 15, -5);
    ell(c, -6, -14, 6.5, 6.5, 0, "#d42a2a"); ell(c, -6, -9.5, 6.5, 1.6, 0, "#f4f4f4");
    ell(c, -4, -22, 3.6, 3.6, 0, "#f6c9a8"); ell(c, -2.6, -19.5, 3, 2.6, 0, "#f6f6f6");
    c.fillStyle = "#d42a2a"; c.beginPath(); c.moveTo(-8, -23.5); c.lineTo(-1, -24); c.lineTo(-7, -30); c.closePath(); c.fill();
    ell(c, -7.5, -30, 1.5, 1.5, 0, "#fff");
  };
  const WRAPS = [["#d8323a", "#ffd34d"], ["#2f8f5b", "#f6f1e6"], ["#3f6fd8", "#ffd34d"], ["#f3f3f6", "#e0262f"], ["#8a4fd1", "#ffd9f0"], ["#e8b43a", "#c3242b"]];
  const drawGift = (c, wrap, lift, glow) => {
    const [box, rib] = wrap;
    if (glow > 0.01) {   // light spilling out of a peeked lid
      c.save(); c.globalCompositeOperation = "lighter";
      const g = c.createRadialGradient(0, -20, 0, 0, -20, 34); g.addColorStop(0, `rgba(255,226,140,${0.8 * glow})`); g.addColorStop(1, "rgba(255,226,140,0)");
      c.fillStyle = g; c.fillRect(-34, -54, 68, 68); c.restore();
    }
    rr(c, -11, -18, 22, 18, 2, box);
    c.fillStyle = "rgba(0,0,0,.14)"; c.fillRect(4, -18, 7, 18);
    c.fillStyle = rib; c.fillRect(-2, -18, 4, 18);
    c.save(); c.translate(-12.5, -17 - lift); c.rotate(-lift * 0.05);
    rr(c, 0, -6, 25, 6, 1.5, box); c.fillStyle = "rgba(255,255,255,.18)"; c.fillRect(0, -6, 25, 1.6);
    c.fillStyle = rib; c.fillRect(10.5, -6, 4, 6);
    ell(c, 8, -9, 4.5, 2.8, -0.5, rib); ell(c, 17, -9, 4.5, 2.8, 0.5, rib); ell(c, 12.5, -7.5, 2, 1.8, 0, rib);
    c.restore();
  };

  (() => {
    const shot = document.getElementById("shot-yard");
    if (!shot) return;
    buildDesk(shot, "pine", musicWin("right:7%;top:11%;width:calc(320*var(--v))"));
    const hint = document.getElementById("yard-hint");
    let pile = null, gifts = [], sleigh = null, bits = [], nextSleigh = Infinity, flurry = null, lastW = 0, hintFor = null, hintUntil = 0, wrapN = 0, seen = false;
    const st = makeStage(shot, ["main"], {
      layout() {
        const k = st.k;
        pile = new Pile(st, [], 26 * k, 0, 0.9, st.H - 48 * k);
        if (lastW) for (const g of gifts) g.x *= st.W / lastW;
        lastW = st.W;
      },
      step(dt) { draw(dt); },
    });
    // the first sleigh comes a moment after the whole mockup is in view
    new IntersectionObserver(([e]) => {
      if (!seen && e.intersectionRatio > 0.95) { seen = true; nextSleigh = 1.8; }
    }, { threshold: [0, 0.5, 0.96, 1] }).observe(shot);
    flurry = makeFlakes(st, { preset: { ...SNOWS[1], amount: 30, crystals: 0.1 } });
    const S = () => st.k * 1.9;
    const MAX_GIFTS = 5;
    const groundAt = (x) => (pile.surface(x - 6 * st.k) + pile.surface(x) + pile.surface(x + 6 * st.k)) / 3;
    // somewhere roomy in the drift, away from the presents already there
    const spot = () => {
      const lo = st.W * 0.12, hi = st.W * 0.88;
      let best = lerp(lo, hi, 0.5), bd = -1;
      for (let n = 0; n < 30; n++) {
        const x = rand(lo, hi), d = Math.min(1e9, ...gifts.filter((g) => !g.leaving).map((g) => Math.abs(g.x - x)));
        if (d > bd) { bd = d; best = x; }
      }
      return best;
    };

    const draw = (dt) => {
      const c = st.cx.main, k = st.k, s = S(), t = st.t;
      c.fillStyle = "#fff";
      flurry.step(dt, c, null, null, null);

      if (dt > 0 && !sleigh) {
        nextSleigh -= dt;
        if (nextSleigh <= 0) {
          const dir = Math.random() < 0.5 ? 1 : -1;
          sleigh = { dir, x: dir > 0 ? -90 * k : st.W + 90 * k, y: st.H * rand(0.12, 0.22), dropX: spot() };
          // room for a new one: the oldest present sinks away
          const live = gifts.filter((g) => !g.leaving);
          if (live.length >= MAX_GIFTS) live[0].leaving = 0.001;
        }
      }
      if (sleigh) {
        if (dt > 0) sleigh.x += sleigh.dir * 260 * k * dt;
        const y = sleigh.y + Math.sin(t * 2) * 6 * k;
        c.save(); c.translate(sleigh.x, y); c.scale(s * sleigh.dir * 0.8, s * 0.8); drawSleigh(c, t); c.restore();
        if (sleigh.dropX !== null && (sleigh.x - sleigh.dropX) * sleigh.dir >= 0) {
          // released from the back of the sleigh, carrying a little of its speed
          gifts.push({ x: sleigh.x - sleigh.dir * 14 * s * 0.8, y: y - 8 * s * 0.8, vx: sleigh.dir * 60 * k, vy: -40 * k, tilt: sleigh.dir * 0.5, spin: 0, state: "fall", t: 0, peek: 0, squash: 0, sink: 0, wrap: WRAPS[wrapN++ % WRAPS.length] });
          sleigh.dropX = null;
        }
        if (sleigh.x < -160 * k || sleigh.x > st.W + 160 * k) { sleigh = null; nextSleigh = rand(2.5, 4); }
      }

      for (let i = gifts.length - 1; i >= 0; i--) {
        const g = gifts[i];
        if (dt > 0) {
          g.t += dt;
          if (g.state === "fall") {
            // gravity with a little air drag; the tumble rights itself as it falls
            g.vy += 560 * k * dt; g.vx *= Math.exp(-dt * 1.2);
            g.x += g.vx * dt; g.y += g.vy * dt;
            g.tilt = Math.sin(g.t * 5) * 0.35 * Math.exp(-g.t * 1.4) + g.tilt * Math.exp(-dt * 3);
            const gy = groundAt(g.x);
            if (g.y >= gy) {
              const hard = g.vy;
              g.y = gy; g.state = "land"; g.t = 0; g.squash = Math.min(1, hard / (500 * k)); g.rest = rand(-0.12, 0.12);
              for (let q = 0; q < 14; q++) bits.push({ x: g.x + rand(-14, 14) * k, y: gy - 2 * k, vx: rand(-80, 80) * k, vy: -rand(70, 180) * k, r: rand(1.1, 2.6) * k, life: 1 });
            }
          } else {
            g.squash *= Math.exp(-dt * 7);
            g.tilt = lerp(g.tilt, g.rest, Math.min(1, dt * 8));
            g.sink = Math.min(1, g.sink + dt * 3);   // settles a little way into the snow
            g.y = groundAt(g.x);
          }
          g.peek = Math.max(0, g.peek - dt * 0.9);
          if (g.leaving) { g.leaving += dt; if (g.leaving > 1) { gifts.splice(i, 1); continue; } }
        }
        const gy = g.y + g.sink * 5 * k + (g.leaving ? g.leaving * 22 * s : 0);
        if (g.state === "land" && !g.leaving) {
          const a = 0.22 + 0.14 * Math.sin(g.t * 3 + i);
          const gr = c.createRadialGradient(g.x, gy - 12 * s, 0, g.x, gy - 12 * s, 30 * s);
          gr.addColorStop(0, `rgba(255,236,170,${a})`); gr.addColorStop(1, "rgba(255,236,170,0)");
          c.fillStyle = gr; c.fillRect(g.x - 30 * s, gy - 42 * s, 60 * s, 60 * s);
        }
        const pk = Math.sin(Math.min(1, g.peek) * Math.PI);   // lid lifts, glows, settles back
        const sq = Math.sin(g.t * 26) * g.squash * (g.state === "land" ? 1 : 0);
        const wob = g.state === "land" ? Math.sin(g.t * 9 + i) * Math.max(0, Math.sin(g.t * 1.3 + i)) * 0.06 + Math.sin(g.peek * 30) * g.peek * 0.12 : 0;
        c.save(); c.translate(g.x, gy); c.rotate(g.tilt + wob); c.scale(s * (1 + sq * 0.12), s * (1 - sq * 0.16));
        if (g.leaving) c.globalAlpha = 1 - g.leaving;
        drawGift(c, g.wrap, pk * 4, pk);
        c.restore();
        if (g.peek > 0.3 && Math.random() < dt * 30) bits.push({ x: g.x + rand(-10, 10) * k, y: gy - 20 * s, vx: rand(-30, 30) * k, vy: -rand(40, 110) * k, r: rand(1, 2) * k, life: 1, spark: true });
      }
      if (hintFor && gifts.includes(hintFor) && performance.now() < hintUntil) {
        const hw = hint.offsetWidth / 2 + 8, hx = clamp(hintFor.x, hw, st.W - hw);
        hint.style.left = hx + "px"; hint.style.setProperty("--ax", (hintFor.x - hx) + "px");   // the bubble stays inside, its pointer stays on the present
    hint.style.top = (hintFor.y - 30 * s) + "px"; hint.classList.add("on");
      } else hint.classList.remove("on");

      for (let i = bits.length - 1; i >= 0; i--) {
        const b = bits[i];
        if (dt > 0) { b.vy += (b.spark ? -40 : 700) * k * dt; b.x += b.vx * dt; b.y += b.vy * dt; b.life -= dt * (b.spark ? 1.1 : 1.4); }
        if (b.life <= 0) { bits.splice(i, 1); continue; }
        c.globalAlpha = Math.min(1, b.life * 2);
        c.fillStyle = b.spark ? "#ffe9a8" : "#fff";
        c.beginPath(); c.arc(b.x, b.y, b.r, 0, TAU); c.fill();
      }
      c.globalAlpha = 1;
      // the drift goes last so presents sit *in* the snow, not on top of it
      pile.draw(c, t);
    };

    const local = (e) => { const r = shot.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
    const giftAt = (x, y) => gifts.find((g) => g.state === "land" && !g.leaving && Math.abs(x - g.x) < 16 * S() && y > g.y - 32 * S() && y < g.y + 8 * S());
    shot.addEventListener("pointerdown", (e) => {
      const g = giftAt(...local(e));
      if (!g) return;
      g.peek = 1;   // a peek, nothing more
      hintFor = g; hintUntil = performance.now() + 2800;
      st.kick(3);
    });
    shot.addEventListener("pointermove", (e) => { shot.style.cursor = giftAt(...local(e)) ? "pointer" : ""; });
  })();
})();
