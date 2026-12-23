//! Trades and subtrades (T7.8, ADR-0107; spec FLU-016, PART-037): which trade a function,
//! part or mounting panel belongs to, the default a new function takes, and the choice a
//! part of several fluid trades asks for when it is placed.

use crate::command::Change;
use crate::format::Choice;
use crate::object::{Document, Object, ObjectId};
use crate::page::PageType;
use crate::value::{Lang, Value};

/// A function's trade, the catalogue's code (FLU-016).
pub const KEY: &str = "trade";
/// A function's subtrade: free text in the project's languages, such as "Water cooling" under cooling (FLU-016).
pub const SUBTRADE_KEY: &str = "subtrade";
/// A page's trade, the default of what is placed on it (FLU-015).
pub const PAGE_KEY: &str = "trade";

crate::format::choice_enum!(
    /// The trades (FLU-016).
    Trade {
        ElectricalEngineering = 1 => "Electrical engineering",
        FluidPower = 2 => "Fluid power",
        FluidPowerUndefined = 3 => "Fluid power (undefined)",
        Hydraulics = 4 => "Hydraulics",
        Pneumatics = 5 => "Pneumatics",
        Cooling = 6 => "Cooling",
        Lubrication = 7 => "Lubrication",
        CoolingLubricant = 8 => "Cooling lubricant",
        GasEngineering = 9 => "Gas engineering",
        ProcessEngineering = 10 => "Process engineering",
        Mechanics = 11 => "Mechanics",
        General = 12 => "General",
    }
);

impl serde::Serialize for Trade {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> serde::Deserialize<'de> for Trade {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        Trade::ALL
            .iter()
            .copied()
            .find(|t| t.name() == name)
            .ok_or_else(|| serde::de::Error::custom(format!("no trade named {name:?}")))
    }
}

/// The specific fluid trades: what a fluid part and a fluid page choose from.
pub const FLUID: [Trade; 6] = [
    Trade::Hydraulics,
    Trade::Pneumatics,
    Trade::Cooling,
    Trade::Lubrication,
    Trade::CoolingLubricant,
    Trade::GasEngineering,
];

impl Trade {
    /// Fluid power, its undefined form and the specific fluid trades.
    pub fn is_fluid(self) -> bool {
        matches!(self, Trade::FluidPower | Trade::FluidPowerUndefined) || FLUID.contains(&self)
    }

    /// Whether a filter for `self` takes in `other` (FLU-016): fluid power takes in every
    /// fluid trade, any trade itself.
    pub fn includes(self, other: Trade) -> bool {
        self == other || (self == Trade::FluidPower && other.is_fluid())
    }

    /// The part property flagging this trade (PART-037); general has none.
    pub fn part_key(self) -> Option<&'static str> {
        Some(match self {
            Trade::ElectricalEngineering => "part.trade_electrical_engineering",
            Trade::FluidPower => "part.trade_fluid_power",
            Trade::FluidPowerUndefined => "part.trade_fluid_power_undefined",
            Trade::Hydraulics => "part.trade_hydraulics",
            Trade::Pneumatics => "part.trade_pneumatics",
            Trade::Cooling => "part.trade_cooling",
            Trade::Lubrication => "part.trade_lubrication",
            Trade::CoolingLubricant => "part.trade_cooling_lubricant",
            Trade::GasEngineering => "part.trade_gas_engineering",
            Trade::ProcessEngineering => "part.trade_process_engineering",
            Trade::Mechanics => "part.trade_mechanics",
            Trade::General => return None,
        })
    }
}

fn stored(o: &Object, key: &str) -> Option<Trade> {
    let code = o.get(key).and_then(Value::as_int)?;
    Trade::ALL.iter().copied().find(|t| t.code() == code)
}

/// The trade of function `o` (FLU-016): its own, else its definition's discipline (fluid
/// power undefined for fluid definitions), else electrical engineering.
pub fn of(o: &Object) -> Trade {
    stored(o, KEY).unwrap_or_else(|| of_definition(crate::function::Function(o).definition_key()))
}

