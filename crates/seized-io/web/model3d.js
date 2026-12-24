// The viewer's 3D area (T9.15, ADR-0152; spec CLD-082): the published layout spaces as glTF,
// drawn by a small WebGL renderer. Mouse: wheel zoom, left-drag rotate, right-drag pan. Touch:
// pinch zoom, one finger rotate, two fingers pan. Hide an object by clicking it in hide mode,
// show all again, reset the view; the navigation cube turns the view to a face, an edge or a
// corner (isometric), animated. The cube's targets and directions are the server's
// (`/viewer/cube`, from `seized_core::markup::cube`). The standalone HTML export of harness
// documents (HPRJ-051) embeds this file and passes `onPick`, called with an object's name
// when it is clicked outside hide mode.
"use strict";

const Model3d = (() => {
  // --- 4×4 matrices, column-major as WebGL takes them ---
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
  const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
  const scale = (a, s) => [a[0] * s, a[1] * s, a[2] * s];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const norm = (a) => { const l = Math.hypot(a[0], a[1], a[2]) || 1; return scale(a, 1 / l); };

  function mul(a, b) {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
      let s = 0;
      for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k];
      o[c * 4 + r] = s;
    }
    return o;
  }
  function perspective(fovy, aspect, near, far) {
    const f = 1 / Math.tan(fovy / 2), nf = 1 / (near - far);
    return new Float32Array([f / aspect, 0, 0, 0, 0, f, 0, 0, 0, 0, (far + near) * nf, -1,
      0, 0, 2 * far * near * nf, 0]);
  }
  function lookAt(eye, target, up) {
    const z = norm(sub(eye, target)), x = norm(cross(up, z)), y = cross(z, x);
    return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0,
      -dot(x, eye), -dot(y, eye), -dot(z, eye), 1]);
  }

  // --- glTF: the embedded buffer, one mesh per node (ADR-0143's writer).
  // The meshes are in mm with z upwards, as markups are; the nodes' matrices, which turn them into
  // glTF's metres with y upwards, are for other programs. ---
  function parse(text) {
    const g = JSON.parse(text);
    const uri = g.buffers?.[0]?.uri || "";
    const b64 = uri.slice(uri.indexOf(",") + 1);
    const bin = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)).buffer;
    const view = (acc) => {
      const a = g.accessors[acc], v = g.bufferViews[a.bufferView];
      const off = (v.byteOffset || 0) + (a.byteOffset || 0);
      const n = a.count * (a.type === "VEC3" ? 3 : 1);
      return a.componentType === 5126 ? new Float32Array(bin, off, n)
        : a.componentType === 5125 ? new Uint32Array(bin, off, n)
        : new Uint16Array(bin, off, n);
    };
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    const objects = (g.nodes || []).filter((n) => n.mesh !== undefined).map((n) => {
      const prim = g.meshes[n.mesh].primitives[0];
      const pos = view(prim.attributes.POSITION), idx = view(prim.indices);
      // Flat shading: every triangle its own three vertices and its face normal.
      const p = new Float32Array(idx.length * 3), nrm = new Float32Array(idx.length * 3);
      for (let t = 0; t < idx.length; t += 3) {
        const v = [0, 1, 2].map((k) => [pos[idx[t + k] * 3], pos[idx[t + k] * 3 + 1], pos[idx[t + k] * 3 + 2]]);
        const fn = norm(cross(sub(v[1], v[0]), sub(v[2], v[0])));
        for (let k = 0; k < 3; k++) {
          p.set(v[k], (t + k) * 3);
          nrm.set(fn, (t + k) * 3);
          for (let i = 0; i < 3; i++) { lo[i] = Math.min(lo[i], v[k][i]); hi[i] = Math.max(hi[i], v[k][i]); }
        }
      }
      return { name: n.name || "", positions: p, normals: nrm };
    });
    if (!objects.length) { lo.fill(0); hi.fill(1); }
    return { objects, lo, hi };
  }

  const VS = `attribute vec3 p; attribute vec3 n; uniform mat4 m; varying float l;
    void main() { gl_Position = m * vec4(p, 1.0); l = 0.35 + 0.65 * abs(dot(normalize(n), normalize(vec3(0.4, 0.3, 0.85)))); }`;
  const FS = `precision mediump float; uniform vec3 c; uniform float pick; varying float l;
    void main() { gl_FragColor = vec4(pick > 0.5 ? c : c * l, 1.0); }`;

  function program(gl) {
    const sh = (type, src) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s);
      return s;
    };
    const pr = gl.createProgram();
    gl.attachShader(pr, sh(gl.VERTEX_SHADER, VS));
    gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(pr);
    return pr;
  }

  // A soft palette: objects told apart by hue.
  const color = (k) => {
    const h = (k * 0.618034) % 1, s = 0.25, v = 0.85;
    const i = Math.floor(h * 6), f = h * 6 - i, p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s);
    return [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][i % 6];
  };

  /** Opens the 3D area on `canvas` with glTF text `gltf`, the cube drawn on `cubeCanvas`. */
  function open(canvas, cubeCanvas, gltf, cubeTable, onPick) {
    const gl = canvas.getContext("webgl", { antialias: true, preserveDrawingBuffer: false });
    if (!gl) throw new Error("This browser cannot draw 3D (WebGL is off)");
    const model = parse(gltf);
    const pr = program(gl);
    const loc = { p: gl.getAttribLocation(pr, "p"), n: gl.getAttribLocation(pr, "n"),
      m: gl.getUniformLocation(pr, "m"), c: gl.getUniformLocation(pr, "c"),
      pick: gl.getUniformLocation(pr, "pick") };
    const objects = model.objects.map((o, k) => {
      const pb = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, pb); gl.bufferData(gl.ARRAY_BUFFER, o.positions, gl.STATIC_DRAW);
      const nb = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, nb); gl.bufferData(gl.ARRAY_BUFFER, o.normals, gl.STATIC_DRAW);
      return { ...o, pb, nb, count: o.positions.length / 3, color: color(k), hidden: false };
    });
    const center = scale(add(model.lo, model.hi), 0.5);
    const size = Math.max(1, Math.hypot(...sub(model.hi, model.lo)));
    const initial = norm([1, -1, 1]);
    const cam = { dir: initial, target: center, distance: size * 1.6 };
    let anim = null, hideMode = false;

    const up = (dir) => (Math.abs(dir[2]) > 0.999 ? [0, 1, 0] : [0, 0, 1]);
    function matrix() {
      const w = canvas.clientWidth || 1, h = canvas.clientHeight || 1;
      const eye = add(cam.target, scale(cam.dir, cam.distance));
      return mul(perspective(0.8, w / h, size / 1000, size * 20), lookAt(eye, cam.target, up(cam.dir)));
    }
    function render(pick) {
      const w = canvas.clientWidth, h = canvas.clientHeight;
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(pick ? 0 : 0.95, pick ? 0 : 0.96, pick ? 0 : 0.97, 1);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.enable(gl.DEPTH_TEST);
      gl.useProgram(pr);
      gl.uniformMatrix4fv(loc.m, false, matrix());
      gl.uniform1f(loc.pick, pick ? 1 : 0);
      objects.forEach((o, k) => {
        if (o.hidden) return;
        // The pick pass colours each object by its number plus one.
        const id = k + 1;
        gl.uniform3fv(loc.c, pick ? [(id & 255) / 255, ((id >> 8) & 255) / 255, ((id >> 16) & 255) / 255] : o.color);
        gl.bindBuffer(gl.ARRAY_BUFFER, o.pb); gl.enableVertexAttribArray(loc.p); gl.vertexAttribPointer(loc.p, 3, gl.FLOAT, false, 0, 0);
        gl.bindBuffer(gl.ARRAY_BUFFER, o.nb); gl.enableVertexAttribArray(loc.n); gl.vertexAttribPointer(loc.n, 3, gl.FLOAT, false, 0, 0);
        gl.drawArrays(gl.TRIANGLES, 0, o.count);
      });
      if (!pick) drawCube();
    }
    function pickAt(x, y) {
      render(true);
      const px = new Uint8Array(4);
      gl.readPixels(Math.round(x), Math.round(canvas.height - y), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
      render(false);
      const id = px[0] | (px[1] << 8) | (px[2] << 16);
      return id > 0 ? objects[id - 1] : null;
    }

    // --- the navigation cube ---
    const ctx = cubeCanvas.getContext("2d");
    const FACES = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
    const axes = (n) => {
      const u = Math.abs(n[2]) === 1 ? [1, 0, 0] : [-n[1], n[0], 0];
      return [u, cross(n, u)];
    };
    let cells = [];
    function project(v) {
      const z = cam.dir, x = norm(cross(up(z), z)), y = cross(z, x);
      const s = cubeCanvas.width * 0.3;
      return [cubeCanvas.width / 2 + dot(v, x) * s, cubeCanvas.height / 2 - dot(v, y) * s];
    }
    function drawCube() {
      ctx.clearRect(0, 0, cubeCanvas.width, cubeCanvas.height);
      cells = [];
      const labels = { "1,0,0": "Right", "-1,0,0": "Left", "0,1,0": "Back", "0,-1,0": "Front", "0,0,1": "Top", "0,0,-1": "Bottom" };
      for (const n of FACES) {
        if (dot(n, cam.dir) <= 1e-6) continue;
        const [u, v] = axes(n);
        // Each face is 3 × 3 cells; the cell at (i, j) names n + i·u + j·v (ADR-0152).
        for (const i of [-1, 0, 1]) for (const j of [-1, 0, 1]) {
          const c = (a, b) => add(n, add(scale(u, a), scale(v, b)));
          const w = 2 / 3, a0 = i * w - w / 2, b0 = j * w - w / 2;
          const quad = [c(a0, b0), c(a0 + w, b0), c(a0 + w, b0 + w), c(a0, b0 + w)].map(project);
          const target = add(n, add(scale(u, i), scale(v, j)));
          cells.push({ quad, target });
          ctx.beginPath();
          quad.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
          ctx.closePath();
          ctx.fillStyle = i === 0 && j === 0 ? "#dbe4f3" : "#eef2f8";
          ctx.fill(); ctx.strokeStyle = "#94a3b8"; ctx.stroke();
        }
        const [lx, ly] = project(n);
        ctx.fillStyle = "#334155"; ctx.font = "22px system-ui"; ctx.textAlign = "center";
        ctx.fillText(labels[n.join(",")], lx, ly + 8);
      }
    }
    const inside = (q, x, y) => {
      let on = false;
      for (let a = 0, b = q.length - 1; a < q.length; b = a++) {
        if ((q[a][1] > y) !== (q[b][1] > y) && x < ((q[b][0] - q[a][0]) * (y - q[a][1])) / (q[b][1] - q[a][1]) + q[a][0]) on = !on;
      }
      return on;
    };
    function turnTo(dir) {
      const from = cam.dir, start = performance.now();
      cancelAnimationFrame(anim);
      const step = (t) => {
        const k = Math.min(1, (t - start) / 400), e = k * k * (3 - 2 * k);
        let d = add(scale(from, 1 - e), scale(dir, e));
        // Opposite directions pass through a side instead of the centre.
        if (Math.hypot(...d) < 1e-3) d = up(from);
        cam.dir = norm(d);
        render(false);
        if (k < 1) anim = requestAnimationFrame(step);
      };
      anim = requestAnimationFrame(step);
    }
    cubeCanvas.onclick = (e) => {
      const r = cubeCanvas.getBoundingClientRect();
      const x = (e.clientX - r.left) * (cubeCanvas.width / r.width), y = (e.clientY - r.top) * (cubeCanvas.height / r.height);
      for (let k = cells.length - 1; k >= 0; k--) {
        if (!inside(cells[k].quad, x, y)) continue;
        const t = cells[k].target.map(Math.round);
        const entry = cubeTable.find(([c]) => c.x === t[0] && c.y === t[1] && c.z === t[2]);
        if (entry) turnTo(entry[1]);
        return;
      }
    };

    // --- mouse and touch ---
    let drag = null;
    const rotate = (dx, dy) => {
      const z = cam.dir, x = norm(cross(up(z), z));
      const yaw = -dx * 0.008, pitch = dy * 0.008;
      // Yaw around the vertical axis, pitch around the screen's horizontal axis.
      const rotZ = (v, a) => [v[0] * Math.cos(a) - v[1] * Math.sin(a), v[0] * Math.sin(a) + v[1] * Math.cos(a), v[2]];
      let d = rotZ(z, yaw);
      const xr = rotZ(x, yaw);
      const along = (v, axis, a) => add(add(scale(v, Math.cos(a)), scale(cross(axis, v), Math.sin(a))), scale(axis, dot(axis, v) * (1 - Math.cos(a))));
      d = norm(along(d, xr, pitch));
      if (Math.abs(d[2]) < 0.995) cam.dir = d;
    };
    const pan = (dx, dy) => {
      const z = cam.dir, x = norm(cross(up(z), z)), y = cross(z, x);
      const k = (cam.distance * 0.8) / (canvas.clientHeight || 1);
      cam.target = add(cam.target, add(scale(x, -dx * k), scale(y, dy * k)));
    };
    const zoom = (f) => { cam.distance = Math.min(size * 10, Math.max(size / 50, cam.distance * f)); };
    canvas.oncontextmenu = (e) => e.preventDefault();
    canvas.onmousedown = (e) => { drag = { x: e.clientX, y: e.clientY, button: e.button, moved: false }; };
    window.addEventListener("mouseup", (e) => {
      if (drag && !drag.moved && drag.button === 0 && e.target === canvas && (hideMode || onPick)) {
        const r = canvas.getBoundingClientRect();
        const o = pickAt(e.clientX - r.left, e.clientY - r.top);
        if (o && hideMode) { o.hidden = true; render(false); }
        else if (onPick) onPick(o ? o.name : null);
      }
      drag = null;
    });
    canvas.onmousemove = (e) => {
      if (!drag) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      if (Math.abs(dx) + Math.abs(dy) > 2) drag.moved = true;
      drag.x = e.clientX; drag.y = e.clientY;
      if (drag.button === 0) rotate(dx, dy); else pan(dx, dy);
      render(false);
    };
    canvas.onwheel = (e) => { e.preventDefault(); zoom(e.deltaY > 0 ? 1.12 : 1 / 1.12); render(false); };
    let touches = null;
    const mid = (t) => [(t[0].clientX + t[1].clientX) / 2, (t[0].clientY + t[1].clientY) / 2];
    const gap = (t) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
    canvas.ontouchstart = (e) => { touches = [...e.touches]; };
    canvas.ontouchmove = (e) => {
      e.preventDefault();
      const now = [...e.touches];
      if (touches && now.length === 1 && touches.length === 1) {
        rotate(now[0].clientX - touches[0].clientX, now[0].clientY - touches[0].clientY);
      } else if (touches && now.length === 2 && touches.length === 2) {
        zoom(gap(touches) / Math.max(1, gap(now)));
        const [a, b] = mid(touches), [c, d] = mid(now);
        pan(c - a, d - b);
      }
      touches = now;
      render(false);
    };
    canvas.ontouchend = (e) => { touches = [...e.touches]; };

    const observer = new ResizeObserver(() => render(false));
    observer.observe(canvas);
    render(false);
    return {
      reset() { cam.dir = initial; cam.target = center; cam.distance = size * 1.6; objects.forEach((o) => (o.hidden = false)); render(false); },
      showAll() { objects.forEach((o) => (o.hidden = false)); render(false); },
      setHideMode(on) { hideMode = on; canvas.style.cursor = on ? "crosshair" : "grab"; },
      close() { observer.disconnect(); cancelAnimationFrame(anim); },
      count: objects.length,
    };
  }

  return { open, parse };
})();
