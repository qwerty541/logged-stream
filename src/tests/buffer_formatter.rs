//! The provided formatters: formatting bytes and buffers (every byte value, as 0.9 rendered it),
//! separators and the constructors and `From` conversions that set them, `Default`, `Clone`,
//! `PartialEq`, `Hash` and `Display`, and the trait bounds (`Send`, `Unpin`, object safety, `Box` and
//! `Arc`). Also the trait's provided `format_buffer` and the memory it reserves, and the forwarding
//! of every method through `Box` and `Arc`.

use super::helpers::assert_send;
use super::helpers::assert_unpin;
use crate::BinaryFormatter;
use crate::BufferFormatter;
use crate::DecimalFormatter;
use crate::LowercaseHexadecimalFormatter;
use crate::OctalFormatter;
use crate::UppercaseHexadecimalFormatter;
use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::Arc;
use std::thread;

const FORMATTING_TEST_VALUES: &[u8] = &[10, 11, 12, 13, 14, 15, 16, 17, 18];

#[test]
fn buffer_formatting() {
    let lowercase_hexadecimal = LowercaseHexadecimalFormatter::new_default();
    let uppercase_hexadecimal = UppercaseHexadecimalFormatter::new_default();
    let decimal = DecimalFormatter::new_default();
    let octal = OctalFormatter::new_default();
    let binary = BinaryFormatter::new_default();

    assert_eq!(
        lowercase_hexadecimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0a:0b:0c:0d:0e:0f:10:11:12")
    );
    assert_eq!(
        uppercase_hexadecimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0A:0B:0C:0D:0E:0F:10:11:12")
    );
    assert_eq!(
        decimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10:11:12:13:14:15:16:17:18")
    );
    assert_eq!(
        octal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("012:013:014:015:016:017:020:021:022")
    );
    assert_eq!(
        binary.format_buffer(FORMATTING_TEST_VALUES),
        String::from(
            "00001010:00001011:00001100:00001101:00001110:00001111:00010000:00010001:00010010"
        )
    );
}

#[test]
fn custom_separator() {
    let lowercase_hexadecimal = LowercaseHexadecimalFormatter::new(Some("-"));
    let uppercase_hexadecimal = UppercaseHexadecimalFormatter::new(Some("-"));
    let decimal = DecimalFormatter::new(Some("-"));
    let octal = OctalFormatter::new(Some("-"));
    let binary = BinaryFormatter::new(Some("-"));

    assert_eq!(
        lowercase_hexadecimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0a-0b-0c-0d-0e-0f-10-11-12")
    );
    assert_eq!(
        uppercase_hexadecimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0A-0B-0C-0D-0E-0F-10-11-12")
    );
    assert_eq!(
        decimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10-11-12-13-14-15-16-17-18")
    );
    assert_eq!(
        octal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("012-013-014-015-016-017-020-021-022")
    );
    assert_eq!(
        binary.format_buffer(FORMATTING_TEST_VALUES),
        String::from(
            "00001010-00001011-00001100-00001101-00001110-00001111-00010000-00010001-00010010"
        )
    );
}

#[test]
fn static_separator() {
    // new_static should produce same results as new, just without allocation
    let lowercase_hexadecimal = LowercaseHexadecimalFormatter::new_static(Some("-"));
    let uppercase_hexadecimal = UppercaseHexadecimalFormatter::new_static(Some("-"));
    let decimal = DecimalFormatter::new_static(Some("-"));
    let octal = OctalFormatter::new_static(Some("-"));
    let binary = BinaryFormatter::new_static(Some("-"));

    assert_eq!(
        lowercase_hexadecimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0a-0b-0c-0d-0e-0f-10-11-12")
    );
    assert_eq!(
        uppercase_hexadecimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0A-0B-0C-0D-0E-0F-10-11-12")
    );
    assert_eq!(
        decimal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10-11-12-13-14-15-16-17-18")
    );
    assert_eq!(
        octal.format_buffer(FORMATTING_TEST_VALUES),
        String::from("012-013-014-015-016-017-020-021-022")
    );
    assert_eq!(
        binary.format_buffer(FORMATTING_TEST_VALUES),
        String::from(
            "00001010-00001011-00001100-00001101-00001110-00001111-00010000-00010001-00010010"
        )
    );
}

#[test]
fn owned_separator() {
    // Test new_owned with runtime strings
    let runtime_sep = String::from(" | ");
    let formatter = DecimalFormatter::new_owned(Some(runtime_sep));
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18")
    );

    // Test with None (should use default)
    let formatter = OctalFormatter::new_owned(None);
    assert_eq!(formatter.get_separator(), ":");
}

