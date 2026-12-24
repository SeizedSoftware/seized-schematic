//! What a finished PDF goes through last (spec PAGE-047): made read-only by encrypting it
//! with permissions that allow no change, and laid out for quick web display (linearised,
//! ISO 32000-1 Annex F), so a viewer shows the first page while the rest still loads.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

use lopdf::{
    Dictionary, Document, EncryptionState, Object, ObjectId, Stream, StringFormat, dictionary,
};

/// `pdf`, read-only and/or laid out for quick web display.
pub(crate) fn finish(pdf: &[u8], read_only: bool, quick_web: bool) -> Result<Vec<u8>, String> {
    let mut doc = Document::load_mem(pdf).map_err(|e| e.to_string())?;
    // An encrypted file must have an ID, and a linearised one should.
    if doc.trailer.get(b"ID").is_err() {
        let id = Object::String(random(16), StringFormat::Hexadecimal);
        doc.trailer.set("ID", vec![id.clone(), id]);
    }
    let protection = if read_only {
        Some(protect(&mut doc)?)
    } else {
        None
    };
    if quick_web {
        return linearised(&doc, protection.as_ref());
    }
    let mut out = Vec::with_capacity(pdf.len());
    doc.save_to(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// `n` random bytes.
fn random(n: usize) -> Vec<u8> {
    std::iter::repeat_with(|| uuid::Uuid::new_v4().into_bytes())
        .flatten()
        .take(n)
        .collect()
}

/// Encrypts `doc` with AES-256: it opens without a password and can be read, printed and
/// copied from, not changed. The owner password that would lift this is random and kept
/// nowhere.
fn protect(doc: &mut Document) -> Result<EncryptionState, String> {
    use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
    use lopdf::{EncryptionVersion, Permissions};
    let key = random(32);
    let owner: String = random(24).iter().map(|b| format!("{b:02x}")).collect();
    let filter: std::sync::Arc<dyn CryptFilter> = std::sync::Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: &owner,
        user_password: "",
        permissions: Permissions::PRINTABLE
            | Permissions::PRINTABLE_IN_HIGH_QUALITY
            | Permissions::COPYABLE
            | Permissions::COPYABLE_FOR_ACCESSIBILITY,
    })
    .map_err(|e| e.to_string())?;
    // AES-256 came with PDF 1.7's extension level 3 and is PDF 2.0's only encryption.
    doc.version = "2.0".into();
    doc.encrypt(&state).map_err(|e| e.to_string())?;
    Ok(state)
}

/// The objects of a file, sorted into the parts of a linearised one (Annex F.3). Each part
/// lists objects in the order they are written.
#[derive(Default)]
struct Parts {
    /// The catalog and what opening the document needs.
    opening: Vec<ObjectId>,
    /// The first page, its page object first.
    first_page: Vec<ObjectId>,
    /// Each other page with the objects it alone uses, its page object first.
    pages: Vec<Vec<ObjectId>>,
    /// Objects several pages use, the first not among them.
    shared: Vec<ObjectId>,
    /// The bookmarks with what they use, their root first.
    outlines: Vec<ObjectId>,
    /// Everything else: the page tree, document information.
    rest: Vec<ObjectId>,
    /// Per page after the first: the objects of the first page's part and the shared ones
    /// it uses.
    uses: Vec<BTreeSet<ObjectId>>,
}

/// The objects `o` refers to.
fn references(o: &Object, out: &mut Vec<ObjectId>) {
    match o {
        Object::Reference(id) => out.push(*id),
        Object::Array(a) => a.iter().for_each(|x| references(x, out)),
        Object::Dictionary(d) => d.iter().for_each(|(_, x)| references(x, out)),
        Object::Stream(s) => s.dict.iter().for_each(|(_, x)| references(x, out)),
        _ => {}
    }
}

/// Everything reached from `from`, in the order it is found, without entering a page: a
/// jump to another page does not make that page part of this one.
fn reached(doc: &Document, from: Vec<ObjectId>, pages: &BTreeSet<ObjectId>) -> Vec<ObjectId> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut queue = std::collections::VecDeque::from(from);
    while let Some(id) = queue.pop_front() {
        if pages.contains(&id) || !seen.insert(id) {
            continue;
        }
        let Some(o) = doc.objects.get(&id) else {
            continue;
        };
        out.push(id);
        let mut next = Vec::new();
        references(o, &mut next);
        queue.extend(next);
    }
    out
}

