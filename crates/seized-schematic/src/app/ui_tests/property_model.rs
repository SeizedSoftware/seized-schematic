//! The property model on a real project (T14.2, PRPB-001 onwards): what a property is worked
//! out to must be of the type the catalogue states, whatever object it is read from.

use seized_core::props::PropertyRegistry;
use seized_core::value::{Value, ValueType};

use crate::state::AppState;

/// Reads every read-only property of every object of the open project, and returns how many
/// had a value.
///
/// A translatable property may be answered with plain text: names of the program come
/// translated already, and a text without a language reads the same in every one.
pub(super) fn assert_values_fit_their_types(s: &AppState) -> usize {
    let registry = PropertyRegistry::shared();
    let ctx = s.derived().unwrap();
    let (mut read, mut wrong) = (0, std::collections::BTreeSet::new());
    for o in s.session().unwrap().doc.iter() {
        for def in registry.class(&o.class).filter(|d| d.read_only) {
            for slot in seized_core::derived::slots(&ctx, o, &def.key) {
                let Some(v) = seized_core::derived::value(&ctx, o, &def.key, slot) else {
                    continue;
                };
                read += 1;
                let plain = matches!(v, Value::Text(_)) && def.value_type == ValueType::MlText;
                if !v.fits(def.value_type) && !plain {
                    wrong.insert(format!(
                        "{}.{}: {:?} is no {:?}",
                        o.class, def.key, v, def.value_type
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    read
}
