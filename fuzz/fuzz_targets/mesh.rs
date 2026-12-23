#![no_main]
use seized_io::mesh_formats as mesh;

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Some((kind, data)) = data.split_first() else {
        return;
    };
    match kind % 3 {
        0 => drop(mesh::read_stl("m", data)),
        1 => drop(mesh::read_gltf("m", data)),
        _ => {
            if let Ok(text) = std::str::from_utf8(data) {
                let _ = mesh::read_obj("m", text);
            }
        }
    }
});