fn parts(doc: &Document) -> Result<Parts, String> {
    let bad = |e: lopdf::Error| e.to_string();
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let is_page: BTreeSet<ObjectId> = pages.iter().copied().collect();
    let root = doc
        .trailer
        .get(b"Root")
        .and_then(Object::as_reference)
        .map_err(bad)?;
    let catalog = doc.get_dictionary(root).map_err(bad)?;
    let mut from = Vec::new();
    for (d, keys) in [
        (
            catalog,
            &[
                "ViewerPreferences",
                "PageMode",
                "Threads",
                "OpenAction",
                "AcroForm",
            ][..],
        ),
        (&doc.trailer, &["Encrypt"][..]),
    ] {
        for k in keys {
            if let Ok(o) = d.get(k.as_bytes()) {
                references(o, &mut from);
            }
        }
    }
    let mut opening = vec![root];
    opening.extend(
        reached(doc, from, &is_page)
            .into_iter()
            .filter(|id| *id != root),
    );
    let reached_by = |d: &Dictionary, keys: &dyn Fn(&[u8]) -> bool| {
        let mut from = Vec::new();
        for (_, o) in d.iter().filter(|(k, _)| keys(k)) {
            references(o, &mut from);
        }
        reached(doc, from, &is_page)
    };
    let mut taken: BTreeSet<ObjectId> = opening.iter().copied().collect();
    let outlines: Vec<ObjectId> = reached_by(catalog, &|k| k == b"Outlines")
        .into_iter()
        .filter(|id| !taken.contains(id))
        .collect();
    taken.extend(&outlines);
    // What the document uses besides its pages belongs to none of them.
    let elsewhere: BTreeSet<ObjectId> = reached_by(catalog, &|k| k != b"Outlines")
        .into_iter()
        .chain(reached_by(&doc.trailer, &|k| k != b"Root"))
        .collect();
    // What each page uses besides itself and what opening the document loaded.
    let mut used: Vec<Vec<ObjectId>> = Vec::with_capacity(pages.len());
    for p in &pages {
        let mut from = Vec::new();
        for (k, v) in doc.get_dictionary(*p).map_err(bad)?.iter() {
            if k != b"Parent" && k != b"Thumb" {
                references(v, &mut from);
            }
        }
        used.push(
            reached(doc, from, &is_page)
                .into_iter()
                .filter(|id| !taken.contains(id))
                .collect(),
        );
    }
    let mut users: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for id in used.iter().flatten() {
        *users.entry(*id).or_default() += 1;
    }
    let (Some(first), Some(first_used)) = (pages.first(), used.first()) else {
        return Err("the PDF has no pages".into());
    };
    let mut out = Parts {
        opening,
        outlines,
        first_page: std::iter::once(*first)
            .chain(first_used.iter().copied())
            .collect(),
        ..Parts::default()
    };
    let in_first: BTreeSet<ObjectId> = out.first_page.iter().copied().collect();
    let mut shared = BTreeSet::new();
    for (p, ids) in pages.iter().zip(&used).skip(1) {
        let (common, own): (Vec<ObjectId>, Vec<ObjectId>) = ids
            .iter()
            .partition(|id| in_first.contains(id) || users[*id] > 1);
        for id in &common {
            if !in_first.contains(id) && shared.insert(*id) {
                out.shared.push(*id);
            }
        }
        out.uses.push(common.into_iter().collect());
        let own = own.into_iter().filter(|id| !elsewhere.contains(id));
        out.pages.push(std::iter::once(*p).chain(own).collect());
    }
    let placed: BTreeSet<ObjectId> = out
        .opening
        .iter()
        .chain(&out.first_page)
        .chain(out.pages.iter().flatten())
        .chain(&out.shared)
        .chain(&out.outlines)
        .copied()
        .collect();
    out.rest = doc
        .objects
        .keys()
        .copied()
        .filter(|id| !placed.contains(id))
        .collect();
    Ok(out)
}

/// `o` with its references renumbered.
fn renumbered(o: &Object, new: &BTreeMap<ObjectId, u32>) -> Object {
    let dict = |d: &Dictionary| {
        let mut out = Dictionary::new();
        for (k, v) in d.iter() {
            out.set(k.clone(), renumbered(v, new));
        }
        out
    };
    match o {
        // A reference to an object that is not there reads as null.
        Object::Reference(id) => new
            .get(id)
            .map_or(Object::Null, |n| Object::Reference((*n, 0))),
        Object::Array(a) => Object::Array(a.iter().map(|x| renumbered(x, new)).collect()),
        Object::Dictionary(d) => Object::Dictionary(dict(d)),
        Object::Stream(s) => {
            let mut s = s.clone();
            s.dict = dict(&s.dict);
            Object::Stream(s)
        }
        o => o.clone(),
    }
}

