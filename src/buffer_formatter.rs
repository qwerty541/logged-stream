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
/// for every buffer; if your formatter has side effects that must, have the filter's
/// [`EventFilter::check`] call [`Event::record`] before it decides.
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
/// [`format_byte`] runs for every byte that is logged, so on a busy stream its cost adds up. Push
/// characters: look up the digits in a table, or let a formatter of this crate append them, as in
/// the example above, which is nearly as fast. `write!(output, "{byte:02x}")` takes more than 10
/// times as long as a table, because it goes through the `std::fmt` machinery for every byte. Pushing
/// the result of a `format!` takes more than 20 times as long, because that also allocates a
/// [`String`] for every byte (`cargo bench --bench buffer-formatter`).
///
/// # Formatting the whole buffer
///
/// Implement [`format_buffer`] as well if the text of a byte depends on its position or on the bytes
/// around it, as in a hexdump or in UTF-8 text, where a character can take several bytes. This
/// formatter shows only the first 4 bytes of a buffer:
///
/// ```
/// use logged_stream::BufferFormatter;
/// use logged_stream::LowercaseHexadecimalFormatter;
///
/// struct TruncatingFormatter(LowercaseHexadecimalFormatter);
///
/// impl BufferFormatter for TruncatingFormatter {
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
/// A formatter that leaves the rendering to another one, for example to count the buffers, should
/// forward all three methods. It compiles without [`format_buffer`], but then uses the provided
/// implementation instead of the wrapped formatter's own. A formatter that changes how each byte
/// looks, like the one that adds `0x` above, should not forward [`format_buffer`], because the
/// wrapped formatter would then render the buffer without the change.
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
    /// `output` may already hold text, such as that of the bytes before this one, so only add to its
    /// end. The separator is added for you.
    fn format_byte(&self, byte: u8, output: &mut String);

    /// Formats `buffer`, the bytes of one read or write, into the message of its record: the text
    /// you see in the log.
    ///
    /// The provided implementation calls [`format_byte`] for every byte, in order, and puts the
    /// separator between two bytes. See [Formatting the whole buffer] for when to write your own.
    ///
    /// [`format_byte`]: BufferFormatter::format_byte
    /// [Formatting the whole buffer]: BufferFormatter#formatting-the-whole-buffer
    fn format_buffer(&self, buffer: &[u8]) -> String {
        format_each_byte(self, buffer, WIDTH_GUESS)
    }
}

// The body of a `BufferFormatter` impl that forwards every method to `**self`. The impls for
// `Box<dyn BufferFormatter>`, for `Arc<T>` and for the `Box` of each provided formatter all use it,
// so that none of them can lose `format_buffer`: without it a wrapper would fall back to the provided
// implementation and silently drop the wrapped formatter's own.
macro_rules! forward_buffer_formatter {
    () => {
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
    };
}

impl BufferFormatter for Box<dyn BufferFormatter> {
    forward_buffer_formatter!();
}

