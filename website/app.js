const REPO = "Chandan-p-l/Linux-uninstaller";
const REPO_URL = `https://github.com/${REPO}`;
const RELEASES_URL = `${REPO_URL}/releases`;
const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
const finePointer = window.matchMedia("(pointer: fine)").matches;

let releaseAssets = {
  deb: `${RELEASES_URL}/download/v0.3.0/linux-uninstaller_0.3.0-1_amd64.deb`,
  tar: `${RELEASES_URL}/download/v0.3.0/linux-uninstaller-0.3.0-x86_64-unknown-linux-gnu.tar.gz`,
};

/* ---------------- 1. Precision Dual-Layer Cursor ---------------- */
function initCursor() {
  if (!finePointer || reduced) return;
  document.body.classList.add("custom-cursor");
  const dot = document.getElementById("cursorDot");
  const ring = document.getElementById("cursorRing");
  const tag = document.getElementById("cursorTag");
  let mx = innerWidth / 2, my = innerHeight / 2, rx = mx, ry = my;
  let visible = false, down = false;

  addEventListener("pointermove", (e) => {
    mx = e.clientX; my = e.clientY;
    if (!visible) { visible = true; dot.style.opacity = "1"; ring.style.opacity = "1"; }
    const hit = e.target.closest("[data-cursor], a, button, select");
    const lbl = hit?.getAttribute("data-cursor") || (hit?.matches(".copy-btn") ? "COPY" : "");
    ring.classList.toggle("is-hover", Boolean(hit) && !lbl);
    ring.classList.toggle("is-tag", Boolean(lbl));
    tag.textContent = lbl;
  }, { passive: true });

  addEventListener("pointerdown", (e) => {
    down = true;
    const r = document.createElement("span");
    r.className = "cursor-ripple";
    r.style.left = `${e.clientX}px`;
    r.style.top = `${e.clientY}px`;
    document.body.appendChild(r);
    setTimeout(() => r.remove(), 540);
  });
  addEventListener("pointerup", () => { down = false; });
  document.addEventListener("mouseleave", () => { dot.style.opacity = "0"; ring.style.opacity = "0"; visible = false; });

  (function loop() {
    rx += (mx - rx) * 0.16;
    ry += (my - ry) * 0.16;
    dot.style.transform = `translate3d(${mx}px,${my}px,0) scale(${down ? 1.4 : 1})`;
    ring.style.transform = `translate3d(${rx}px,${ry}px,0) scale(${down ? 0.85 : 1})`;
    requestAnimationFrame(loop);
  })();
}

/* ---------------- 2. Scroll Progress & Nav Active State ---------------- */
function initScroll() {
  const beam = document.getElementById("scrollBeam");
  const links = [...document.querySelectorAll(".topbar-nav .nav-item[href^='#']")];
  const sections = links.map((a) => document.querySelector(a.getAttribute("href"))).filter(Boolean);
  const update = () => {
    const max = Math.max(1, document.documentElement.scrollHeight - innerHeight);
    beam.style.transform = `scaleX(${Math.min(1, Math.max(0, scrollY / max))})`;
    let cur = sections[0]?.id;
    sections.forEach((s) => { if (s.getBoundingClientRect().top <= innerHeight * 0.35) cur = s.id; });
    links.forEach((a) => a.classList.toggle("active", a.getAttribute("href") === `#${cur}`));
  };
  addEventListener("scroll", update, { passive: true });
  update();
}

