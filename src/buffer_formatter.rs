use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

const DEFAULT_SEPARATOR: &str = ":";

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Trait
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

/// This trait allows to format bytes buffer using [`format_buffer`] method. It should be implemented for
/// structures which are going to be used as formatting part inside [`LoggedStream`].
///
/// To write a formatter, implement two small methods: [`get_separator`] returns what goes between two
/// bytes, and [`format_byte`] appends the text of one byte to the message. The provided
/// [`format_buffer`] does the rest.
///
/// [`LoggedStream`] calls [`format_buffer`] lazily, at most once per read or write, and only for the
/// reads and writes that a filter asks to see formatted or that are logged. Do not rely on it running
/// for every buffer. If your formatter has to see every read and write, for example to count them, use
/// a filter whose [`EventFilter::check`] calls [`Event::record`] before it decides.
///
/// # Examples
///
/// A formatter that renders each byte as `0x`-prefixed hexadecimal. The separator and the digits come
/// from a formatter of this crate:
///
/// ```
/// use logged_stream::BufferFormatter;
/// use logged_stream::LowercaseHexadecimalFormatter;
///
/// struct PrefixedHexadecimalFormatter(LowercaseHexadecimalFormatter);
///
/// impl BufferFormatter for PrefixedHexadecimalFormatter {
///     fn get_separator(&self) -> &str {
///         self.0.get_separator()
///     }
///
///     fn format_byte(&self, byte: u8, output: &mut String) {
///         output.push_str("0x");
///         self.0.format_byte(byte, output);
///     }
/// }
///
/// let hexadecimal = LowercaseHexadecimalFormatter::new(Some(" "));
/// let formatter = PrefixedHexadecimalFormatter(hexadecimal);
/// assert_eq!(formatter.format_buffer(&[0x16, 0x03, 0x01]), "0x16 0x03 0x01");
/// ```
///
/// # Performance
///
/// [`format_byte`] runs for every byte that gets formatted, so on a busy stream its cost adds up. Push
/// characters: let a formatter of this crate append the digits, as in the example above, or look them
/// up in a table of your own. `write!(output, "{byte:02x}")` takes about 10 times as long, because it
/// goes through the `std::fmt` machinery for every byte. Pushing the result of a `format!` takes about
/// 25 times as long, because that also allocates a [`String`] for every byte
/// (`cargo bench --bench buffer-formatter`).
///
/// # Formatting the whole buffer
///
/// Implement [`format_buffer`] as well if the text of a byte depends on its position or on the bytes
/// around it, as in a hexdump or in UTF-8 text, where a character can take several bytes. Your method
/// replaces the provided one, so it has to add the separators itself, and it must not call
/// `self.format_buffer`, which would call your method again without end. To change the message of
/// another formatter, wrap that one. This formatter shows only the first 4 bytes of a buffer:
///
/// ```
/// use logged_stream::BufferFormatter;
/// use logged_stream::LowercaseHexadecimalFormatter;
///
/// struct TruncatingFormatter<F>(F);
///
/// impl<F: BufferFormatter> BufferFormatter for TruncatingFormatter<F> {
///     fn get_separator(&self) -> &str {
///         self.0.get_separator()
///     }
///
///     fn format_byte(&self, byte: u8, output: &mut String) {
///         self.0.format_byte(byte, output);
///     }
///
///     fn format_buffer(&self, buffer: &[u8]) -> String {
///         if buffer.len() > 4 {
///             self.0.format_buffer(&buffer[..4]) + "..."
///         } else {
///             self.0.format_buffer(buffer)
///         }
///     }
/// }
///
/// let formatter = TruncatingFormatter(LowercaseHexadecimalFormatter::new_default());
/// assert_eq!(formatter.format_buffer(&[1, 2, 3, 4, 5]), "01:02:03:04...");
/// assert_eq!(formatter.format_buffer(&[1, 2]), "01:02");
/// ```
///
/// [`LoggedStream`] calls only [`format_buffer`], but a formatter that wraps yours may call the other
/// two methods, so they should give something sensible too.
///
/// # Wrapping another formatter
///
/// A formatter that leaves the formatting to another one, for example to count the buffers that get
/// formatted, should forward all three methods. It compiles without [`format_buffer`], but then the
/// provided method runs instead of the wrapped formatter's own. A formatter that changes the text of
/// each byte, like the one that adds `0x` above, or the separator, should not forward
/// [`format_buffer`], because the wrapped formatter would then format the buffer without the change.
///
/// # Wrapping in a `Box` or an `Arc`
///
/// A `Box<T>` is a formatter whenever `T` is one, so you can box a formatter of your own as it is or
/// as a `Box<dyn BufferFormatter>`. For an `Arc<T>`, `T` must be `Sync` as well, because
/// `BufferFormatter` requires `Send`, and `Arc<T>` is `Send` only when `T: Send + Sync`. The concrete
/// formatters in this crate are `Sync`, so `Arc<LowercaseHexadecimalFormatter>` and friends work
/// directly. For an erased trait object you must spell the bound out as
/// `Arc<dyn BufferFormatter + Sync>`; a plain `Arc<dyn BufferFormatter>` does **not** implement
/// `BufferFormatter`.
///
/// [`get_separator`]: BufferFormatter::get_separator
/// [`format_byte`]: BufferFormatter::format_byte
/// [`format_buffer`]: BufferFormatter::format_buffer
/// [`LoggedStream`]: crate::LoggedStream
/// [`EventFilter::check`]: crate::EventFilter::check
/// [`Event::record`]: crate::Event::record
pub trait BufferFormatter: Send + 'static {
    /// Returns the separator that [`format_buffer`] puts between two bytes, or `""` for none.
    ///
    /// [`format_buffer`]: BufferFormatter::format_buffer
    fn get_separator(&self) -> &str;

    /// Appends the text of one byte to `output`, the message being built.
    ///
    /// The text can have any length, which need not be the same for every byte. `output` may already
    /// hold text, such as that of the bytes before this one, so only add to its end. Do not add the
    /// separator or reserve memory: [`format_buffer`] does both.
    ///
    /// [`format_buffer`]: BufferFormatter::format_buffer
    fn format_byte(&self, byte: u8, output: &mut String);

    /// Formats `buffer`, the bytes of one read or write, into the message of its record: the text
    /// you see in the log. `buffer` can be empty, as it is for a synchronous read at the end of a
    /// stream.
    ///
    /// The provided implementation calls [`format_byte`] for every byte, in order, and puts the
    /// separator between two bytes. See [Formatting the whole buffer] for when to write your own.
    ///
    /// [`format_byte`]: BufferFormatter::format_byte
    /// [Formatting the whole buffer]: BufferFormatter#formatting-the-whole-buffer
    fn format_buffer(&self, buffer: &[u8]) -> String {
        let mut output = String::new();
        let Some((&first, rest)) = buffer.split_first() else {
            return output;
        };
        let separator = self.get_separator();
        self.format_byte(first, &mut output);
        // The first byte shows how much room the others need. If they need more, `output` grows.
        let room = rest.len().saturating_mul(separator.len() + output.len());
        let mut output = with_room(output, room);
        match *separator.as_bytes() {
            // A separator of one byte gets a loop of its own: copying a string whose length is known
            // only at run time is a `memcpy` call for every byte, which can cost more than the byte
            // itself. A `str` of one byte is always ASCII; the range lets the compiler know.
            [separator @ 0..=0x7f] => {
                for &byte in rest {
                    output.push(char::from(separator));
                    self.format_byte(byte, &mut output);
                }
            }
            _ => {
                for &byte in rest {
                    output.push_str(separator);
                    self.format_byte(byte, &mut output);
                }
            }
        }
        // A logger that keeps the record would keep the spare room too.
        output.shrink_to_fit();
        output
    }
}

