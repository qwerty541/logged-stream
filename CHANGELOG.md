# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

### Added

- Implemented `EventFilter` for `Arc<T>` where `T: EventFilter + ?Sized + Sync`, as is already the case for `BufferFormatter`. Several streams can now share one filter. If it is a filter of your own that keeps its state in an atomic or behind a lock, your program can also change it while the streams use it, for example to switch the logging of reads and writes on and off. `AllFilter` and `AnyFilter` are not `Sync`, so share the filters inside them instead.
- Implemented `Logger` for `Arc<Mutex<T>>` where `T: Logger + ?Sized`, with the `Mutex` of the standard library. Your program can now keep hold of a logger that a stream uses, for example to read the records of a `MemoryStorageLogger` after the stream has been moved into a library, split or dropped. Several streams can share one logger, too. The `Logger` documentation has an example and says what to avoid while you hold the lock.

### Changed

- **Breaking:** `BufferFormatter::format_byte` now appends the text of a byte to the message instead of returning it, so formatting a buffer no longer allocates a `String` for every byte. Its signature is now `fn format_byte(&self, byte: u8, output: &mut String)`. The other two methods keep their signatures: `get_separator` is still required, and `format_buffer` is still provided.

  To migrate a custom formatter, push the text to `output` instead of returning it:

  **Before:**
  ```rust
  impl BufferFormatter for MyFormatter {
      fn get_separator(&self) -> &str {
          " "
      }

      fn format_byte(&self, byte: &u8) -> String {
          format!("{byte:#04x}")
      }
  }
  ```

  **After:**
  ```rust
  impl BufferFormatter for MyFormatter {
      fn get_separator(&self) -> &str {
          " "
      }

      fn format_byte(&self, byte: u8, output: &mut String) {
          const DIGITS: &[u8; 16] = b"0123456789abcdef";
          output.push_str("0x");
          output.push(char::from(DIGITS[usize::from(byte >> 4)]));
          output.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
      }
  }
  ```

  This renders the same output as before, about 20 to 30 times as fast, because it looks up the digits in a table instead of running `format!` for every byte. You don't have to write a table: keep a `LowercaseHexadecimalFormatter` in a field and replace the three lines that use `DIGITS` with `self.hexadecimal.format_byte(byte, output)`, which is about as fast, or faster. The formatting macros still work: `write!(output, "{byte:#04x}").unwrap()`, with `use std::fmt::Write as _;`, is about 3 times as fast as before, and `output.push_str(&format!("{byte:#04x}"))` about 1.4 times.

  Inside `format_byte`, `byte` is now a `u8` instead of a `&u8`, so remove any `*` in front of it there. `output` already holds the bytes before this one, so only add to its end.

  Every call to `format_byte` now has to pass the `String` to add the text to:
  - If your `format_byte` calls another formatter's, pass `output` on: `self.inner.format_byte(byte, output)`.
  - If your own `format_buffer` calls `format_byte`, pass the message it is building: `for &byte in buffer { self.format_byte(byte, &mut message); }`. Add the separators yourself, as before.
  - If you need the text itself, for example to pad it or to compare it in a test, pass an empty `String`: `let mut text = String::new(); formatter.format_byte(byte, &mut text);`. For one of this crate's formatters, `format_buffer(&[byte])` returns the same text.
- **Breaking:** `BufferFormatter` and `Logger` are now implemented for a `Box` of any formatter or logger, as `EventFilter` already was. Before, only their boxed trait objects (`Box<dyn BufferFormatter>`, `Box<dyn Logger>`) and a `Box` of each provided formatter or logger implemented them, so a formatter or logger of your own had to be boxed as a trait object. If your code has its own `impl BufferFormatter for Box<MyFormatter>` or `impl Logger for Box<MyLogger>`, the compiler now rejects it as a conflicting implementation (E0119), so remove it: the new ones forward every method, `format_buffer` included. The same error appears if you implement a trait of your own both for every formatter or logger, as in `impl<T: Logger> MyTrait for T`, and for a `Box` of one of yours; there, remove the one for the `Box`.
- The provided formatters now render a buffer of 1000 bytes about 20 to 60 times faster with a one-byte separator, such as the default `:`, or with none, and about 12 to 25 times faster with a longer one. Before, they made a separate `String` for every byte with `format!` and then joined these strings; now the digits are copied from a table, built at compile time, straight into the message. Their output is unchanged, byte for byte, whether a formatter is used directly, boxed or in an `Arc`.

  In `cargo bench --bench stream` on a laptop (Intel Core i5-8265U), formatting an 8 KiB read and storing its record in a `MemoryStorageLogger` now takes about 12 µs instead of about 0.72 ms, and a 64-byte read about 0.2 µs instead of about 6 µs. How much a whole program gains depends on what else it does per read: a logger that writes its records out, such as `ConsoleLogger`, now usually costs more than the formatting. `logged_tcp_proxy`, which prints every payload at the debug level, relays about 8 times as much traffic.

