//! Work instructions as a PDF (HPRJ-068): each scenario on pages of its own, its name and
//! description, then its steps with their texts and pictures as the layout wants them.

use super::*;
use crate::output::measure;
use seized_core::harness_rich::{Line, Run};

/// How the steps lie on the paper.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// Width and height in mm.
    pub paper: (f64, f64),
    pub per_page: usize,
    /// The picture beside the text, not below it.
    pub beside: bool,
    /// An installed font; the built-in one when empty or not installed.
    pub font: String,
    /// The size of the texts in points; headings are larger.
    pub size: f64,
}

pub struct Scenario {
    pub name: String,
    pub text: Vec<Line>,
    pub steps: Vec<Step>,
}

pub struct Step {
    pub title: String,
    pub text: Vec<Line>,
    pub picture: Option<Picture>,
}

/// RGBA pixels, their width and height.
pub type Picture = (Vec<u8>, u32, u32);

const MARGIN: f64 = 15.0;
/// Between a text and its picture and between two steps.
const GAP: f64 = 4.0;
/// A picture lower than this shows nothing: its step takes a page of its own instead.
const LOWEST: f64 = 40.0;
/// Millimetres in a point.
const POINT: f64 = 25.4 / 72.0;
const LEADING: f64 = 1.4;
/// The part of the width a text beside its picture takes.
const TEXT_PART: f64 = 0.4;

/// A font face for one look of a text.
struct Face {
    font: OutputFont,
    /// No bold face was found: the text is drawn twice, a little apart.
    embolden: bool,
}

/// The faces of a font: upright and italic, each regular and bold.
struct Faces([Face; 4]);

impl Faces {
    fn load<R: Resources>(family: &str, builtin: &[Arc<Loaded>], res: &mut R) -> Faces {
        Faces(std::array::from_fn(|k| {
            let (bold, italic) = (k & 1 == 1, k & 2 == 2);
            let own = (!family.is_empty())
                .then(|| res.font(family, bold, italic))
                .flatten()
                .and_then(|f| Some((Arc::new(Loaded::new(&f)?), f.italic_face)));
            let italic_face = own.as_ref().is_some_and(|(_, i)| *i);
            Face {
                embolden: bold && own.is_none(),
                font: OutputFont {
                    chain: own
                        .into_iter()
                        .map(|(l, _)| l)
                        .chain(builtin.iter().cloned())
                        .collect(),
                    vertical: false,
                    italic_face,
                },
            }
        }))
    }

    fn of(&self, r: &Run) -> &Face {
        &self.0[usize::from(r.bold) + 2 * usize::from(r.italic)]
    }

    fn width(&self, r: &Run, em: f64) -> f64 {
        measure(&self.of(r).font.chain, &r.text, em).0
    }
}

/// A row of a wrapped text: its pieces and where each begins.
#[derive(Default)]
struct Row(Vec<(f64, Run)>);

/// What is drawn on a page, from the paper's lower left corner in mm.
enum Mark {
    Row { row: Row, at: Point, em: f64 },
    Picture { corners: [Point; 4], key: String },
}

/// The words of `line`, each with the space after it. One word may change its look inside.
fn words(line: &Line) -> Vec<Vec<Run>> {
    let mut out: Vec<Vec<Run>> = vec![Vec::new()];
    for r in &line.runs {
        for part in r.text.split_inclusive(' ') {
            let word = out.last_mut().expect("begun with one");
            word.push(Run {
                text: part.to_string(),
                ..r.clone()
            });
            if part.ends_with(' ') {
                out.push(Vec::new());
            }
        }
    }
    out
}

/// `line` broken into rows of at most `width`.
fn wrap(faces: &Faces, line: &Line, em: f64, width: f64) -> Vec<Row> {
    let indent = if line.item { em * 1.2 } else { 0.0 };
    let mut rows = vec![Row::default()];
    if line.item {
        let dot = Run {
            text: "•".into(),
            ..Run::default()
        };
        rows[0].0.push((em * 0.3, dot));
    }
    let mut x = indent;
    let put = |x: &mut f64, rows: &mut Vec<Row>, piece: Run| {
        let w = faces.width(&piece, em);
        let row = &mut rows.last_mut().expect("begun with one").0;
        // Pieces of one look stay one text, which a reader can search.
        match row.last_mut() {
            Some((_, last)) if *x > indent && same_look(last, &piece) => {
                last.text.push_str(&piece.text);
            }
            _ => row.push((*x, piece)),
        }
        *x += w;
    };
    for word in words(line) {
        let bare: f64 = word
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let mut r = r.clone();
                if k + 1 == word.len() {
                    r.text.truncate(r.text.trim_end().len());
                }
                faces.width(&r, em)
            })
            .sum();
        if x > indent && x + bare > width {
            rows.push(Row::default());
            x = indent;
        }
        if indent + bare <= width {
            for r in word {
                put(&mut x, &mut rows, r);
            }
            continue;
        }
        // Longer than a whole row, such as a path: broken where the row ends.
        for r in word {
            for c in r.text.chars() {
                let one = Run {
                    text: c.to_string(),
                    ..r.clone()
                };
                if x > indent && x + faces.width(&one, em) > width {
                    rows.push(Row::default());
                    x = indent;
                }
                put(&mut x, &mut rows, one);
            }
        }
    }
    rows
}