/// Object `n` as a file holds it.
fn indirect(n: u32, o: &Object) -> Result<Vec<u8>, String> {
    let mut out = format!("{n} 0 obj\n").into_bytes();
    lopdf::Writer::write_object(&mut out, o).map_err(|e| e.to_string())?;
    out.extend_from_slice(b"\nendobj\n");
    Ok(out)
}

/// Bits written from the highest down, as hint tables pack them.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn put(&mut self, value: u64, bits: u32) {
        for k in (0..bits).rev() {
            if self.used.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if value >> k & 1 == 1
                && let Some(last) = self.bytes.last_mut()
            {
                *last |= 0x80 >> (self.used % 8);
            }
            self.used += 1;
        }
    }

    /// Each item of a hint table starts a new byte.
    fn column(&mut self, values: impl IntoIterator<Item = u64>, bits: u32) {
        for v in values {
            self.put(v, bits);
        }
        self.used = self.used.next_multiple_of(8);
    }
}

/// How many bits hold every value up to `max`.
fn width(max: u64) -> u32 {
    u64::BITS - max.leading_zeros()
}

/// The least of `v` and the bits its other values need above it.
fn spread(v: &[u64]) -> (u64, u32) {
    let least = v.iter().copied().min().unwrap_or(0);
    let most = v.iter().copied().max().unwrap_or(0);
    (least, width(most - least))
}

/// An object written: its number and bytes.
type Written = (u32, Vec<u8>);

fn length(part: &[Written]) -> u64 {
    part.iter().map(|(_, b)| b.len() as u64).sum()
}

