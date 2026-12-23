//! Formatting the selection with the values of the call (AUTO-051): connection graphics,
//! graphic elements, texts and component texts. StartInteraction starts them by name with
//! their values as its parameters. A value left out, empty or `?` stays as it is; `bylayer`
//! takes the layer's.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param, RESULT};
use seized_core::command::Change;
use seized_core::connection_data as cd;
use seized_core::format::{self, Choice};
use seized_core::layers::{LAYER_KEY, Layers, TextBox};
use seized_core::object::Object;
use seized_core::object::ObjectId;
use seized_core::props::class;
use seized_core::text::{self, Alignment, BoxRules};
use seized_core::value::Value;

use crate::action_params::{failed, invalid};
use crate::state::AppState;

/// What a call says about one value.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Given<T> {
    /// Nothing: it stays.
    Unchanged,
    /// The element's own value goes: its layer's (or the default) shows.
    ByLayer,
    Is(T),
}

impl<T> Given<T> {
    fn map<U>(self, f: impl FnOnce(T) -> U) -> Given<U> {
        match self {
            Given::Unchanged => Given::Unchanged,
            Given::ByLayer => Given::ByLayer,
            Given::Is(v) => Given::Is(f(v)),
        }
    }

    /// Sets `target` where a value or `bylayer` was given.
    fn put(self, target: &mut Option<T>) {
        match self {
            Given::Unchanged => {}
            Given::ByLayer => *target = None,
            Given::Is(v) => *target = Some(v),
        }
    }
}

/// Parameter `name` read by `parse`; `what` says what it takes when it does not read.
fn read<T>(
    c: &ActionContext,
    name: &str,
    what: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<Given<T>, ActionError> {
    match c.get(name).map(str::trim) {
        None | Some("" | "?") => Ok(Given::Unchanged),
        Some(v) if plain(v) == "bylayer" => Ok(Given::ByLayer),
        Some(v) => parse(v)
            .map(Given::Is)
            .ok_or_else(|| invalid(format!("{name} is {what}, not '{v}'"))),
    }
}

/// A name without case, blanks and dashes: `dash-dot` is "Dash dot".
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .flat_map(char::to_lowercase)
        .collect()
}

/// A length in mm, or with its unit.
fn length(c: &ActionContext, name: &str) -> Result<Given<f64>, ActionError> {
    read(c, name, "a length such as 2.5mm or 0.1inch", |v| {
        let (n, unit) = cd::parse_length(v)?;
        let mm = n * unit.map_or(Some(1.0), cd::LengthUnit::mm)?;
        (mm >= 0.0).then_some(mm)
    })
}

fn decimal(c: &ActionContext, name: &str) -> Result<Given<f64>, ActionError> {
    read(c, name, "a number", |v| v.parse().ok())
}

fn yes(c: &ActionContext, name: &str) -> Result<Given<bool>, ActionError> {
    read(c, name, "0 or 1", |v| match v {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    })
}

/// One of `T`'s choices by its code or its English name.
fn choice<T: Choice>(c: &ActionContext, name: &str) -> Result<Given<T>, ActionError> {
    let known: Vec<String> = T::ALL
        .iter()
        .map(|t| format!("{} ({})", t.code(), t.name()))
        .collect();
    read(c, name, &known.join(", "), |v| {
        T::ALL
            .iter()
            .copied()
            .find(|t| t.code().to_string() == v || plain(t.name()) == plain(v))
    })
}

/// A colour of the palette by its number or one of the names.
fn color(c: &ActionContext) -> Result<Given<i64>, ActionError> {
    const NAMES: [(&str, i64); 10] = [
        ("red", 1),
        ("yellow", 2),
        ("green", 3),
        ("cyan", 4),
        ("blue", 5),
        ("magenta", 6),
        ("black", 7),
        ("white", 7),
        ("darkgray", 8),
        ("lightgray", 9),
    ];
    read(c, "color", "a colour number from 0 to 255 or a name", |v| {
        NAMES
            .iter()
            .find(|(n, _)| *n == plain(v))
            .map(|(_, k)| *k)
            .or_else(|| v.parse().ok().filter(|n| (0..=255).contains(n)))
    })
}