fn same_look(a: &Run, b: &Run) -> bool {
    (a.bold, a.italic, a.underline) == (b.bold, b.italic, b.underline)
}

fn heading(text: &str) -> Line {
    Line {
        item: false,
        runs: vec![Run {
            text: text.to_string(),
            bold: true,
            ..Run::default()
        }],
    }
}

/// The pages being filled.
struct Sheets {
    paper: (f64, f64),
    pages: Vec<Vec<Mark>>,
    /// How far down the last page is filled.
    y: f64,
}

impl Sheets {
    fn top(&self) -> f64 {
        self.paper.1 - MARGIN
    }

    fn next(&mut self) {
        self.pages.push(Vec::new());
        self.y = self.top();
    }

    fn mark(&mut self, m: Mark) {
        self.pages.last_mut().expect("a page is begun").push(m);
    }

    /// `rows` from where the page is filled on, over as many pages as they take.
    fn rows(&mut self, rows: Vec<(Row, f64)>) {
        for (row, em) in rows {
            if self.y - em * LEADING < MARGIN {
                self.next();
            }
            let at = pt(MARGIN, self.y);
            self.mark(Mark::Row { row, at, em });
            self.y -= em * LEADING;
        }
    }

    /// The picture `key` of `size` pixels as large as fits into the box from `at`, its upper
    /// left corner.
    fn picture(&mut self, key: String, size: (u32, u32), at: Point, room: (f64, f64)) {
        let (w, h) = (f64::from(size.0), f64::from(size.1));
        let k = (room.0 / w).min(room.1 / h);
        let (w, h) = (w * k, h * k);
        let corners = [
            pt(at.x, at.y - h),
            pt(at.x + w, at.y - h),
            pt(at.x + w, at.y),
            pt(at.x, at.y),
        ];
        self.mark(Mark::Picture { corners, key });
    }
}

fn height(rows: &[(Row, f64)]) -> f64 {
    rows.iter().map(|(_, em)| em * LEADING).sum()
}

/// Lays `scenarios` out; the pictures are known by the numbers of scenario and step.
fn pages(scenarios: &[Scenario], l: &Layout, faces: &Faces) -> Vec<Vec<Mark>> {
    let em = l.size * POINT;
    let full = l.paper.0 - 2.0 * MARGIN;
    let wrapped = |title: &str, large: f64, text: &[Line], width: f64| -> Vec<(Row, f64)> {
        let title = wrap(faces, &heading(title), em * large, width)
            .into_iter()
            .map(|r| (r, em * large));
        let text = text.iter().flat_map(|t| wrap(faces, t, em, width));
        title.chain(text.map(|r| (r, em))).collect()
    };
    let mut s = Sheets {
        paper: l.paper,
        pages: Vec::new(),
        y: 0.0,
    };
    for (n, sc) in scenarios.iter().enumerate() {
        s.next();
        s.rows(wrapped(&sc.name, 1.6, &sc.text, full));
        s.y -= GAP;
        let per_page = l.per_page.max(1);
        // The steps share what the heading leaves; a page of steps has all of it.
        let mut first = s.y;
        let mut room = (first - MARGIN) / per_page as f64;
        if room < LOWEST {
            s.next();
            first = s.y;
            room = (first - MARGIN) / per_page as f64;
        }
        let mut place = 0;
        for (k, step) in sc.steps.iter().enumerate() {
            if place == per_page {
                s.next();
                first = s.y;
                room = (first - MARGIN) / per_page as f64;
                place = 0;
            }
            let picture = step.picture.as_ref().map(|(_, w, h)| (*w, *h));
            let beside = l.beside && picture.is_some();
            let width = if beside { full * TEXT_PART } else { full };
            let rows = wrapped(&step.title, 1.2, &step.text, width);
            let high = height(&rows);
            let lowest = if picture.is_some() && !beside {
                GAP + LOWEST.min(room / 2.0)
            } else {
                0.0
            };
            let key = picture_key(n, k);
            let free = room - GAP;
            if high + lowest <= free {
                s.y = first - room * place as f64;
                let top = s.y;
                s.rows(rows);
                if let Some(size) = picture {
                    let (at, room) = if beside {
                        let x = width + GAP;
                        (pt(MARGIN + x, top), (full - x, free))
                    } else {
                        (pt(MARGIN, s.y - GAP), (full, free - high - GAP))
                    };
                    s.picture(key, size, at, room);
                }
                place += 1;
                continue;
            }
            // A text too long for its share runs over pages of the step's own.
            if s.y < s.top() {
                s.next();
            }
            let rows = wrapped(&step.title, 1.2, &step.text, full);
            s.rows(rows);
            if let Some(size) = picture {
                if s.y - GAP - LOWEST < MARGIN {
                    s.next();
                } else {
                    s.y -= GAP;
                }
                s.picture(key, size, pt(MARGIN, s.y), (full, s.y - MARGIN));
            }
            place = per_page;
        }
    }
    s.pages
}

