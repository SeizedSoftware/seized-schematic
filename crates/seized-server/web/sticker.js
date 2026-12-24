// QR codes of the machine documentation (T14.31; spec CLD-052): the sticker as a picture and as a
// PDF page, and reading a code with the camera or from a picture.
"use strict";

const Sticker = (() => {
  const { T, L, h, button, attempt } = Shell;
  /** The sticker's size in millimetres, and the points a millimetre has: 600 an inch. */
  const WIDTH = 60, HEIGHT = 30, SCALE = 600 / 25.4;
  const GENERAL = { contacts: L("Contacts"), delivered: L("Delivery date"), installed: L("Installation date"),
    operated: L("Operation date") };
  /** The largest picture a code is read from, in bytes, and the most points sent of it. */
  const LARGEST = 5e6, POINTS = 1.4e6;

  /** What the item `key` of the machine information is called. */
  const labelOf = (key) => (GENERAL[key] ? T(GENERAL[key]) : key.replace(/^field:/, ""));

  function picture(svg) {
    return new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => reject(new Error(T("The picture cannot be shown")));
      img.src = "data:image/svg+xml," + encodeURIComponent(svg);
    });
  }

  /** `text` in lines of at most `width`, no more than `most`; the last one ends with an ellipsis. */
  function lines(g, text, width, most) {
    const out = [""];
    for (const word of text.replace(/\s+/g, " ").split(/(?<=[ /_-])/)) {
      let rest = word;
      while (rest) {
        const line = out[out.length - 1];
        if (g.measureText((line + rest).trimEnd()).width <= width) {
          out[out.length - 1] = line + rest;
          rest = "";
        } else if (line) {
          out.push("");
        } else {
          let n = rest.length - 1;
          while (n > 1 && g.measureText(rest.slice(0, n)).width > width) n -= 1;
          out[out.length - 1] = rest.slice(0, n);
          out.push("");
          rest = rest.slice(n);
        }
      }
    }
    if (out.length <= most) return out;
    let last = out[most - 1];
    while (last && g.measureText(last + "…").width > width) last = last.slice(0, -1);
    return [...out.slice(0, most - 1), last + "…"];
  }

  /** Draws the sticker of `d`: its name, its code (none yet leaves the place empty) and its items. */
  async function draw(d) {
    const c = h("canvas", { width: Math.round(WIDTH * SCALE), height: Math.round(HEIGHT * SCALE) });
    const g = c.getContext("2d");
    g.scale(SCALE, SCALE);
    g.fillStyle = "#fff";
    g.fillRect(0, 0, WIDTH, HEIGHT);
    g.imageSmoothingEnabled = false;
    if (d.qr) {
      g.drawImage(await picture(d.qr), 1, 1, HEIGHT - 2, HEIGHT - 2);
    } else {
      g.strokeStyle = "#999";
      g.lineWidth = 0.2;
      g.strokeRect(4, 4, HEIGHT - 8, HEIGHT - 8);
    }
    const left = HEIGHT, width = WIDTH - HEIGHT - 2;
    g.fillStyle = "#000";
    g.textBaseline = "alphabetic";
    let y = 3;
    const write = (text, size, weight, most) => {
      g.font = weight + " " + size + "px system-ui, sans-serif";
      for (const line of lines(g, text, width, most)) {
        y += size * 1.15;
        g.fillText(line.trimEnd(), left, y);
      }
    };
    write(d.name, 3.4, "700", d.sticker.length ? 2 : 5);
    for (const item of d.sticker) {
      y += 1.2;
      write(labelOf(item.key), 1.9, "400", 1);
      write(item.value, 2.5, "600", d.sticker.length > 1 ? 1 : 3);
    }
    return c;
  }

  const png = (canvas) => new Promise((resolve) => { canvas.toBlob(resolve, "image/png"); });

  /** The sticker as a PDF page of its size: the same picture as the preview, in shades of grey. */
  async function pdf(canvas) {
    const { width, height } = canvas;
    const rgba = canvas.getContext("2d").getImageData(0, 0, width, height).data;
    const grey = new Uint8Array(width * height);
    for (let i = 0; i < grey.length; i += 1) grey[i] = rgba[i * 4];
    const packed = await new Response(new Blob([grey]).stream().pipeThrough(new CompressionStream("deflate"))).arrayBuffer();
    const [w, tall] = [WIDTH, HEIGHT].map((mm) => ((mm / 25.4) * 72).toFixed(3));
    const show = "q " + w + " 0 0 " + tall + " 0 0 cm /S Do Q";
    const parts = [
      ["<</Type/Catalog/Pages 2 0 R>>"],
      ["<</Type/Pages/Kids[3 0 R]/Count 1>>"],
      ["<</Type/Page/Parent 2 0 R/MediaBox[0 0 " + w + " " + tall + "]/Resources<</XObject<</S 5 0 R>>>>/Contents 4 0 R>>"],
      ["<</Length " + show.length + ">>stream\n" + show + "\nendstream"],
      ["<</Type/XObject/Subtype/Image/Width " + width + "/Height " + height
        + "/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/FlateDecode/Length " + packed.byteLength + ">>stream\n",
      packed, "\nendstream"],
    ];
    const sizeOf = (p) => (typeof p === "string" ? p.length : p.byteLength);
    const out = ["%PDF-1.4\n"];
    const places = [];
    let at = sizeOf(out[0]);
    parts.forEach((part, i) => {
      places.push(at);
      for (const p of [i + 1 + " 0 obj\n", ...part, "\nendobj\n"]) {
        out.push(p);
        at += sizeOf(p);
      }
    });
    out.push("xref\n0 " + (parts.length + 1) + "\n0000000000 65535 f \n"
      + places.map((p) => String(p).padStart(10, "0") + " 00000 n \n").join("")
      + "trailer<</Size " + (parts.length + 1) + "/Root 1 0 R>>\nstartxref\n" + at + "\n%%EOF\n");
    return new Blob(out, { type: "application/pdf" });
  }

  function saveAs(blob, name) {
    const url = URL.createObjectURL(blob);
    h("a", { href: url, download: name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  }

  /** The preview of the sticker of `d`; it can be dragged away as a picture. */
  function preview(d) {
    const place = h("img", { className: "sticker", alt: T("Sticker of {}", d.name) });
    attempt(async () => {
      const url = URL.createObjectURL(await png(await draw(d)));
      place.onload = () => { if (!place.isConnected) URL.revokeObjectURL(url); };
      place.src = url;
      place.addEventListener("dragstart", (e) => {
        e.dataTransfer.setData("DownloadURL", "image/png:" + d.name + ".png:" + url);
      });
    });
    return place;
  }

  const buttons = (d) => [
    button(T("Sticker (PDF)"), () => attempt(async () => saveAs(await pdf(await draw(d)), d.name + ".pdf"))),
    button(T("Sticker (PNG)"), () => attempt(async () => saveAs(await png(await draw(d)), d.name + ".png"))),
  ];

  // ---- Reading codes ----

  let detector = null;
  /** The browser's own reader, where it has one. */
  async function own() {
    if (detector === null) {
      const there = "BarcodeDetector" in window
        && (await window.BarcodeDetector.getSupportedFormats().catch(() => [])).includes("qr_code");
      detector = there ? new window.BarcodeDetector({ formats: ["qr_code"] }) : false;
    }
    return detector;
  }

  /** The text of a QR code in `source`, an image or video of `width` by `height`; none is "". */
  async function read(source, width, height) {
    if (!width || !height) return "";
    const by = await own();
    if (by) {
      const found = await by.detect(source).catch(() => []);
      if (found.length) return found[0].rawValue;
    }
    const k = Math.min(1, Math.sqrt(POINTS / (width * height)));
    const w = Math.max(21, Math.floor(width * k)), tall = Math.max(21, Math.floor(height * k));
    const g = h("canvas", { width: w, height: tall }).getContext("2d", { willReadFrequently: true });
    g.fillStyle = "#fff";
    g.fillRect(0, 0, w, tall);
    g.drawImage(source, 0, 0, w, tall);
    const rgba = g.getImageData(0, 0, w, tall).data;
    const grey = new Uint8Array(w * tall);
    for (let i = 0; i < grey.length; i += 1) {
      grey[i] = (rgba[i * 4] * 299 + rgba[i * 4 + 1] * 587 + rgba[i * 4 + 2] * 114) / 1000;
    }
    const texts = await Shell.json("PUT", "/documentations/read-code?width=" + w, new Blob([grey]));
    return texts[0] || "";
  }

  async function fromFile(file) {
    if (file.size > LARGEST) throw new Error(T("The picture is larger than {}", Shell.size(LARGEST)));
    const url = URL.createObjectURL(file);
    try {
      const img = new Image();
      img.src = url;
      await img.decode().catch(() => { throw new Error(T("The picture cannot be shown")); });
      // A drawing without a size of its own gets one a code can be read at.
      const [w, tall] = [img.naturalWidth || 800, img.naturalHeight || 800];
      const text = await read(img, w, tall);
      if (!text) throw new Error(T("There is no QR code in the picture that can be read"));
      return text;
    } finally {
      URL.revokeObjectURL(url);
    }
  }

  /** Asks for a code: with the camera, from a picture, or typed. Resolves with its text or null. */
  async function scan(title) {
    let stream = null, over = false;
    const text = await Shell.dialog(title, (close) => {
      const video = h("video", { className: "camera", muted: true, playsInline: true, hidden: true });
      const note = h("p", { className: "muted", role: "status" });
      const error = h("p", { className: "error", role: "alert" });
      const camera = button(T("Use the camera"), async () => {
        camera.disabled = true;
        try {
          stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" } });
          if (over) return stop();
          video.srcObject = stream;
          video.hidden = false;
          await video.play();
          note.textContent = T("Hold the code in front of the camera");
          while (!over) {
            const found = await read(video, video.videoWidth, video.videoHeight);
            if (found) return close(found);
            await new Promise((done) => { setTimeout(done, 400); });
          }
        } catch (e) {
          error.textContent = e.name === "NotAllowedError" ? T("The browser does not give the camera to this page") : e.message;
          camera.disabled = false;
        }
        return undefined;
      }, "main");
      const there = navigator.mediaDevices && navigator.mediaDevices.getUserMedia;
      return [error, there ? camera : h("p", { className: "muted" }, T("Pages use the camera over HTTPS only.")), video, note,
        Shell.field(T("Picture of the code"), { type: "file", accept: ".jpg,.jpeg,.png,.svg,.gif,.bmp",
          onchange: async (e) => {
            error.textContent = "";
            try {
              if (e.target.files[0]) close(await fromFile(e.target.files[0]));
            } catch (x) {
              error.textContent = x.message;
            }
          } }),
        Shell.form({}, T("Next"), (v) => close(v.text.trim()),
          Shell.field(T("Or what the code says"), { name: "text", required: true, maxLength: 2000 }))];
    });
    over = true;
    stop();
    return text;

    function stop() {
      if (stream) stream.getTracks().forEach((t) => t.stop());
    }
  }

  return { preview, buttons, scan, labelOf, GENERAL };
})();
