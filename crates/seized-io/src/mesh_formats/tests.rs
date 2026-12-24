//! The 3D model files: written and read back, and files as other programs write them.

use super::*;

fn cube() -> Solid {
    let m = seized_geom::view3d::Mesh::cuboid(v3(0.0, 0.0, 0.0), v3(10.0, 20.0, 30.0), [1.0; 4]);
    Solid {
        item: None,
        name: "Body 1".into(),
        device_tag: String::new(),
        part: String::new(),
        enclosure: false,
        positions: m.positions,
        triangles: m.triangles,
        colors: Vec::new(),
    }
}

fn bounds(n: &ModelNode) -> (Vec3, Vec3) {
    let ps: Vec<Vec3> = n.parts().iter().flat_map(|p| p.positions.clone()).collect();
    ps.iter().fold((ps[0], ps[0]), |(lo, hi), p| {
        (
            v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
            v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
        )
    })
}

#[test]
fn stl_obj_and_gltf_round_trip_and_stl_has_no_tree() {
    let s = [cube()];
    // T10.22 AC: an STL import has no tree structure.
    let n = read_stl("Box", &stl("Box", &s)).unwrap();
    assert_eq!(n.children.len(), 1);
    assert!(n.children[0].children.is_empty());
    assert_eq!(n.parts()[0].triangles.len(), 12);
    assert_eq!(bounds(&n).1, v3(10.0, 20.0, 30.0));
    let ascii = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n";
    assert_eq!(
        read_stl("A", ascii.as_bytes()).unwrap().parts()[0]
            .triangles
            .len(),
        1
    );
    // OBJ keeps its objects.
    let n = read_obj("Box", &obj("Box", &[cube(), cube()])).unwrap();
    assert_eq!(n.children.len(), 2);
    assert_eq!(n.children[0].name, "Body_1");
    let quad = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n";
    assert_eq!(read_obj("Q", quad).unwrap().parts()[0].triangles.len(), 2);
    assert!(read_obj("Q", "f 1 2 3\n").is_err());
    // glTF from ADR-0143's writer, with a node translation and extras.
    let text = crate::export3d::gltf("Box", &s, false);
    let n = read_gltf("Box", text.as_bytes()).unwrap();
    assert_eq!(n.parts().len(), 1);
    assert_eq!(bounds(&n).1, v3(10.0, 20.0, 30.0));
    let mut j: serde_json::Value = serde_json::from_str(&text).unwrap();
    // A node of another program: metres, y upwards.
    let node = j["nodes"][0].as_object_mut().unwrap();
    node.remove("matrix");
    j["nodes"][0]["translation"] = serde_json::json!([0.0, 2.0, 0.0]);
    j["nodes"][0]["extras"] = serde_json::json!({"Supplier": "ACME"});
    let n = read_gltf("Box", j.to_string().as_bytes()).unwrap();
    assert_eq!(bounds(&n).0, v3(0.0, -30000.0, 2000.0));
    assert_eq!(bounds(&n).1, v3(10000.0, 0.0, 22000.0));
    assert_eq!(
        n.children[0].props,
        vec![("Supplier".to_string(), "ACME".to_string())]
    );
    j["buffers"][0]["uri"] = serde_json::json!("box.bin");
    assert!(read_gltf("Box", j.to_string().as_bytes()).is_err());
}

