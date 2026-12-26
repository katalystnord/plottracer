//! What a binding checks before it reads its arguments, in one place.
//!
//! A panic in wasm takes the whole window with it, and the usual cause is an array shorter than the numbers beside
//! it say: an image against its width and height, a list against its counts. The bridges never send such a thing;
//! if a fault upstream ever does, these answer with an Error the caller can catch, as a TypeScript function that
//! reads a missing value does. None of them has a limit of its own choosing: a size is refused when it does not
//! match the data beside it, or when there is no memory for it.

use wasm_bindgen::prelude::*;

fn refuse<T>(message: String) -> Result<T, JsError> {
    Err(JsError::new(&message))
}

/// `len` elements hold `width` by `height` of them, `each` per pixel. The product must itself fit in memory's range,
/// so the core can multiply freely.
fn covers(len: usize, width: usize, height: usize, each: usize, what: &str) -> Result<(), JsError> {
    // four bytes per pixel whatever is asked, since a mask's caller may be answered with an image
    let fits = width.checked_mul(height).filter(|n| n.checked_mul(4).is_some());
    match fits.and_then(|n| n.checked_mul(each)) {
        Some(need) if need <= len => Ok(()),
        _ => refuse(format!("The {what} has {len} values, too few for {width} by {height} pixels.")),
    }
}

/// An RGBA image holds every pixel its size promises.
pub(crate) fn image(data: &[u8], width: usize, height: usize) -> Result<(), JsError> {
    covers(data.len(), width, height, 4, "image")
}

/// A mask holds one byte for every pixel its size promises.
pub(crate) fn mask(data: &[u8], width: usize, height: usize) -> Result<(), JsError> {
    covers(data.len(), width, height, 1, "mask")
}

/// The first `N` of a list that must have at least that many.
pub(crate) fn first<const N: usize, T: Clone>(list: &[T], what: &str) -> Result<[T; N], JsError> {
    match list.first_chunk::<N>() {
        Some(a) => Ok(a.clone()),
        None => refuse(format!("The {what} has {} values, and needs {N}.", list.len())),
    }
}

/// A concatenated list cut back into its pieces, `each` elements for every one counted.
pub(crate) fn pieces<'a, T>(counts: impl IntoIterator<Item = usize>, each: usize, all: &'a [T], what: &str) -> Result<Vec<&'a [T]>, JsError> {
    let mut rest = all;
    counts
        .into_iter()
        .map(|n| match n.checked_mul(each).and_then(|n| rest.split_at_checked(n)) {
            Some((piece, after)) => {
                rest = after;
                Ok(piece)
            }
            None => refuse(format!("The {what} is shorter than its counts say.")),
        })
        .collect()
}

/// There is memory for a list of `count` `T`s. Asked before a count becomes a size, since running out is a panic.
pub(crate) fn room<T>(count: f64, what: &str) -> Result<(), JsError> {
    // a count that is no size at all (NaN, infinite, negative) is the function's own to refuse, in its own way
    if count.is_finite() && Vec::<T>::new().try_reserve_exact(count as usize).is_err() {
        return refuse(format!("There is no memory for {count} {what}."));
    }
    Ok(())
}
