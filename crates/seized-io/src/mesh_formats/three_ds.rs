//! 3D Studio meshes, `.3ds` (HPRJ-042): the editor's objects as they stand. Their corners are
//! stored where the object is, so the key frames' transforms, which move animations, are not
//! needed.

use seized_core::export3d::ModelNode;
use seized_geom::view3d::v3;

const MAIN: u16 = 0x4d4d;
const EDITOR: u16 = 0x3d3d;
const MASTER_SCALE: u16 = 0x0100;
const OBJECT: u16 = 0x4000;
const MESH: u16 = 0x4100;
const CORNERS: u16 = 0x4110;
const FACES: u16 = 0x4120;

/// The chunks in `bytes`, each with its contents.
fn chunks(mut bytes: &[u8]) -> Result<Vec<(u16, &[u8])>, String> {
    let mut out = Vec::new();
    while let [a, b, l0, l1, l2, l3, ..] = *bytes {
        let len = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
        let body = bytes.get(6..len).ok_or("The 3DS file is cut off")?;
        out.push((u16::from_le_bytes([a, b]), body));
        bytes = &bytes[len..];
    }
    Ok(out)
}

fn find<'a>(chunks: &[(u16, &'a [u8])], id: u16) -> Option<&'a [u8]> {
    chunks.iter().find(|(k, _)| *k == id).map(|(_, b)| *b)
}

/// The `count` entries of `size` bytes that follow a chunk's count.
fn entries(body: &[u8], size: usize) -> Result<impl Iterator<Item = &[u8]>, String> {
    let [a, b, rest @ ..] = body else {
        return Err("The 3DS file is cut off".into());
    };
    let count = u16::from_le_bytes([*a, *b]) as usize;
    let all = rest.get(..count * size).ok_or("The 3DS file is cut off")?;
    Ok(all.chunks_exact(size))
}

pub fn read(name: &str, bytes: &[u8]) -> Result<ModelNode, String> {
    let main = chunks(bytes)?;
    let main = find(&main, MAIN).ok_or("This is no 3DS file")?;
    let main = chunks(main)?;
    let editor = chunks(find(&main, EDITOR).ok_or("The 3DS file holds no objects")?)?;
    let real = |b: &[u8]| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let scale = find(&editor, MASTER_SCALE)
        .filter(|b| b.len() >= 4)
        .map(real)
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0);
    let mut parts = Vec::new();
    for (_, body) in editor.iter().filter(|(k, _)| *k == OBJECT) {
        let end = body
            .iter()
            .position(|b| *b == 0)
            .ok_or("A 3DS object without a name")?;
        let mut part = ModelNode {
            name: String::from_utf8_lossy(&body[..end]).into_owned(),
            ..ModelNode::default()
        };
        for (_, mesh) in chunks(&body[end + 1..])?.iter().filter(|(k, _)| *k == MESH) {
            let mesh = chunks(mesh)?;
            let (Some(corners), Some(faces)) = (find(&mesh, CORNERS), find(&mesh, FACES)) else {
                continue;
            };
            let base = part.positions.len() as u32;
            for c in entries(corners, 12)? {
                let p = v3(real(c), real(&c[4..]), real(&c[8..]));
                part.positions.push(p * scale);
            }
            for f in entries(faces, 8)? {
                let t = [0, 2, 4].map(|k| base + u32::from(u16::from_le_bytes([f[k], f[k + 1]])));
                if t.iter().any(|k| *k as usize >= part.positions.len()) {
                    return Err("A 3DS face names no corner".into());
                }
                part.triangles.push(t);
            }
        }
        if part.is_part() {
            parts.push(part);
        }
    }
    Ok(super::file_node(name, parts))
}