/// The trade a definition's discipline gives (FLU-016).
pub fn of_definition(key: &str) -> Trade {
    match key.split('/').next().unwrap_or("") {
        "fluid_power" => Trade::FluidPowerUndefined,
        "process_engineering" => Trade::ProcessEngineering,
        "mechanics" => Trade::Mechanics,
        _ => Trade::ElectricalEngineering,
    }
}

/// The trade of page `p`, if it names one (FLU-015).
pub fn of_page(p: &Object) -> Option<Trade> {
    stored(p, PAGE_KEY)
}

/// The trade a new function of definition `definition` takes on page `page` (FLU-016): for
/// a fluid definition, or a general one on a fluid page, `chosen` (what its part is for),
/// else the page's fluid trade, else that of the fluid function inserted last, else fluid
/// power (undefined). None for other definitions, which read as their discipline's: on any
/// other page a general one is electrical engineering.
pub fn for_new(
    doc: &Document,
    definition: &str,
    page: Option<ObjectId>,
    chosen: Option<Trade>,
) -> Option<Trade> {
    let page = page.and_then(|p| doc.get(p));
    let fluid = of_definition(definition) == Trade::FluidPowerUndefined
        || (definition.starts_with("general/")
            && page.is_some_and(|p| is_fluid_page(crate::page::PageRef(p).page_type())));
    if !fluid {
        return None;
    }
    Some(
        chosen
            .or_else(|| page.and_then(of_page))
            .filter(|t| t.is_fluid())
            .or_else(|| last_inserted(doc))
            .unwrap_or(Trade::FluidPowerUndefined),
    )
}

/// The trade of the fluid function inserted last (FLU-016, FLU-019), when it has a specific
/// one. Object ids grow with their creation, so the highest is the last.
fn last_inserted(doc: &Document) -> Option<Trade> {
    doc.of_class(crate::function::CLASS)
        .filter_map(|o| Some((o.id, stored(o, KEY).filter(|t| FLUID.contains(t))?)))
        .max_by_key(|(id, _)| *id)
        .map(|(_, t)| t)
}

/// The changes to the trade of placed function `o` when it takes definition `definition`
/// instead (FLU-016): a stored trade that the new definition contradicts goes, and a fluid
/// definition gets one as a new function does.
pub fn on_new_definition(doc: &Document, o: &Object, definition: &str) -> Vec<Change> {
    let new = for_new(doc, definition, o.parent, None);
    let now = stored(o, KEY);
    let fits = match new {
        Some(_) => now.is_some_and(Trade::is_fluid),
        None => !now.is_some_and(Trade::is_fluid),
    };
    if fits {
        return Vec::new();
    }
    vec![Change::SetProp {
        id: o.id,
        key: KEY.into(),
        slot: 0,
        value: new.map(|t| Value::Int(t.code())),
    }]
}

/// The fluid definition an electrical device box, device connection point, PLC box or PLC
/// connection point takes on a fluid page (FLU-025, FLU-026): the fluid power definition of
/// the same report role and point count, its group's general one first. None for other
/// definitions.
pub fn fluid_counterpart(key: &str) -> Option<String> {
    use crate::function_definitions::ReportRole as R;
    let lib = crate::function_definitions::library();
    let d = lib.get(key)?;
    if key.starts_with("fluid_power/")
        || !matches!(
            d.report,
            R::DeviceBox | R::DeviceConnectionPoint | R::PlcBox | R::PlcPoint
        )
    {
        return None;
    }
    let n = d.point_count();
    lib.definitions
        .iter()
        .filter(|f| {
            f.key.starts_with("fluid_power/")
                && f.report == d.report
                && f.point_count() == n
                && !f.deprecated
        })
        // The general one of the first group, else the first.
        .min_by_key(|f| !f.general)
        .map(|f| f.key.clone())
}