/* ---------------- 3. Real LiDAR Point-Cloud Hero + Cursor Wave + Tactile Folder Tilt ---------------- */
function initFolder() {
  const wrap = document.getElementById("folderWrap");
  const hero = document.getElementById("heroSection");
  const artLayer = document.getElementById("heroArtLayer");
  const artImg = document.getElementById("heroArtImg");
  const canvas = document.getElementById("heroWaveCanvas");

  if (wrap && finePointer && !reduced) {
    const front = wrap.querySelector(".folder-front");
    wrap.addEventListener("pointermove", (e) => {
      const r = wrap.getBoundingClientRect();
      const px = (e.clientX - r.left) / r.width;
      const py = (e.clientY - r.top) / r.height;
      front.style.setProperty("--mx", `${(px * 100).toFixed(1)}%`);
      front.style.setProperty("--my", `${(py * 100).toFixed(1)}%`);
      wrap.style.transform = `rotateX(${((0.5 - py) * 7).toFixed(2)}deg) rotateY(${((px - 0.5) * 9).toFixed(2)}deg)`;
    });
    wrap.addEventListener("pointerleave", () => { wrap.style.transform = ""; });
  }

  if (!canvas || !hero) return;
  const ctx = canvas.getContext("2d");
  let w = 0, h = 0, dpr = 1;
  let mx = 0.5, my = 0.5, smx = 0.5, smy = 0.5, active = false;
  let shocks = [];
  let dust = [];
  let scatterPts = []; // Real luminance-sampled particles directly from hero-pointcloud.jpg

  function sampleArtworkParticles() {
    if (!artImg || !artImg.complete || !artImg.naturalWidth) return;
    const imgRect = artImg.getBoundingClientRect();
    const heroRect = hero.getBoundingClientRect();
    const rw = Math.round(imgRect.width);
    const rh = Math.round(imgRect.height);
    if (rw < 40 || rh < 40) return;

    const off = document.createElement("canvas");
    off.width = 240;
    off.height = Math.max(80, Math.round(240 * (rh / rw)));
    const o = off.getContext("2d");
    o.drawImage(artImg, 0, 0, off.width, off.height);
    const data = o.getImageData(0, 0, off.width, off.height).data;

    const oxBase = imgRect.left - heroRect.left;
    const oyBase = imgRect.top - heroRect.top;
    scatterPts = [];
    for (let y = 0; y < off.height; y += 2) {
      for (let x = 0; x < off.width; x += 2) {
        const idx = (y * off.width + x) * 4;
        const lum = (data[idx] + data[idx + 1] + data[idx + 2]) / 3;
        if (lum < 68 || Math.random() > 0.65) continue;
        const sx = oxBase + (x / off.width) * rw;
        const sy = oyBase + (y / off.height) * rh;
        scatterPts.push({
          ox: sx, oy: sy, x: sx, y: sy, vx: 0, vy: 0,
          lum: lum / 255,
          phase: Math.random() * Math.PI * 2,
        });
      }
    }
  }

  const resize = () => {
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    w = hero.clientWidth;
    h = hero.clientHeight;
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    dust = [];
    for (let i = 0; i < 120; i++) {
      dust.push({
        x: Math.random() * w,
        y: Math.random() * h * 0.8,
        r: 0.7 + Math.random() * 1.1,
        vy: -0.08 - Math.random() * 0.14,
        phase: Math.random() * Math.PI * 2,
      });
    }
    sampleArtworkParticles();
  };

  if (artImg) {
    if (artImg.complete) sampleArtworkParticles();
    else artImg.addEventListener("load", sampleArtworkParticles, { once: true });
  }

  hero.addEventListener("pointermove", (e) => {
    const r = hero.getBoundingClientRect();
    mx = (e.clientX - r.left) / w;
    my = (e.clientY - r.top) / h;
    active = true;
  }, { passive: true });
  hero.addEventListener("pointerleave", () => { active = false; });
  hero.addEventListener("pointerdown", (e) => {
    const r = hero.getBoundingClientRect();
    shocks.push({ x: e.clientX - r.left, y: e.clientY - r.top, r: 0, alpha: 1 });
  });
  addEventListener("resize", resize);
  resize();

  let t = 0;
  function draw() {
    t += 0.014;
    smx += ((active ? mx : 0.5) - smx) * 0.08;
    smy += ((active ? my : 0.5) - smy) * 0.08;
    ctx.clearRect(0, 0, w, h);

    // Subtle 3D parallax drift on the photorealistic LiDAR handshake artwork
    if (artLayer && !reduced) {
      const shiftX = (smx - 0.5) * -22;
      const shiftY = (smy - 0.5) * -12;
      artLayer.style.transform = `translate3d(calc(-50% + ${shiftX.toFixed(1)}px), ${shiftY.toFixed(1)}px, 0)`;
    }

    // 1. Drifting ambient dust motes
    for (let i = 0; i < dust.length; i++) {
      const m = dust[i];
      if (!reduced) { m.y += m.vy; if (m.y < 0) m.y = h * 0.8; }
      const tw = 0.22 + 0.52 * (Math.sin(t * 1.6 + m.phase) * 0.5 + 0.5);
      ctx.fillStyle = `rgba(240, 244, 250, ${(tw * 0.42).toFixed(2)})`;
      ctx.fillRect(m.x, m.y, m.r, m.r);
    }

    // 2. Interactive lower stippled terrain wave reacting to cursor & click shockwaves
    const px = smx * w;
    const py = smy * h;
    const rows = 36;
    const cols = w < 720 ? 74 : 128;
    const camShiftY = (smy - 0.5) * 32;
    const camShiftX = (smx - 0.5) * 24;

    for (let rz = 0; rz < rows; rz++) {
      const z = rz / (rows - 1);
      const yBase = h * (0.42 + Math.pow(z, 1.18) * 0.64) + camShiftY * (1 - z * 0.5);
      for (let cx = 0; cx < cols; cx++) {
        const u = cx / (cols - 1);
        const xBase = u * (w + 80) - 40 - camShiftX * (z - 0.4);
        let disp = (Math.sin(u * 6.4 + t * 0.9 + z * 3.8) * 36 + Math.cos(u * 3.3 - t * 0.65 + z * 6.2) * 26) * (0.42 + Math.sin(z * Math.PI) * 0.6);
        let glow = 0;
        const d = Math.hypot(xBase - px, (yBase + disp) - py);
        if (active && d < 210) {
          const p = 1 - d / 210;
          disp -= p * p * 68;
          glow = p * p;
        }
        for (let s = 0; s < shocks.length; s++) {
          const sk = shocks[s];
          const rd = Math.abs(Math.hypot(xBase - sk.x, (yBase + disp) - sk.y) - sk.r);
          if (rd < 48) {
            const rp = (1 - rd / 48) * sk.alpha;
            disp -= Math.sin(rp * Math.PI) * 38;
            glow = Math.min(1, glow + rp * 0.9);
          }
        }
        const hash = ((Math.sin(cx * 127.1 + rz * 311.7) * 43758.5453) % 1 + 1) % 1;
        const hi = Math.max(0, Math.min(1, (-disp + 30) / 76));
        if (hash > 0.72 + hi * 0.22 + glow * 0.25) continue;
        const a = Math.min(0.95, (0.14 + Math.sin(z * Math.PI) * 0.50) * (0.45 + hi * 0.55) + glow * 0.55);
        const sz = (z > 0.6 ? 1.9 : 1.3) + glow * 1.1;
        ctx.fillStyle = `rgba(244, 247, 252, ${a.toFixed(2)})`;
        ctx.fillRect(xBase, yBase + disp, sz, sz);
      }
    }

    // 3. Interactive scatter particles directly sampled from hero-pointcloud.jpg
    for (let i = 0; i < scatterPts.length; i++) {
      const f = scatterPts[i];
      const d = active ? Math.hypot(f.x - px, f.y - py) : 9999;
      let tx = f.ox;
      let ty = f.oy;
      let boost = 0;
      if (active && d < 120 && d > 0.1) {
        const p = 1 - d / 120;
        const push = p * p * 38;
        tx += ((f.x - px) / d) * push;
        ty += ((f.y - py) / d) * push;
        boost = p;
      }
      for (let s = 0; s < shocks.length; s++) {
        const sk = shocks[s];
        const sd = Math.hypot(f.x - sk.x, f.y - sk.y);
        const rd = Math.abs(sd - sk.r);
        if (rd < 42 && sd > 0.1) {
          const rp = (1 - rd / 42) * sk.alpha;
          tx += ((f.x - sk.x) / sd) * rp * 30;
          ty += ((f.y - sk.y) / sd) * rp * 30;
          boost = Math.max(boost, rp);
        }
      }
      f.vx = (f.vx + (tx - f.x) * 0.14) * 0.76;
      f.vy = (f.vy + (ty - f.y) * 0.14) * 0.76;
      f.x += f.vx;
      f.y += f.vy;

      // Only glow visibly when displaced/near cursor or shimmering lightly
      if (boost > 0.04) {
        const a = Math.min(1, 0.35 + f.lum * 0.55 * boost + boost * 0.45);
        ctx.fillStyle = `rgba(255, 255, 255, ${a.toFixed(2)})`;
        ctx.fillRect(f.x, f.y, 1.8 + boost * 1.4, 1.8 + boost * 1.4);
      }
    }

    for (let s = shocks.length - 1; s >= 0; s--) {
      shocks[s].r += 8.5;
      shocks[s].alpha *= 0.965;
      if (shocks[s].alpha < 0.03) shocks.splice(s, 1);
    }

    if (!reduced) requestAnimationFrame(draw);
  }
  draw();
}

