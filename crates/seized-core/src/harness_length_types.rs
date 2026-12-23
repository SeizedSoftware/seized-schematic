//! The length types of wires and cables (T14.24, ADR-0284; spec HDOC-057), each at the
//! "from" and the "to" end.
//!
//! Going from an end along a wire, three places matter: where the component ends (reference
//! point 1 to there is the residual length), where the first covering begins (a cable's
//! insulation, a bundle, a duct or a tray), and where the first twist begins. The visible
//! wire lies between the component and the covering; the twist splits it. Whatever lies
//! before the component's end is inside it. So the exposed length is always the sum of its
//! untwisted and its twisted part, as the specification asks.

use crate::harness_doc as hd;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_routing as hr;
use crate::object::{Document, Object};

/// The lengths at one end, mm.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lengths {
    /// Inside the component: reference point 1 to the component's end.
    pub residual: f64,
    /// Visible between the component and the next covering or component.
    pub exposed: f64,
    /// The visible part before the first twist.
    pub untwisted: f64,
    /// The visible part in a twist.
    pub exposed_twisted: f64,
    /// Twisted, inside the component.
    pub residual_twisted: f64,
    /// Covered (the insulation of its cable), inside the component.
    pub residual_insulation: f64,
}

/// How far the component at end `side` reaches along the wire: the length a cable drawing
/// measures between a connector's pins and its back.
fn component(doc: &Document, o: &Object, side: EndSide) -> f64 {
    match hpa::end(o, side) {
        End::Pin { placement, .. } | End::Aux(placement) => {
            crate::harness_cable_drawing::connector_length(doc, placement)
        }
        End::Free(_) => 0.0,
    }
}

/// The lengths of path `o` at end `side`.
pub fn lengths(doc: &Document, o: &Object, side: EndSide) -> Lengths {
    let mut pieces = hr::pieces(doc, o);
    let raw: f64 = pieces.iter().map(|(_, l)| l).sum();
    let (near, far) = (side, side.other());
    if near == EndSide::B {
        pieces.reverse();
    }
    let residual = component(doc, o, near).min(raw);
    let twist = |id| {
        doc.get(id)
            .is_some_and(|p| p.text(hd::PATH_KIND_KEY) == "twist")
    };
    // Where the first covering and the first twist begin; without one, the far component.
    let end = (raw - component(doc, o, far)).max(residual);
    let (mut covered, mut twisted) = (end, end);
    let (mut any_cover, mut any_twist) = (false, false);
    let mut at = 0.0;
    for (through, length) in pieces {
        match through {
            Some(id) if twist(id) => {
                if !any_twist {
                    twisted = at;
                }
                any_twist = true;
            }
            Some(_) => {
                covered = at;
                any_cover = true;
                break;
            }
            None => {}
        }
        at += length;
    }
    let exposed = (covered - residual).max(0.0);
    let untwisted = (twisted.min(covered) - residual).max(0.0);
    Lengths {
        residual,
        exposed,
        untwisted,
        exposed_twisted: exposed - untwisted,
        residual_twisted: if any_twist {
            (residual - twisted).max(0.0)
        } else {
            0.0
        },
        residual_insulation: if any_cover {
            (residual - covered).max(0.0)
        } else {
            0.0
        },
    }
}