fn picture_key(scenario: usize, step: usize) -> String {
    format!("instruction-{scenario}-{step}")
}

/// The PDF of `scenarios`, called `title`.
pub fn instructions<R: Resources>(
    title: &str,
    scenarios: &[Scenario],
    layout: &Layout,
    res: &mut R,
) -> Result<Vec<u8>, String> {
    let mut doc = Document::new();
    let builtin = crate::output::builtin(res)?;
    let faces = Faces::load(&layout.font, &builtin, res);
    let mut images: HashMap<String, Option<krilla::image::Image>> = HashMap::new();
    for (n, sc) in scenarios.iter().enumerate() {
        for (k, step) in sc.steps.iter().enumerate() {
            if let Some((data, w, h)) = &step.picture {
                let img = krilla::image::Image::from_rgba8(data.clone(), *w, *h);
                images.insert(picture_key(n, k), Some(img));
            }
        }
    }
    let (w, h) = layout.paper;
    let pages = pages(scenarios, layout, &faces);
    let count = pages.len();
    for (n, marks) in pages.into_iter().enumerate() {
        let settings = krilla::page::PageSettings::from_wh((w * PT) as f32, (h * PT) as f32)
            .ok_or("the page has no size")?;
        let mut p = doc.start_page_with(settings);
        let mut surface = p.surface();
        // Page mm, y up, onto PDF points, y down from the top.
        surface.push_transform(&krilla_transform(Affine([PT, 0.0, 0.0, -PT, 0.0, h * PT])));
        let mut s = PdfSurface {
            surface: &mut surface,
            res,
            colors: Colors::COLOR,
            builtin: &builtin,
            images: &mut images,
            opaque: false,
        };
        let number = Run {
            text: format!("{} / {count}", n + 1),
            ..Run::default()
        };
        let em = 8.0 * POINT;
        let at = pt(w - MARGIN - faces.width(&number, em), MARGIN - GAP);
        let number = Mark::Row {
            row: Row(vec![(0.0, number)]),
            at,
            em,
        };
        for m in marks.into_iter().chain([number]) {
            match m {
                Mark::Picture { corners, key } => {
                    s.image(corners, &key);
                }
                Mark::Row { row, at, em } => {
                    for (x, r) in &row.0 {
                        write(&mut s, &faces, r, pt(at.x + x, at.y), em);
                    }
                }
            }
        }
        surface.pop();
        surface.finish();
        p.finish();
    }
    doc.set_metadata(
        krilla::metadata::Metadata::new()
            .title(title.to_string())
            .creator(seized_core::APP_NAME.to_string()),
    );
    doc.finish().map_err(|e| format!("{e:?}"))
}