#[test]
fn files_are_written_by_extension_and_read_back() {
    let tmp = tempfile::tempdir().unwrap();
    for ext in ["step", "stpz", "gltf", "obj", "3mf", "iges", "wrl"] {
        let p = tmp.path().join(format!("box.{ext}"));
        write(&p, "Box", &[cube(), cube()], &WriteOptions::default()).unwrap();
        let (n, missing) = read(&p, &ReadOptions::default()).unwrap();
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!(n.parts().len(), 2, "{ext}");
        assert!((volume(&n) - 12_000.0).abs() < 0.1, "{ext}: {}", volume(&n));
        close(bounds(&n), [0.0; 3], [10.0, 20.0, 30.0]);
    }
    // STL has no structure: one part.
    let p = tmp.path().join("box.stl");
    write(&p, "Box", &[cube(), cube()], &WriteOptions::default()).unwrap();
    assert_eq!(
        read(&p, &ReadOptions::default()).unwrap().0.parts().len(),
        1
    );
    let p = tmp.path().join("box.wrl");
    write(&p, "Box", &[cube()], &WriteOptions::default()).unwrap();
    assert!(p.with_extension("wri").exists());
    assert!(
        write(
            &tmp.path().join("box.jt"),
            "Box",
            &[cube()],
            &WriteOptions::default()
        )
        .is_err()
    );
    assert!(
        write(
            &tmp.path().join("box.stl"),
            "Box",
            &[],
            &WriteOptions::default()
        )
        .is_err()
    );
}

