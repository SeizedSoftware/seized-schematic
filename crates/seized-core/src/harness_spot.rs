//! What a point of a nailboard or cable drawing is known by (T14.24, ADR-0285; spec HDOC-030,
//! HDOC-032, HDOC-043, HDOC-046): the object at it. Its place comes out of the layout, so
//! whatever names one (a dimension, a nail, a moved or shrunk segment) stays with it through
//! every Update.

use std::fmt;

use crate::harness_paths::EndSide;
use crate::object::ObjectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Spot {
    /// A control point of a path, a user control point of the drawing, or a part on a path.
    At(ObjectId),
    /// An end of a path.
    End(ObjectId, EndSide),
    /// The left or right edge of a part on a path, where a cable drawing's dimensions can
    /// begin and end (HDOC-032).
    Left(ObjectId),
    Right(ObjectId),
    /// A custom dimension point of a placed symbol (HPRT-043): the object, and the point in
    /// its part.
    Symbol {
        object: ObjectId,
        point: ObjectId,
    },
}

impl Spot {
    pub fn id(self) -> ObjectId {
        match self {
            Spot::At(id) | Spot::End(id, _) | Spot::Left(id) | Spot::Right(id) => id,
            Spot::Symbol { object, .. } => object,
        }
    }

    /// The spot whose node this one is at.
    pub fn on_path(self) -> Spot {
        match self {
            Spot::Left(id) | Spot::Right(id) => Spot::At(id),
            s => s,
        }
    }

    /// As stored: `id`, `id:a`, `id:b`, `id<`, `id>` or `id/point`.
    pub fn parse(text: &str) -> Option<Spot> {
        let text = text.trim();
        if let Some(x) = text.strip_suffix(":a") {
            return Some(Spot::End(ObjectId::parse(x)?, EndSide::A));
        }
        if let Some(x) = text.strip_suffix(":b") {
            return Some(Spot::End(ObjectId::parse(x)?, EndSide::B));
        }
        if let Some(x) = text.strip_suffix('<') {
            return Some(Spot::Left(ObjectId::parse(x)?));
        }
        if let Some(x) = text.strip_suffix('>') {
            return Some(Spot::Right(ObjectId::parse(x)?));
        }
        if let Some((object, point)) = text.split_once('/') {
            return Some(Spot::Symbol {
                object: ObjectId::parse(object)?,
                point: ObjectId::parse(point)?,
            });
        }
        ObjectId::parse(text).map(Spot::At)
    }
}

impl From<ObjectId> for Spot {
    fn from(id: ObjectId) -> Spot {
        Spot::At(id)
    }
}

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Spot::At(id) => write!(f, "{id}"),
            Spot::End(id, EndSide::A) => write!(f, "{id}:a"),
            Spot::End(id, EndSide::B) => write!(f, "{id}:b"),
            Spot::Left(id) => write!(f, "{id}<"),
            Spot::Right(id) => write!(f, "{id}>"),
            Spot::Symbol { object, point } => write!(f, "{object}/{point}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_reads_back_as_written() {
        let id = ObjectId::new();
        for s in [
            Spot::At(id),
            Spot::End(id, EndSide::A),
            Spot::End(id, EndSide::B),
            Spot::Left(id),
            Spot::Right(id),
            Spot::Symbol {
                object: id,
                point: ObjectId::new(),
            },
        ] {
            assert_eq!(Spot::parse(&s.to_string()), Some(s));
        }
        assert_eq!(Spot::parse("nothing"), None);
    }
}
