//! Which symbol a topology function shows (CAB-043, CAB-044, ADR-0265): the topology symbol
//! of its function definition, or else of its category, sized for its page's scale.

use crate::command::Change;
use crate::component::{LIBRARY_KEY, NUMBER_KEY, VARIANT_KEY};
use crate::object::{Document, ObjectId};
use crate::symbol::{Symbol, SymbolLibrary};
use crate::symbol_starter::topology as delivered;
use crate::value::Value;

/// The topology symbols one page can take: the project's own, and those of the delivered
/// library nearest its scale, which joins the project when the first of them is chosen.
pub struct Symbols {
    scale: f64,
    /// Library and symbol of the project's topology symbols, by library name.
    own: Vec<(String, std::rc::Rc<Symbol>)>,
    /// None when the project holds a library of its name.
    delivered: Option<SymbolLibrary>,
    /// A symbol of the delivered library was chosen.
    needed: bool,
}

/// How far a symbol sized for 1:`a` is from a page of 1:`b`: as a ratio, so that 1:20 is as
/// far from 1:10 as from 1:40.
fn distance(a: f64, b: f64) -> f64 {
    (a / b).ln().abs()
}

/// How well a symbol of definition `have` stands for a function of definition `want`; less
/// is better.
fn rank(have: &str, want: &str) -> Option<u8> {
    if have == want {
        Some(0)
    } else if delivered::category(have) == delivered::category(want) {
        Some(1)
    } else {
        (have == delivered::GENERAL_DEFINITION).then_some(2)
    }
}

impl Symbols {
    pub fn of(doc: &Document, page: ObjectId) -> Symbols {
        let scale = doc
            .get(page)
            .map_or(1.0, |p| crate::page::PageRef(p).scale());
        let mut own = Vec::new();
        let mut names = Vec::new();
        for lib in crate::project_symbols::libraries(doc) {
            own.extend(
                crate::project_symbols::topology_symbols(doc, lib.id)
                    .into_iter()
                    .map(|s| (lib.name.clone(), s)),
            );
            names.push(lib.name);
        }
        let nearest = delivered::SCALES
            .into_iter()
            .min_by(|a, b| {
                distance(f64::from(*a), scale).total_cmp(&distance(f64::from(*b), scale))
            })
            .expect("there are delivered scales");
        Symbols {
            scale,
            own,
            delivered: (!names.contains(&delivered::name(nearest)))
                .then(|| delivered::library(nearest)),
            needed: false,
        }
    }