### Documentation

- Documented how to write a formatter: the `BufferFormatter` documentation now has an example that formats byte by byte and one that needs the whole buffer, says what `write!` and `format!` cost, with benchmark numbers, and explains which methods a formatter that wraps another one should forward.

## v0.9.0 (16.11.2026)

### Added

- Added `Event`, which represents something that happened on the stream (a read, write, error, shutdown, drop or `Open` marker) and is what `EventFilter::check` now receives (see *Changed*). It offers:
  - `Event::record`: the record exactly as it would be logged.
  - `Event::bytes`: the raw bytes of a read or write, exactly as they passed through the stream, or `None` for any other event.
  - `Event::kind`: the event kind.

  `Event::read`, `Event::write` and `Event::message` build one, for example to test a filter.
- Added a `custom-filters` example: two filters keep the same events, one by judging the formatted record and the other by judging the raw bytes, and the example shows how many writes each had formatted.
- Added a `stream` benchmark (`cargo bench --bench stream`) that compares a bare read with reads through `LoggedStream`, rejected or logged, by filters that do or do not ask for the formatted record.

### Changed

- **Breaking:** Renamed three items, because they describe events (what happened on the stream, which filters judge) rather than records (the log entries that loggers receive):
  - `RecordKind` is now `EventKind`.
  - `RecordFilter` is now `EventFilter`.
  - `RecordKindFilter` is now `EventKindFilter`.

  There are no aliases, so replace the old names in your code. `Record` and the `Logger` API keep their names. Log output is unchanged; only the `Debug` output of the renamed filter shows its new name.
- **Breaking:** `EventFilter::check` now receives an `&Event<'_>` instead of a `&Record`, so that a filter can judge a read or write on its raw bytes as well as on the formatted record. To migrate a custom filter, rename the trait, change the signature, take the record from the event and replace any other old names in the body. The rest of the body stays as it is and takes the same decisions.

  **Before:**
  ```rust
  impl RecordFilter for MyFilter {
      fn check(&self, record: &Record) -> bool {
          record.kind == RecordKind::Write && record.message.contains("ff:ff")
      }
  }
  ```

  **After:**
  ```rust
  impl EventFilter for MyFilter {
      fn check(&self, event: &Event<'_>) -> bool {
          let record = event.record();
          record.kind == EventKind::Write && record.message.contains("ff:ff")
      }
  }
  ```

  Code that calls `check` directly, for example in tests, now passes an `Event` built with `Event::read`, `Event::write` or `Event::message`. An event built with `Event::message` has no bytes, whatever its kind, so test a filter that judges bytes with `Event::read` and `Event::write`. The event takes the record's timestamp itself, so a test can no longer choose it.
- Reads and writes are now formatted lazily: at most once, and only when a filter asks for the formatted record (`Event::record`) or when the record of the accepted event is logged. A read or write that the filter rejects without asking for it, by its kind as `EventKindFilter` does or on its raw bytes, is no longer formatted at all and costs about as much as the IO itself.

  In `cargo bench --bench stream` on a laptop (Intel Core i5-8265U), rejecting an 8 KiB read by its kind now takes about 0.09 µs, against about 0.72 ms when the read is formatted first, as every read was before (about 8,000 times faster). For a 64-byte read it is about 4 ns against about 6 µs.

  Logged reads and writes cost the same as before, because they still have to be formatted. A filter migrated as shown above also costs the same as before, because it asks for the formatted record of every event; to benefit, have it decide on `Event::kind` or `Event::bytes` where it can.

  Two things behave differently:
  - A formatter with side effects or internal state is no longer called for reads and writes rejected without formatting. To have every read and write formatted again, call `Event::record` at the start of the filter's `check`.
  - A read or write accepted without asking for the formatted record (for example by `DefaultFilter` or `EventKindFilter`) is formatted, and so timestamped, just after the filter's check instead of just before it.

### Fixed

