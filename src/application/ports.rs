//! The traits the application needs the outside world to implement.

/// The bytes of an open file. Implementations must not change them while the
/// source is alive.
pub trait ByteSource: Send + Sync {
    /// The whole content.
    fn bytes(&self) -> &[u8];
}

impl ByteSource for Vec<u8> {
    fn bytes(&self) -> &[u8] {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vector_is_its_own_bytes() {
        let source = vec![1, 2, 3];
        assert_eq!(ByteSource::bytes(&source), [1, 2, 3]);
    }
}
