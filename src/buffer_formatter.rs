use std::borrow::Cow;
use std::fmt;
use std::slice;
use std::sync::Arc;

const DEFAULT_SEPARATOR: &str = ":";

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Trait
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

/// This trait allows to format bytes buffer using [`format_buffer`] method. It should be implemented for
/// structures which are going to be used as formatting part inside [`LoggedStream`].
///
/// [`LoggedStream`] calls [`format_buffer`] lazily, at most once per read or write, and only for the
/// reads and writes that a filter asks to see formatted or that are logged. Do not rely on it running
/// for every buffer; if your formatter has side effects that must, have the filter's
/// [`EventFilter::check`] call [`Event::record`] before it decides.
///
/// # Performance
///
/// The provided [`format_buffer`] calls [`format_byte`] for every byte, so it allocates a [`String`]
/// for each of them, at a cost of tens of nanoseconds per byte. The formatters in this crate override
/// [`format_buffer`] to render the whole buffer into a single [`String`] instead, which with the
/// default separator is about thirty times faster (`cargo bench --bench buffer-formatter`). If your
/// formatter handles a lot of traffic, override [`format_buffer`] as well. If it wraps another
/// formatter, forward [`format_buffer`] to it, as the implementations for `Box` and `Arc` do;
/// otherwise every buffer goes through the provided implementation, however fast the wrapped one is.
///
/// # Wrapping in an `Arc`
///
/// `BufferFormatter` is implemented for `Box<dyn BufferFormatter>` unconditionally, but the blanket
/// impl for `Arc<T>` additionally requires `T: Sync` — because `BufferFormatter` requires `Send`,
/// and `Arc<T>` is `Send` only when `T: Send + Sync`. The concrete formatters in this crate are
/// `Sync`, so `Arc<LowercaseHexadecimalFormatter>` and friends work directly. For an erased trait
/// object you must spell the bound out as `Arc<dyn BufferFormatter + Sync>`; a plain
/// `Arc<dyn BufferFormatter>` does **not** implement `BufferFormatter`.
///
/// [`format_buffer`]: BufferFormatter::format_buffer
/// [`format_byte`]: BufferFormatter::format_byte
/// [`LoggedStream`]: crate::LoggedStream
/// [`EventFilter::check`]: crate::EventFilter::check
/// [`Event::record`]: crate::Event::record
pub trait BufferFormatter: Send + 'static {
    /// This method returns a separator which will be inserted between bytes during [`format_buffer`] method call.
    /// It should be implemented manually.
    ///
    /// [`format_buffer`]: BufferFormatter::format_buffer
    fn get_separator(&self) -> &str;

    /// This method accepts one byte from the buffer and formats it into a [`String`]. It should be implemented
    /// manually.
    fn format_byte(&self, byte: &u8) -> String;

    /// This method accepts a buffer of bytes and formats it into a [`String`]. Its provided implementation calls
    /// [`format_byte`] for every byte and puts the separator between the results. Override it to render the
    /// buffer without a [`String`] per byte, as the formatters in this crate do; see
    /// [Performance](BufferFormatter#performance).
    ///
    /// [`format_byte`]: BufferFormatter::format_byte
    fn format_buffer(&self, buffer: &[u8]) -> String {
        let separator = self.get_separator();
        let mut formatted = String::new();
        for (index, byte) in buffer.iter().enumerate() {
            if index > 0 {
                formatted.push_str(separator);
            }
            formatted.push_str(&self.format_byte(byte));
        }
        // Growing as it goes can leave up to half of the capacity unused, and a logger that keeps
        // the record would keep that too.
        formatted.shrink_to_fit();
        formatted
    }
}

