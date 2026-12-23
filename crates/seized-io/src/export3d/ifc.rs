//! The IFC writer (P3D-047, ADR-0246): IFC 2x3, 4 and 4.3 from the same elements. The layout
//! space is a building on a site of the project; the enclosures stand in it and hold what is
//! mounted in them.

use std::fmt::Write as _;

use seized_core::export3d::Solid;
use seized_core::export3d::ifc::{Element, IfcObject, IfcValue, IfcVersion, ValueType, global_id};
use seized_core::object::ObjectId;

use super::{esc, n};

/// What an IFC file is written from.
pub struct Building<'a> {
    pub project: (ObjectId, &'a str),
    /// The layout space.
    pub space: (ObjectId, &'a str),
    pub elements: &'a [Element],
    pub version: IfcVersion,
    /// When the file is written, seconds since 1970 (UTC).
    pub at: i64,
}

/// The entity of `object` in `version` and its attributes after the tag.
fn entity(object: IfcObject, version: IfcVersion) -> (String, &'static str) {
    if version != IfcVersion::Ifc2x3 {
        // The predefined type stays open: nothing in the project says which it is.
        return (object.label().to_uppercase(), ",$");
    }
    let (name, rest) = match object {
        IfcObject::BuildingElementProxy => ("IFCBUILDINGELEMENTPROXY", ",.ELEMENT."),
        IfcObject::ElectricDistributionBoard => {
            ("IFCELECTRICDISTRIBUTIONPOINT", ",.CONTROLPANEL.,$")
        }
        IfcObject::ProtectiveDevice | IfcObject::SwitchingDevice => ("IFCFLOWCONTROLLER", ""),
        IfcObject::Controller | IfcObject::Sensor | IfcObject::Actuator => {
            ("IFCDISTRIBUTIONCONTROLELEMENT", ",$")
        }
        IfcObject::ElectricMotor | IfcObject::Transformer => ("IFCENERGYCONVERSIONDEVICE", ""),
        IfcObject::ElectricAppliance | IfcObject::Outlet => ("IFCFLOWTERMINAL", ""),
        IfcObject::JunctionBox => ("IFCFLOWFITTING", ""),
        IfcObject::CableCarrierSegment | IfcObject::CableSegment => ("IFCFLOWSEGMENT", ""),
        IfcObject::Member => ("IFCMEMBER", ""),
        IfcObject::Plate => ("IFCPLATE", ""),
    };
    (name.into(), rest)
}

/// The data section as it grows.
#[derive(Default)]
struct Data {
    text: String,
    last: usize,
}

impl Data {
    fn add(&mut self, entity: &str) -> usize {
        self.last += 1;
        let _ = writeln!(self.text, "#{}={entity};", self.last);
        self.last
    }

    /// The representation item of `s` and its type.
    fn geometry(&mut self, s: &Solid, version: IfcVersion) -> usize {
        if version == IfcVersion::Ifc2x3 {
            // It has no tessellated geometry, and a B-rep would claim that every model is
            // closed.
            let points: Vec<usize> = s
                .positions
                .iter()
                .map(|p| {
                    self.add(&format!(
                        "IFCCARTESIANPOINT(({},{},{}))",
                        n(p.x),
                        n(p.y),
                        n(p.z)
                    ))
                })
                .collect();
            let faces: Vec<usize> = s
                .triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| points[i as usize]);
                    let l = self.add(&format!("IFCPOLYLOOP((#{a},#{b},#{c}))"));
                    let bound = self.add(&format!("IFCFACEOUTERBOUND(#{l},.T.)"));
                    self.add(&format!("IFCFACE((#{bound}))"))
                })
                .collect();
            let set = self.add(&format!("IFCCONNECTEDFACESET({})", refs(&faces)));
            return self.add(&format!("IFCFACEBASEDSURFACEMODEL((#{set}))"));
        }
        let points: Vec<String> = s
            .positions
            .iter()
            .map(|p| format!("({},{},{})", n(p.x), n(p.y), n(p.z)))
            .collect();
        let tags = if version == IfcVersion::Ifc4x3 {
            ",$"
        } else {
            ""
        };
        let list = self.add(&format!(
            "IFCCARTESIANPOINTLIST3D(({}){tags})",
            points.join(",")
        ));
        let index: Vec<String> = s
            .triangles
            .iter()
            .map(|t| format!("({},{},{})", t[0] + 1, t[1] + 1, t[2] + 1))
            .collect();
        self.add(&format!(
            "IFCTRIANGULATEDFACESET(#{list},$,$,({}),$)",
            index.join(",")
        ))
    }

    fn property(&mut self, name: &str, v: &IfcValue) -> usize {
        let value = match v {
            IfcValue::Text(t, text) => format!("{}('{}')", t.names().0.to_uppercase(), esc(text)),
            IfcValue::Number(t, x) => format!("{}({})", t.names().0.to_uppercase(), n(*x)),
            IfcValue::Integer(i) => format!("{}({i})", ValueType::Integer.names().0.to_uppercase()),
            IfcValue::Boolean(b) => format!("IFCBOOLEAN({})", if *b { ".T." } else { ".F." }),
        };
        self.add(&format!(
            "IFCPROPERTYSINGLEVALUE('{}',$,{value},$)",
            esc(name)
        ))
    }
}