- `Box<dyn BufferFormatter>` and `Arc<T>` now forward `format_buffer` to the formatter they wrap. Previously, a formatter that overrides `format_buffer` lost its override once boxed or put in an `Arc`, and its buffers were formatted by the default join of `format_byte` results instead. The provided formatters do not override `format_buffer`, so their output is unchanged.

### Documentation

- Documented what a filter can judge (the formatted record, the raw bytes or the kind), why the formatted record is the simplest to write against, and what formatting costs, with benchmark numbers.
- Defined the terms *event* (what happened on the stream, judged by filters) and *record* (the log entry made from an accepted event, received by loggers) in the README and crate documentation, and used them consistently throughout.
- Corrected the `EventKind::Error` documentation and the README's event kinds table, which said that `WouldBlock` and `WriteZero` are skipped. Only a synchronous read or write skips them (`WriteZero` on writes only); an asynchronous read or write produces an `Error` event for every error.
- Corrected the claim in the README and crate documentation that all three traits have blanket implementations for `Box<...>`. Only `EventFilter` does. `BufferFormatter` and `Logger` are implemented for their boxed trait objects and for a `Box` of each provided implementation, so box your own formatter or logger as a trait object.

### Dependencies

- Updated `tokio` from 1.53.1 to 1.54.1
- Updated `log` from 0.4.34 to 0.4.35

## v0.8.0 (14.09.2026)

### Added

- Added an optional line prefix to `FileLogger`, configurable via the new `with_prefix`, `set_prefix`, `clear_prefix` and `prefix` methods, mirroring the `ConsoleLogger` prefix added in v0.7.0. When set, the prefix is written verbatim after the timestamp and immediately before the record kind character, which helps disambiguate output when several `LoggedStream`s (for example one per connection) write to the same file. No prefix is configured by default, so existing usage is unaffected.
- Added `FileLogger::open`, which opens (creating it if needed) the file at the provided path in append mode. Append mode is what makes it safe for several `FileLogger`s to write to one file concurrently, so this is now the recommended constructor when a file is shared; `FileLogger::new` still accepts an already opened file.
- Implemented `Debug` for `FileLogger`, which previously was the only provided logger without it and therefore could not be used with the `Debug` implementation of `LoggedStream`.

### Fixed

- `FileLogger` now renders each log record into a single buffer and writes it with one `write_all` call, instead of formatting directly into the file. Because `std::fs::File` is unbuffered, the previous implementation issued a separate write call per format piece, so several loggers appending to the same file spliced their lines into each other and produced unreadable output. This also reduces the number of write calls per record from seven to one. Output for a single logger is unchanged.

### Documentation

- Added a `shared-file-logger` example showing several concurrent connections logging into one shared file, each `LoggedStream` with its own prefixed `FileLogger`, and explaining why append mode and single-call line writes are what make that safe.
- Documented how to extend `LoggedStream` with custom parts: added a *Custom implementations* section to the README (with a trait / required-methods table and a worked `BufferFormatter` example) and clarified across the README and the mirrored rustdoc that every part — the wrapped IO object, formatter, filter and logger — can be replaced with your own implementation when no provided one fits.

### Dependencies

- Updated `tokio` from 1.52.3 to 1.53.1
- Updated `log` from 0.4.33 to 0.4.34

## v0.7.0 (20.07.2026)

### Added

- Added an optional line prefix to `ConsoleLogger`, configurable via the new `with_prefix`, `set_prefix`, `clear_prefix` and `prefix` methods. When set, the prefix is printed at the beginning of every log line, which helps disambiguate output when several `LoggedStream`s (for example one per connection) log to the same console. No prefix is configured by default, so existing usage is unaffected.
- Added `LoggedStream::log_open`, which emits a custom `Open` record (the `+` marker) carrying a caller-supplied message — for example to mark the start of a connection (`"Established connection with 127.0.0.1:8080"`). The record passes through the filter like any other; `RecordKind::Open` is otherwise never emitted automatically.

### Fixed

- `Error` records are now passed through the configured filter like every other record kind. Previously read and write errors were logged unconditionally, so a filter that excluded `RecordKind::Error` (for example a `RecordKindFilter` without it) would still emit them. `DefaultFilter` accepts all records, so default behavior is unchanged.

### Documentation