#[test]
fn a_step_assembly_keeps_its_structure_and_custom_properties() {
    let text = include_str!("../../tests/data/step/assembly.step");
    // A custom property of the first part, as CAD systems write one.
    let part = text
        .lines()
        .rfind(|l| l.contains("PRODUCT_DEFINITION('"))
        .and_then(|l| l.split('=').next())
        .unwrap()
        .trim();
    let added = format!(
        "#900001=PROPERTY_DEFINITION('user defined attribute','',{part});\n\
         #900002=DESCRIPTIVE_REPRESENTATION_ITEM('Material','PA66');\n\
         #900003=REPRESENTATION('',(#900002),$);\n\
         #900004=PROPERTY_DEFINITION_REPRESENTATION(#900001,#900003);\nENDSEC;\nEND-ISO"
    );
    let text = text.replacen("ENDSEC;\nEND-ISO", &added, 1);
    let (file, missing) = read_step("asm", &text, &ReadOptions::default()).unwrap();
    assert!(missing.is_empty(), "{missing:?}");
    fn list(n: &ModelNode, depth: usize, out: &mut Vec<(usize, String, usize)>) {
        out.push((depth, n.name.clone(), n.props.len()));
        for c in &n.children {
            list(c, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    list(&file, 0, &mut out);
    let row = |d: usize, n: &str, p: usize| (d, n.to_string(), p);
    assert_eq!(
        out,
        [
            row(0, "asm", 0),
            row(1, "Rail assembly", 0),
            row(2, "Pin", 1),
            row(2, "Pin", 1)
        ]
    );
    let pin = &file.children[0].children[0];
    assert_eq!(pin.props, [("Material".to_string(), "PA66".to_string())]);
}

#[test]
fn proprietary_formats_are_refused_by_name() {
    let m = refused("SLDPRT").unwrap();
    assert!(m.contains("SolidWorks") && m.contains("STEP"));
    assert!(READ.iter().chain(WRITTEN).all(|e| refused(e).is_none()));
}

/// The volume the triangles enclose: right only when all face outwards.
fn volume(n: &ModelNode) -> f64 {
    n.parts()
        .iter()
        .flat_map(|p| {
            p.triangles
                .iter()
                .map(|t| t.map(|k| p.positions[k as usize]))
        })
        .map(|[a, b, c]| a.dot(b.cross(c)) / 6.0)
        .sum()
}

fn close(a: (Vec3, Vec3), lo: [f64; 3], hi: [f64; 3]) {
    let lo = v3(lo[0], lo[1], lo[2]);
    let hi = v3(hi[0], hi[1], hi[2]);
    assert!(
        (a.0 - lo).length() < 0.02 && (a.1 - hi).length() < 0.02,
        "{a:?}"
    );
}

/// Reads `bytes` as a file with `ext`.
fn file(ext: &str, bytes: &[u8]) -> Result<(ModelNode, Vec<String>), String> {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join(format!("m.{ext}"));
    std::fs::write(&p, bytes).unwrap();
    read(&p, &ReadOptions::default())
}

#[test]
fn compressed_step_files_are_read_with_zip_and_with_gzip() {
    use std::io::Write;
    let step = crate::export3d::step("Box", &[cube()], &[], StepVersion::Ap242, false);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
    gz.write_all(step.as_bytes()).unwrap();
    let zip = crate::list_file::zip(&[("Box.STP", step.clone().into_bytes())]);
    for bytes in [gz.finish().unwrap(), zip] {
        let (n, _) = file("stpz", &bytes).unwrap();
        assert!((volume(&n) - 6000.0).abs() < 1e-3);
    }
    let other = crate::list_file::zip(&[("readme.txt", b"x".to_vec())]);
    assert!(file("stpz", &other).unwrap_err().contains("no stp file"));
}

#[test]
fn a_3mf_file_keeps_its_components_and_unit() {
    let model = r#"<?xml version="1.0"?>
<model unit="centimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources>
  <object id="1" name="Pin" type="model"><mesh><vertices>
   <vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1"/>
  </vertices><triangles>
   <triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3"/><triangle v1="1" v2="2" v3="3"/><triangle v1="0" v2="3" v3="2"/>
  </triangles></mesh></object>
  <object id="2" name="Pair" type="model"><components>
   <component objectid="1"/><component objectid="1" transform="1 0 0 0 1 0 0 0 1 5 0 0"/>
  </components></object>
 </resources>
 <build><item objectid="2"/></build>
</model>"#;
    let rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="r" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#;
    let zip = crate::list_file::zip(&[
        ("_rels/.rels", rels.as_bytes().to_vec()),
        ("3D/3dmodel.model", model.as_bytes().to_vec()),
    ]);
    let (n, _) = file("3mf", &zip).unwrap();
    assert_eq!(n.children[0].name, "Pair");
    assert_eq!(n.parts().len(), 2);
    close(bounds(&n), [0.0; 3], [60.0, 10.0, 10.0]);
    assert!(
        (volume(&n) - 2.0 * 1000.0 / 6.0).abs() < 1e-6,
        "{}",
        volume(&n)
    );
}

#[test]
fn a_3ds_file_brings_its_objects() {
    let chunk = |id: u16, body: &[u8]| {
        let mut v = id.to_le_bytes().to_vec();
        v.extend((body.len() as u32 + 6).to_le_bytes());
        v.extend(body);
        v
    };
    let c = cube();
    let mut corners = (c.positions.len() as u16).to_le_bytes().to_vec();
    for p in &c.positions {
        for x in [p.x, p.y, p.z] {
            corners.extend((x as f32).to_le_bytes());
        }
    }
    let mut faces = (c.triangles.len() as u16).to_le_bytes().to_vec();
    for t in &c.triangles {
        for k in t {
            faces.extend((*k as u16).to_le_bytes());
        }
        faces.extend([0, 0]);
    }
    let mesh = chunk(
        0x4100,
        &[chunk(0x4110, &corners), chunk(0x4120, &faces)].concat(),
    );
    let object = chunk(0x4000, &[b"Housing\0".to_vec(), mesh].concat());
    let scale = chunk(0x0100, &2.0f32.to_le_bytes());
    let main = chunk(0x4d4d, &chunk(0x3d3d, &[scale, object].concat()));
    let (n, _) = file("3ds", &main).unwrap();
    assert_eq!(n.children[0].name, "Housing");
    assert!((volume(&n) - 48_000.0).abs() < 1e-3);
    assert!(file("3ds", &main[..main.len() - 3]).is_err());
}

#[test]
fn a_collada_scene_is_turned_and_scaled() {
    // A tetrahedron of 1 inch with Y up, moved along Y, once as triangles and once as a
    // polygon list; its texture coordinates stand between the corners.
    let text = r##"<?xml version="1.0"?>
<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
 <asset><unit name="inch" meter="0.0254"/><up_axis>Y_UP</up_axis></asset>
 <library_geometries><geometry id="g"><mesh>
  <source id="p"><float_array id="pa" count="12">0 0 0 1 0 0 0 1 0 0 0 1</float_array>
   <technique_common><accessor source="#pa" count="4" stride="3"/></technique_common></source>
  <vertices id="v"><input semantic="POSITION" source="#p"/></vertices>
  <triangles count="2"><input semantic="VERTEX" source="#v" offset="0"/><input semantic="TEXCOORD" source="#t" offset="1"/>
   <p>0 0 2 0 1 0 0 0 1 0 3 0</p></triangles>
  <polylist count="2"><input semantic="VERTEX" source="#v" offset="0"/><vcount>3 3</vcount><p>1 2 3 0 3 2</p></polylist>
 </mesh></geometry></library_geometries>
 <library_visual_scenes><visual_scene id="s"><node id="n" name="Cap">
  <translate>0 2 0</translate><instance_geometry url="#g"/>
 </node></visual_scene></library_visual_scenes>
 <scene><instance_visual_scene url="#s"/></scene>
</COLLADA>"##;
    let (n, _) = file("dae", text.as_bytes()).unwrap();
    assert_eq!(n.children[0].name, "Cap");
    close(bounds(&n), [0.0, -25.4, 50.8], [25.4, 0.0, 76.2]);
    assert!((volume(&n) - 25.4f64.powi(3) / 6.0).abs() < 1e-3);
}

#[test]
fn vrml_scenes_of_both_versions_are_read() {
    let two = "#VRML V2.0 utf8\n\
        DEF Cap Transform { translation 10 0 0 rotation 0 0 1 1.5707963 scale 2 1 1 children [\n\
          DEF B Shape { geometry Box { size 1 2 4 } } # a comment\n\
          Transform { translation 0 0 10 children USE B }\n\
        ] }\n\
        Shape { geometry Extrusion { } }";
    let (n, missing) = file("wrl", two.as_bytes()).unwrap();
    assert_eq!(n.parts().len(), 2);
    assert_eq!(missing, ["Extrusion"]);
    close(bounds(&n), [9e3, -12e3, -1e3], [11e3, 2e3, 1e3]);
    assert!((volume(&n) / 1e9 - 32.0).abs() < 1e-6, "{}", volume(&n));
    // 1.0 keeps a state: the translation moves what follows it in the separator.
    let one = "#VRML V1.0 ascii\n\
        Separator { Translation { translation 5 0 0 } Cube { width 2 height 2 depth 2 } }\n\
        Separator { Coordinate3 { point [ 0 0 0, 1 0 0, 0 1 0, 0 0 1 ] }\n\
          IndexedFaceSet { coordIndex [ 0,2,1,-1, 0,1,3,-1, 1,2,3,-1, 0,3,2,-1 ] } }";
    let (n, _) = file("wrl", one.as_bytes()).unwrap();
    close(bounds(&n), [0.0, -1e3, -1e3], [6e3, 1e3, 1e3]);
    assert!(
        (volume(&n) / 1e9 - 8.0 - 1.0 / 6.0).abs() < 1e-6,
        "{}",
        volume(&n)
    );
}

#[test]
fn ifc_files_of_every_version_are_read_back() {
    use seized_core::export3d::ifc::{Element, IfcObject, IfcValue, IfcVersion, ValueType};
    use seized_core::object::ObjectId;
    let element = |name: &str, inside| Element {
        object: IfcObject::BuildingElementProxy,
        item: ObjectId::new(),
        name: name.into(),
        device_tag: String::new(),
        solids: vec![cube()],
        inside,
        sets: vec![(
            "Own".into(),
            vec![("Maker".into(), IfcValue::Text(ValueType::Label, "Ä".into()))],
        )],
    };
    for version in IfcVersion::ALL {
        let text = crate::export3d::ifc(&crate::export3d::Building {
            project: (ObjectId::new(), "P"),
            space: (ObjectId::new(), "BR1"),
            elements: &[element("Gehäuse", None), element("K1", Some(0))],
            version,
            at: 0,
        });
        let zip = crate::list_file::zip(&[("a.ifc", text.clone().into_bytes())]);
        for (n, missing) in [file("ifc", text.as_bytes()), file("ifczip", &zip)].map(Result::unwrap)
        {
            assert!(missing.is_empty(), "{missing:?}");
            assert_eq!(n.parts().len(), 2, "{version:?}");
            assert!((volume(&n) - 12_000.0).abs() < 1e-3);
            let k1 = n.parts().into_iter().find(|p| p.name == "K1").unwrap();
            assert!(
                k1.props.contains(&("Maker".into(), "Ä".into())),
                "{:?}",
                k1.props
            );
        }
    }
}

/// An IFC file in metres with one product for each of `items`, a list of data lines whose
/// item is `#100`, `#200`, ….
fn ifc_of(items: &[&str]) -> Vec<u8> {
    let mut d = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCPROJECT('p',$,'P',$,$,$,$,(#6),#2);\n#2=IFCUNITASSIGNMENT((#3,#4));\n\
         #3=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #4=IFCCONVERSIONBASEDUNIT(#9,.PLANEANGLEUNIT.,'DEGREE',#5);\n\
         #5=IFCMEASUREWITHUNIT(IFCPLANEANGLEMEASURE(0.0174532925199433),#8);\n\
         #6=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#11,$);\n\
         #8=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n#9=IFCDIMENSIONALEXPONENTS(0,0,0,0,0,0,0);\n\
         #10=IFCCARTESIANPOINT((0.,0.,0.));\n#11=IFCAXIS2PLACEMENT3D(#10,$,$);\n\
         #12=IFCCARTESIANPOINT((0.,0.,1.));\n#13=IFCAXIS2PLACEMENT3D(#12,$,$);\n\
         #14=IFCLOCALPLACEMENT($,#13);\n#15=IFCDIRECTION((0.,0.,1.));\n\
         #16=IFCDIRECTION((0.,1.,0.));\n",
    );
    for (k, i) in items.iter().enumerate() {
        let n = 100 * (k + 1);
        let (rep, shape, product) = (n + 90, n + 91, n + 92);
        d.push_str(i);
        d.push_str(&format!(
            "\n#{rep}=IFCSHAPEREPRESENTATION(#6,'Body','SweptSolid',(#{n}));\n\
             #{shape}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}));\n\
             #{product}=IFCBUILDINGELEMENTPROXY('i{n}',$,'N{n}',$,$,#14,#{shape},$,$);\n"
        ));
    }
    d.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    d.into_bytes()
}

#[test]
fn ifc_solids_of_other_programs_are_read() {
    let near = |n: &ModelNode, v: f64| {
        let got = volume(n);
        // Round shapes are a little smaller with straight edges.
        assert!(got <= v * 1.000_001 && got > v * 0.985, "{got} for {v}");
    };
    let pi = std::f64::consts::PI;
    let bytes = ifc_of(&[
        // A pipe of 2 m, extruded downwards.
        "#100=IFCEXTRUDEDAREASOLID(#101,#11,#102,2.);\n#102=IFCDIRECTION((0.,0.,-1.));\n\
         #101=IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,$,$,0.5,0.1);",
        // A quarter ring round the Y axis.
        "#200=IFCREVOLVEDAREASOLID(#201,#11,#202,90.);\n#202=IFCAXIS1PLACEMENT(#10,#16);\n\
         #201=IFCRECTANGLEPROFILEDEF(.AREA.,$,#203,0.2,0.4);\n#203=IFCAXIS2PLACEMENT2D(#204,$);\n\
         #204=IFCCARTESIANPOINT((1.,0.));",
        // A bar through a mapped item of twice the size.
        "#300=IFCMAPPEDITEM(#301,#302);\n#301=IFCREPRESENTATIONMAP(#11,#303);\n\
         #302=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#12,2.,$);\n\
         #303=IFCSHAPEREPRESENTATION(#6,'Body','SweptSolid',(#304));\n\
         #304=IFCEXTRUDEDAREASOLID(#305,#11,#15,1.);\n#305=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,0.1,0.1);",
        // A half disc: a trimmed arc and its chord.
        "#400=IFCEXTRUDEDAREASOLID(#401,#11,#15,1.);\n\
         #401=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#402);\n\
         #402=IFCCOMPOSITECURVE((#403,#404),.F.);\n\
         #403=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#405);\n\
         #404=IFCCOMPOSITECURVESEGMENT(.CONTINUOUS.,.T.,#406);\n\
         #405=IFCTRIMMEDCURVE(#407,(IFCPARAMETERVALUE(0.)),(IFCPARAMETERVALUE(180.)),.T.,.PARAMETER.);\n\
         #406=IFCPOLYLINE((#408,#409));\n#407=IFCCIRCLE(#410,1.);\n\
         #408=IFCCARTESIANPOINT((-1.,0.));\n#409=IFCCARTESIANPOINT((1.,0.));\n\
         #410=IFCAXIS2PLACEMENT2D(#411,$);\n#411=IFCCARTESIANPOINT((0.,0.));",
        // The same half disc with an arc through three points.
        "#500=IFCEXTRUDEDAREASOLID(#501,#11,#15,1.);\n\
         #501=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#502);\n\
         #502=IFCINDEXEDPOLYCURVE(#503,(IFCARCINDEX((1,2,3)),IFCLINEINDEX((3,1))),.F.);\n\
         #503=IFCCARTESIANPOINTLIST2D(((1.,0.),(0.,1.),(-1.,0.)));",
    ]);
    let (n, missing) = file("ifc", &bytes).unwrap();
    assert!(missing.is_empty(), "{missing:?}");
    let part = |k: usize| &n.children[k];
    assert_eq!(part(0).name, "N100");
    close(
        bounds(part(0)),
        [-500.0, -500.0, -1000.0],
        [500.0, 500.0, 1000.0],
    );
    near(part(0), pi * (0.25 - 0.16) * 2.0 * 1e9);
    near(part(1), 0.08 * pi / 2.0 * 1e9);
    close(
        bounds(part(2)),
        [-100.0, -100.0, 2000.0],
        [100.0, 100.0, 4000.0],
    );
    near(part(2), 0.04 * 2.0 * 1e9);
    near(part(3), pi / 2.0 * 1e9);
    near(part(4), pi / 2.0 * 1e9);
}

#[test]
fn what_an_ifc_file_has_beyond_that_is_named() {
    let odd = "#100=IFCSECTIONEDSPINE($,(),());";
    let whole = "#200=IFCEXTRUDEDAREASOLID(#201,#11,#15,1.);\n\
                 #201=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,1.,1.);";
    let (n, missing) = file("ifc", &ifc_of(&[odd, whole])).unwrap();
    assert_eq!(n.parts().len(), 1);
    assert_eq!(missing, ["the shape IFCSECTIONEDSPINE"]);
    let e = file("ifc", &ifc_of(&[odd])).unwrap_err();
    assert!(e.contains("IFCSECTIONEDSPINE"), "{e}");
    let step = crate::export3d::step("Box", &[cube()], &[], StepVersion::Ap242, false);
    assert!(
        file("ifc", step.as_bytes())
            .unwrap_err()
            .contains("no IFC file")
    );
}

/// The group codes and values of a DXF file, separated by blanks and `|`.
fn dxf_pairs(t: &str) -> Vec<(i16, String)> {
    t.split('|')
        .map(|p| {
            let (code, value) = p.trim().split_once(' ').unwrap();
            (code.parse().unwrap(), value.trim().to_string())
        })
        .collect()
}

#[test]
fn the_3d_objects_of_a_dxf_file_are_read_as_text_and_as_binary() {
    // In a block a tetrahedron as a polyface mesh; it is placed twice as large, turned and
    // moved, with an attribute. Beside it one as a MESH, a net, and what cannot be read.
    let t = "0 SECTION|2 HEADER|9 $INSUNITS|70 5|0 ENDSEC|0 SECTION|2 BLOCKS\
        |0 BLOCK|2 CAP|10 1|20 0|30 0\
        |0 POLYLINE|8 Caps|66 1|70 64\
        |0 VERTEX|10 1|20 0|30 0|70 192|0 VERTEX|10 2|20 0|30 0|70 192\
        |0 VERTEX|10 1|20 1|30 0|70 192|0 VERTEX|10 1|20 0|30 1|70 192\
        |0 VERTEX|70 128|71 1|72 3|73 -2|0 VERTEX|70 128|71 1|72 2|73 4\
        |0 VERTEX|70 128|71 2|72 3|73 4|0 VERTEX|70 128|71 1|72 4|73 3|0 SEQEND\
        |0 ENDBLK|0 ENDSEC|0 SECTION|2 ENTITIES\
        |0 INSERT|2 CAP|66 1|10 10|20 0|30 0|41 2|42 2|43 2|50 90|0 ATTRIB|2 MAKER|1 ACME|0 SEQEND\
        |0 MESH|8 Mesh|91 0|92 4|10 0|20 0|30 0|10 1|20 0|30 0|10 0|20 1|30 0|10 0|20 0|30 1\
        |93 16|90 3|90 0|90 2|90 1|90 3|90 0|90 1|90 3|90 3|90 1|90 2|90 3|90 3|90 0|90 3|90 2\
        |94 1|90 0|90 1|95 0\
        |0 POLYLINE|8 Net|66 1|70 16|71 2|72 2\
        |0 VERTEX|10 0|20 0|30 5|70 64|0 VERTEX|10 0|20 1|30 5|70 64\
        |0 VERTEX|10 1|20 0|30 5|70 64|0 VERTEX|10 1|20 1|30 5|70 64|0 SEQEND\
        |0 3DFACE|8 0|10 0|20 0|30 6|11 1|21 0|31 6|12 1|22 1|32 6|13 1|23 1|33 6\
        |0 LINE|8 0|10 0|20 0|11 90|21 0|0 3DSOLID|8 0|0 ENDSEC|0 EOF";
    let text: String = dxf_pairs(t)
        .iter()
        .map(|(c, v)| format!("{c:>3}\r\n{v}\r\n"))
        .collect();
    let mut binary = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
    for (c, v) in dxf_pairs(t) {
        binary.extend(c.to_le_bytes());
        match c {
            10..=59 => binary.extend(v.parse::<f64>().unwrap().to_le_bytes()),
            60..=79 => binary.extend(v.parse::<i16>().unwrap().to_le_bytes()),
            90..=99 => binary.extend(v.parse::<i32>().unwrap().to_le_bytes()),
            _ => binary.extend(v.bytes().chain([0])),
        }
    }
    for bytes in [text.as_bytes(), &binary] {
        let (n, missing) = file("dxf", bytes).unwrap();
        assert_eq!(missing, ["the ACIS data of 3DSOLID"]);
        let names: Vec<&str> = n.children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["CAP", "Mesh", "Net", "0"]);
        let cap = &n.children[0];
        assert_eq!(cap.props, [("MAKER".to_string(), "ACME".to_string())]);
        close(bounds(cap), [80.0, 0.0, 0.0], [100.0, 20.0, 20.0]);
        assert!((volume(cap) - 8000.0 / 6.0).abs() < 1e-6);
        assert!((volume(&n.children[1]) - 1000.0 / 6.0).abs() < 1e-6);
        assert_eq!(n.children[2].triangles.len(), 2);
        // A face of three corners repeats its last one.
        assert_eq!(n.children[3].triangles.len(), 1);
    }
}

/// `cube` moved, one after the other.
fn row(n: usize) -> Vec<Solid> {
    (0..n)
        .map(|k| {
            let mut c = cube();
            c.name = format!("Body {k}");
            for p in &mut c.positions {
                *p = *p + v3(50.0 * k as f64, 0.0, 0.0);
            }
            c
        })
        .collect()
}

#[test]
fn repeated_geometry_is_written_once_and_reads_back_in_its_places() {
    // HLIB-069 AC: the file with references is smaller, and holds the same.
    let tmp = tempfile::tempdir().unwrap();
    let solids = row(6);
    for ext in ["step", "gltf"] {
        let size = |shared: bool| {
            let p = tmp.path().join(format!("{shared}.{ext}"));
            let o = WriteOptions {
                shared,
                ..WriteOptions::default()
            };
            write(&p, "Row", &solids, &o).unwrap();
            let (n, missing) = read(&p, &ReadOptions::default()).unwrap();
            assert!(missing.is_empty(), "{missing:?}");
            assert_eq!(n.parts().len(), 6, "{ext} {shared}");
            let (lo, hi) = bounds(&n);
            assert!((lo - v3(0.0, 0.0, 0.0)).length() < 1e-3, "{ext} {lo:?}");
            assert!((hi - v3(260.0, 20.0, 30.0)).length() < 1e-3, "{ext} {hi:?}");
            std::fs::metadata(&p).unwrap().len()
        };
        let (shared, plain) = (size(true), size(false));
        assert!(shared * 2 < plain, "{ext}: {shared} of {plain}");
    }
}

#[test]
fn a_step_file_is_read_as_the_settings_ask() {
    let mut solids = row(2);
    for s in &mut solids {
        s.name = String::new();
    }
    let text = crate::export3d::step("Part", &solids, &[], StepVersion::Ap242, false);
    let names = |text: &str, o: &ReadOptions| -> Vec<String> {
        let mut n = read_step("File", text, o).unwrap().0;
        name_nodes(&mut n, o);
        n.parts().iter().map(|p| p.name.clone()).collect()
    };
    let o = ReadOptions::default();
    assert_eq!(names(&text, &o), ["Solid:1", "Solid:2"]);
    let one = ReadOptions {
        split_bodies: false,
        ..o.clone()
    };
    assert_eq!(names(&text, &one), ["Part"]);
    // A named coordinate system is a reference object, once asked for.
    let named = text.replacen("AXIS2_PLACEMENT_3D('',", "AXIS2_PLACEMENT_3D('CS1',", 1);
    assert_eq!(names(&named, &o).len(), 2);
    let aids = ReadOptions {
        coordinate_systems: Some(20.0),
        ..o.clone()
    };
    let n = read_step("File", &named, &aids).unwrap().0;
    let aid = n.parts().into_iter().find(|p| p.aid.is_some()).unwrap();
    assert_eq!(
        (aid.name.as_str(), aid.aid.as_ref().unwrap().size),
        ("CS1", 20.0)
    );
    // A body made a surface model goes when surfaces are not wanted.
    let at = text.find("MANIFOLD_SOLID_BREP('',").unwrap();
    let end = at + text[at..].find(')').unwrap();
    let shell = &text[at + "MANIFOLD_SOLID_BREP('',".len()..end];
    let surface = format!(
        "{}SHELL_BASED_SURFACE_MODEL('',({shell}){}",
        &text[..at],
        &text[end..]
    );
    assert_eq!(names(&surface, &o).len(), 2);
    let solid_only = ReadOptions {
        surfaces: false,
        ..o
    };
    assert_eq!(names(&surface, &solid_only).len(), 1);
}