fn refs(ids: &[usize]) -> String {
    let ids: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
    format!("({})", ids.join(","))
}

/// The IFC file of a layout space (P3D-047).
pub fn ifc(b: &Building<'_>) -> String {
    let mut d = Data::default();
    // Who wrote it: required on every object by IFC 2x3.
    let person = d.add("IFCPERSON($,'Undefined',$,$,$,$,$,$)");
    let organization = d.add("IFCORGANIZATION($,'Undefined',$,$,$)");
    let user = d.add(&format!(
        "IFCPERSONANDORGANIZATION(#{person},#{organization},$)"
    ));
    let developer = d.add("IFCORGANIZATION($,'Seized Software',$,$,$)");
    let application = d.add(&format!(
        "IFCAPPLICATION(#{developer},'{}','Seized Schematic','SeizedSchematic')",
        env!("CARGO_PKG_VERSION")
    ));
    let owner = d.add(&format!(
        "IFCOWNERHISTORY(#{user},#{application},$,.NOCHANGE.,$,$,$,{})",
        b.at
    ));
    let units: Vec<usize> = [
        "LENGTHUNIT.,.MILLI.,.METRE",
        "MASSUNIT.,.KILO.,.GRAM",
        "PLANEANGLEUNIT.,$,.RADIAN",
        "ELECTRICVOLTAGEUNIT.,$,.VOLT",
        "ELECTRICCURRENTUNIT.,$,.AMPERE",
        "POWERUNIT.,$,.WATT",
    ]
    .iter()
    .map(|u| d.add(&format!("IFCSIUNIT(*,.{u}.)")))
    .collect();
    let units = d.add(&format!("IFCUNITASSIGNMENT({})", refs(&units)));
    let origin = d.add("IFCCARTESIANPOINT((0.,0.,0.))");
    let world = d.add(&format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"));
    let context = d.add(&format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{world},$)"
    ));
    let body = d.add(&format!(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{context},$,.MODEL_VIEW.,$)"
    ));
    let (project_id, project_name) = b.project;
    let (space_id, space_name) = b.space;
    let project = d.add(&format!(
        "IFCPROJECT('{}',#{owner},'{}',$,$,$,$,(#{context}),#{units})",
        global_id(project_id, ""),
        esc(project_name)
    ));
    let site_at = d.add(&format!("IFCLOCALPLACEMENT($,#{world})"));
    let site = d.add(&format!(
        "IFCSITE('{}',#{owner},'Site',$,$,#{site_at},$,$,.ELEMENT.,$,$,$,$,$)",
        global_id(space_id, "site")
    ));
    let building_at = d.add(&format!("IFCLOCALPLACEMENT(#{site_at},#{world})"));
    let building = d.add(&format!(
        "IFCBUILDING('{}',#{owner},'{}',$,$,#{building_at},$,$,.ELEMENT.,$,$,$)",
        global_id(space_id, ""),
        esc(space_name)
    ));
    // Each element's own number and placement; an enclosure comes before what is in it.
    let mut written: Vec<(usize, usize)> = Vec::new();
    for e in b.elements {
        let inside = e.inside.and_then(|k| written.get(k)).map(|w| w.1);
        let at = d.add(&format!(
            "IFCLOCALPLACEMENT(#{},#{world})",
            inside.unwrap_or(building_at)
        ));
        let shape = if e.solids.is_empty() {
            "$".to_string()
        } else {
            let items: Vec<usize> = e.solids.iter().map(|s| d.geometry(s, b.version)).collect();
            let kind = if b.version == IfcVersion::Ifc2x3 {
                "SurfaceModel"
            } else {
                "Tessellation"
            };
            let rep = d.add(&format!(
                "IFCSHAPEREPRESENTATION(#{body},'Body','{kind}',{})",
                refs(&items)
            ));
            let shape = d.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"));
            format!("#{shape}")
        };
        let (class, rest) = entity(e.object, b.version);
        let tag = if e.device_tag.is_empty() {
            "$".to_string()
        } else {
            format!("'{}'", esc(&e.device_tag))
        };
        let element = d.add(&format!(
            "{class}('{}',#{owner},'{}',$,$,#{at},{shape},{tag}{rest})",
            global_id(e.item, ""),
            esc(&e.name)
        ));
        written.push((element, at));
        for (set, properties) in &e.sets {
            let ids: Vec<usize> = properties
                .iter()
                .map(|(name, v)| d.property(name, v))
                .collect();
            let pset = d.add(&format!(
                "IFCPROPERTYSET('{}',#{owner},'{}',$,{})",
                global_id(e.item, &format!("set {set}")),
                esc(set),
                refs(&ids)
            ));
            d.add(&format!(
                "IFCRELDEFINESBYPROPERTIES('{}',#{owner},$,$,(#{element}),#{pset})",
                global_id(e.item, &format!("defines {set}"))
            ));
        }
    }
    for (parent, child, role) in [(project, site, "sites"), (site, building, "buildings")] {
        d.add(&format!(
            "IFCRELAGGREGATES('{}',#{owner},$,$,#{parent},(#{child}))",
            global_id(space_id, role)
        ));
    }
    let of = |parent: Option<usize>| -> Vec<usize> {
        b.elements
            .iter()
            .zip(&written)
            .filter(|(e, _)| e.inside == parent)
            .map(|(_, w)| w.0)
            .collect()
    };
    let free = of(None);
    if !free.is_empty() {
        d.add(&format!(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',#{owner},$,$,{},#{building})",
            global_id(space_id, "contains"),
            refs(&free)
        ));
    }
    for (k, e) in b.elements.iter().enumerate() {
        let parts = of(Some(k));
        if !parts.is_empty() {
            d.add(&format!(
                "IFCRELAGGREGATES('{}',#{owner},$,$,#{},{})",
                global_id(e.item, "parts"),
                written[k].0,
                refs(&parts)
            ));
        }
    }
    let schema = match b.version {
        IfcVersion::Ifc2x3 => "IFC2X3",
        IfcVersion::Ifc4 => "IFC4",
        IfcVersion::Ifc4x3 => "IFC4X3_ADD2",
    };
    let (y, mo, day, h, mi, s) = seized_core::datetime::utc(b.at);
    let at = format!("{y:04}-{mo:02}-{day:02}T{h:02}:{mi:02}:{s:02}");
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [notYetAssigned]'),'2;1');\n\
         FILE_NAME('{}.ifc','{at}',(''),(''),'Seized Schematic','Seized Schematic','');\n\
         FILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        esc(space_name),
        d.text
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::model3d::Model;
    use seized_geom::view3d::v3;

    fn element(object: IfcObject, inside: Option<usize>, drawn: bool) -> Element {
        let m = Model::cuboid(v3(0.0, 0.0, 0.0), v3(100.0, 50.0, 20.0));
        Element {
            object,
            item: ObjectId::new(),
            name: "Gehäuse".into(),
            device_tag: "K1".into(),
            solids: drawn
                .then(|| Solid {
                    positions: m.positions,
                    triangles: m.triangles,
                    ..Solid::default()
                })
                .into_iter()
                .collect(),
            inside,
            sets: vec![(
                "Own".into(),
                vec![
                    ("Height".into(), IfcValue::Number(ValueType::Length, 20.0)),
                    ("Safe".into(), IfcValue::Boolean(true)),
                    ("Count".into(), IfcValue::Integer(3)),
                    ("Maker".into(), IfcValue::Text(ValueType::Label, "Ä".into())),
                ],
            )],
        }
    }

    /// Every object class once in an enclosure, in every version. With `SEIZED_EXPORTS=dir` the
    /// files are kept, for an independent validator (ADR-0246).
    #[test]
    fn every_version_and_object() {
        for version in IfcVersion::ALL {
            let mut elements = vec![element(IfcObject::ElectricDistributionBoard, None, true)];
            elements.extend(IfcObject::ALL.map(|o| element(o, Some(0), true)));
            elements.push(element(IfcObject::BuildingElementProxy, None, false));
            let building = Building {
                project: (ObjectId::new(), "P"),
                space: (ObjectId::new(), "BR1"),
                elements: &elements,
                version,
                at: 1_766_500_000,
            };
            let text = ifc(&building);
            assert!(text.is_ascii());
            assert_eq!(text, ifc(&building), "the same ids in every export");
            // No GlobalId twice, all of 22 characters.
            let ids: Vec<&str> = text
                .lines()
                .filter_map(|l| l.split_once("('")?.1.split_once("',#").map(|x| x.0))
                .filter(|t| !t.contains(','))
                .collect();
            assert!(ids.len() > 3 * elements.len(), "{}", ids.len());
            assert!(ids.iter().all(|i| i.len() == 22), "{ids:?}");
            let unique: std::collections::HashSet<_> = ids.iter().collect();
            assert_eq!(unique.len(), ids.len());
            let shapes = text.matches("IFCSHAPEREPRESENTATION").count();
            assert_eq!(shapes, elements.len() - 1, "the last one has no geometry");
            if let Ok(dir) = std::env::var("SEIZED_EXPORTS") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("{version:?}.ifc")),
                    text,
                )
                .unwrap();
            }
        }
    }
}