/// Returns `output` with room for `room` more bytes, or as it is if there is not that much memory.
/// `room` is only an estimate, which an unusually long first byte makes far too high, so it must not be
/// able to fail.
///
/// It takes the `String` by value and returns it on purpose. With a `&mut String`, or with the
/// reservation in `format_buffer` itself, the compiler makes the loops there up to twice as slow.
fn with_room(mut output: String, room: usize) -> String {
    let _ = output.try_reserve_exact(room);
    output
}

// `Box` and `Arc` forward `format_buffer` too. They would compile without it, but then fall back to the
// provided implementation and silently drop the wrapped formatter's own.
impl<T: BufferFormatter + ?Sized> BufferFormatter for Box<T> {
    #[inline]
    fn get_separator(&self) -> &str {
        (**self).get_separator()
    }

    #[inline]
    fn format_byte(&self, byte: u8, output: &mut String) {
        (**self).format_byte(byte, output)
    }

    #[inline]
    fn format_buffer(&self, buffer: &[u8]) -> String {
        (**self).format_buffer(buffer)
    }
}

impl<T: BufferFormatter + ?Sized + Sync> BufferFormatter for Arc<T> {
    #[inline]
    fn get_separator(&self) -> &str {
        (**self).get_separator()
    }

    #[inline]
    fn format_byte(&self, byte: u8, output: &mut String) {
        (**self).format_byte(byte, output)
    }