#[test]
fn from_cow() {
    // Test with borrowed Cow
    let sep_borrowed: Cow<'static, str> = Cow::Borrowed(" | ");
    let formatter = DecimalFormatter::from(sep_borrowed);
    assert_eq!(formatter.get_separator(), " | ");

    // Test with owned Cow
    let sep_owned: Cow<'static, str> = Cow::Owned(String::from(" | "));
    let formatter = OctalFormatter::from(sep_owned);
    assert_eq!(formatter.get_separator(), " | ");

    // Test using .into()
    let formatter: UppercaseHexadecimalFormatter = Cow::Borrowed("-").into();
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0A-0B-0C-0D-0E-0F-10-11-12")
    );

    // Test all formatters
    let lowercase_hex: LowercaseHexadecimalFormatter = Cow::Borrowed(" ").into();
    let binary: BinaryFormatter = Cow::<'static, str>::Owned(String::from(",")).into();

    assert_eq!(lowercase_hex.get_separator(), " ");
    assert_eq!(binary.get_separator(), ",");
}

#[test]
fn from_static_str() {
    // Test From<&str> with string literals
    let formatter = DecimalFormatter::from("-");
    assert_eq!(formatter.get_separator(), "-");
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10-11-12-13-14-15-16-17-18")
    );

    // Test using .into()
    let formatter: OctalFormatter = " | ".into();
    assert_eq!(formatter.get_separator(), " | ");

    // Test with runtime &str (this is the key improvement)
    let runtime_string = String::from(" -> ");
    let runtime_str: &str = runtime_string.as_str();
    let formatter: UppercaseHexadecimalFormatter = runtime_str.into();
    assert_eq!(formatter.get_separator(), " -> ");
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0A -> 0B -> 0C -> 0D -> 0E -> 0F -> 10 -> 11 -> 12")
    );

    // Test all formatter types
    let _decimal: DecimalFormatter = " ".into();
    let _octal: OctalFormatter = ",".into();
    let _uppercase_hex: UppercaseHexadecimalFormatter = "-".into();
    let _lowercase_hex: LowercaseHexadecimalFormatter = "::".into();
    let _binary: BinaryFormatter = "_".into();
}

#[test]
fn from_string() {
    // Test From<String>
    let separator = String::from(" -> ");
    let formatter = DecimalFormatter::from(separator);
    assert_eq!(formatter.get_separator(), " -> ");
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10 -> 11 -> 12 -> 13 -> 14 -> 15 -> 16 -> 17 -> 18")
    );

    // Test using .into()
    let formatter: UppercaseHexadecimalFormatter = String::from(" ").into();
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("0A 0B 0C 0D 0E 0F 10 11 12")
    );

    // Test all formatter types
    let _decimal: DecimalFormatter = String::from("-").into();
    let _octal: OctalFormatter = String::from(",").into();
    let _uppercase_hex: UppercaseHexadecimalFormatter = String::from("::").into();
    let _lowercase_hex: LowercaseHexadecimalFormatter = String::from(" | ").into();
    let _binary: BinaryFormatter = String::from("_").into();
}

#[test]
fn from_option_static_str() {
    // Test From<Option<&str>> with Some
    let formatter = DecimalFormatter::from(Some("-"));
    assert_eq!(formatter.get_separator(), "-");

    // Test From<Option<&str>> with None (should use default)
    let formatter = OctalFormatter::from(None as Option<&str>);
    assert_eq!(formatter.get_separator(), ":");

    // Test using .into()
    let formatter: UppercaseHexadecimalFormatter = Some(" ").into();
    assert_eq!(formatter.get_separator(), " ");

    let formatter: LowercaseHexadecimalFormatter = (None as Option<&str>).into();
    assert_eq!(formatter.get_separator(), ":");

    // Test with runtime &str
    let runtime_string = String::from(" | ");
    let runtime_str: &str = runtime_string.as_str();
    let formatter: BinaryFormatter = Some(runtime_str).into();
    assert_eq!(formatter.get_separator(), " | ");

    // Test all formatter types
    let _decimal: DecimalFormatter = Some("->").into();
    let _octal: OctalFormatter = (None as Option<&str>).into();
    let _uppercase_hex: UppercaseHexadecimalFormatter = Some(",").into();
    let _lowercase_hex: LowercaseHexadecimalFormatter = Some("::").into();
    let _binary: BinaryFormatter = (None as Option<&str>).into();
}

