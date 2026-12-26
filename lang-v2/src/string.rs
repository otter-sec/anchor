//! A UTF-8 string backed by Anchor's allocator-aware [`crate::Vec`].

use {
    crate::Vec,
    core::{
        borrow::Borrow,
        fmt,
        hash::{Hash, Hasher},
        ops::Deref,
        str,
    },
    wincode::{SchemaRead, SchemaWrite},
};

/// An owned, UTF-8 string that can be used by generated code on and off chain.
///
/// The bytes use the same configured sequence representation as `Vec<u8>`,
/// which keeps this type compatible with Anchor's Borsh-shaped wire format.
pub struct String {
    bytes: Vec<u8>,
}

impl String {
    /// Creates an empty string.
    pub const fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    /// Creates a string after validating that `bytes` is UTF-8.
    pub fn from_utf8(bytes: Vec<u8>) -> Result<Self, str::Utf8Error> {
        str::from_utf8(bytes.as_slice())?;
        Ok(Self { bytes })
    }

    /// Returns the string as a UTF-8 slice.
    pub fn as_str(&self) -> &str {
        // The only way to construct a String is through a constructor that
        // validates UTF-8 or through SchemaRead below, which does the same.
        unsafe { str::from_utf8_unchecked(self.bytes.as_slice()) }
    }

    /// Returns the UTF-8 bytes in this string.
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// Returns the number of bytes in this string.
    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Returns whether this string contains no bytes.
    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Appends a UTF-8 string slice.
    pub fn push_str(&mut self, value: &str) {
        self.bytes.extend_from_slice(value.as_bytes());
    }
}

impl Default for String {
    fn default() -> Self {
        Self::new()
    }
}

impl Clone for String {
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes.clone(),
        }
    }
}

impl From<&str> for String {
    fn from(value: &str) -> Self {
        Self::from_utf8(Vec::from(value)).expect("a string slice is valid UTF-8")
    }
}

impl From<alloc::string::String> for String {
    fn from(value: alloc::string::String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<String> for alloc::string::String {
    fn from(value: String) -> Self {
        value.as_str().into()
    }
}

impl TryFrom<Vec<u8>> for String {
    type Error = str::Utf8Error;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        Self::from_utf8(value)
    }
}

impl AsRef<str> for String {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for String {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl Deref for String {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

impl fmt::Debug for String {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(formatter)
    }
}

impl fmt::Display for String {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl PartialEq for String {
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl PartialEq<&str> for String {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl Eq for String {}

impl PartialOrd for String {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        self.as_str().partial_cmp(other.as_str())
    }
}

impl Ord for String {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl Hash for String {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_str().hash(state);
    }
}

unsafe impl<C> SchemaWrite<C> for String
where
    C: wincode::config::Config,
{
    type Src = Self;

    fn size_of(value: &Self::Src) -> wincode::WriteResult<usize> {
        <Vec<u8> as SchemaWrite<C>>::size_of(&value.bytes)
    }

    fn write(writer: impl wincode::io::Writer, value: &Self::Src) -> wincode::WriteResult<()> {
        <Vec<u8> as SchemaWrite<C>>::write(writer, &value.bytes)
    }
}

unsafe impl<'de, C> SchemaRead<'de, C> for String
where
    C: wincode::config::Config,
{
    type Dst = Self;

    fn read(
        reader: impl wincode::io::Reader<'de>,
        dst: &mut core::mem::MaybeUninit<Self::Dst>,
    ) -> wincode::ReadResult<()> {
        let bytes = <Vec<u8> as SchemaRead<'de, C>>::get(reader)?;
        str::from_utf8(bytes.as_slice())
            .map_err(|_| wincode::ReadError::Custom("string is not valid UTF-8"))?;
        dst.write(Self { bytes });
        Ok(())
    }
}