/* ---------------- 4. Swiss Pixel-Matrix Workbench (Cobalt Dither + Charcoal/Orange Matrix) ---------------- */
function initCadWorkbench() {
  const cobalt = document.getElementById("cobaltCanvas");
  const matrix = document.getElementById("matrixCanvas");
  if (!cobalt || !matrix) return;

  const badgeText = document.getElementById("pxBadgeText");
  const srcNameEl = document.getElementById("pxSrcName");
  const exEl = document.getElementById("pxExample");
  const safeEl = document.getElementById("pxSafety");

  const SOURCES = {
    all:    { badge: "2,965 Records Indexed", name: "ALL ADAPTERS",     ex: "manual:system:opt-audiorelay · dpkg:audiorelay", safe: "ZERO RAW DELETE", ratio: 0.09 },
    apt:    { badge: "2,907 APT / DEB",       name: "APT / DEB",        ex: "apt:system:systemd (PROTECTED)",                 safe: "ESSENTIAL GUARD", ratio: 0.14 },
    snap:   { badge: "31 Snap Packages",      name: "SNAP",             ex: "snap:system:snapd (BASE PROTECTED)",             safe: "SNAPSHOT SAFE",   ratio: 0.05 },
    pip:    { badge: "13 Python pip (user)",  name: "PYTHON PIP",       ex: "pip:user:* (~/.local/lib/python*)",              safe: "USER SCOPE ONLY", ratio: 0.035 },
    opt:    { badge: "9 Manual /opt Bundles", name: "MANUAL /OPT",      ex: "DaVinci Resolve (8.44 GiB) · AudioRelay",        safe: "DPKG CROSS-CHECK",ratio: 0.03 },
    broken: { badge: "3 Broken .desktop",     name: "ORPHANED ENTRIES", ex: "Missing Exec= binary target",                    safe: "NEVER EXECUTED",  ratio: 0.02 },
  };

  let activeSrc = "all";

  // Left panel: Electric Cobalt Blue ordered-dither sculptural wave (Ref A)
  const cCtx = cobalt.getContext("2d");
  const cPanel = cobalt.parentElement;
  let cw = 0, ch = 0, cmx = -999, cmy = -999;
  const resizeC = () => { cw = cobalt.width = cPanel.clientWidth; ch = cobalt.height = cPanel.clientHeight; };
  cPanel.addEventListener("pointermove", (e) => {
    const r = cPanel.getBoundingClientRect();
    cmx = e.clientX - r.left; cmy = e.clientY - r.top;
  }, { passive: true });
  cPanel.addEventListener("pointerleave", () => { cmx = -999; cmy = -999; });

  const bayer4 = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
  ];

  // Right panel: Charcoal square-cell matrix with glowing signal-orange nodes (Ref B)
  const mCtx = matrix.getContext("2d");
  const mPanel = matrix.parentElement;
  let mw = 0, mh = 0, mmx = -999, mmy = -999;
  let cells = [];

  const resizeM = () => {
    mw = matrix.width = mPanel.clientWidth;
    mh = matrix.height = mPanel.clientHeight;
    const step = 16;
    const cols = Math.floor(mw / step);
    const rows = Math.floor(mh / step);
    cells = [];
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const nx = c / cols;
        const ny = r / rows;
        // Organic continent-like cluster mask echoing Ref B
        const blob1 = Math.exp(-Math.pow((nx - 0.24) / 0.20, 2) - Math.pow((ny - 0.30) / 0.26, 2));
        const blob2 = Math.exp(-Math.pow((nx - 0.68) / 0.26, 2) - Math.pow((ny - 0.42) / 0.34, 2));
        const blob3 = Math.exp(-Math.pow((nx - 0.56) / 0.14, 2) - Math.pow((ny - 0.78) / 0.20, 2));
        const blob4 = Math.exp(-Math.pow((nx - 0.14) / 0.11, 2) - Math.pow((ny - 0.78) / 0.14, 2));
        const land = Math.max(blob1, blob2, blob3, blob4) + (Math.sin(c * 0.7 + r * 0.9) * 0.08);
        if (land > 0.36) {
          cells.push({
            x: c * step + 2,
            y: r * step + 2,
            hash: ((Math.sin(c * 127.1 + r * 311.7) * 43758.5453) % 1 + 1) % 1,
            phase: Math.random() * Math.PI * 2,
            land,
          });
        }
      }
    }
  };

  mPanel.addEventListener("pointermove", (e) => {
    const r = mPanel.getBoundingClientRect();
    mmx = e.clientX - r.left; mmy = e.clientY - r.top;
  }, { passive: true });
  mPanel.addEventListener("pointerleave", () => { mmx = -999; mmy = -999; });

  addEventListener("resize", () => { resizeC(); resizeM(); });
  resizeC(); resizeM();

  // Filter buttons update both the badge and active orange cluster
  document.querySelectorAll("#pxFilters .px-fbtn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("#pxFilters .px-fbtn").forEach((b) => {
        b.classList.remove("active"); b.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active"); btn.setAttribute("aria-selected", "true");
      activeSrc = btn.dataset.src;
      const meta = SOURCES[activeSrc];
      badgeText.textContent = meta.badge;
      srcNameEl.textContent = meta.name;
      exEl.textContent = meta.ex;
      safeEl.textContent = meta.safe;
    });
  });

  let t = 0;
  function drawCobalt() {
    cCtx.fillStyle = "#0d2bd4";
    cCtx.fillRect(0, 0, cw, ch);
    const cell = 7;
    cCtx.fillStyle = "#f4f7ff";
    const cols = Math.ceil(cw / cell), rows = Math.ceil(ch / cell);
    for (let r = 0; r < rows; r++) {
      const ny = r / rows;
      if (ny > 0.80) continue;
      for (let c = 0; c < cols; c++) {
        const nx = c / cols;
        // Bold sculpted figure/arc silhouette in crisp ordered Bayer dither (Ref A)
        const dome = Math.exp(-Math.pow((nx - 0.52) / 0.28, 2) - Math.pow((ny - 0.26) / 0.22, 2));
        const arcY = 0.56 + Math.sin(nx * 3.1 - 0.3) * 0.14;
        const arc = Math.exp(-Math.pow((ny - arcY) / 0.11, 2));
        const head = Math.exp(-Math.pow((nx - 0.44) / 0.085, 2) - Math.pow((ny - 0.16) / 0.095, 2));
        let lum = Math.max(dome * 0.72, arc * 0.92, head * 1.15);
        const dist = Math.hypot(c * cell - cmx, r * cell - cmy);
        if (dist < 130) lum += (1 - dist / 130) * 0.48;
        lum += Math.sin(t + nx * 4 + ny * 3) * 0.06;
        const threshold = bayer4[r & 3][c & 3] / 16;
        if (lum > threshold + 0.18) {
          cCtx.fillRect(c * cell, r * cell, cell - 2, cell - 2);
        }
      }
    }
  }

  function drawMatrix() {
    mCtx.fillStyle = "#181818";
    mCtx.fillRect(0, 0, mw, mh);
    const meta = SOURCES[activeSrc];
    for (let i = 0; i < cells.length; i++) {
      const cell = cells[i];
      const d = Math.hypot(cell.x - mmx, cell.y - mmy);
      const near = d < 92;
      const blink = Math.sin(t * 2.1 + cell.phase) > 0.78;
      const isHot = cell.hash < meta.ratio || (near && cell.hash < 0.32);

      if (isHot) {
        mCtx.fillStyle = blink || near ? "#ff5c0a" : "#ff4d00";
        mCtx.fillRect(cell.x, cell.y, 11, 11);
      } else {
        const g = Math.floor(38 + cell.land * 26);
        mCtx.fillStyle = `rgb(${g},${g},${g})`;
        mCtx.fillRect(cell.x, cell.y, 11, 11);
      }
    }
  }

  function loop() {
    t += 0.018;
    drawCobalt();
    drawMatrix();
    if (!reduced) requestAnimationFrame(loop);
  }
  loop();
}

