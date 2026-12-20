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

/// A value kept on disk between runs, such as the settings.
pub trait Store<T> {
    /// The stored value, or the default when there is none or it cannot be
    /// read.
    fn load(&self) -> T;

    /// Replaces the stored value.
    ///
    /// # Errors
    ///
    /// When the value cannot be written.
    fn save(&self, value: &T) -> std::io::Result<()>;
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