/// `doc` linearised; `protection` is what its objects are encrypted with.
fn linearised(doc: &Document, protection: Option<&EncryptionState>) -> Result<Vec<u8>, String> {
    let p = parts(doc)?;
    // The objects of the second half are numbered first, so each cross-reference table is
    // one run of numbers.
    let mut new: BTreeMap<ObjectId, u32> = BTreeMap::new();
    let mut next = 1u32;
    let second: Vec<ObjectId> = p
        .pages
        .iter()
        .flatten()
        .chain(&p.shared)
        .chain(&p.outlines)
        .chain(&p.rest)
        .copied()
        .collect();
    for id in second {
        new.insert(id, next);
        next += 1;
    }
    let half = next;
    let (parameters, hints) = (half, half + 1);
    next += 2;
    for id in p.opening.iter().chain(&p.first_page) {
        new.insert(*id, next);
        next += 1;
    }
    let size = next;
    let write = |ids: &[ObjectId]| -> Result<Vec<Written>, String> {
        ids.iter()
            .filter_map(|id| Some((new.get(id)?, doc.objects.get(id)?)))
            .map(|(n, o)| Ok((*n, indirect(*n, &renumbered(o, &new))?)))
            .collect()
    };
    let opening = write(&p.opening)?;
    let first_page = write(&p.first_page)?;
    let pages = p
        .pages
        .iter()
        .map(|ids| write(ids))
        .collect::<Result<Vec<_>, _>>()?;
    let shared = write(&p.shared)?;
    let outlines = write(&p.outlines)?;
    let rest = write(&p.rest)?;

    let mut trailer = Dictionary::new();
    for (k, v) in doc.trailer.iter() {
        if matches!(k.as_slice(), b"Root" | b"Info" | b"ID" | b"Encrypt") {
            trailer.set(k.clone(), renumbered(v, &new));
        }
    }
    let body = |d: &Dictionary| -> Result<Vec<u8>, String> {
        let mut out = b"trailer\n".to_vec();
        lopdf::Writer::write_object(&mut out, &Object::Dictionary(d.clone()))
            .map_err(|e| e.to_string())?;
        Ok(out)
    };
    // Numbers known only at the end are written ten digits wide, so nothing moves.
    let wide = |v: usize| format!("{v:010}");
    let header = {
        let mut h = format!("%PDF-{}\n%", doc.version).into_bytes();
        h.extend_from_slice(&[0xe2, 0xe3, 0xcf, 0xd3, b'\n']);
        h
    };
    let parameters_of = |len: usize, hint: (usize, usize), end: usize, main: usize| {
        let first = first_page.first().map_or(0, |(n, _)| *n);
        format!(
            "{parameters} 0 obj\n<</Linearized 1/L {}/H[{} {}]/O {first}/E {}/N {}/T {}>>\nendobj\n",
            wide(len),
            wide(hint.0),
            wide(hint.1),
            wide(end),
            p.pages.len() + 1,
            wide(main),
        )
        .into_bytes()
    };
    let first_trailer = |main: usize| -> Result<Vec<u8>, String> {
        let mut out = body(&trailer)?;
        // The dictionary is closed again after what it lacks.
        out.truncate(out.len() - 2);
        out.extend_from_slice(
            format!("/Size {size}/Prev {}>>\nstartxref\n0\n%%EOF\n", wide(main)).as_bytes(),
        );
        Ok(out)
    };
    let table = |from: u32, offsets: &[usize]| {
        let mut t = Vec::new();
        for o in offsets {
            t.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        (format!("xref\n{from} {}\n", offsets.len()).into_bytes(), t)
    };

    let first_xref = header.len() + parameters_of(0, (0, 0), 0, 0).len();
    let in_first = (size - half) as usize;
    let opening_at = first_xref
        + table(half, &vec![0; in_first]).0.len()
        + in_first * 20
        + first_trailer(0)?.len();
    let hint_at = opening_at + length(&opening) as usize;
    // Offsets in the hint tables are counted as if the hint stream was not there.
    let uses: Vec<Vec<u32>> = p
        .uses
        .iter()
        .map(|ids| ids.iter().filter_map(|id| new.get(id).copied()).collect())
        .collect();
    let mut hint = hint_stream(
        &uses,
        hint_at as u64,
        &first_page,
        &pages,
        &shared,
        &outlines,
    );
    if let Some(state) = protection {
        lopdf::encryption::encrypt_object(state, (hints, 0), &mut hint)
            .map_err(|e| e.to_string())?;
    }
    let hint = indirect(hints, &hint)?;
    let first_at = hint_at + hint.len();
    let first_end = first_at + length(&first_page) as usize;

    let mut offsets = vec![0usize; size as usize];
    offsets[parameters as usize] = header.len();
    offsets[hints as usize] = hint_at;
    let mut second_half = Vec::new();
    for (mut at, part) in [(opening_at, &opening), (first_at, &first_page)] {
        for (n, b) in part {
            offsets[*n as usize] = at;
            at += b.len();
        }
    }
    for (n, b) in pages
        .iter()
        .flatten()
        .chain(&shared)
        .chain(&outlines)
        .chain(&rest)
    {
        offsets[*n as usize] = first_end + second_half.len();
        second_half.extend_from_slice(b);
    }
    let main_xref = first_end + second_half.len();
    let main_head = format!("xref\n0 {half}\n");
    // /T points at the white space before the table's first entry.
    let main_entries = main_xref + main_head.len() - 1;
    let main_trailer = {
        let mut out = body(&trailer)?;
        out.truncate(out.len() - 2);
        out.extend_from_slice(
            format!("/Size {half}>>\nstartxref\n{first_xref}\n%%EOF\n").as_bytes(),
        );
        out
    };
    let len = main_xref + main_head.len() + half as usize * 20 + main_trailer.len();

    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&header);
    out.extend(parameters_of(
        len,
        (hint_at, hint.len()),
        first_end,
        main_entries,
    ));
    let (head, entries) = table(half, &offsets[half as usize..]);
    out.extend(head);
    out.extend(entries);
    out.extend(first_trailer(main_xref)?);
    for (_, b) in &opening {
        out.extend_from_slice(b);
    }
    out.extend(hint);
    for (_, b) in &first_page {
        out.extend_from_slice(b);
    }
    out.extend(second_half);
    out.extend_from_slice(main_head.as_bytes());
    out.write_all(b"0000000000 65535 f \n")
        .map_err(|e| e.to_string())?;
    out.extend(table(0, &offsets[1..half as usize]).1);
    out.extend(main_trailer);
    debug_assert_eq!(out.len(), len);
    Ok(out)
}