#[test]
fn from_option_string() {
    // Test From<Option<String>> with Some
    let separator = Some(String::from(" | "));
    let formatter = DecimalFormatter::from(separator);
    assert_eq!(formatter.get_separator(), " | ");

    // Test From<Option<String>> with None (should use default)
    let formatter = BinaryFormatter::from(None as Option<String>);
    assert_eq!(formatter.get_separator(), ":");

    // Test using .into()
    let formatter: UppercaseHexadecimalFormatter = Some(String::from("-")).into();
    assert_eq!(formatter.get_separator(), "-");

    let formatter: OctalFormatter = (None as Option<String>).into();
    assert_eq!(formatter.get_separator(), ":");

    // Test all formatter types
    let _decimal: DecimalFormatter = Some(String::from("::")).into();
    let _octal: OctalFormatter = (None as Option<String>).into();
    let _uppercase_hex: UppercaseHexadecimalFormatter = Some(String::from(" ")).into();
    let _lowercase_hex: LowercaseHexadecimalFormatter = Some(String::from(",")).into();
    let _binary: BinaryFormatter = (None as Option<String>).into();
}

#[test]
fn every_byte_value() {
    assert_renders_like_format(LowercaseHexadecimalFormatter::new, |byte| {
        format!("{byte:02x}")
    });
    assert_renders_like_format(UppercaseHexadecimalFormatter::new, |byte| {
        format!("{byte:02X}")
    });
    assert_renders_like_format(DecimalFormatter::new, |byte| format!("{byte}"));
    assert_renders_like_format(OctalFormatter::new, |byte| format!("{byte:03o}"));
    assert_renders_like_format(BinaryFormatter::new, |byte| format!("{byte:08b}"));
}

#[test]
fn capacity_fits_the_rendering() {
    // A record keeps its message's capacity for as long as a logger keeps the record, so a message
    // must not keep room it does not use. The first byte decides how much is reserved, and decimal
    // numbers differ in width: a short first one reserves too little, and a long one too much. A few
    // bytes more are fine, as an allocator may round up.
    let mut short_first = [255; 1_000];
    short_first[0] = 1;
    let mut long_first = [1; 1_000];
    long_first[0] = 255;
    let buffers: [&[u8]; 4] = [&[0xab], &[1, 22, 255], &short_first, &long_first];
    for separator in ["", ":", "→", "-".repeat(100).as_str()] {
        let formatters: [Box<dyn BufferFormatter>; 5] = [
            Box::new(LowercaseHexadecimalFormatter::new(Some(separator))),
            Box::new(UppercaseHexadecimalFormatter::new(Some(separator))),
            Box::new(DecimalFormatter::new(Some(separator))),
            Box::new(OctalFormatter::new(Some(separator))),
            Box::new(BinaryFormatter::new(Some(separator))),
        ];
        for formatter in &formatters {
            for buffer in buffers {
                let formatted = formatter.format_buffer(buffer);
                assert!(
                    formatted.capacity() - formatted.len() <= 16,
                    "{} bytes reserved for the {} of {} bytes, separator {} bytes",
                    formatted.capacity(),
                    formatted.len(),
                    buffer.len(),
                    separator.len()
                );
            }
        }
    }
}

#[test]
fn edge_cases() {
    let formatter = DecimalFormatter::new_default();

    // Empty buffer
    assert_eq!(formatter.format_buffer(&[]), "");

    // Single byte
    assert_eq!(formatter.format_buffer(&[42]), "42");

    // Multi-character separator
    let formatter = DecimalFormatter::new(Some(" -> "));
    assert_eq!(formatter.format_buffer(&[1, 2, 3]), "1 -> 2 -> 3");

    // Empty string separator
    let formatter = DecimalFormatter::new(Some(""));
    assert_eq!(formatter.format_buffer(&[10, 11, 12]), "101112");
}

#[test]
fn default_trait() {
    // Test Default implementation
    let decimal = DecimalFormatter::default();
    let octal = OctalFormatter::default();
    let uppercase_hex = UppercaseHexadecimalFormatter::default();
    let lowercase_hex = LowercaseHexadecimalFormatter::default();
    let binary = BinaryFormatter::default();

    // All should use default separator
    assert_eq!(decimal.get_separator(), ":");
    assert_eq!(octal.get_separator(), ":");
    assert_eq!(uppercase_hex.get_separator(), ":");
    assert_eq!(lowercase_hex.get_separator(), ":");
    assert_eq!(binary.get_separator(), ":");
}

#[test]
fn clone() {
    // Test Clone trait
    let original = DecimalFormatter::new(Some("-"));
    let cloned = original.clone();

    assert_eq!(original.get_separator(), cloned.get_separator());
    assert_eq!(
        original.format_buffer(&[1, 2, 3]),
        cloned.format_buffer(&[1, 2, 3])
    );

    // Verify they're independent (though Cow makes this subtle)
    let original_result = original.format_buffer(&[10, 20]);
    let cloned_result = cloned.format_buffer(&[10, 20]);
    assert_eq!(original_result, cloned_result);
}