/* ---------------- 5. Glowing Emerald Node Safety Gate (Ref 2) ---------------- */
function initNodeGate() {
  const select = document.getElementById("targetSelect");
  const title = document.getElementById("nvTitle");
  const detail = document.getElementById("nvDetail");
  const dot = document.querySelector(".nv-dot");

  const verdicts = {
    etc: ["blocked", "BLOCKED · PROTECTED ROOT", "Refusing to delete protected system root: /etc"],
    systemd: ["blocked", "BLOCKED · CORE PACKAGE", "Package 'systemd' is a protected core system package"],
    kernel: ["blocked", "BLOCKED · KERNEL PREFIX", "Matches protected system prefix 'linux-image-'"],
    ssh: ["blocked", "BLOCKED · USER CREDENTIALS", "Refusing to delete protected user directory: ~/.ssh"],
    audiorelay: ["delegated", "DELEGATED · OWNED BY DPKG", "Owned by DEB 'audiorelay'. Remove via apt:system:audiorelay."],
    cache: ["review", "PROBABLE · USER REVIEW", "Exact XDG identifier match. Requires explicit approval."],
    traversal: ["blocked", "BLOCKED · PATH TRAVERSAL", "Parent traversal ('..') rejected before symlink resolution."],
  };

  const apply = () => {
    const [cls, t, d] = verdicts[select.value] || verdicts.etc;
    dot.className = `nv-dot ${cls}`;
    title.textContent = t;
    detail.textContent = d;
  };
  select.addEventListener("change", apply);
  apply();
}

