//! How deeply formulas and files from outside may nest (ADR-0312). Their readers call
//! themselves for each level, and running out of stack ends the program: unlike a panic,
//! nothing catches it.

/// Room left on the stack below which a nesting level gets a new segment on the heap, and
/// the size of that segment (ADR-0182).
const STACK_RED_ZONE: usize = 64 * 1024;
const STACK_SEGMENT: usize = 1 << 20;

/// `level` on a stack with room for it, for readers whose levels take much of it: Windows
/// gives the main thread 1 MB.
pub fn on_enough_stack<R>(level: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(STACK_RED_ZONE, STACK_SEGMENT, level)
}

/// Far more than anyone writes.
const MAX_DEPTH: usize = 100;

/// `a + b + c …` builds a tree as deep as it is long without nesting anything.
const MAX_TOKENS: usize = 2000;

/// Fails when `depth` levels are too many.
pub fn check_depth(depth: usize) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(format!("Nested more than {MAX_DEPTH} levels deep"));
    }
    Ok(())
}

/// Fails when a formula of `tokens` parts is too long.
pub fn check_length(tokens: usize) -> Result<(), String> {
    if tokens > MAX_TOKENS {
        return Err(format!("Longer than {MAX_TOKENS} parts"));
    }
    Ok(())
}