#[test]
fn arc_impl() {
    // Test Arc<T> implementation
    let formatter = Arc::new(DecimalFormatter::new(Some(" -> ")));
    assert_eq!(formatter.get_separator(), " -> ");
    assert_eq!(
        formatter.format_buffer(FORMATTING_TEST_VALUES),
        String::from("10 -> 11 -> 12 -> 13 -> 14 -> 15 -> 16 -> 17 -> 18")
    );

    // Test Arc can be cloned and shared
    let formatter_clone = Arc::clone(&formatter);
    assert_eq!(formatter_clone.format_buffer(&[42, 43]), "42 -> 43");

    // Test all formatter types with Arc
    let octal = Arc::new(OctalFormatter::new_default());
    assert_eq!(octal.format_buffer(&[8, 9, 10]), "010:011:012");

    let uppercase_hex = Arc::new(UppercaseHexadecimalFormatter::new(Some(",")));
    assert_eq!(uppercase_hex.format_buffer(&[255, 254]), "FF,FE");

    let lowercase_hex = Arc::new(LowercaseHexadecimalFormatter::new(Some(" ")));
    assert_eq!(lowercase_hex.format_buffer(&[0xAB, 0xCD]), "ab cd");

    let binary = Arc::new(BinaryFormatter::new(Some("|")));
    assert_eq!(binary.format_buffer(&[3, 7]), "00000011|00000111");
}

#[test]
fn arc_trait_object() {
    // Test Arc<dyn BufferFormatter + Sync>
    let formatter: Arc<dyn BufferFormatter + Sync> = Arc::new(DecimalFormatter::new(Some("-")));

    assert_eq!(formatter.get_separator(), "-");
    assert_eq!(formatter.format_buffer(&[1, 2, 3]), "1-2-3");

    // Test with different formatter types
    let formatters: Vec<Arc<dyn BufferFormatter + Sync>> = vec![
        Arc::new(DecimalFormatter::new_default()),
        Arc::new(OctalFormatter::new_default()),
        Arc::new(UppercaseHexadecimalFormatter::new_default()),
        Arc::new(LowercaseHexadecimalFormatter::new_default()),
        Arc::new(BinaryFormatter::new_default()),
    ];

    let data = vec![10u8];
    let results: Vec<String> = formatters.iter().map(|f| f.format_buffer(&data)).collect();

    assert_eq!(results[0], "10"); // Decimal
    assert_eq!(results[1], "012"); // Octal
    assert_eq!(results[2], "0A"); // Uppercase Hex
    assert_eq!(results[3], "0a"); // Lowercase Hex
    assert_eq!(results[4], "00001010"); // Binary

    // Test Arc trait object can be cloned
    let formatter_clone = Arc::clone(&formatters[0]);
    assert_eq!(formatter_clone.format_buffer(&[42]), "42");
}

#[test]
fn arc_thread_safety() {
    // Test that Arc<T: BufferFormatter> can be shared across threads
    let formatter = Arc::new(DecimalFormatter::new(Some(" | ")));
    let formatter_clone = Arc::clone(&formatter);

    let handle = thread::spawn(move || formatter_clone.format_buffer(&[1, 2, 3, 4, 5]));

    let result = handle.join().unwrap();
    assert_eq!(result, "1 | 2 | 3 | 4 | 5");

    // Original formatter still works
    assert_eq!(formatter.format_buffer(&[10, 20]), "10 | 20");
}

#[test]
fn arc_wrapper_types() {
    // Test that Arc types work
    let arc_formatter = Arc::new(OctalFormatter::new(Some("-")));
    assert_eq!(arc_formatter.format_buffer(&[8, 9]), "010-011");

    // Test Arc trait object
    let arc_trait: Arc<dyn BufferFormatter + Sync> = Arc::new(DecimalFormatter::new(Some(" ")));
    assert_eq!(arc_trait.format_buffer(&[1, 2, 3]), "1 2 3");
}

/// Overrides `format_buffer` with something its other two methods would not give, so a test can tell
/// whether the override or the provided implementation ran.
struct LengthFormatter;

impl BufferFormatter for LengthFormatter {
    fn get_separator(&self) -> &str {
        "|"
    }

    fn format_byte(&self, _byte: u8, output: &mut String) {
        output.push_str("byte");
    }

    fn format_buffer(&self, buffer: &[u8]) -> String {
        format!("{} bytes", buffer.len())
    }
}