/* ---------------- 6. Monochrome Bayer-Dithered Stipple Field (Ref 4) ---------------- */
function initDitherCanvas() {
  const canvas = document.getElementById("ditherCanvas");
  const sec = canvas.parentElement;
  const ctx = canvas.getContext("2d");
  let w = 0, h = 0, mx = -999, my = -999;

  function resize() {
    w = canvas.width = sec.clientWidth;
    h = canvas.height = sec.clientHeight;
  }
  sec.addEventListener("pointermove", (e) => {
    const r = sec.getBoundingClientRect();
    mx = e.clientX - r.left; my = e.clientY - r.top;
  }, { passive: true });
  sec.addEventListener("pointerleave", () => { mx = -999; my = -999; });
  addEventListener("resize", resize);
  resize();

  let t = 0;
  function draw() {
    t += 0.018;
    ctx.clearRect(0, 0, w, h);
    const step = 10;
    ctx.fillStyle = "#e6e9ef";
    for (let y = 0; y < h; y += step) {
      for (let x = 0; x < w; x += step) {
        // Horizontal reaching arc silhouettes echoing Ref 4
        const ny = (y / h - 0.5) * 2;
        const leftReach = x < w * 0.44 ? Math.exp(-Math.pow(ny - Math.sin(x * 0.008) * 0.15, 2) * 14) * (0.2 + 0.8 * (x / (w * 0.44))) : 0;
        const rightReach = x > w * 0.56 ? Math.exp(-Math.pow(ny + Math.sin(x * 0.008) * 0.15, 2) * 14) * (0.2 + 0.8 * ((w - x) / (w * 0.44))) : 0;
        let inten = Math.max(leftReach, rightReach);
        const dist = Math.hypot(x - mx, y - my);
        if (dist < 160) inten += (1 - dist / 160) * 0.55;
        const hash = ((Math.sin(x * 12.9898 + y * 78.233) * 43758.5453) % 1 + 1) % 1;
        if (inten > 0.18 && inten > hash * 0.88 + Math.sin(t + x * 0.02) * 0.08) {
          ctx.fillRect(x, y, 2.5, 2.5);
        }
      }
    }
    if (!reduced) requestAnimationFrame(draw);
  }
  draw();
}