// The body of a `BufferFormatter` impl that forwards every method to `**self`. The impls for
// `Box<dyn BufferFormatter>`, for `Arc<T>` and for the `Box` of each provided formatter all use it,
// so that none of them can lose `format_buffer`: a wrapper without it would fall back to the provided
// implementation, dropping the wrapped formatter's override, which for the provided formatters
// changes nothing but the speed. `box_and_arc_forward_format_buffer` tests it with an override that
// changes the output.
macro_rules! forward_buffer_formatter {
    () => {
        #[inline]
        fn get_separator(&self) -> &str {
            (**self).get_separator()
        }

        #[inline]
        fn format_byte(&self, byte: &u8) -> String {
            (**self).format_byte(byte)
        }

        #[inline]
        fn format_buffer(&self, buffer: &[u8]) -> String {
            (**self).format_buffer(buffer)
        }
    };
}

impl BufferFormatter for Box<dyn BufferFormatter> {
    forward_buffer_formatter!();
}

impl<T: BufferFormatter + ?Sized + Sync> BufferFormatter for Arc<T> {
    forward_buffer_formatter!();
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Rendering for the provided formatters
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

/// Renders `buffer` into a single `String`, allocated once: the digits of each byte, with `separator`
/// between bytes. `digits[byte]` holds the digits of `byte` left-aligned in `WIDTH` places, and
/// `length(byte)` says how many of those places they fill.
///
/// The provided formatters use it for both `format_byte` and `format_buffer`, so the two cannot
/// disagree. Besides allocating once, it avoids copies whose length is known only at run time: each
/// is a `memcpy` call, which would cost about as much per byte as everything else together. So a
/// byte's digits are copied as one fixed-size array and then cut back to their length, and a one-byte
/// separator, such as the default `:`, is pushed as a byte. The result keeps no spare capacity, which
/// a logger that keeps the record would keep too: room is reserved for `WIDTH` places per byte and a
/// separator between each two bytes, which is the exact length for every formatter but decimal, and
/// a decimal result is shrunk to fit afterwards.
#[inline]
fn render<const WIDTH: usize>(
    buffer: &[u8],
    separator: &str,
    digits: &'static [[u8; WIDTH]; 256],
    length: impl Fn(u8) -> usize + Copy,
) -> String {
    if !separator.is_ascii() {
        return render_chars(buffer, separator, digits, length);
    }
    let push_digits = move |rendered: &mut Vec<u8>, byte: u8| {
        rendered.extend_from_slice(&digits[usize::from(byte)]);
        rendered.truncate(rendered.len() - WIDTH + length(byte));
    };
    let mut rendered = match *separator.as_bytes() {
        [] => join(buffer, WIDTH, 0, |_| {}, push_digits),
        [separator_byte] => join(
            buffer,
            WIDTH,
            1,
            |rendered| rendered.push(separator_byte),
            push_digits,
        ),
        _ => join(
            buffer,
            WIDTH,
            separator.len(),
            |rendered| rendered.extend_from_slice(separator.as_bytes()),
            push_digits,
        ),
    };
    // Does nothing when the digits filled all the room, as they always do but for decimal.
    rendered.shrink_to_fit();
    String::from_utf8(rendered).expect("ASCII digits joined by an ASCII separator are valid UTF-8")
}

/// [`render`] for a separator that is not ASCII, such as `→`. The UTF-8 check at the end of
/// [`render`] is fast only over ASCII text, so here the digits go into the `String` directly, one
/// character at a time, which needs no check. That is slower than copying them, but faster than the
/// check would be with such a separator.
fn render_chars<const WIDTH: usize>(
    buffer: &[u8],
    separator: &str,
    digits: &'static [[u8; WIDTH]; 256],
    length: impl Fn(u8) -> usize,
) -> String {
    let mut rendered = String::with_capacity(capacity(buffer.len(), WIDTH, separator.len()));
    for (index, &byte) in buffer.iter().enumerate() {
        if index > 0 {
            rendered.push_str(separator);
        }
        for &digit in &digits[usize::from(byte)][..length(byte)] {
            rendered.push(char::from(digit));
        }
    }
    rendered.shrink_to_fit();
    rendered
}

/// Pushes the digits of every byte of `buffer` with `push_digits`, at most `width` of them, and calls
/// `push_separator`, which pushes `separator_length` bytes, between two bytes. The buffer is allocated
/// once with room for all of it, decimal's copy of three places before the cut included: every byte
/// before that copy took three places at most.
#[inline]
fn join(
    buffer: &[u8],
    width: usize,
    separator_length: usize,
    push_separator: impl Fn(&mut Vec<u8>),
    push_digits: impl Fn(&mut Vec<u8>, u8),
) -> Vec<u8> {
    let mut rendered = Vec::with_capacity(capacity(buffer.len(), width, separator_length));
    let mut bytes = buffer.iter();
    if let Some(&first) = bytes.next() {
        push_digits(&mut rendered, first);
        for &byte in bytes {
            push_separator(&mut rendered);
            push_digits(&mut rendered, byte);
        }
    }
    rendered
}

/// Room for the renderings of `count` bytes, `width` bytes each at most, with a separator of
/// `separator_length` bytes between each two: there is none before the first or after the last.
///
/// `pub(crate)` so that `tests::buffer_formatter` can check it: a result's capacity does not show
/// what was reserved for it, since the result is shrunk to fit.
#[inline]
pub(crate) fn capacity(count: usize, width: usize, separator_length: usize) -> usize {
    count * width + count.saturating_sub(1) * separator_length
}

const DIGITS: &[u8; 16] = b"0123456789abcdef";
const UPPERCASE_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

static LOWERCASE_HEXADECIMAL_DIGITS: [[u8; 2]; 256] = padded_digits(16, DIGITS);
static UPPERCASE_HEXADECIMAL_DIGITS: [[u8; 2]; 256] = padded_digits(16, UPPERCASE_DIGITS);
static OCTAL_DIGITS: [[u8; 3]; 256] = padded_digits(8, DIGITS);
static BINARY_DIGITS: [[u8; 8]; 256] = padded_digits(2, DIGITS);
static DECIMAL_DIGITS: [[u8; 3]; 256] = decimal_digits();

/// The digits of every byte value in base `radix`, padded with leading zeros to `WIDTH` digits, as
/// `format!("{byte:02x}")` and the like render them. Built at compile time.
const fn padded_digits<const WIDTH: usize>(
    radix: usize,
    alphabet: &[u8; 16],
) -> [[u8; WIDTH]; 256] {
    let mut table = [[0; WIDTH]; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut value = byte;
        let mut position = WIDTH;
        while position > 0 {
            position -= 1;
            table[byte][position] = alphabet[value % radix];
            value /= radix;
        }
        byte += 1;
    }
    table
}

/// The decimal digits of every byte value, without leading zeros, as `format!("{byte}")` renders
/// them: they fill the first [`decimal_length`] of three places, and the places after them stay
/// zero. Built at compile time.
const fn decimal_digits() -> [[u8; 3]; 256] {
    let mut table = [[0; 3]; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut value = byte;
        let mut position = decimal_length(byte as u8);
        while position > 0 {
            position -= 1;
            table[byte][position] = DIGITS[value % 10];
            value /= 10;
        }
        byte += 1;
    }
    table
}

/// How many decimal digits `byte` has, from one to three.
#[inline]
const fn decimal_length(byte: u8) -> usize {
    1 + (byte >= 10) as usize + (byte >= 100) as usize
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Macro for Formatter Generation
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

// `$digits` is the formatter's table of every byte's digits and `$length` how many digits a byte has, as
// `render` takes them.
macro_rules! define_formatter {
    (
        $(#[$struct_meta:meta])*
        $name:ident,
        $digits:ident,
        $length:expr
    ) => {
        $(#[$struct_meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name {
            separator: Cow<'static, str>,
        }

        impl $name {
            /// Construct a new instance of
            #[doc = concat!("`", stringify!($name), "`")]
            /// using provided borrowed separator. In case if provided
            /// separator will be [`None`], then default separator (`:`) will be used.
            pub fn new(provided_separator: Option<&str>) -> Self {
                Self {
                    separator: provided_separator
                        .map(|s| Cow::Owned(s.to_string()))
                        .unwrap_or(Cow::Borrowed(DEFAULT_SEPARATOR)),
                }
            }

            /// Construct a new instance of
            #[doc = concat!("`", stringify!($name), "`")]
            /// using provided static borrowed separator. In case if provided
            /// separator will be [`None`], then default separator (`:`) will be used. This method avoids allocation for
            /// static string separators.
            pub fn new_static(provided_separator: Option<&'static str>) -> Self {
                Self {
                    separator: provided_separator
                        .map(Cow::Borrowed)
                        .unwrap_or(Cow::Borrowed(DEFAULT_SEPARATOR)),
                }
            }

            /// Construct a new instance of
            #[doc = concat!("`", stringify!($name), "`")]
            /// using provided owned separator. In case if provided
            /// separator will be [`None`], then default separator (`:`) will be used.
            pub fn new_owned(provided_separator: Option<String>) -> Self {
                Self {
                    separator: provided_separator
                        .map(Cow::Owned)
                        .unwrap_or(Cow::Borrowed(DEFAULT_SEPARATOR)),
                }
            }

            /// Construct a new instance of
            #[doc = concat!("`", stringify!($name), "`")]
            /// using default separator (`:`).
            pub fn new_default() -> Self {
                Self {
                    separator: Cow::Borrowed(DEFAULT_SEPARATOR),
                }
            }
        }

        impl BufferFormatter for $name {
            #[inline]
            fn get_separator(&self) -> &str {
                &self.separator
            }

            #[inline]
            fn format_byte(&self, byte: &u8) -> String {
                render(slice::from_ref(byte), "", &$digits, $length)
            }

            #[inline]
            fn format_buffer(&self, buffer: &[u8]) -> String {
                render(buffer, &self.separator, &$digits, $length)
            }
        }

        impl BufferFormatter for Box<$name> {
            forward_buffer_formatter!();
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new_default()
            }
        }

        impl From<Cow<'static, str>> for $name {
            fn from(separator: Cow<'static, str>) -> Self {
                Self { separator }
            }
        }

        impl From<&str> for $name {
            fn from(separator: &str) -> Self {
                Self::new(Some(separator))
            }
        }

        impl From<String> for $name {
            fn from(separator: String) -> Self {
                Self::new_owned(Some(separator))
            }
        }

        impl From<Option<&str>> for $name {
            fn from(separator: Option<&str>) -> Self {
                Self::new(separator)
            }
        }

        impl From<Option<String>> for $name {
            fn from(separator: Option<String>) -> Self {
                Self::new_owned(separator)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}(separator: {:?})", stringify!($name), self.separator)
            }
        }
    };
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Formatters definitions
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

define_formatter!(
    /// This implementation of [`BufferFormatter`] trait formats provided bytes buffer in decimal number system.
    DecimalFormatter,
    DECIMAL_DIGITS,
    decimal_length
);

define_formatter!(
    /// This implementation of [`BufferFormatter`] trait formats provided bytes buffer in octal number system.
    OctalFormatter,
    OCTAL_DIGITS,
    |_| 3
);

define_formatter!(
    /// This implementation of [`BufferFormatter`] trait formats provided bytes buffer in hexadecimal number system.
    UppercaseHexadecimalFormatter,
    UPPERCASE_HEXADECIMAL_DIGITS,
    |_| 2
);

define_formatter!(
    /// This implementation of [`BufferFormatter`] trait formats provided bytes buffer in hexadecimal number system.
    LowercaseHexadecimalFormatter,
    LOWERCASE_HEXADECIMAL_DIGITS,
    |_| 2
);

define_formatter!(
    /// This implementation of [`BufferFormatter`] trait formats provided bytes buffer in binary number system.
    BinaryFormatter,
    BINARY_DIGITS,
    |_| 8
);