/// The subtrades to choose from for trade `t` (FLU-016), in language `lang`: those the
/// project's functions of the trade have, and those its parts give it.
pub fn subtrades(doc: &Document, t: Trade, lang: &Lang) -> Vec<String> {
    let text = |o: &Object, key: &str| {
        let text = o.get(key)?.as_ml()?.get(lang, lang)?.trim().to_string();
        (!text.is_empty()).then_some(text)
    };
    let functions = doc
        .of_class(crate::function::CLASS)
        .filter(|o| of(o) == t)
        .filter_map(|o| text(o, SUBTRADE_KEY));
    let part_key = t
        .part_key()
        .map(|k| k.replacen("part.trade_", "part.subtrade_", 1));
    let parts = part_key
        .iter()
        .flat_map(|k| doc.of_class(crate::parts::CLASS).filter_map(|p| text(p, k)));
    functions
        .chain(parts)
        .collect::<std::collections::BTreeSet<String>>()
        .into_iter()
        .collect()
}

/// The trades part `part` is flagged with (PART-037).
pub fn of_part(part: &Object) -> Vec<Trade> {
    Trade::ALL
        .iter()
        .copied()
        .filter(|t| {
            t.part_key()
                .and_then(|k| part.get(k))
                .and_then(Value::as_bool)
                == Some(true)
        })
        .collect()
}

/// What placing part `part` asks (PART-037): with more than one fluid trade, those trades
/// and fluid power (undefined); none otherwise.
pub fn choices(part: &Object) -> Option<Vec<Trade>> {
    let fluid: Vec<Trade> = of_part(part)
        .into_iter()
        .filter(|t| FLUID.contains(t))
        .collect();
    (fluid.len() > 1).then(|| {
        let mut v = fluid;
        v.push(Trade::FluidPowerUndefined);
        v
    })
}

/// The changes giving `functions` trade `t` (PART-037: the choice applies to the device's
/// functions; FLU-016: a trade set for many at once).
pub fn set(functions: &[ObjectId], t: Trade) -> Vec<Change> {
    functions
        .iter()
        .map(|id| Change::set(*id, KEY, Value::Int(t.code())))
        .collect()
}

/// The changes giving the device of `functions` trade `t` (PART-037): its fluid and general
/// functions, never a solenoid or another electrical function of it (FLU-016). With
/// `media_code`, a DT after ISO 1219-2 takes the trade's media code and its next free item.
pub fn set_device(
    doc: &Document,
    functions: &[ObjectId],
    t: Trade,
    media_code: bool,
) -> Vec<Change> {
    use crate::identifier::Block;
    let fluid: Vec<&Object> = functions
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| {
            let d = crate::function::Function(o).definition_key();
            of_definition(d).is_fluid() || (d.starts_with("general/") && of(o).is_fluid())
        })
        .collect();
    let mut out = set(&fluid.iter().map(|o| o.id).collect::<Vec<_>>(), t);
    let retag = media_code
        && fluid.first().is_some_and(|o| {
            crate::fluid_tag::Parts::parse(o.text(Block::Device.key()))
                .is_some_and(|p| Some(p.media.as_str()) != crate::fluid_tag::media_code(t))
        });
    if retag && let Some(dt) = crate::fluid_tag::propose(doc, t) {
        // The whole device moves, its solenoids too: they share its DT.
        out.extend(
            functions
                .iter()
                .map(|id| Change::set(*id, Block::Device.key(), Value::Text(dt.clone()))),
        );
    }
    out
}