/* ---------------- 7. Retro CLI Terminal Tabs ---------------- */
function initRetroCLI() {
  const samples = {
    scan: ["linux-uninstaller scan", `Discovered 2965 application record(s).\n  APT / DEB                  2907\n  Snap                       31\n  Python pip                 13\n  Manual / /opt              9\n  Broken Desktop Entry       3\n  Flatpak (System)           1\n  NPM Global                 1\nCache updated: ~/.local/share/linux-uninstaller/state.db`],
    info: ["linux-uninstaller info manual:system:opt-audiorelay", `Name:         AudioRelay\nPackage ID:   audiorelay\nExecutable:   /opt/audiorelay/bin/AudioRelay\nInstall Dir:  /opt/audiorelay (95.9 MiB)\nSource:       /opt (dpkg:audiorelay)\nConfidence:   Verified\nEvidence:     [dpkg-query -S] Owned by DEB package 'audiorelay'`],
    dryrun: ["linux-uninstaller uninstall manual:system:opt-audiorelay --complete --dry-run", `Warnings:\n  * Owned by DEB 'audiorelay'. Prefer apt:system:audiorelay.\n  * /opt/audiorelay skipped from direct file deletion\nProbable Files Requiring Review (1):\n  ? ~/.cache/audiorelay (exact XDG cache match)`],
    leftovers: ["linux-uninstaller leftovers", `Detected residual items:\n  [DEB Residual Config]  chatgpt\n  [DEB Residual Config]  infinitary\n  [DEB Residual Config]  libts0t64\n  [Orphaned Desktop]     3 broken shortcuts`],
    safety: ["linux-uninstaller uninstall apt:system:systemd --normal --dry-run", `BLOCKED BY SAFETY POLICY:\n  ! Package 'systemd' is a protected core system package\n\n{"ok":false,"message":"Refusing to delete protected system root: /etc"}`],
  };
  const cmdEl = document.getElementById("retroCmd");
  const outEl = document.getElementById("retroOut");
  let timer = null;
  function run(k) {
    const [cmd, out] = samples[k];
    if (timer) clearInterval(timer);
    cmdEl.textContent = ""; outEl.textContent = "";
    if (reduced) { cmdEl.textContent = cmd; outEl.textContent = out; return; }
    let i = 0;
    timer = setInterval(() => {
      cmdEl.textContent += cmd[i++] || "";
      if (i >= cmd.length) { clearInterval(timer); timer = null; outEl.textContent = out; }
    }, 12);
  }
  document.querySelectorAll(".r-tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".r-tab").forEach((b) => { b.classList.remove("active"); b.setAttribute("aria-selected", "false"); });
      btn.classList.add("active"); btn.setAttribute("aria-selected", "true");
      run(btn.dataset.cmd);
    });
  });
  cmdEl.textContent = samples.scan[0];
  outEl.textContent = samples.scan[1];
}

