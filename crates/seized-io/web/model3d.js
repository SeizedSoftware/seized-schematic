// The viewer's 3D area (T9.15, ADR-0152; spec CLD-082): the published layout spaces as glTF,
// drawn by a small WebGL renderer. Mouse: wheel zoom, left-drag rotate, right-drag pan. Touch:
// pinch zoom, one finger rotate, two fingers pan. Hide an object by clicking it in hide mode,
// show all again, reset the view; the navigation cube turns the view to a face, an edge or a
// corner (isometric), animated. The cube's targets and directions are the server's
// (`/viewer/cube`, from `seized_core::markup::cube`). The standalone HTML export of harness
// documents (HPRJ-051) embeds this file and passes `onPick`, called with an object's name
// when it is clicked outside hide mode, and `flat` to have the browser's plain 2D canvas draw
// the model instead of WebGL (HDOC-067); it shows the views and steps it holds through `look`,
// `hide`, `highlight` and `cut`.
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
    // A material's colour as the screen shows it, and how opaque it is; null: none.
    const material = (m) => {
      const f = g.materials?.[m]?.pbrMetallicRoughness?.baseColorFactor;
      const shown = (v) => (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055);
      return f ? [shown(f[0]), shown(f[1]), shown(f[2]), f[3]] : null;
    };
    const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
    const objects = (g.nodes || []).filter((n) => n.mesh !== undefined).map((n) => {
      const parts = g.meshes[n.mesh].primitives.map((prim) => ({ pos: view(prim.attributes.POSITION),
        idx: view(prim.indices), color: prim.material === undefined ? null : material(prim.material) }));
      // What is seen through is drawn after the rest.
      const clear = (part) => (part.color?.[3] ?? 1) < 1;
      parts.sort((a, b) => clear(a) - clear(b));
      const count = parts.reduce((sum, part) => sum + part.idx.length, 0);
      const opaque = parts.reduce((sum, part) => sum + (clear(part) ? 0 : part.idx.length), 0);
      // Flat shading: every triangle its own three vertices and its face normal.
      const p = new Float32Array(count * 3), nrm = new Float32Array(count * 3);
      // Four numbers a vertex, the last 0 where the object's own colour stands.
      const colors = new Float32Array(count * 4);
      let at = 0;
      for (const { pos, idx, color } of parts) for (let t = 0; t < idx.length; t += 3) {
        const v = [0, 1, 2].map((k) => [pos[idx[t + k] * 3], pos[idx[t + k] * 3 + 1], pos[idx[t + k] * 3 + 2]]);
        const fn = norm(cross(sub(v[1], v[0]), sub(v[2], v[0])));
        for (let k = 0; k < 3; k++, at++) {
          p.set(v[k], at * 3);
          nrm.set(fn, at * 3);
          if (color) colors.set(color, at * 4);
          for (let i = 0; i < 3; i++) { lo[i] = Math.min(lo[i], v[k][i]); hi[i] = Math.max(hi[i], v[k][i]); }
        }
      }
      return { name: n.name || "", positions: p, normals: nrm, colors, opaque };
    });
    if (!objects.length) { lo.fill(0); hi.fill(1); }
    return { objects, lo, hi };
  }

  /** How many cutting planes WebGL takes. */
  const PLANES = 8;
  // How far a point lies beyond each cutting plane runs straight over a triangle.
  const VS = `attribute vec3 p; attribute vec3 n; attribute vec4 k; uniform mat4 m; uniform vec4 cut[${PLANES}];
    varying float l; varying vec4 own; varying vec4 d0; varying vec4 d1;
    float beyond(vec4 c) { return dot(p, c.xyz) - c.w; }
    void main() {
      own = k; gl_Position = m * vec4(p, 1.0); l = 0.35 + 0.65 * abs(dot(normalize(n), normalize(vec3(0.4, 0.3, 0.85))));
      d0 = vec4(beyond(cut[0]), beyond(cut[1]), beyond(cut[2]), beyond(cut[3]));
      d1 = vec4(beyond(cut[4]), beyond(cut[5]), beyond(cut[6]), beyond(cut[7]));
    }`;
  // Cut open, a body shows its inside in its plain colour, as if it were closed there.
  const FS = `precision mediump float; uniform vec3 c; uniform float plain; uniform float pick; uniform float open;
    varying float l; varying vec4 own; varying vec4 d0; varying vec4 d1;
    void main() {
      if (any(greaterThan(d0, vec4(0.0))) || any(greaterThan(d1, vec4(0.0)))) discard;
      vec4 s = plain > 0.5 || own.a == 0.0 ? vec4(c, 1.0) : own;
      gl_FragColor = pick > 0.5 ? vec4(c, 1.0) : vec4(s.rgb * (open > 0.5 && !gl_FrontFacing ? 1.0 : l), s.a);
    }`;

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

  /** What draws `objects` with WebGL on the ground and with the cutting planes of `look`:
   * `draw(matrix)`, and `pick(x, y, matrix)` for the number of the object at a point of the
   * canvas, or -1. */
  function webgl(canvas, objects, look) {
    const gl = canvas.getContext("webgl", { antialias: true, preserveDrawingBuffer: false });
    if (!gl) throw new Error("This browser cannot draw 3D (WebGL is off)");
    const pr = program(gl);
    const loc = { p: gl.getAttribLocation(pr, "p"), n: gl.getAttribLocation(pr, "n"),
      k: gl.getAttribLocation(pr, "k"), plain: gl.getUniformLocation(pr, "plain"),
      m: gl.getUniformLocation(pr, "m"), c: gl.getUniformLocation(pr, "c"),
      pick: gl.getUniformLocation(pr, "pick"), open: gl.getUniformLocation(pr, "open"),
      cut: gl.getUniformLocation(pr, "cut") };
    const buffer = (data) => { const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW); return b; };
    const buffers = objects.map((o) => ({ p: buffer(o.positions), n: buffer(o.normals), k: buffer(o.colors) }));
    const attribute = (at, size, from) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, from);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, size, gl.FLOAT, false, 0, 0);
    };
    function draw(m, pick) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(...(pick ? [0, 0, 0] : look.ground), 1);
      const planes = new Float32Array(PLANES * 4);
      look.planes.slice(0, PLANES).forEach((p, k) => planes.set(p, k * 4));
      const none = new Float32Array(PLANES * 4);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.enable(gl.DEPTH_TEST);
      gl.useProgram(pr);
      gl.uniformMatrix4fv(loc.m, false, m);
      gl.uniform1f(loc.pick, pick ? 1 : 0);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      for (const clear of [false, true]) {
        // What is seen through hides nothing behind it.
        const blend = clear && !pick;
        gl[blend ? "enable" : "disable"](gl.BLEND);
        gl.depthMask(!blend);
        objects.forEach((o, k) => {
          const first = clear ? o.opaque : 0, count = (clear ? o.positions.length / 3 : o.opaque) - first;
          if (o.hidden || !count) return;
          // The pick pass colours each object by its number plus one.
          const id = k + 1;
          gl.uniform3fv(loc.c, pick ? [(id & 255) / 255, ((id >> 8) & 255) / 255, ((id >> 16) & 255) / 255]
            : o.marked ? MARKED : o.color);
          gl.uniform1f(loc.plain, o.marked ? 1 : 0);
          gl.uniform1f(loc.open, look.planes.length && !o.whole ? 1 : 0);
          gl.uniform4fv(loc.cut, o.whole ? none : planes);
          attribute(loc.p, 3, buffers[k].p);
          attribute(loc.n, 3, buffers[k].n);
          attribute(loc.k, 4, buffers[k].k);
          gl.drawArrays(gl.TRIANGLES, first, count);
        });
      }
      gl.depthMask(true);
    }
    function pick(x, y, m) {
      draw(m, true);
      const px = new Uint8Array(4);
      gl.readPixels(Math.round(x), Math.round(canvas.height - y), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
      draw(m, false);
      return (px[0] | (px[1] << 8) | (px[2] << 16)) - 1;
    }
    return { draw: (m) => draw(m, false), pick };
  }

  /** The same with the 2D canvas: every pixel worked out here, the nearest triangle kept. */
  function flat(canvas, objects, look) {
    const ctx = canvas.getContext("2d");
    const light = norm([0.4, 0.3, 0.85]);
    let image, pixels, near, owner;
    function draw(m) {
      const w = canvas.width, h = canvas.height;
      if (!w || !h) return;
      if (!image || image.width !== w || image.height !== h) {
        image = ctx.createImageData(w, h);
        pixels = new Uint32Array(image.data.buffer);
        near = new Float32Array(w * h);
        owner = new Int32Array(w * h);
      }
      const [red, green, blue] = look.ground.map((v) => Math.round(v * 255));
      pixels.fill((0xff000000 | (blue << 16) | (green << 8) | red) >>> 0);
      near.fill(0);
      owner.fill(-1);
      const x = [0, 0, 0], y = [0, 0, 0], z = [0, 0, 0];
      for (const clear of [false, true]) objects.forEach((o, k) => {
        if (o.hidden) return;
        const p = o.positions, n = o.normals, own = o.colors;
        const planes = o.whole ? [] : look.planes;
        const beyond = planes.map(() => [0, 0, 0]);
        for (let t = clear ? o.opaque * 3 : 0; t < (clear ? p.length : o.opaque * 3); t += 9) {
          let behind = false;
          for (let i = 0; i < 3; i++) {
            const v = t + 3 * i;
            const d = m[3] * p[v] + m[7] * p[v + 1] + m[11] * p[v + 2] + m[15];
            if (d <= 0) { behind = true; break; }
            // 1 / depth runs straight over the screen, the depth itself does not.
            z[i] = 1 / d;
            x[i] = ((m[0] * p[v] + m[4] * p[v + 1] + m[8] * p[v + 2] + m[12]) / d + 1) * w / 2;
            y[i] = (1 - (m[1] * p[v] + m[5] * p[v + 1] + m[9] * p[v + 2] + m[13]) / d) * h / 2;
            planes.forEach((c, j) => { beyond[j][i] = (c[0] * p[v] + c[1] * p[v + 1] + c[2] * p[v + 2] - c[3]) * z[i]; });
          }
          const area = (x[1] - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (y[1] - y[0]);
          if (behind || Math.abs(area) < 1e-9) continue;
          // On the screen y runs down, so a front face has a negative area.
          const shade = planes.length && area > 0 ? 255 : 255 * (0.35 + 0.65 * Math.abs(n[t] * light[0] + n[t + 1] * light[1] + n[t + 2] * light[2]));
          const a = (t / 3) * 4, alpha = o.marked || !own[a + 3] ? 1 : own[a + 3];
          const c = (o.marked ? MARKED : own[a + 3] ? [own[a], own[a + 1], own[a + 2]] : o.color)
            .map((v) => Math.round(v * shade));
          const rgb = (0xff000000 | (c[2] << 16) | (c[1] << 8) | c[0]) >>> 0;
          const x0 = Math.max(0, Math.ceil(Math.min(...x) - 0.5)), x1 = Math.min(w - 1, Math.floor(Math.max(...x) - 0.5));
          const y0 = Math.max(0, Math.ceil(Math.min(...y) - 0.5)), y1 = Math.min(h - 1, Math.floor(Math.max(...y) - 0.5));
          for (let j = y0; j <= y1; j++) for (let i = x0; i <= x1; i++) {
            const px = i + 0.5, py = j + 0.5;
            const b = ((px - x[0]) * (y[2] - y[0]) - (x[2] - x[0]) * (py - y[0])) / area;
            const g = ((x[1] - x[0]) * (py - y[0]) - (px - x[0]) * (y[1] - y[0])) / area;
            if (b < 0 || g < 0 || b + g > 1) continue;
            if (beyond.some((e) => e[0] + b * (e[1] - e[0]) + g * (e[2] - e[0]) > 0)) continue;
            const d = z[0] + b * (z[1] - z[0]) + g * (z[2] - z[0]), at = j * w + i;
            if (d <= near[at]) continue;
            owner[at] = k;
            if (alpha === 1) { near[at] = d; pixels[at] = rgb; continue; }
            const under = pixels[at];
            const mix = (from) => Math.round(((under >> from) & 255) * (1 - alpha) + c[from / 8] * alpha) << from;
            pixels[at] = (0xff000000 | mix(16) | mix(8) | mix(0)) >>> 0;
          }
        }
      });
      ctx.putImageData(image, 0, 0);
    }
    return {
      draw,
      pick(x, y, m) {
        draw(m);
        return image ? owner[Math.floor(y) * canvas.width + Math.floor(x)] ?? -1 : -1;
      },
    };
  }

  /** Whether (x, y) lies in polygon `q`. */
  function inside(q, x, y) {
    let on = false;
    for (let a = 0, b = q.length - 1; a < q.length; b = a++) {
      if ((q[a][1] > y) !== (q[b][1] > y) && x < ((q[b][0] - q[a][0]) * (y - q[a][1])) / (q[b][1] - q[a][1]) + q[a][0]) on = !on;
    }
    return on;
  }

  // A soft palette: objects told apart by hue.
  const color = (k) => {
    const h = (k * 0.618034) % 1, s = 0.25, v = 0.85;
    const i = Math.floor(h * 6), f = h * 6 - i, p = v * (1 - s), q = v * (1 - f * s), t = v * (1 - (1 - f) * s);
    return [[v, t, p], [q, v, p], [p, v, t], [p, q, v], [t, p, v], [v, p, q]][i % 6];
  };

  /** The colour of a marked object. */
  const MARKED = [1, 0.62, 0.15];

  /** What stands on the navigation cube's faces; a page in another language replaces it. */
  const labels = { "1,0,0": "Right", "-1,0,0": "Left", "0,1,0": "Back", "0,-1,0": "Front", "0,0,1": "Top", "0,0,-1": "Bottom" };

  /** Opens the 3D area on `canvas` with glTF text `gltf`, the cube drawn on `cubeCanvas`. */
  function open(canvas, cubeCanvas, gltf, cubeTable, onPick, useFlat) {
    const model = parse(gltf);
    const objects = model.objects.map((o, k) => ({ ...o, color: color(k), hidden: false }));
    // The ground behind the model, the cutting planes and the pixels drawn for one of the page.
    const look = { ground: [0.95, 0.96, 0.97], planes: [], ratio: 1 };
    const painter = (useFlat ? flat : webgl)(canvas, objects, look);
    const center = scale(add(model.lo, model.hi), 0.5);
    const size = Math.max(1, Math.hypot(...sub(model.hi, model.lo)));
    const initial = norm([1, -1, 1]);
    const cam = { dir: initial, target: center, distance: size * 1.6, up: null };
    let anim = null, hideMode = false;

    /** A view given with its own upright keeps it until the model is turned. */
    const up = (dir) => (dir === cam.dir && cam.up) || (Math.abs(dir[2]) > 0.999 ? [0, 1, 0] : [0, 0, 1]);
    function matrix() {
      const w = canvas.clientWidth || 1, h = canvas.clientHeight || 1;
      const eye = add(cam.target, scale(cam.dir, cam.distance));
      return mul(perspective(0.8, w / h, size / 1000, size * 20), lookAt(eye, cam.target, up(cam.dir)));
    }
    function render() {
      const w = Math.round(canvas.clientWidth * look.ratio), h = Math.round(canvas.clientHeight * look.ratio);
      if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
      painter.draw(matrix());
      drawCube();
    }
    const pickAt = (x, y) => objects[painter.pick(x * look.ratio, y * look.ratio, matrix())] || null;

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
    function turnTo(dir) {
      const from = cam.dir, start = performance.now();
      cam.up = null;
      cancelAnimationFrame(anim);
      const step = (t) => {
        const k = Math.min(1, (t - start) / 400), e = k * k * (3 - 2 * k);
        let d = add(scale(from, 1 - e), scale(dir, e));
        // Opposite directions pass through a side instead of the centre.
        if (Math.hypot(...d) < 1e-3) d = up(from);
        cam.dir = norm(d);
        render();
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
      cam.up = null;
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
    const released = (e) => {
      if (drag && !drag.moved && drag.button === 0 && e.target === canvas && (hideMode || onPick)) {
        const r = canvas.getBoundingClientRect();
        const o = pickAt(e.clientX - r.left, e.clientY - r.top);
        if (o && hideMode) { o.hidden = true; render(); }
        else if (!hideMode && onPick) onPick(o ? o.name : null, objects.indexOf(o));
      }
      drag = null;
    };
    window.addEventListener("mouseup", released);
    canvas.onmousemove = (e) => {
      if (!drag) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      if (Math.abs(dx) + Math.abs(dy) > 2) drag.moved = true;
      drag.x = e.clientX; drag.y = e.clientY;
      if (drag.button === 0) rotate(dx, dy); else pan(dx, dy);
      render();
    };
    canvas.onwheel = (e) => { e.preventDefault(); zoom(e.deltaY > 0 ? 1.12 : 1 / 1.12); render(); };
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
      render();
    };
    canvas.ontouchend = (e) => { touches = [...e.touches]; };

    const observer = new ResizeObserver(() => render());
    observer.observe(canvas);
    render();
    return {
      reset() { cam.dir = initial; cam.up = null; cam.target = center; cam.distance = size * 1.6; objects.forEach((o) => (o.hidden = false)); render(); },
      showAll() { objects.forEach((o) => (o.hidden = false)); render(); },
      setHideMode(on) { hideMode = on; canvas.style.cursor = on ? "crosshair" : "grab"; },
      /** Marks the object of number `k` alone, none with -1. */
      mark(k) { objects.forEach((o, i) => { o.marked = i === k; }); render(); },
      /** Looks from `dir` at `target`, `up` upright, with `scale` mm for each of the page's pixels. */
      look({ target, dir, up: upright, scale: mm }) {
        cancelAnimationFrame(anim);
        cam.dir = norm(dir); cam.up = upright; cam.target = target;
        cam.distance = (mm * (canvas.clientHeight || 1)) / 2 / Math.tan(0.4);
        render();
      },
      turnTo,
      /** Shows the whole model from where it is seen now. */
      fit() { cam.target = center; cam.distance = size * 1.6; render(); },
      /** Hides the objects of these numbers and no others. */
      hide(numbers) { objects.forEach((o, i) => { o.hidden = numbers.includes(i); }); render(); },
      highlight(numbers) { objects.forEach((o, i) => { o.marked = numbers.includes(i); }); render(); },
      /** Cuts away what lies beyond `planes`, each [x, y, z, offset], but of the objects `whole`. */
      cut(planes, whole) {
        objects.forEach((o, i) => { o.whole = whole.includes(i); });
        look.planes = planes;
        render();
      },
      /** How the model is drawn: the ground's colour, and how many pixels for one of the page. */
      draw({ ground, ratio }) { Object.assign(look, { ground, ratio }); render(); },
      close() { observer.disconnect(); cancelAnimationFrame(anim); window.removeEventListener("mouseup", released); },
      count: objects.length,
    };
  }

  return { open, parse, labels };
})();
