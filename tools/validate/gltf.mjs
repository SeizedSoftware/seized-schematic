// The Khronos validator's report on a glTF file, with the bounds of its scene in the world
// (T14.34). Used by validate.py.
import { readFileSync } from "node:fs";
import validator from "gltf-validator";

const text = readFileSync(process.argv[2]);
const report = await validator.validateBytes(new Uint8Array(text), { maxIssues: 50 });

const multiply = (a, b) =>
  Array.from({ length: 16 }, (_, n) =>
    [0, 1, 2, 3].reduce((sum, k) => sum + a[(n % 4) + 4 * k] * b[4 * (n >> 2) + k], 0),
  );
const IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

const gltf = JSON.parse(text);
const low = [Infinity, Infinity, Infinity];
const high = [-Infinity, -Infinity, -Infinity];
const visit = (index, parent) => {
  const node = gltf.nodes[index];
  if (node.translation || node.rotation || node.scale) throw new Error("only matrices are read");
  const m = multiply(parent, node.matrix ?? IDENTITY);
  for (const { attributes } of gltf.meshes[node.mesh]?.primitives ?? []) {
    const { min, max } = gltf.accessors[attributes.POSITION];
    for (let corner = 0; corner < 8; corner++) {
      const p = [0, 1, 2].map((k) => ((corner >> k) & 1 ? max[k] : min[k]));
      for (let k = 0; k < 3; k++) {
        const v = m[k] * p[0] + m[k + 4] * p[1] + m[k + 8] * p[2] + m[k + 12];
        low[k] = Math.min(low[k], v);
        high[k] = Math.max(high[k], v);
      }
    }
  }
  for (const child of node.children ?? []) visit(child, m);
};
for (const node of gltf.scenes[gltf.scene].nodes) visit(node, IDENTITY);

console.log(JSON.stringify({ ...report, bounds: [low, high] }));