impl<T: BufferFormatter + ?Sized + Sync> BufferFormatter for Arc<T> {
    forward_buffer_formatter!();
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Rendering
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

/// How many characters per byte the provided [`BufferFormatter::format_buffer`] reserves. It cannot know
/// how many `format_byte` will push: this is enough for `0x16` and everything shorter, and a wider
/// format makes the message grow.
const WIDTH_GUESS: usize = 4;

/// The provided [`BufferFormatter::format_buffer`]: every byte of `buffer` as `format_byte` appends it,
/// with the separator between two bytes. The message starts with room for `width` characters per byte
/// and ends without spare capacity, which a logger that keeps the record would keep too.
#[inline]
fn format_each_byte<F>(formatter: &F, buffer: &[u8], width: usize) -> String
where
    F: BufferFormatter + ?Sized,
{
    let separator = formatter.get_separator();
    let output = String::with_capacity(capacity(buffer.len(), width, separator.len()));
    let format_byte = |output: &mut String, byte: u8| formatter.format_byte(byte, output);
    let mut output = match *separator.as_bytes() {
        // Copying a string whose length is known only at run time is a `memcpy` call for every byte,
        // which can cost as much as the byte itself. Pushing a character is not.
        [separator] => join(
            output,
            buffer,
            |output| output.push(char::from(separator)),
            format_byte,
        ),
        _ => join(
            output,
            buffer,
            |output| output.push_str(separator),
            format_byte,
        ),
    };
    output.shrink_to_fit();
    output
}

/// The provided formatters' own `format_buffer`. It gives what [`format_each_byte`] would, but faster:
/// `digits[byte]` holds the digits of `byte` left-aligned in `WIDTH` places, and `length(byte)` says
/// how many of those places they fill, so all the digits of a byte are copied at once, as one
/// fixed-size array, and then cut back to their length. That takes a buffer of bytes, which becomes a
/// `String` through one UTF-8 check at the end.
///
/// The buffer has room for `WIDTH` places per byte, so also for the copy before the cut.
#[inline]
fn render<const WIDTH: usize>(
    formatter: &impl BufferFormatter,
    buffer: &[u8],
    digits: &'static [[u8; WIDTH]; 256],
    length: impl Fn(u8) -> usize + Copy,
) -> String {
    let separator = formatter.get_separator();
    if !separator.is_ascii() {
        // The UTF-8 check is fast only over ASCII text. With a separator such as `→` it would take
        // longer than the copying saves.
        return format_each_byte(formatter, buffer, WIDTH);
    }
    let rendered = Vec::with_capacity(capacity(buffer.len(), WIDTH, separator.len()));
    let push_digits = move |rendered: &mut Vec<u8>, byte: u8| {
        rendered.extend_from_slice(&digits[usize::from(byte)]);
        rendered.truncate(rendered.len() - WIDTH + length(byte));
    };
    let mut rendered = match *separator.as_bytes() {
        [] => join(rendered, buffer, |_| {}, push_digits),
        [separator] => join(
            rendered,
            buffer,
            |rendered| rendered.push(separator),
            push_digits,
        ),
        _ => join(
            rendered,
            buffer,
            |rendered| rendered.extend_from_slice(separator.as_bytes()),
            push_digits,
        ),
    };
    // Does nothing when the digits filled all the room, as they always do but for decimal.
    rendered.shrink_to_fit();
    String::from_utf8(rendered).expect("ASCII digits joined by an ASCII separator are valid UTF-8")
}

/// The provided formatters' `format_byte`, with the digits of `byte` as [`render`] takes them.
#[inline]
fn append_digits<const WIDTH: usize>(
    byte: u8,
    output: &mut String,
    digits: &'static [[u8; WIDTH]; 256],
    length: impl Fn(u8) -> usize,
) {
    for &digit in &digits[usize::from(byte)][..length(byte)] {
        // Digits are ASCII, so the mask changes nothing, but it tells the compiler, which then
        // leaves out the code that pushes a character of more than one byte.
        output.push(char::from(digit & 0x7f));
    }
}

/// Calls `push_byte` for every byte of `buffer`, and `push_separator` between two of them.
#[inline]
fn join<Output>(
    mut output: Output,
    buffer: &[u8],
    push_separator: impl Fn(&mut Output),
    push_byte: impl Fn(&mut Output, u8),
) -> Output {
    let mut bytes = buffer.iter();
    if let Some(&first) = bytes.next() {
        push_byte(&mut output, first);
        for &byte in bytes {
            push_separator(&mut output);
            push_byte(&mut output, byte);
        }
    }
    output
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
// `render` and `append_digits` take them.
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
                append_digits(byte, output, &$digits, $length)
            }

            #[inline]
            fn format_buffer(&self, buffer: &[u8]) -> String {
                render(self, buffer, &$digits, $length)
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