- Restructured the crate description in the README and the mirrored crate-level and `LoggedStream` rustdoc: split the four-part overview into an *Architecture* section and a table-based *Provided implementations* section for easier scanning.
- Documented that wrapping a `BufferFormatter` in `Arc<T>` requires `T: Sync` (unlike `Box<...>`): the concrete formatters satisfy this, but an erased trait object must be written as `Arc<dyn BufferFormatter + Sync>`.
- Rewrote the README *Use Cases* section: reframed the examples around what you can build with the library and corrected wording that implied built-in features the crate does not provide (per-operation latency measurement, parsed database queries).
- Reworked the README for a get-running-first flow: added a tagline and highlights, a runnable in-memory *Quick start*, a *Record kinds* output legend, and links to the examples and docs, then moved the architecture and implementation reference below the examples.
- Fixed the README console example so it compiles on the Rust 2024 edition — it now initializes logging via `env_logger::builder()` rather than the now-`unsafe` `env::set_var`, and uses the current API (`LowercaseHexadecimalFormatter::new_default()` and the unit `DefaultFilter`).
- Created CLAUDE.md with codebase guidance for AI-assisted development.

### Dependencies

- Updated `chrono` from 0.4.44 to 0.4.45
- Updated `log` from 0.4.30 to 0.4.33
- Updated `itertools` from 0.14.0 to 0.15.0
- Updated `env_logger` from 0.11.10 to 0.11.11

## v0.6.0 (06.06.2026)

### Changed

- Migrated the codebase to the 2024 edition of Rust.
- Bumped MSRV from 1.71.1 to 1.85.1.

### Documentation

- Updated copyright year in license file to 2023-2026.
- Updated the README and CONTRIBUTING documents with the new MSRV and other relevant information.

### Dependencies

- Updated `tokio` from 1.49.0 to 1.52.3
- Updated `env_logger` from 0.11.6 to 0.11.10
- Updated `chrono` from 0.4.43 to 0.4.44
- Updated `log` from 0.4.29 to 0.4.30

## v0.5.0 (28.02.2026)

### Added

- Added `AllFilter` and `AnyFilter` composite filters for combining multiple `RecordFilter`s with AND and OR logic respectively.
- Added `new_static` method to all `BufferFormatter` structures to allow creating instances with static string separators.
- Implemented `fmt::Display`, `Eq`, `PartialEq` and `Hash` for all `BufferFormatter` structures.
- Implemented `From<Cow<'static, str>>`, `From<&str>`, `From<String>`, `From<Option<&str>>` and `From<Option<String>>` for all `BufferFormatter` structures.
- Implemented `BufferFormatter` for `Arc<T>` where `T: BufferFormatter + ?Sized + Sync`.

### Changed

- All `BufferFormatter` structures now use `Cow<'static, str>` under the hood for memory optimization and flexibility.
- Refactored `BufferFormatter` structures using a macro-based generation approach to reduce code duplication and improve maintainability.

### Documentation

- Created security protocol document with instructions for reporting security vulnerabilities.
- Created basic contributing document with instructions for contributing to the project.
- Updated license badge to be clickable and link to the license file in the repository.
- Updated Rust version badge to be clickable.
- Added total lines count badge to the README file.
- Added COCOMO badge to the README file.

### Dependencies

- Updated `bytes` from 1.4.0 to 1.11.1
- Updated `tokio` from 1.45.0 to 1.49.0
- Updated `slab` from 0.4.10 to 0.4.11
- Updated `chrono` from 0.4.41 to 0.4.43
- Updated `log` from 0.4.27 to 0.4.29
- Updated `criterion` from 0.5.1 to 0.8.2

## v0.4.1 (15.05.2025)

### Changed

- Changed MSRV from 1.63.0 to 1.71.1.

### Fixed

- Resolved multiple `too_long_first_doc_paragraph` clippy warnings on the nightly toolchain.

### Documentation

- Created code of conduct document.
- Added badge with total crate downloads count to the README file.
- Minor README improvements.

### Dependencies

- Updated `log` from 0.4.21 to 0.4.27
- Updated `tokio` from 1.38.0 to 1.45.0
- Updated `env_logger` from 0.10.2 to 0.11.6
- Updated `chrono` from 0.4.38 to 0.4.41
- Updated `itertools` from 0.13.0 to 0.14.0

---

## v0.4.0 (03.07.2024)

### Added

- Added `FileLogger` structure which is the new `Logger` trait implementation, it writes log records into a file.
- Created an example of `FileLogger` structure usage.
- Created basic performance tests for `BufferFormatter` and `RecordFilter` traits implementations using `criterion` library.
- Added `#[inline]` attribute to several methods to improve performance based on the results of performance tests.

### Fixed

- Removed unnecessary imports to fix clippy lints.
- Fixed indentation of documentation comments in several places to fix `doc_lazy_continuation` clippy lint.