    #[inline]
    fn format_buffer(&self, buffer: &[u8]) -> String {
        (**self).format_buffer(buffer)
    }
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Digits
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

const DIGITS: &[u8; 16] = b"0123456789abcdef";
const UPPERCASE_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

// The digits of every byte value, from 0 to 255, one after another, each in the same number of places.
// Built at compile time.
//
// Keep them constants. `format_byte` is compiled in the crate that uses a formatter, where the compiler
// knows the content of a constant, but not of a static from another crate. With statics, every copy in
// `append_digits` is a `memcpy` call, and formatting takes up to 6 times as long.
const LOWERCASE_HEXADECIMAL_DIGITS: &str = as_text(&padded_digits::<{ 256 * 2 }>(16, DIGITS));
const UPPERCASE_HEXADECIMAL_DIGITS: &str =
    as_text(&padded_digits::<{ 256 * 2 }>(16, UPPERCASE_DIGITS));
const OCTAL_DIGITS: &str = as_text(&padded_digits::<{ 256 * 3 }>(8, DIGITS));
const BINARY_DIGITS: &str = as_text(&padded_digits::<{ 256 * 8 }>(2, DIGITS));
const DECIMAL_DIGITS: &str = as_text(&decimal_digits());

/// The digits of every byte value in base `radix`, padded with leading zeros to the same number of
/// places, as `format!("{byte:02x}")` and the like render them.
const fn padded_digits<const LENGTH: usize>(radix: usize, alphabet: &[u8; 16]) -> [u8; LENGTH] {
    let width = LENGTH / 256;
    let mut digits = [0; LENGTH];
    let mut byte = 0;
    while byte < 256 {
        let mut value = byte;
        let mut position = width;
        while position > 0 {
            position -= 1;
            digits[byte * width + position] = alphabet[value % radix];
            value /= radix;
        }
        byte += 1;
    }
    digits
}

/// The decimal digits of every byte value, without leading zeros, as `format!("{byte}")` renders
/// them: they fill the first [`decimal_length`] of three places, and the places after them stay zero.
const fn decimal_digits() -> [u8; 256 * 3] {
    let mut digits = [0; 256 * 3];
    let mut byte = 0;
    while byte < 256 {
        let mut value = byte;
        let mut position = decimal_length(byte as u8);
        while position > 0 {
            position -= 1;
            digits[byte * 3 + position] = DIGITS[value % 10];
            value /= 10;
        }
        byte += 1;
    }
    digits
}

/// How many decimal digits `byte` has, from one to three.
#[inline]
const fn decimal_length(byte: u8) -> usize {
    1 + (byte >= 10) as usize + (byte >= 100) as usize
}

const fn as_text(digits: &'static [u8]) -> &'static str {
    match std::str::from_utf8(digits) {
        Ok(text) => text,
        Err(_) => panic!("digits are ASCII"),
    }
}

/// Appends the digits of `byte`: they fill the first `length` of its places in `digits`, one of the
/// constants above.
///
/// It copies all the places at once and then cuts off the unused ones, which only decimal numbers
/// have. That is faster than copying only the digits, because the compiler knows how long the copy is.
#[inline]
fn append_digits(byte: u8, output: &mut String, digits: &str, length: usize) {
    let width = digits.len() / 256;
    let start = usize::from(byte) * width;
    output.push_str(&digits[start..start + width]);
    output.truncate(output.len() - width + length);
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Macro for Formatter Generation
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

// `$digits` holds the digits of every byte value, and `$length` says how many of them a byte has, as
// `append_digits` takes them.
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
            fn format_byte(&self, byte: u8, output: &mut String) {
                append_digits(byte, output, $digits, $length(byte))
            }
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