/// `none` 0, or the box's fixed sides: `width`, `height`, `both`.
fn fixed(c: &ActionContext) -> Result<Given<(bool, bool)>, ActionError> {
    read(c, "adjustframe", "none, width, height or both", |v| {
        Some(match plain(v).as_str() {
            "none" => (false, false),
            "width" => (true, false),
            "height" => (false, true),
            "both" => (true, true),
            _ => return None,
        })
    })
}

type Values = Vec<(&'static str, Given<Value>)>;

fn visibility(c: &ActionContext) -> Result<Given<Value>, ActionError> {
    Ok(yes(c, "visible")?.map(|on| {
        Value::Int(
            if on {
                format::Visibility::Visible
            } else {
                format::Visibility::Invisible
            }
            .code(),
        )
    }))
}

impl AppState {
    /// The layer a call names, by number or name.
    fn layer_given(&self, c: &ActionContext) -> Result<Given<Value>, ActionError> {
        let layers = self.session().map(|s| Layers::of(&s.doc));
        read(c, "layer", "a layer of the project", |v| {
            let layers = layers.as_ref()?;
            v.parse()
                .ok()
                .and_then(|n| layers.get(n))
                .or_else(|| layers.by_name(v))
                .map(|l| Value::Int(l.id))
        })
    }

    /// The selected elements `takes` accepts, changed by `change` in one step; `result` is
    /// how many there are.
    fn format_selection(
        &mut self,
        c: &mut ActionContext,
        label: &str,
        takes: impl Fn(&Object) -> bool,
        change: impl Fn(&Object) -> Vec<Change>,
    ) -> Result<(), ActionError> {
        let nothing = || failed("Select the elements to format first".into());
        let page = self.element_selection.page.ok_or_else(nothing)?;
        let doc = &self.session().ok_or_else(nothing)?.doc;
        let chosen: Vec<&Object> = self
            .element_selection
            .ids
            .iter()
            .filter_map(|id: &ObjectId| doc.get(*id))
            .filter(|o| takes(o))
            .collect();
        if chosen.is_empty() {
            return Err(nothing());
        }
        let changes: Vec<Change> = chosen.iter().flat_map(|o| change(o)).collect();
        c.set(RESULT, chosen.len().to_string());
        let label = self.i18n.tr(label).to_string();
        self.commit_on_page(page, label, changes).map_err(failed)
    }

    /// Texts, lines and shapes, and definition points: plain properties of the element.
    fn format_action(&mut self, id: &str, c: &mut ActionContext) -> Result<(), ActionError> {
        let line = |keys: [&'static str; 4]| -> Result<Values, ActionError> {
            Ok(vec![
                (keys[0], length(c, "width")?.map(Value::Coord)),
                (keys[1], color(c)?.map(Value::Int)),
                (
                    keys[2],
                    choice::<format::LineType>(c, "type")?.map(|t| Value::Int(t.code())),
                ),
                (keys[3], length(c, "patternlength")?.map(Value::Coord)),
            ])
        };
        let (values, takes): (Values, fn(&Object) -> bool) = match id {
            "FormatConnections" => (
                line([cd::FORMAT[2], cd::FORMAT[1], cd::FORMAT[3], cd::FORMAT[4]])?,
                |o| {
                    [
                        seized_core::definition_point::CLASS,
                        seized_core::potential::CLASS,
                        seized_core::net::CLASS,
                    ]
                    .contains(&o.class.as_str())
                },
            ),
            "FormatGraphics" => {
                let mut v = line([
                    seized_core::graphics::LINE_THICKNESS_KEY,
                    format::COLOR_KEY,
                    format::LINE_TYPE_KEY,
                    format::PATTERN_LENGTH_KEY,
                ])?;
                v.push((
                    format::LINE_END_KEY,
                    choice::<format::LineEnd>(c, "lineendstyle")?.map(|e| Value::Int(e.code())),
                ));
                v.push((format::VISIBILITY_KEY, visibility(c)?));
                v.push((
                    format::FILL_KEY,
                    choice::<format::Fill>(c, "filled")?.map(|f| Value::Int(f.code())),
                ));
                v.push((LAYER_KEY, self.layer_given(c)?));
                (v, |o| o.class == class::GRAPHICAL_ELEMENT)
            }
            _ => {
                let fixed = fixed(c)?;
                let v = vec![
                    (text::SIZE_KEY, length(c, "height")?.map(Value::Coord)),
                    (format::COLOR_KEY, color(c)?.map(Value::Int)),
                    (
                        text::ALIGNMENT_KEY,
                        choice::<Alignment>(c, "justification")?.map(|a| Value::Int(a.code())),
                    ),
                    (text::ANGLE_KEY, decimal(c, "angle")?.map(Value::Dec)),
                    (
                        text::FONT_KEY,
                        read(c, "font", "a font slot from 1 to 10", |v| {
                            v.parse()
                                .ok()
                                .filter(|n| (1..=text::FONT_SLOTS).contains(n))
                        })?
                        .map(Value::Int),
                    ),
                    (format::VISIBILITY_KEY, visibility(c)?),
                    (text::BOLD_KEY, yes(c, "bold")?.map(Value::Bool)),
                    (text::ITALIC_KEY, yes(c, "italic")?.map(Value::Bool)),
                    (text::UNDERLINE_KEY, yes(c, "underline")?.map(Value::Bool)),
                    (
                        text::TEXT_BOX_KEY,
                        choice::<TextBox>(c, "showtextbox")?.map(|b| Value::Int(b.code())),
                    ),
                    (
                        text::BOX_ACTIVE_KEY,
                        yes(c, "setframeactive")?.map(Value::Bool),
                    ),
                    (
                        text::BOX_WIDTH_KEY,
                        length(c, "framewidth")?.map(Value::Coord),
                    ),
                    (
                        text::BOX_HEIGHT_KEY,
                        length(c, "frameheight")?.map(Value::Coord),
                    ),
                    (text::WIDTH_FIXED_KEY, fixed.map(|f| Value::Bool(f.0))),
                    (text::HEIGHT_FIXED_KEY, fixed.map(|f| Value::Bool(f.1))),
                    (
                        text::ROW_SPACING_KEY,
                        decimal(c, "linespacing")?.map(Value::Dec),
                    ),
                    (LAYER_KEY, self.layer_given(c)?),
                    (
                        text::NO_TRANSLATE_KEY,
                        yes(c, "donttranslate")?.map(Value::Bool),
                    ),
                    (
                        text::ONE_LANGUAGE_KEY,
                        read(c, "language", "all or variable", |v| match v {
                            "all" => Some(Value::Bool(false)),
                            "variable" => Some(Value::Bool(true)),
                            _ => None,
                        })?,
                    ),
                ];
                (v, |o| o.class == class::TEXT)
            }
        };
        self.format_selection(c, "Assign format", takes, |o| {
            values
                .iter()
                .filter_map(|(key, given)| {
                    let mut value = o.get(key).cloned();
                    given.clone().put(&mut value);
                    (o.get(key) != value.as_ref()).then(|| Change::SetProp {
                        id: o.id,
                        key: (*key).into(),
                        slot: 0,
                        value,
                    })
                })
                .collect()
        })
    }

    /// The placed property texts of the selected components: every one, or the one
    /// `propertyId` and `propertyIndex` name. The arrangement becomes the component's own.
    fn format_component_texts(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let only = crate::action_params::given(c, "propertyId").map(str::to_string);
        let slot: u16 = crate::action_params::number(c, "propertyIndex")?.unwrap_or(0);
        let height = length(c, "height")?;
        let align = choice::<Alignment>(c, "justification")?;
        let angle = decimal(c, "angle")?;
        let visible = yes(c, "visible")?;
        let text_box = choice::<TextBox>(c, "showtextbox")?;
        let frame = yes(c, "setframeactive")?;
        let (width, box_height) = (length(c, "framewidth")?, length(c, "frameheight")?);
        let fixed = fixed(c)?;
        let row = decimal(c, "linespacing")?;
        let paragraph = length(c, "paragraphspacing")?;
        let leader = yes(c, "leaderline")?;
        // `all` one under the other, `horizontal` side by side, `variable`, or a language.
        let language = read(
            c,
            "language",
            "all, horizontal, variable or a language",
            |v| Some(v.to_string()),
        )?;
        let session = self
            .session()
            .ok_or_else(|| failed("No project is open".into()))?;
        let doc = session.doc.clone();
        self.format_selection(
            c,
            "Assign format",
            |o| seized_core::component::arrangements(&doc, o).is_some(),
            |o| {
                let Some(a) = seized_core::component::arrangements(&doc, o) else {
                    return Vec::new();
                };
                let mut own = a.shown.clone();
                for p in own.properties.iter_mut().filter(|p| {
                    only.as_ref()
                        .is_none_or(|k| *k == p.property && slot == p.slot)
                }) {
                    height.put(&mut p.size);
                    if let Given::Is(a) = align {
                        p.align = a.code();
                    }
                    match angle {
                        Given::Is(a) => p.angle = a,
                        Given::ByLayer => p.angle = 0.0,
                        Given::Unchanged => {}
                    }
                    match visible {
                        Given::Is(on) => p.visible = on,
                        Given::ByLayer => p.visible = true,
                        Given::Unchanged => {}
                    }
                    text_box.map(Choice::code).put(&mut p.text_box);
                    row.put(&mut p.row_spacing);
                    if let Given::Is(mm) = paragraph {
                        p.paragraph_spacing = mm;
                    }
                    if let Given::Is(on) = leader {
                        p.leader = on;
                    }
                    if let Given::Is(l) = &language {
                        p.languages_horizontal = l == "horizontal";
                        p.language = match l.as_str() {
                            "all" | "horizontal" => String::new(),
                            other => other.to_string(),
                        };
                    }
                    if frame == Given::Is(false) {
                        p.align_box = None;
                    } else if frame == Given::Is(true) || p.align_box.is_some() {
                        let b = p.align_box.get_or_insert_with(BoxRules::default);
                        if let Given::Is(mm) = width {
                            b.width = mm;
                        }
                        if let Given::Is(mm) = box_height {
                            b.height = mm;
                        }
                        if let Given::Is((w, h)) = fixed {
                            (b.width_fixed, b.height_fixed) = (w, h);
                        }
                    }
                }
                if own == a.shown {
                    return Vec::new();
                }
                seized_core::component::choice_changes(
                    o,
                    &seized_core::component::ArrangementChoice::Own,
                    &own,
                )
            },
        )
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const WIDTH: Param = Param::optional("width", "The line thickness: 0.35mm, 0.01inch", "?");
    const COLOR: Param = Param::optional(
        "color",
        "The colour by its palette number, or black, red, yellow, green, cyan, blue, magenta, white, light gray, dark gray",
        "?",
    );
    const TYPE: Param = Param::optional(
        "type",
        "The line type: solid, dashed, dotted, dash-dot, dash-dot-dot, long dash, or its code",
        "?",
    );
    const PATTERN: Param = Param::optional("patternlength", "The line's pattern length", "?");
    const VISIBLE: Param = Param::optional("visible", "1 shown, 0 hidden", "?");
    const LAYER: Param = Param::optional("layer", "The layer, by its number or name", "?");
    const HEIGHT: Param = Param::optional("height", "The font size: 3.5mm", "?");
    const JUSTIFICATION: Param = Param::optional(
        "justification",
        "The alignment: Lower left, Basis left, Middle left, Upper left, … centre, … right, or its code from 0 to 11",
        "?",
    );
    const ANGLE: Param = Param::optional("angle", "The angle in degrees", "?");
    const TEXT_BOX: Param = Param::optional("showtextbox", "none, rectangle, ellipse or oval", "?");
    const FRAME: Param = Param::optional("setframeactive", "1 uses the alignment box", "?");
    const FRAME_WIDTH: Param = Param::optional("framewidth", "The alignment box's width", "?");
    const FRAME_HEIGHT: Param = Param::optional("frameheight", "The alignment box's height", "?");
    const ADJUST: Param = Param::optional(
        "adjustframe",
        "What of the text the alignment box fixes: none, width, height or both",
        "?",
    );
    const ROW: Param = Param::optional("linespacing", "The row spacing, 1 for single", "?");
    const TEXTS: &[Param] = &[
        Param::optional(
            "language",
            "all, or variable for the project's variable language",
            "?",
        ),
        HEIGHT,
        COLOR,
        JUSTIFICATION,
        ANGLE,
        Param::optional("font", "The font slot, 1 to 10", "?"),
        VISIBLE,
        Param::optional("bold", "1 or 0", "?"),
        Param::optional("italic", "1 or 0", "?"),
        Param::optional("underline", "1 or 0", "?"),
        TEXT_BOX,
        FRAME,
        FRAME_WIDTH,
        FRAME_HEIGHT,
        ADJUST,
        ROW,
        LAYER,
        Param::optional("donttranslate", "1 leaves the text out of translation", "?"),
    ];
    const GRAPHICS: &[Param] = &[
        WIDTH,
        COLOR,
        TYPE,
        PATTERN,
        Param::optional(
            "lineendstyle",
            "None, Arrow at the end, …, or its code",
            "?",
        ),
        VISIBLE,
        Param::optional("filled", "No fill, Single colour, …, or its code", "?"),
        LAYER,
    ];
    for (id, label, description, params) in [
        (
            "FormatConnections",
            "Format connections",
            "Give the selected definition points a line format; ? or nothing leaves a value, bylayer clears it",
            &[WIDTH, COLOR, TYPE, PATTERN] as &[Param],
        ),
        (
            "FormatGraphics",
            "Format graphics",
            "Give the selected lines and shapes a format; ? or nothing leaves a value, bylayer clears it",
            GRAPHICS,
        ),
        (
            "FormatText",
            "Format texts",
            "Give the selected texts a format; ? or nothing leaves a value, bylayer clears it",
            TEXTS,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description).params(params),
            move |s: &mut AppState, c| s.format_action(id, c),
        );
        r.enabled_when(id, |s| s.can_edit());
    }
    const COMPONENT: &[Param] = &[
        Param::optional(
            "propertyId",
            "Only this property's text; every one without",
            "",
        ),
        Param::optional("propertyIndex", "With propertyId: its index", "0"),
        Param::optional(
            "language",
            "all under each other, horizontal for side by side, variable, or a language such as en",
            "?",
        ),
        HEIGHT,
        JUSTIFICATION,
        ANGLE,
        VISIBLE,
        TEXT_BOX,
        FRAME,
        FRAME_WIDTH,
        FRAME_HEIGHT,
        ADJUST,
        ROW,
        Param::optional(
            "paragraphspacing",
            "The space to the texts docked to it",
            "?",
        ),
        Param::optional(
            "leaderline",
            "1 draws a line from the text to the component",
            "?",
        ),
    ];
    r.register(
        ActionDef::new(
            "FormatComponentTexts",
            "Format component texts",
            "Format the property texts of the selected components; ? or nothing leaves a value, bylayer clears it",
        )
        .params(COMPONENT),
        |s: &mut AppState, c| s.format_component_texts(c),
    );
    r.enabled_when("FormatComponentTexts", |s| s.can_edit());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_geom::Point;

    fn start(s: &mut AppState, name: &str, pairs: &[(&str, &str)]) -> Result<(), ActionError> {
        let mut c: ActionContext = [("Name", name)]
            .iter()
            .chain(pairs)
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        s.run_action(Some(Channel::Script), "StartInteraction", &mut c)
    }

    fn select(s: &mut AppState, page: ObjectId, id: ObjectId) {
        s.element_selection.page = Some(page);
        s.element_selection.ids = [id].into_iter().collect();
    }

    #[test]
    fn an_interaction_formats_the_selected_texts() {
        // AUTO-051 acceptance: StartInteraction /Name:<text format> /height:10mm /color:3
        // /angle:-90 formats selected texts accordingly while leaving ? fields unchanged.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut o = Object::new(class::TEXT);
        o.parent = Some(page);
        o.props.insert_raw(text::BOLD_KEY, 0, Value::Bool(true));
        let id = o.id;
        s.commit_on_page(page, "text".into(), vec![Change::Insert(o)])
            .unwrap();
        let pairs = [
            ("height", "10mm"),
            ("color", "3"),
            ("angle", "-90"),
            ("bold", "?"),
            ("justification", "Middle centre"),
        ];
        assert!(start(&mut s, "FormatText", &pairs).is_err(), "no selection");
        select(&mut s, page, id);
        start(&mut s, "FormatText", &pairs).unwrap();
        let text =
            |s: &AppState, k: &str| s.session().unwrap().doc.get(id).unwrap().get(k).cloned();
        assert_eq!(text(&s, text::SIZE_KEY), Some(Value::Coord(10.0)));
        assert_eq!(text(&s, format::COLOR_KEY), Some(Value::Int(3)));
        assert_eq!(text(&s, text::ANGLE_KEY), Some(Value::Dec(-90.0)));
        assert_eq!(text(&s, text::ALIGNMENT_KEY), Some(Value::Int(6)));
        assert_eq!(text(&s, text::BOLD_KEY), Some(Value::Bool(true)));
        // An inch is 25.4 mm; bylayer clears; a wrong value names the parameter.
        start(&mut s, "FormatText/height:1inch", &[("color", "bylayer")]).unwrap();
        assert_eq!(text(&s, text::SIZE_KEY), Some(Value::Coord(25.4)));
        assert_eq!(text(&s, format::COLOR_KEY), None);
        assert!(start(&mut s, "FormatText", &[("color", "mauve")]).is_err());
        assert!(
            start(&mut s, "FormatGraphics", &[("color", "red")]).is_err(),
            "a text is no graphic element"
        );
    }

    #[test]
    fn component_texts_are_formatted_one_or_all() {
        // AUTO-051: propertyId restricts it to one placed property.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let id = s
            .place_symbol(
                page,
                Point::new(40.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        select(&mut s, page, id);
        let shown = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            seized_core::component::arrangements(doc, doc.get(id).unwrap())
                .unwrap()
                .shown
                .properties
        };
        let first = shown(&s)[0].clone();
        assert!(shown(&s).len() > 1);
        start(
            &mut s,
            "FormatComponentTexts",
            &[
                ("propertyId", &first.property),
                ("propertyIndex", &first.slot.to_string()),
                ("height", "5mm"),
                ("visible", "0"),
            ],
        )
        .unwrap();
        let now = shown(&s);
        assert_eq!((now[0].size, now[0].visible), (Some(5.0), false));
        assert!(now[1..].iter().all(|p| p.size.is_none()));
        start(&mut s, "FormatComponentTexts", &[("height", "2mm")]).unwrap();
        assert!(shown(&s).iter().all(|p| p.size == Some(2.0)));
    }

    #[test]
    fn definition_points_and_lines_take_a_line_format() {
        // AUTO-051: connection graphics and graphic elements.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut point = Object::new(seized_core::definition_point::CLASS);
        point.parent = Some(page);
        let mut line = Object::new(class::GRAPHICAL_ELEMENT);
        line.parent = Some(page);
        let (p, l) = (point.id, line.id);
        s.commit_on_page(
            page,
            "elements".into(),
            vec![Change::Insert(point), Change::Insert(line)],
        )
        .unwrap();
        let pairs = [("width", "0.7"), ("color", "blue"), ("type", "dash-dot")];
        let get = |s: &AppState, id: ObjectId, k: &str| {
            s.session().unwrap().doc.get(id).unwrap().get(k).cloned()
        };
        select(&mut s, page, p);
        start(&mut s, "FormatConnections", &pairs).unwrap();
        assert_eq!(get(&s, p, cd::FORMAT[2]), Some(Value::Coord(0.7)));
        assert_eq!(get(&s, p, cd::FORMAT[1]), Some(Value::Int(5)));
        assert_eq!(get(&s, p, cd::FORMAT[3]), Some(Value::Int(3)));
        select(&mut s, page, l);
        start(&mut s, "FormatGraphics", &pairs).unwrap();
        assert_eq!(get(&s, l, format::COLOR_KEY), Some(Value::Int(5)));
        assert_eq!(get(&s, l, format::LINE_TYPE_KEY), Some(Value::Int(3)));
    }
}