### Documentation

- Table of contents currently hidden by default.
- Extended description section with use cases information.

### Dependencies

- Updated `itertools` from 0.12.1 to 0.13.0
- Updated `mio` from 0.8.10 to 0.8.11
- Updated `log` from 0.4.20 to 0.4.21
- Updated `chrono` from 0.4.34 to 0.4.38
- Updated `tokio` from 1.36.0 to 1.38.0

---

## v0.3.5 (24.02.2024)

### Dependencies

- Updated `itertools` from 0.11.0 to 0.12.1.
- Updated `tokio` from 1.32.0 to 1.36.0.
- Updated `env_logger` from 0.10.0 to 0.10.1.
- Updated `chrono` from 0.4.31 to 0.4.34.

---

## v0.3.4 (07.10.2023)

### Changed

- Changed MSRV from 1.60.0 to 1.63.0.

### Documentation

- Improved README file.

### Dependencies

- Updated `tokio` from 1.31.0 to 1.32.0.
- Updated `chrono` from 0.4.26 to 0.4.31.

---

## v0.3.3 (13.08.2023)

### Dependencies

- Updated `itertools` from 0.10.5 to 0.11.0.
- Updated `log` from 0.4.18 to 0.4.20.
- Updated `tokio` from 1.28.2 to 1.31.0.

---

## v0.3.2 (12.06.2023)

### Changed

- Updated the `new` method signature for all `BufferFormatter` trait implementations.

  **Before:**
  ```rust
  pub fn new(provided_separator: Option<&'static str>) -> Self;
  ```

  **After:**
  ```rust
  pub fn new(provided_separator: Option<&str>) -> Self;
  ```

### Dependencies

- Updated several dependencies.

---

## v0.3.1 (09.06.2023)

### Added

- Added `new_owned` and `new_default` methods for all `BufferFormatter` trait implementations.
- Implemented the `Default` trait for all `BufferFormatter` trait implementations.

### Changed

- Updated the `BufferFormatter::get_separator` method signature.

  **Before:**
  ```rust
  fn get_separator(&self) -> &'static str;
  ```

  **After:**
  ```rust
  fn get_separator(&self) -> &str;
  ```

### Testing

- Increased test coverage.

### Documentation

- Improved the examples section in the README file.

---

## v0.3.0 (30.05.2023)

### Added

- Added documentation for all public (exported) items (issue #10).
- Split `HexadecimalFormatter` into lowercase and uppercase variants (issue #12).

### Testing

- Increased test coverage.

---

## v0.2.5 (02.05.2023)

### Added

- Implemented `BufferFormatter`, `RecordFilter`, and `Logger` traits for boxed structures that already implement these traits.
- Implemented these traits for their boxed trait objects.
- Made these traits require the `Send` marker.

### Testing

- Added tests to cover the above changes.

---

## v0.2.4 (29.04.2023)

### Changed

- Made the `BufferFormatter`, `RecordFilter`, and `Logger` traits object-safe and removed the `Sized` requirement.
- Corrected the implementation of the above change and added tests (fix for issues introduced in `v0.2.3`).

---

## v0.2.3 (26.04.2023)

### Changed

- Made structures implementing the `BufferFormatter`, `RecordFilter`, and `Logger` traits require the `Sized` marker.
- Enabled the use of these traits as trait objects (e.g., `Box<dyn BufferFormatter>`).

---

## v0.2.2 (18.04.2023)

### Added

- Added categories to the `Cargo.toml` file.

### Changed

- Excluded the `examples` folder from the published package to reduce its size.

### Documentation

- Improved the README file.

---

## v0.2.1 (17.04.2023)

### Changed

- Excluded redundant files and folders from the published package to reduce its size.
- Updated `ConsoleLogger` to exclude timestamps from log strings (can now be handled by `env_logger`).
- Updated `ConsoleLogger` to ignore the provided log level for error-kind log records.

### Documentation

- Improved the README file.

---

## v0.2.0 (14.04.2023)

### Added

- Extended the `LoggedStream` structure with a fourth component for log record filtering.
- Introduced the `RecordFilter` trait for the new filtering component.
- Added implementations of the `RecordFilter` trait:
  - `DefaultFilter`: Accepts all log records.
  - `RecordKindFilter`: Accepts log records of specified kinds.

### Documentation

- Improved several sections in the README file.

### Removed

- Removed redundant dependency features.

---

## v0.1.0 (13.04.2023)

### Initial Release

- Initial release of the `logged-stream` crate.
