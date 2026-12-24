//! Fixed-offset byte access with no index, no slice range and no panic path.
//!
//! The crate parses untrusted bytes, so a bad offset must not be able to abort
//! the process. Offset and length are const generics: a window that does not
//! fit the array fails the build (a wrong offset that still fits is for the
//! vectors to catch), and once monomorphised the bounds test is a constant, so
//! the fallback arm below is removed by the optimiser and costs no branch.

/// Copies the `N` bytes at `OFF` out of `src`.
pub(crate) fn get<const OFF: usize, const N: usize, const L: usize>(src: &[u8; L]) -> [u8; N] {
    const { assert!(OFF + N <= L) };
    src.get(OFF..)
        .and_then(<[u8]>::first_chunk::<N>)
        .copied()
        .unwrap_or([0; N])
}

/// Writes `src` at `OFF` in `dst`.
pub(crate) fn put<const OFF: usize, const N: usize, const L: usize>(
    dst: &mut [u8; L],
    src: &[u8; N],
) {
    const { assert!(OFF + N <= L) };
    if let Some(chunk) = dst.get_mut(OFF..).and_then(<[u8]>::first_chunk_mut::<N>) {
        *chunk = *src;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_reads_the_named_window() {
        let src = [0u8, 1, 2, 3, 4, 5, 6, 7];
        assert_eq!(get::<0, 2, 8>(&src), [0, 1]);
        assert_eq!(get::<3, 4, 8>(&src), [3, 4, 5, 6]);
        assert_eq!(get::<6, 2, 8>(&src), [6, 7]);
        assert_eq!(get::<8, 0, 8>(&src), []);
    }

    #[test]
    fn put_writes_only_the_named_window() {
        let mut dst = [0u8; 8];
        put::<2, 3, 8>(&mut dst, &[9, 8, 7]);
        assert_eq!(dst, [0, 0, 9, 8, 7, 0, 0, 0]);
        put::<6, 2, 8>(&mut dst, &[1, 2]);
        assert_eq!(dst, [0, 0, 9, 8, 7, 0, 1, 2]);
        put::<0, 1, 8>(&mut dst, &[5]);
        assert_eq!(dst, [5, 0, 9, 8, 7, 0, 1, 2]);
    }
}