/// The primary hint stream (Annex F.4): where each page lies, which shared objects it needs
/// (`uses`, per page after the first), and where those and the bookmarks lie. `at` is where the first page
/// would start without the stream.
fn hint_stream(
    uses: &[Vec<u32>],
    at: u64,
    first_page: &[Written],
    pages: &[Vec<Written>],
    shared: &[Written],
    outlines: &[Written],
) -> Object {
    let counts: Vec<u64> = std::iter::once(first_page.len())
        .chain(pages.iter().map(Vec::len))
        .map(|n| n as u64)
        .collect();
    let lengths: Vec<u64> = std::iter::once(length(first_page))
        .chain(pages.iter().map(|p| length(p)))
        .collect();
    // Shared objects are known by their place among the first page's objects, then the
    // shared ones.
    let place: BTreeMap<u32, u64> = first_page
        .iter()
        .chain(shared)
        .map(|(n, _)| *n)
        .zip(0u64..)
        .collect();
    let uses: Vec<Vec<u64>> = std::iter::once(Vec::new())
        .chain(
            uses.iter()
                .map(|ids| ids.iter().filter_map(|n| place.get(n).copied()).collect()),
        )
        .collect();
    let (least_count, count_bits) = spread(&counts);
    let (least_length, length_bits) = spread(&lengths);
    let uses_bits = width(uses.iter().map(Vec::len).max().unwrap_or(0) as u64);
    let id_bits = width(place.len() as u64);
    let mut b = Bits::default();
    b.put(least_count, 32);
    b.put(at, 32);
    b.put(count_bits.into(), 16);
    b.put(least_length, 32);
    b.put(length_bits.into(), 16);
    // The content stream's place in its page is not told apart: viewers take the page as a
    // whole.
    b.put(0, 32);
    b.put(0, 16);
    b.put(least_length, 32);
    b.put(length_bits.into(), 16);
    b.put(uses_bits.into(), 16);
    b.put(id_bits.into(), 16);
    b.put(0, 16);
    b.put(4, 16);
    b.column(counts.iter().map(|c| c - least_count), count_bits);
    b.column(lengths.iter().map(|l| l - least_length), length_bits);
    b.column(uses.iter().map(|u| u.len() as u64), uses_bits);
    b.column(uses.iter().flatten().copied(), id_bits);
    b.column(lengths.iter().map(|l| l - least_length), length_bits);
    let shared_table = b.bytes.len();

    let groups: Vec<u64> = first_page
        .iter()
        .chain(shared)
        .map(|(_, b)| b.len() as u64)
        .collect();
    let (least_group, group_bits) = spread(&groups);
    let shared_at = at + length(first_page) + pages.iter().map(|p| length(p)).sum::<u64>();
    b.put(shared.first().map_or(0, |(n, _)| u64::from(*n)), 32);
    b.put(if shared.is_empty() { 0 } else { shared_at }, 32);
    b.put(first_page.len() as u64, 32);
    b.put(groups.len() as u64, 32);
    b.put(0, 16);
    b.put(least_group, 32);
    b.put(group_bits.into(), 16);
    b.column(groups.iter().map(|g| g - least_group), group_bits);
    // No group has a signature, and each is one object.
    b.column(groups.iter().map(|_| 0), 1);

    let mut dict = dictionary! { "S" => shared_table as i64 };
    if let Some((first, _)) = outlines.first() {
        dict.set("O", b.bytes.len() as i64);
        b.put(u64::from(*first), 32);
        b.put(shared_at + length(shared), 32);
        b.put(outlines.len() as u64, 32);
        b.put(length(outlines), 32);
    }

    Object::Stream(Stream::new(dict, b.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three pages that share a font; the first and third also share a picture.
    fn sample() -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let tree = doc.new_object_id();
        let font = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let picture = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 9.into(), 9.into()],
            },
            b"0 0 9 9 re f".to_vec(),
        ));
        let kids: Vec<Object> = (0..3)
            .map(|k| {
                let text = format!("BT /F 12 Tf 50 50 Td (Page {k}) Tj ET");
                let content = doc.add_object(Stream::new(dictionary! {}, text.into_bytes()));
                let mut resources = dictionary! { "Font" => dictionary! { "F" => font } };
                if k != 1 {
                    resources.set("XObject", dictionary! { "P" => picture });
                }
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => tree, "Contents" => content,
                    "MediaBox" => vec![0.into(), 0.into(), 200.into(), 100.into()],
                    "Resources" => resources,
                })
                .into()
            })
            .collect();
        doc.objects.insert(
            tree,
            dictionary! { "Type" => "Pages", "Count" => 3, "Kids" => kids.clone() }.into(),
        );
        // A bookmark to the second page, its place an object of its own that the first page's
        // link uses too.
        let place = doc.add_object(vec![kids[1].clone(), "Fit".into()]);
        let link = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Link", "Dest" => place,
            "Rect" => vec![0.into(), 0.into(), 9.into(), 9.into()],
        });
        if let Ok(Object::Dictionary(d)) = doc.get_object_mut(kids[0].as_reference().unwrap()) {
            d.set("Annots", vec![link.into()]);
        }
        let outlines = doc.new_object_id();
        let entry = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Two"), "Parent" => outlines, "Dest" => place,
        });
        doc.objects.insert(
            outlines,
            dictionary! { "Type" => "Outlines", "First" => entry, "Last" => entry, "Count" => 1 }
                .into(),
        );
        let root = doc.add_object(dictionary! {
            "Type" => "Catalog", "Pages" => tree, "Outlines" => outlines,
        });
        doc.trailer.set("Root", root);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn texts(pdf: &[u8]) -> Vec<String> {
        let doc = Document::load_mem(pdf).unwrap();
        (1..=3)
            .map(|k| doc.extract_text(&[k]).unwrap().trim().to_string())
            .collect()
    }

    #[test]
    fn a_read_only_pdf_opens_without_a_password_and_allows_no_change() {
        let out = finish(&sample(), true, false).unwrap();
        let doc = Document::load_mem(&out).unwrap();
        let state = doc.encryption_state.as_ref().unwrap();
        let may = state.permissions();
        use lopdf::Permissions as P;
        assert!(may.contains(P::PRINTABLE | P::COPYABLE));
        assert!(!may.intersects(P::MODIFIABLE | P::ANNOTABLE | P::FILLABLE | P::ASSEMBLABLE));
        assert_eq!(texts(&out), ["Page 0", "Page 1", "Page 2"]);
        assert!(
            !out.windows(6).any(|w| w == b"Page 1"),
            "the text is encrypted"
        );
    }

    #[test]
    fn bookmarks_lie_together_and_belong_to_no_page() {
        // Annex F.4.5; qpdf checks the numbers of the hint tables (tools/validate).
        let doc = Document::load_mem(&sample()).unwrap();
        let p = parts(&doc).unwrap();
        assert_eq!(p.outlines.len(), 3, "the root, the bookmark and its place");
        assert!(!p.first_page.contains(&p.outlines[2]));
        let out = finish(&sample(), false, true).unwrap();
        let read = Document::load_mem(&out).unwrap();
        let hints = read
            .objects
            .values()
            .filter_map(|o| o.as_stream().ok())
            .find(|s| s.dict.has(b"S"))
            .unwrap();
        let at = hints.dict.get(b"O").and_then(Object::as_i64).unwrap() as usize;
        let table: Vec<u32> = hints.content[at..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_be_bytes(*b))
            .collect();
        assert_eq!((table.len(), table[2]), (4, 3), "{table:?}");
    }

    #[test]
    fn a_pdf_for_quick_web_display_starts_with_its_first_page() {
        for read_only in [false, true] {
            let out = finish(&sample(), read_only, true).unwrap();
            if let Ok(dir) = std::env::var("SEIZED_PDF_OUT") {
                std::fs::write(format!("{dir}/web_{read_only}.pdf"), &out).unwrap();
            }
            assert_eq!(texts(&out), ["Page 0", "Page 1", "Page 2"], "{read_only}");
            let head = String::from_utf8_lossy(&out[..200]).into_owned();
            let number = |key: &str| -> usize {
                let from = head.find(key).unwrap() + key.len();
                head[from..]
                    .trim_start()
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
                    .parse()
                    .unwrap()
            };
            assert!(head.contains("/Linearized 1"));
            assert_eq!(number("/L "), out.len());
            assert_eq!(number("/N "), 3);
            // The first page ends where the parameters say, before any other page.
            let first = &out[..number("/E ")];
            let pages = |b: &[u8]| b.windows(10).filter(|w| w == b"/Type/Page").count();
            let named = |b: &[u8]| b.windows(11).filter(|w| w == b"/Type/Pages").count();
            assert_eq!(pages(first) - named(first), 1);
            assert_eq!(pages(&out) - named(&out), 3);
        }
    }
}