#[test]
fn box_and_arc_forward_every_method() {
    fn assert_forwards(formatter: impl BufferFormatter) {
        assert_eq!(formatter.get_separator(), "|");
        let mut output = String::from("a ");
        formatter.format_byte(0x01, &mut output);
        assert_eq!(output, "a byte");
        // The provided implementation would give "byte|byte".
        assert_eq!(formatter.format_buffer(&[0x01, 0x02]), "2 bytes");
    }

    assert_forwards(Box::new(LengthFormatter));
    let box_trait: Box<dyn BufferFormatter> = Box::new(LengthFormatter);
    assert_forwards(box_trait);
    assert_forwards(Arc::new(LengthFormatter));
    let arc_trait: Arc<dyn BufferFormatter + Sync> = Arc::new(LengthFormatter);
    assert_forwards(arc_trait);
}

/// Implements only the two required methods, so its `format_buffer` is the provided one. Zero
/// renders as nothing, so a test can tell that the separator still goes on both sides of it.
struct PerByteFormatter(&'static str);

impl BufferFormatter for PerByteFormatter {
    fn get_separator(&self) -> &str {
        self.0
    }

    fn format_byte(&self, byte: u8, output: &mut String) {
        if byte > 0 {
            output.push_str(&byte.to_string());
        }
    }
}

#[test]
fn provided_format_buffer() {
    // Every byte as `format_byte` writes it, with the separator between two bytes: none before the
    // first or after the last.
    let formatter = PerByteFormatter(":");
    assert_eq!(formatter.format_buffer(&[]), "");
    assert_eq!(formatter.format_buffer(&[7]), "7");
    assert_eq!(formatter.format_buffer(&[1, 22, 255]), "1:22:255");
    assert_eq!(formatter.format_buffer(&[0, 1, 0]), ":1:");

    // A separator of one byte is pushed in a way of its own; these are not.
    let render = |separator| PerByteFormatter(separator).format_buffer(&[1, 22, 255]);
    assert_eq!(render(""), "122255");
    assert_eq!(render(" -> "), "1 -> 22 -> 255");
    assert_eq!(render("→"), "1→22→255");
}

/// Renders every byte as the length of the message so far, so a test can tell what `format_byte` was
/// given to append to.
struct OffsetFormatter;

impl BufferFormatter for OffsetFormatter {
    fn get_separator(&self) -> &str {
        ":"
    }

    fn format_byte(&self, _byte: u8, output: &mut String) {
        output.push_str(&output.len().to_string());
    }
}

#[test]
fn provided_format_buffer_hands_over_the_message() {
    // A `String` of its own for every byte would give "0:0:0", and cost an allocation per byte.
    assert_eq!(OffsetFormatter.format_buffer(&[0; 3]), "0:2:4");
}

/// Notes how much room it finds in the message for every byte, so a test can tell when the memory is
/// reserved. The separator is long, so that room for one too many shows.
#[derive(Default)]
struct RoomFormatter(RefCell<Vec<usize>>);

impl BufferFormatter for RoomFormatter {
    fn get_separator(&self) -> &str {
        " ------------------------------ "
    }

    fn format_byte(&self, _byte: u8, output: &mut String) {
        self.0.borrow_mut().push(output.capacity());
        output.push_str("0x00");
    }
}

#[test]
fn provided_format_buffer_reserves_after_the_first_byte() {
    // Nothing is reserved before the first byte, because its text is what shows how much the message
    // needs. From the second byte on there is room for all of it: no less, which would make it grow,
    // and no more. A few bytes more are fine, as an allocator may round up.
    let formatter = RoomFormatter::default();
    let length = formatter.format_buffer(&[0; 1_000]).len();
    let rooms = formatter.0.into_inner();
    assert_eq!(rooms.len(), 1_000);
    assert_eq!(rooms[0], 0);
    for room in &rooms[1..] {
        assert!(
            (length..=length + 16).contains(room),
            "{room} bytes reserved for {length}"
        );
    }
}

/// Renders every byte as a run of dashes, as long as its value.
struct DashesFormatter;

impl BufferFormatter for DashesFormatter {
    fn get_separator(&self) -> &str {
        ":"
    }

    fn format_byte(&self, byte: u8, output: &mut String) {
        output.push_str(&"-".repeat(usize::from(byte)));
    }
}

#[test]
fn provided_format_buffer_fits_any_width() {
    // The first byte decides how much is reserved. Whether the others take as much, more or less, the
    // message is complete and, as a logger may keep it, holds no unused capacity. A few bytes more
    // are fine, as an allocator may round up.
    for (first, others) in [(0, 0), (1, 1), (40, 40), (0, 40), (1, 3), (40, 1)] {
        let mut buffer = [others; 1_000];
        buffer[0] = first;
        let formatted = DashesFormatter.format_buffer(&buffer);
        let dashes = buffer.map(|byte| "-".repeat(usize::from(byte)));
        assert_eq!(formatted, dashes.join(":"));
        assert!(
            formatted.capacity() - formatted.len() <= 16,
            "{} bytes reserved for {}",
            formatted.capacity(),
            formatted.len()
        );
    }
}

/// Renders every byte as a dot, and puts a header of a mebibyte in front of the first one.
struct HeaderFormatter;

impl BufferFormatter for HeaderFormatter {
    fn get_separator(&self) -> &str {
        ""
    }

    fn format_byte(&self, _byte: u8, output: &mut String) {
        if output.is_empty() {
            output.push_str(&"=".repeat(1 << 20));
        }
        output.push('.');
    }
}

#[test]
fn provided_format_buffer_survives_a_long_first_byte() {
    // Going by the first byte, this message needs a tebibyte, which is more memory than there is. It
    // needs only two mebibytes, so it must come out all the same.
    let formatted = HeaderFormatter.format_buffer(&vec![0; 1 << 20]);
    assert_eq!(formatted.len(), 2 << 20);
    assert!(formatted.capacity() - formatted.len() <= 16);
}

#[test]
fn partial_eq() {
    // Test equality with same separator
    let formatter1 = DecimalFormatter::new(Some("-"));
    let formatter2 = DecimalFormatter::new(Some("-"));
    assert_eq!(formatter1, formatter2);

    // Test equality with default separator
    let formatter3 = DecimalFormatter::new_default();
    let formatter4 = DecimalFormatter::new(None);
    assert_eq!(formatter3, formatter4);

    // Test inequality with different separators
    let formatter5 = DecimalFormatter::new(Some("-"));
    let formatter6 = DecimalFormatter::new(Some(":"));
    assert_ne!(formatter5, formatter6);

    // Note: different formatter types cannot be compared in Rust (type mismatch is a compile-time error);
    // this test only checks that same-type formatters with the same separator are equal.
    let octal1 = OctalFormatter::new(Some(" "));
    let octal2 = OctalFormatter::new(Some(" "));
    assert_eq!(octal1, octal2);

    // Test with static constructor
    let formatter7 = UppercaseHexadecimalFormatter::new_static(Some("-"));
    let formatter8 = UppercaseHexadecimalFormatter::new(Some("-"));
    assert_eq!(formatter7, formatter8);

    // Test with owned constructor
    let formatter9 = LowercaseHexadecimalFormatter::new_owned(Some(String::from(",")));
    let formatter10 = LowercaseHexadecimalFormatter::new(Some(","));
    assert_eq!(formatter9, formatter10);
}

#[test]
fn hash() {
    use std::collections::HashMap;

    // Test that formatters with same separator hash to same value
    let formatter1 = DecimalFormatter::new(Some("-"));
    let formatter2 = DecimalFormatter::new(Some("-"));

    let mut map = HashMap::new();
    map.insert(formatter1, "first");
    map.insert(formatter2, "second"); // Should overwrite "first"

    assert_eq!(map.len(), 1);
    assert_eq!(map.get(&DecimalFormatter::new(Some("-"))), Some(&"second"));

    // Test using formatters in HashSet
    use std::collections::HashSet;
    let mut set = HashSet::new();
    set.insert(OctalFormatter::new(Some(":")));
    set.insert(OctalFormatter::new(Some(":")));
    set.insert(OctalFormatter::new(Some("-")));

    assert_eq!(set.len(), 2); // Two unique separators

    // Test that all formatter types can be hashed (separately)
    let mut decimal_set = HashSet::new();
    decimal_set.insert(DecimalFormatter::new_default());
    decimal_set.insert(DecimalFormatter::new(Some("-")));
    assert_eq!(decimal_set.len(), 2);

    let mut octal_set = HashSet::new();
    octal_set.insert(OctalFormatter::new_default());
    assert_eq!(octal_set.len(), 1);

    let mut upper_hex_set = HashSet::new();
    upper_hex_set.insert(UppercaseHexadecimalFormatter::new(Some(" ")));
    assert_eq!(upper_hex_set.len(), 1);

    let mut lower_hex_set = HashSet::new();
    lower_hex_set.insert(LowercaseHexadecimalFormatter::new(Some(" ")));
    assert_eq!(lower_hex_set.len(), 1);

    let mut binary_set = HashSet::new();
    binary_set.insert(BinaryFormatter::new_static(Some(",")));
    assert_eq!(binary_set.len(), 1);
}

#[test]
fn display() {
    // Test Display implementation with regular separators
    let formatter = DecimalFormatter::new(Some("-"));
    assert_eq!(
        format!("{}", formatter),
        "DecimalFormatter(separator: \"-\")"
    );

    let formatter = OctalFormatter::new_default();
    assert_eq!(format!("{}", formatter), "OctalFormatter(separator: \":\")");

    let formatter = UppercaseHexadecimalFormatter::new(Some(" | "));
    assert_eq!(
        format!("{}", formatter),
        "UppercaseHexadecimalFormatter(separator: \" | \")"
    );

    let formatter = LowercaseHexadecimalFormatter::new(Some(""));
    assert_eq!(
        format!("{}", formatter),
        "LowercaseHexadecimalFormatter(separator: \"\")"
    );

    let formatter = BinaryFormatter::new_owned(Some(String::from(" -> ")));
    assert_eq!(
        format!("{}", formatter),
        "BinaryFormatter(separator: \" -> \")"
    );

    // Test that Display output is useful for logging
    let formatter = DecimalFormatter::new_static(Some("::"));
    let output = format!("Using formatter: {}", formatter);
    assert_eq!(
        output,
        "Using formatter: DecimalFormatter(separator: \"::\")"
    );
}

#[test]
fn display_with_special_characters() {
    // Test Display implementation properly escapes special characters
    // This prevents log forging and ensures unambiguous output

    // Test newline character
    let formatter = DecimalFormatter::new(Some("\n"));
    assert_eq!(
        format!("{}", formatter),
        "DecimalFormatter(separator: \"\\n\")"
    );

    // Test tab character
    let formatter = OctalFormatter::new(Some("\t"));
    assert_eq!(
        format!("{}", formatter),
        "OctalFormatter(separator: \"\\t\")"
    );

    // Test carriage return
    let formatter = UppercaseHexadecimalFormatter::new(Some("\r"));
    assert_eq!(
        format!("{}", formatter),
        "UppercaseHexadecimalFormatter(separator: \"\\r\")"
    );

    // Test double quote character
    let formatter = LowercaseHexadecimalFormatter::new(Some("\""));
    assert_eq!(
        format!("{}", formatter),
        "LowercaseHexadecimalFormatter(separator: \"\\\"\")"
    );

    // Test backslash character
    let formatter = BinaryFormatter::new(Some("\\"));
    assert_eq!(
        format!("{}", formatter),
        "BinaryFormatter(separator: \"\\\\\")"
    );

    // Test multiple special characters combined
    let formatter = DecimalFormatter::new(Some("\n\t\r\"\\"));
    assert_eq!(
        format!("{}", formatter),
        "DecimalFormatter(separator: \"\\n\\t\\r\\\"\\\\\")"
    );

    // Test potential log forging attempt
    let malicious_sep = "\nINFO: Fake log entry";
    let formatter = OctalFormatter::new(Some(malicious_sep));
    let output = format!("{}", formatter);
    // The newline should be escaped, preventing it from creating a new log line
    assert!(output.contains("\\n"));
    assert!(!output.contains("\nINFO"));
    assert_eq!(
        output,
        "OctalFormatter(separator: \"\\nINFO: Fake log entry\")"
    );

    // Test unicode and other edge cases
    let formatter = UppercaseHexadecimalFormatter::new(Some("→\u{200B}←")); // Arrow with zero-width space
    let output = format!("{}", formatter);
    // Should contain the escaped or properly formatted unicode
    assert!(output.contains("separator:"));
}

/// Asserts that the formatters `new` makes render every byte value, with `format_byte` and in a
/// buffer, as `expected` does: the `format!` call each provided formatter made per byte up to 0.9.
/// The buffer is checked with separators of every kind: none, one ASCII character, which is pushed in
/// a way of its own, longer ones, and one that is not ASCII (`→`).
fn assert_renders_like_format<F>(new: impl Fn(Option<&str>) -> F, expected: impl Fn(u8) -> String)
where
    F: BufferFormatter + Sync,
{
    for formatter in wrapped(|| new(None)) {
        for byte in 0..=u8::MAX {
            // Appended to what is there already.
            let mut output = String::from("a ");
            formatter.format_byte(byte, &mut output);
            assert_eq!(output, format!("a {}", expected(byte)));
            assert_eq!(formatter.format_buffer(&[byte]), expected(byte));
        }
        assert_eq!(formatter.format_buffer(&[]), "");
    }

    let every_byte: Vec<u8> = (0..=u8::MAX).collect();
    for separator in ["", ":", " ", ", ", " -> ", "→"] {
        let rendered = every_byte
            .iter()
            .map(|&byte| expected(byte))
            .collect::<Vec<String>>()
            .join(separator);
        for formatter in wrapped(|| new(Some(separator))) {
            assert_eq!(formatter.get_separator(), separator);
            assert_eq!(
                formatter.format_buffer(&every_byte),
                rendered,
                "separator {separator:?}"
            );
        }
    }
}

/// The formatter `make` returns, as it is, in a `Box` and in an `Arc`, each behind a
/// `Box<dyn BufferFormatter>`: a call goes through the trait object's forwarding, then the wrapper's.
fn wrapped<F>(make: impl Fn() -> F) -> [Box<dyn BufferFormatter>; 3]
where
    F: BufferFormatter + Sync,
{
    [
        Box::new(make()),
        Box::new(Box::new(make())),
        Box::new(Arc::new(make())),
    ]
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Trait assertions
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

fn assert_buffer_formatter<T: BufferFormatter>() {}

#[test]
fn unpin() {
    assert_unpin::<BinaryFormatter>();
    assert_unpin::<DecimalFormatter>();
    assert_unpin::<LowercaseHexadecimalFormatter>();
    assert_unpin::<UppercaseHexadecimalFormatter>();
    assert_unpin::<OctalFormatter>();
}

#[test]
fn trait_object_safety() {
    // Assert trait object construction.
    let lowercase_hexadecimal: Box<dyn BufferFormatter> =
        Box::new(LowercaseHexadecimalFormatter::new(None));
    let uppercase_hexadecimal: Box<dyn BufferFormatter> =
        Box::new(UppercaseHexadecimalFormatter::new(None));
    let decimal: Box<dyn BufferFormatter> = Box::new(DecimalFormatter::new(None));
    let octal: Box<dyn BufferFormatter> = Box::new(OctalFormatter::new(None));
    let binary: Box<dyn BufferFormatter> = Box::new(BinaryFormatter::new(None));

    // Assert that trait object methods are dispatchable.
    for formatter in [
        lowercase_hexadecimal,
        uppercase_hexadecimal,
        decimal,
        octal,
        binary,
    ] {
        assert_eq!(formatter.get_separator(), ":");
        let mut output = String::new();
        formatter.format_byte(b't', &mut output);
        assert!(!output.is_empty());
        assert!(!formatter.format_buffer(b"test").is_empty());
    }
}

#[test]
fn boxed() {
    assert_buffer_formatter::<Box<dyn BufferFormatter>>();
    assert_buffer_formatter::<Box<dyn BufferFormatter + Sync>>();
    // A formatter that is not one of the provided ones.
    assert_buffer_formatter::<Box<LengthFormatter>>();
    assert_buffer_formatter::<Box<LowercaseHexadecimalFormatter>>();
    assert_buffer_formatter::<Box<UppercaseHexadecimalFormatter>>();
    assert_buffer_formatter::<Box<DecimalFormatter>>();
    assert_buffer_formatter::<Box<OctalFormatter>>();
    assert_buffer_formatter::<Box<BinaryFormatter>>();
}

#[test]
fn arc() {
    assert_buffer_formatter::<Arc<LowercaseHexadecimalFormatter>>();
    assert_buffer_formatter::<Arc<UppercaseHexadecimalFormatter>>();
    assert_buffer_formatter::<Arc<DecimalFormatter>>();
    assert_buffer_formatter::<Arc<OctalFormatter>>();
    assert_buffer_formatter::<Arc<BinaryFormatter>>();
    assert_buffer_formatter::<Arc<dyn BufferFormatter + Sync>>();
}

#[test]
fn send() {
    assert_send::<LowercaseHexadecimalFormatter>();
    assert_send::<UppercaseHexadecimalFormatter>();
    assert_send::<DecimalFormatter>();
    assert_send::<OctalFormatter>();
    assert_send::<BinaryFormatter>();

    assert_send::<Box<dyn BufferFormatter>>();
    assert_send::<Box<LowercaseHexadecimalFormatter>>();
    assert_send::<Box<UppercaseHexadecimalFormatter>>();
    assert_send::<Box<DecimalFormatter>>();
    assert_send::<Box<OctalFormatter>>();
    assert_send::<Box<BinaryFormatter>>();

    // Arc wrapper types
    assert_send::<Arc<LowercaseHexadecimalFormatter>>();
    assert_send::<Arc<UppercaseHexadecimalFormatter>>();
    assert_send::<Arc<DecimalFormatter>>();
    assert_send::<Arc<OctalFormatter>>();
    assert_send::<Arc<BinaryFormatter>>();
    assert_send::<Arc<dyn BufferFormatter + Sync>>();
}