    /// The symbol of a function of `definition`, as the values naming it: the one sized
    /// nearest the page's scale, then the one nearest the definition, then the project's.
    pub fn choose(&mut self, definition: &str) -> Option<[(&'static str, Value); 3]> {
        self.choose_among(definition, |_| true)
    }

    /// The symbol of a partial routing path running up or down (CAB-047).
    pub fn partial_path(&mut self, up: bool) -> Option<[(&'static str, Value); 3]> {
        let number = crate::connection_symbol::partial_path(up);
        self.choose_among(crate::routing::PARTIAL_PATH, |s| s.number == number)
    }

    fn choose_among(
        &mut self,
        definition: &str,
        fits: impl Fn(&Symbol) -> bool,
    ) -> Option<[(&'static str, Value); 3]> {
        let own = self.own.iter().map(|(l, s)| (l.as_str(), &**s, false));
        let delivered = self
            .delivered
            .iter()
            .flat_map(|l| l.symbols.values().map(|s| (l.name.as_str(), s, true)));
        let (library, symbol, delivered) = own
            .chain(delivered)
            .filter(|(_, s, _)| !s.prevent_placement && fits(s))
            .filter_map(|(l, s, new)| {
                let rank = rank(s.function.as_deref()?, definition)?;
                Some(((distance(s.topology?, self.scale), rank, new), (l, s, new)))
            })
            .min_by(|((a, ar, an), _), ((b, br, bn), _)| {
                a.total_cmp(b).then(ar.cmp(br)).then(an.cmp(bn))
            })?
            .1;
        self.needed |= delivered;
        Some([
            (LIBRARY_KEY, Value::Text(library.into())),
            (NUMBER_KEY, Value::Int(i64::from(symbol.number))),
            (
                VARIANT_KEY,
                Value::Text(symbol.default_variant(None).label().into()),
            ),
        ])
    }

    /// The changes adding the delivered library if a symbol of it was chosen.
    pub fn library_changes(self, doc: &Document) -> Result<Vec<Change>, String> {
        match self.delivered.filter(|_| self.needed) {
            Some(lib) => {
                let root =
                    crate::connection_symbol::root_of(doc).ok_or("the project has no root")?;
                Ok(crate::project_symbols::add(doc, root, &lib)?.1)
            }
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::component::SymbolRef;
    use crate::connection_symbol::{PARTIAL_PATH_DOWN, PARTIAL_PATH_UP};
    use crate::device_tag::Completion;
    use crate::function::{self, Function, Representation};
    use crate::identifier::Block;
    use crate::object::Object;
    use crate::props::{PropertyRegistry, class};
    use crate::symbol::VariantName;
    use seized_geom::Point;

    const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";

    /// A project with a page of type `t` and scale 1:`scale`.
    fn fixture(t: &str, scale: f64) -> (Session, ObjectId) {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        page.props.insert_raw("page_type", 0, Value::Text(t.into()));
        page.props.insert_raw("scale", 0, Value::Dec(scale));
        let id = page.id;
        let mut s = Session::new(crate::object::Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        (s, id)
    }

    fn function(s: &mut Session, key: &str, dt: &str) -> ObjectId {
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let tag = [(Block::Device, dt.to_string())];
        let (id, ch) = function::create(&s.doc, root, key, &tag, &Completion::default()).unwrap();
        s.commit("f", ch).unwrap();
        id
    }

    fn place(s: &mut Session, page: ObjectId, f: ObjectId, x: f64) -> ObjectId {
        let (t, ch) = crate::topology::new_topology_function(
            &s.doc,
            page,
            f,
            Point::new(x, 0.0),
            &Completion::default(),
        )
        .unwrap();
        s.commit("t", ch).unwrap();
        t
    }

    #[test]
    fn a_function_placed_as_topology_takes_the_symbol_of_its_category_and_scale() {
        // CAB-044 acceptance: a contactor becomes a topology function with the matching
        // symbol. CAB-043: sized for the page's scale.
        for (scale, library) in [
            (1.0, "Topology_1"),
            (10.0, "Topology_20"),
            (50.0, "Topology_50"),
            (200.0, "Topology_100"),
        ] {
            let (mut s, page) = fixture("topology", scale);
            let k1 = function(&mut s, COIL, "K1");
            let t = place(&mut s, page, k1, 0.0);
            let o = s.doc.get(t).unwrap();
            let r = SymbolRef::of(o).unwrap();
            assert_eq!(r.library, library);
            let symbol = crate::component::symbol(&s.doc, &r.library, r.number).unwrap();
            assert_eq!(
                delivered::category(symbol.function.as_deref().unwrap()),
                delivered::category(COIL)
            );
            assert_eq!(Function(o).definition_key(), COIL, "its own definition");
            // The next one finds the library in the project.
            let k2 = function(&mut s, COIL, "K2");
            place(&mut s, page, k2, 100.0);
            assert_eq!(crate::project_symbols::libraries(&s.doc).len(), 1);
        }
    }

    #[test]
    fn a_symbol_of_the_project_s_own_comes_first_and_a_strange_category_gets_the_general_one() {
        let (mut s, page) = fixture("topology", 50.0);
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let mut mine = SymbolLibrary::new("Mine", "");
        let mut coil = delivered::library(50)
            .symbols
            .into_values()
            .find(|x| {
                delivered::category(x.function.as_deref().unwrap()) == delivered::category(COIL)
            })
            .unwrap();
        coil.number = 7;
        mine.insert(coil).unwrap();
        let (_, ch) = crate::project_symbols::add(&s.doc, root, &mine).unwrap();
        s.commit("lib", ch).unwrap();
        let k1 = function(&mut s, COIL, "K1");
        let t = place(&mut s, page, k1, 0.0);
        let r = SymbolRef::of(s.doc.get(t).unwrap()).unwrap();
        assert_eq!((r.library.as_str(), r.number), ("Mine", 7));
        let mut symbols = Symbols::of(&s.doc, page);
        let general = symbols
            .choose("mechanics/enclosure_system/enclosure/enclosure/enclosure")
            .unwrap();
        assert_eq!(general[1].1, Value::Int(i64::from(delivered::GENERAL)));
        assert!(!symbols.library_changes(&s.doc).unwrap().is_empty());
    }

    #[test]
    fn a_topology_symbol_makes_a_topology_function_on_any_page() {
        // CAB-043: a symbol with a topology connection point gets type Topology on
        // insertion, here on a schematic; a schematic's function cannot take it.
        let (mut s, page) = fixture("multi_line", 1.0);
        let root = s.doc.of_class(class::PROJECT).next().unwrap().id;
        let lib = delivered::library(1);
        for l in [&lib, &crate::symbol_starter::library()] {
            let (_, ch) = crate::project_symbols::add(&s.doc, root, l).unwrap();
            s.commit("lib", ch).unwrap();
        }
        let c = Completion::default();
        let at = Point::new(40.0, 40.0);
        let symbol = &lib.symbols[&101];
        let (id, ch) =
            crate::component::place(&s.doc, page, &lib.name, symbol, VariantName::A, at, &c)
                .unwrap();
        s.commit("place", ch).unwrap();
        let o = s.doc.get(id).unwrap();
        assert_eq!(Function(o).representation(), Representation::Topology);
        assert!(crate::topology::is_topology_function(o));
        let coil = &crate::symbol_starter::library().symbols[&1];
        let (k, ch) = crate::component::place(
            &s.doc,
            page,
            crate::symbol_starter::NAME,
            coil,
            VariantName::A,
            Point::new(80.0, 80.0),
            &c,
        )
        .unwrap();
        s.commit("coil", ch).unwrap();
        let e = crate::component::swap_symbol(&s.doc, k, &lib.name, 101, false).unwrap_err();
        assert!(e.contains("topology symbol"), "{e}");
    }

    #[test]
    fn a_symbol_has_a_topology_connection_point_or_ordinary_ones() {
        // CAB-043.
        let mut coil = crate::symbol_starter::library().symbols[&1].clone();
        coil.topology = Some(1.0);
        assert!(matches!(
            coil.validate(),
            Err(crate::symbol::SymbolError::Topology(_))
        ));
        let mut general = delivered::library(1).symbols[&delivered::GENERAL].clone();
        general.topology = Some(0.0);
        assert!(general.validate().is_err(), "no page scale");
    }

    #[test]
    fn a_library_scaled_up_is_for_a_larger_page_scale() {
        // MD-016: how a library for 1:200 is made from the one for 1:100.
        let lib = delivered::library(100);
        let scaled = lib
            .scaled(
                "Topology_200",
                &crate::symbol::Scaling {
                    grid_mm: 200.0,
                    text_factor: 2,
                    round_to: None,
                },
            )
            .unwrap();
        assert!(scaled.symbols.values().all(|x| x.topology == Some(200.0)));
    }

    #[test]
    fn every_category_a_symbol_can_be_drawn_for_has_a_topology_symbol() {
        // CAB-043: the topology symbol per function category.
        let lib = delivered::library(1);
        let have: Vec<&str> = lib
            .symbols
            .values()
            .map(|x| delivered::category(x.function.as_deref().unwrap()))
            .collect();
        for d in &crate::function_definitions::library().definitions {
            if crate::symbol_starter::catalogue::shapes(d).is_some() {
                assert!(have.contains(&delivered::category(&d.key)), "{}", d.key);
            }
        }
    }

    #[test]
    fn a_partial_path_shows_its_direction() {
        // CAB-047, CAB-053: a symbol for up and one for down; the direction turns it.
        let (mut s, page) = fixture("topology", 50.0);
        let c = Completion::default();
        let at = Point::new(0.0, 0.0);
        let (_, ch) = crate::topology::new_routing_point(&s.doc, page, at, false, &[], &c).unwrap();
        s.commit("rp", ch).unwrap();
        let (id, ch) = crate::routing::next_partial_path(&s.doc, page, at, true, &c).unwrap();
        s.commit("up", ch).unwrap();
        let number = |s: &Session| SymbolRef::of(s.doc.get(id).unwrap()).unwrap().number;
        assert_eq!(number(&s), PARTIAL_PATH_UP);
        let down = Change::set(
            id,
            crate::routing::DIRECTION_KEY,
            Value::Int(crate::routing::DOWN),
        );
        s.commit("down", vec![down]).unwrap();
        let ch = crate::routing::turned_arrows(&s.doc).unwrap();
        s.commit_system("arrow", ch).unwrap();
        assert_eq!(number(&s), PARTIAL_PATH_DOWN);
        // The special library has both too.
        let special = crate::connection_symbol::library();
        for n in [PARTIAL_PATH_UP, PARTIAL_PATH_DOWN] {
            assert!(special.symbols[&n].topology.is_some());
        }
    }

    #[test]
    fn a_cable_line_on_a_topology_page_is_a_topology_cable() {
        // CAB-043: its definition and representation; a cable all the same.
        let (s, page) = fixture("topology", 1.0);
        let (a, b) = (Point::new(0.0, 0.0), Point::new(0.0, 20.0));
        let c = Completion::default();
        let (_, ch) = crate::cable::new_line(&s.doc, page, a, b, false, &c).unwrap();
        let Change::Insert(o) = &ch[0] else {
            panic!("the function comes first");
        };
        assert_eq!(Function(o).definition_key(), crate::cable::TOPOLOGY_CABLE);
        assert_eq!(Function(o).representation(), Representation::Topology);
        assert!(crate::cable::is_cable(o));
        assert!(!crate::topology::is_topology_function(o), "no target");
    }
}