/* ---------------- 8. Variable-Radius Halftone Dot-Matrix Cards (Ref 6) ---------------- */
function initHalftoneCards() {
  document.querySelectorAll(".ht-canvas").forEach((canvas) => {
    const card = canvas.parentElement;
    const isBlue = canvas.dataset.color === "blue";
    const ctx = canvas.getContext("2d");
    let w = 0, h = 0, mx = -999, my = -999;

    const resize = () => { w = canvas.width = card.clientWidth; h = canvas.height = card.clientHeight; };
    card.addEventListener("pointermove", (e) => {
      const r = card.getBoundingClientRect();
      mx = e.clientX - r.left; my = e.clientY - r.top;
    }, { passive: true });
    card.addEventListener("pointerleave", () => { mx = -999; my = -999; });
    addEventListener("resize", resize);
    resize();

    let t = isBlue ? 0 : 2.1;
    function draw() {
      t += 0.022;
      ctx.clearRect(0, 0, w, h);
      const gap = 18;
      for (let y = gap / 2; y < h; y += gap) {
        for (let x = gap / 2; x < w; x += gap) {
          const nx = x / w, ny = y / h;
          const wave = Math.sin(nx * 5.2 + t) * Math.cos(ny * 4.4 - t * 0.7) * 0.5 + 0.5;
          const bias = isBlue ? (0.85 - ny * 0.35) : (0.95 - ny * 0.8 + nx * 0.25);
          let rad = Math.max(0.6, (wave * 0.65 + bias * 0.65) * 4.2);
          const d = Math.hypot(x - mx, y - my);
          if (d < 150) rad += (1 - d / 150) * 3.8;
          ctx.beginPath();
          ctx.arc(x, y, Math.min(7.2, rad), 0, Math.PI * 2);
          ctx.fillStyle = isBlue
            ? `rgba(47, 125, 255, ${(0.22 + (rad / 7.2) * 0.65).toFixed(2)})`
            : `rgba(240, 126, 61, ${(0.18 + (rad / 7.2) * 0.66).toFixed(2)})`;
          ctx.fill();
        }
      }
      if (!reduced) requestAnimationFrame(draw);
    }
    draw();
  });
}

/* ---------------- 9. Install Hub ---------------- */
function initInstallHub() {
  const methods = {
    deb: {
      desc: "Recommended for Ubuntu 26.04 LTS, Debian, and Linux Mint. Installs CLI, Polkit helper, icon, and .desktop entry — removable cleanly with APT.",
      cmds: ["sudo apt install ./linux-uninstaller_0.3.0-1_amd64.deb", "sudo apt remove linux-uninstaller"],
      foot: "1.9 MB · Native GTK4/Libadwaita GUI + Rust CLI · SHA-256 verified",
      label: "Download .deb",
      key: "deb",
    },
    script: {
      desc: "Downloads the latest GitHub Release, verifies SHA256SUMS, and installs the .deb or portable binary.",
      cmds: [`curl -fsSL https://raw.githubusercontent.com/${REPO}/main/scripts/install.sh | bash`],
      foot: "Refuses unverified installs",
      label: "View install.sh",
      href: `${REPO_URL}/blob/main/scripts/install.sh`,
    },
    tar: {
      desc: "Portable archive for Fedora, Arch, openSUSE, and any x86_64 distro — zero system modifications.",
      cmds: ["tar -xzf linux-uninstaller-0.3.0-x86_64-unknown-linux-gnu.tar.gz", "install -m 755 linux-uninstaller-*/bin/linux-uninstaller* ~/.local/bin/"],
      foot: "2.4 MB archive · bundled SQLite",
      label: "Download .tar.gz",
      key: "tar",
    },
    source: {
      desc: "Build the Rust workspace and produce your own .deb + .tar.gz without sudo.",
      cmds: [`git clone git@github.com:${REPO}.git && cd Linux-uninstaller`, "bash scripts/build-deb.sh"],
      foot: "Rust 1.85+ · dpkg-deb",
      label: "Browse source",
      href: REPO_URL,
    },
  };
  const box = document.getElementById("instBox");
  const render = (k) => {
    const m = methods[k];
    const href = m.href || releaseAssets[m.key] || RELEASES_URL;
    box.innerHTML = `
      <p>${m.desc}</p>
      ${m.cmds.map((c, i) => `<div class="inst-cmd"><code id="ic-${i}">${c}</code><button type="button" class="copy-btn" data-cp="ic-${i}">Copy</button></div>`).join("")}
      <div class="inst-foot"><span>${m.foot}</span><a href="${href}" target="_blank" rel="noopener noreferrer">${m.label} →</a></div>
    `;
    box.querySelectorAll("[data-cp]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(document.getElementById(btn.dataset.cp).textContent);
          btn.textContent = "Copied ✓";
          setTimeout(() => { btn.textContent = "Copy"; }, 1400);
        } catch { btn.textContent = "Select"; }
      });
    });
  };
  document.querySelectorAll(".i-tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".i-tab").forEach((b) => { b.classList.remove("active"); b.setAttribute("aria-selected", "false"); });
      btn.classList.add("active"); btn.setAttribute("aria-selected", "true");
      render(btn.dataset.inst);
    });
  });
  render("deb");
}

