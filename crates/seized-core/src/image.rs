//! Raster images on pages (T2.20; spec GED-043, GED-044, GED-027): elements of class
//! `image` whose geometry is their frame, a rectangle, referring to their file.

use seized_geom::Shape;

use crate::command::Change;
use crate::files::FileRef;
use crate::object::{Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The file: a path below the project's images folder when copied, else the full path.
pub const FILE_KEY: &str = "image_file";
/// The image's own size (mm), for sizes in percent (GED-044).
pub const ORIGINAL_WIDTH_KEY: &str = "image_original_width";
pub const ORIGINAL_HEIGHT_KEY: &str = "image_original_height";
/// Width and height change together (GED-044); on by default.
pub const KEEP_ASPECT_KEY: &str = "keep_aspect_ratio";

/// The colour of the line round an image; no line while unset (HPRJ-048).
pub const BORDER_COLOR_KEY: &str = "image_border_color";

/// Pixels per inch assumed for an image's own size.
pub const DPI: f64 = 96.0;

/// The size (mm) of an image `pixels` wide or high.
pub fn mm_of(pixels: u32) -> f64 {
    f64::from(pixels) * 25.4 / DPI
}

/// A new image on `page` filling `frame` (a rectangle), showing `file` (ADR-0013).
pub fn new_image(
    page: ObjectId,
    frame: Shape,
    file: &FileRef,
    original: (f64, f64),
) -> (ObjectId, Change) {
    let mut o = Object::new(class::IMAGE);
    o.parent = Some(page);
    file.apply(&mut o, FILE_KEY);
    for (k, v) in [
        (crate::graphics::GEOMETRY_KEY, Value::Shape(frame)),
        (ORIGINAL_WIDTH_KEY, Value::Coord(original.0)),
        (ORIGINAL_HEIGHT_KEY, Value::Coord(original.1)),
        (KEEP_ASPECT_KEY, Value::Bool(true)),
    ] {
        o.props.insert_raw(k, 0, v);
    }
    (o.id, Change::Insert(o))
}

/// The colour of the line round image `o`, if it has one.
pub fn border(o: &Object) -> Option<u8> {
    o.get(BORDER_COLOR_KEY)
        .and_then(Value::as_int)
        .map(crate::format::clamp_color)
}

/// The file of image `o`.
pub fn file_of(o: &Object) -> &str {
    o.get(FILE_KEY).and_then(Value::as_text).unwrap_or("")
}