/// Whether page type `t` is a fluid page type (FLU-015).
pub fn is_fluid_page(t: PageType) -> bool {
    matches!(
        t,
        PageType::FluidSchematic | PageType::FluidFunctionOverview
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_two_fluid_trades_offers_both_and_undefined() {
        // PART-037 acceptance: hydraulics and pneumatics, plus fluid power (undefined).
        let mut part = Object::new(crate::parts::CLASS);
        for t in [
            Trade::Hydraulics,
            Trade::Pneumatics,
            Trade::ElectricalEngineering,
        ] {
            part.props
                .insert_raw(t.part_key().unwrap(), 0, Value::Bool(true));
        }
        assert_eq!(
            choices(&part).unwrap(),
            [
                Trade::Hydraulics,
                Trade::Pneumatics,
                Trade::FluidPowerUndefined
            ]
        );
        let mut one = Object::new(crate::parts::CLASS);
        one.props
            .insert_raw(Trade::Hydraulics.part_key().unwrap(), 0, Value::Bool(true));
        assert!(choices(&one).is_none(), "one fluid trade asks nothing");
        assert!(Trade::FluidPower.includes(Trade::Pneumatics));
        assert!(!Trade::Hydraulics.includes(Trade::Pneumatics));
        assert_eq!(
            of_definition("fluid_power/actuators_heater_heat_exchanger/cylinder/x/y"),
            Trade::FluidPowerUndefined
        );
        assert_eq!(
            of_definition("electrical_engineering/a/b/c/d"),
            Trade::ElectricalEngineering
        );
    }

    fn fluid_project() -> (crate::command::Session, ObjectId) {
        use crate::command::Session;
        use crate::props::{PropertyRegistry, class};
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &crate::symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(PageType::FluidSchematic.key().into()),
        );
        page.props
            .insert_raw(PAGE_KEY, 0, Value::Int(Trade::Hydraulics.code()));
        let page_id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, page_id)
    }

    #[test]
    fn a_hydraulic_cylinder_takes_the_page_trade_and_is_listed() {
        // FLU-014 acceptance: a fluid page accepts a hydraulic cylinder, which takes the
        // page's trade and is reported in the bill of materials.
        let (mut s, page) = fluid_project();
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.key
                    .starts_with("fluid_power/actuators_heater_heat_exchanger/cylinder/")
            })
            .unwrap()
            .key
            .clone();
        let c = crate::device_tag::Completion::default();
        let (cyl, ch) = crate::function::create(
            &s.doc,
            page,
            &key,
            &[(crate::identifier::Block::Device, "1A1".into())],
            &c,
        )
        .unwrap();
        s.commit("f", ch).unwrap();
        assert_eq!(of(s.doc.get(cyl).unwrap()), Trade::Hydraulics);
        let ch = crate::part_reference::set_rows(
            &s.doc,
            cyl,
            &[crate::part_reference::Row::new("CYL.1", "")],
        )
        .unwrap();
        s.commit("p", ch).unwrap();
        let listed: Vec<String> = crate::bom::entries(&s.doc, &c, &crate::bom::Include::default())
            .into_iter()
            .map(|e| e.number)
            .collect();
        assert!(listed.contains(&"CYL.1".to_string()), "{listed:?}");
    }

    #[test]
    fn an_electrical_symbol_on_a_fluid_page_is_a_pair_cross_reference() {
        // FLU-015 acceptance: a solenoid (a coil of the electrical library) placed on a
        // fluid power schematic takes the representation type pair cross-reference.
        let (mut s, page) = fluid_project();
        let sym = crate::component::symbol(&s.doc, crate::symbol_starter::NAME, 1).unwrap();
        let (id, ch) = crate::component::place(
            &s.doc,
            page,
            crate::symbol_starter::NAME,
            &sym,
            crate::symbol::VariantName::A,
            seized_geom::Point::new(40.0, 100.0),
            &Default::default(),
        )
        .unwrap();
        s.commit("place", ch).unwrap();
        let o = s.doc.get(id).unwrap();
        assert_eq!(
            crate::function::Function(o).representation(),
            crate::function::Representation::PairCrossReference
        );
        assert_eq!(of(o), Trade::ElectricalEngineering);
    }
}