fn write<R: Resources>(s: &mut PdfSurface<'_, '_, R>, faces: &Faces, r: &Run, at: Point, em: f64) {
    let face = faces.of(r);
    let twice = if face.embolden { 2 } else { 1 };
    for k in 0..twice {
        s.text(&TextRun {
            text: &r.text,
            top_left: pt(at.x + em * 0.035 * f64::from(k), at.y),
            angle: 0.0,
            em,
            font: Some(&face.font),
            color: [0, 0, 0, 255],
            italic: r.italic && !face.font.italic_face,
            underline: r.underline && k == 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Test;
    use super::*;
    use seized_core::harness_rich::lines;

    const LAYOUT: Layout = Layout {
        paper: (210.0, 297.0),
        per_page: 1,
        beside: false,
        font: String::new(),
        size: 11.0,
    };

    fn step(title: &str, text: &str) -> Step {
        Step {
            title: title.into(),
            text: lines(text),
            picture: Some(([200, 30, 30, 255].repeat(12), 4, 3)),
        }
    }

    fn scenario(steps: Vec<Step>) -> Scenario {
        Scenario {
            name: "Assembly".into(),
            text: lines("With gloves."),
            steps,
        }
    }

    fn faces() -> Faces {
        let builtin = crate::output::builtin(&mut Test).unwrap();
        Faces::load("", &builtin, &mut Test)
    }

    /// The texts and pictures of each page.
    fn laid(s: &[Scenario], l: &Layout) -> Vec<(Vec<String>, Vec<[Point; 4]>)> {
        pages(s, l, &faces())
            .into_iter()
            .map(|marks| {
                let (mut texts, mut pictures) = (Vec::new(), Vec::new());
                for m in marks {
                    match m {
                        Mark::Row { row, at, em } => {
                            let text: String = row.0.iter().map(|(_, r)| r.text.as_str()).collect();
                            assert!(at.y - em >= MARGIN && at.y <= l.paper.1 - MARGIN, "{text}");
                            texts.push(text.trim_end().to_string());
                        }
                        Mark::Picture { corners, .. } => pictures.push(corners),
                    }
                }
                (texts, pictures)
            })
            .collect()
    }

    #[test]
    fn a_page_per_step_or_several_steps_on_one() {
        // HPRJ-068 AC: both steps of a scenario appear.
        let of = || {
            vec![scenario(vec![
                step("1. Place", "a"),
                step("2. Fit", "- b"),
                step("3. Close", ""),
            ])]
        };
        let one = laid(&of(), &LAYOUT);
        assert_eq!(one.len(), 3);
        assert_eq!(one[0].0, ["Assembly", "With gloves.", "1. Place", "a"]);
        assert_eq!(one[1].0, ["2. Fit", "•b"]);
        assert!(one.iter().all(|(_, p)| p.len() == 1));
        let two = Layout {
            per_page: 2,
            ..LAYOUT
        };
        let two = laid(&of(), &two);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].1.len(), 2);
        // The second picture lies below the first.
        assert!(two[0].1[1][2].y < two[0].1[0][0].y);
        let pdf = instructions("Assembly", &of(), &LAYOUT, &mut Test).unwrap();
        let pdf = lopdf::Document::load_mem(&pdf).unwrap();
        assert_eq!(pdf.get_pages().len(), 3);
        assert!(pdf.extract_text(&[2]).unwrap().contains("2. Fit"));
    }

    #[test]
    fn a_text_beside_its_picture_stays_beside_it() {
        let l = Layout {
            beside: true,
            paper: (297.0, 210.0),
            ..LAYOUT
        };
        let text = "Press the seal into the housing until it clicks. ".repeat(4);
        let marks = pages(&[scenario(vec![step("1. Fit", &text)])], &l, &faces());
        let left = marks[0].iter().find_map(|m| match m {
            Mark::Picture { corners, .. } => Some(corners[0].x),
            _ => None,
        });
        let f = faces();
        for m in &marks[0] {
            let Mark::Row { row, at, em } = m else {
                continue;
            };
            for (x, r) in &row.0 {
                assert!(
                    at.x + x + f.width(r, *em) < left.unwrap() + em,
                    "{}",
                    r.text
                );
            }
        }
        assert!(marks[0].len() > 6, "wrapped");
    }

    #[test]
    fn a_long_text_runs_over_pages_and_none_of_it_is_lost() {
        let text: String = (0..150).map(|n| format!("Line {n}\n")).collect();
        let long = "x".repeat(400);
        let s = [scenario(vec![
            step("1. A", ""),
            step("2. B", &text),
            step("3. C", &long),
        ])];
        let l = Layout {
            per_page: 2,
            ..LAYOUT
        };
        let p = laid(&s, &l);
        let all: Vec<&String> = p.iter().flat_map(|(t, _)| t).collect();
        for n in 0..150 {
            assert!(all.iter().any(|t| **t == format!("Line {n}")), "{n}");
        }
        assert_eq!(
            all.iter().map(|t| t.matches('x').count()).sum::<usize>(),
            400
        );
        assert_eq!(p.iter().map(|(_, p)| p.len()).sum::<usize>(), 3);
    }
}