/* ---------------- 10. Stippled 3D Particle Terrain Wave (Ref 5) ---------------- */
function initWaveCanvas() {
  const canvas = document.getElementById("waveCanvas");
  const wrap = canvas.parentElement;
  const ctx = canvas.getContext("2d");
  let w = 0, h = 0, mx = 0.5, my = 0.5;
  const resize = () => { w = canvas.width = wrap.clientWidth; h = canvas.height = wrap.clientHeight; };
  wrap.addEventListener("pointermove", (e) => {
    const r = wrap.getBoundingClientRect();
    mx = (e.clientX - r.left) / r.width;
    my = (e.clientY - r.top) / r.height;
  }, { passive: true });
  addEventListener("resize", resize);
  resize();

  let t = 0;
  function draw() {
    t += 0.014;
    ctx.clearRect(0, 0, w, h);
    const cols = 104, rows = 30;
    for (let rz = 0; rz < rows; rz++) {
      const zNorm = rz / (rows - 1);
      const yBase = h * (0.28 + zNorm * 0.68);
      for (let cx = 0; cx < cols; cx++) {
        const xNorm = cx / (cols - 1);
        const ridge =
          Math.sin(xNorm * 8.5 + t + zNorm * 3.0) * 34 +
          Math.cos(xNorm * 4.2 - t * 0.8 + zNorm * 5.2) * 26 +
          Math.exp(-Math.pow((xNorm - mx) * 5, 2) - Math.pow((zNorm - my) * 4, 2)) * -48;
        const x = xNorm * w;
        const y = yBase + ridge * (1 - zNorm * 0.45);
        const alpha = (0.12 + Math.sin(zNorm * Math.PI) * 0.62) * (0.6 + 0.4 * Math.sin(cx * 0.4 + rz));
        ctx.fillStyle = `rgba(240, 244, 250, ${alpha.toFixed(2)})`;
        ctx.fillRect(x, y, zNorm > 0.6 ? 2 : 1.5, zNorm > 0.6 ? 2 : 1.5);
      }
    }
    if (!reduced) requestAnimationFrame(draw);
  }
  draw();
}

/* ---------------- 11. GitHub Live Hydration ---------------- */
async function hydrateGitHub() {
  try {
    const r = await fetch(`https://api.github.com/repos/${REPO}`);
    if (r.ok) {
      const d = await r.json();
      if (typeof d.stargazers_count === "number") {
        const el = document.getElementById("ghStars");
        el.textContent = `★ ${d.stargazers_count}`;
        el.hidden = false;
      }
    }
  } catch { /* offline */ }
  try {
    const r = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`);
    if (!r.ok) return;
    const d = await r.json();
    const assets = d.assets || [];
    const deb = assets.find((a) => a.name.endsWith(".deb"));
    const tar = assets.find((a) => a.name.endsWith(".tar.gz"));
    releaseAssets = { deb: deb?.browser_download_url, tar: tar?.browser_download_url };
    if (d.tag_name) document.getElementById("heroTag").textContent = d.tag_name;
    if (releaseAssets.deb) {
      document.querySelectorAll('[data-gh="deb"]').forEach((el) => el.setAttribute("href", releaseAssets.deb));
    }
  } catch { /* no release yet */ }
}

initCursor();
initScroll();
initFolder();
initCadWorkbench();
initNodeGate();
initDitherCanvas();
initRetroCLI();
initHalftoneCards();
initInstallHub();
initWaveCanvas();
hydrateGitHub();
