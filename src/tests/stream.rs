//! `LoggedStream` basics: bytes pass through unchanged, synchronous and asynchronous reads and
//! writes are logged with the configured formatter (a flush is not), the memory and channel
//! loggers' accessors work through the stream, streams share a logger in an `Arc<Mutex>`, and the
//! trait bounds and `Debug` output.

use super::helpers::RecordingWriter;
use super::helpers::assert_send;
use super::helpers::assert_unpin;
use crate::ChannelLogger;
use crate::DecimalFormatter;
use crate::DefaultFilter;
use crate::EventKind;
use crate::LoggedStream;
use crate::LowercaseHexadecimalFormatter;
use crate::MemoryStorageLogger;
use crate::UppercaseHexadecimalFormatter;
use std::cell::RefCell;
use std::io::Cursor;
use std::io::Read;
use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::Barrier;
use std::sync::Mutex;
use std::thread;

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Construction & transparency
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

#[test]
fn read_returns_inner_bytes_unchanged() {
    let data = vec![0x01, 0x02, 0x03, 0x04];
    let mut stream = LoggedStream::new(
        Cursor::new(data.clone()),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    let mut buf = [0u8; 4];
    stream.read_exact(&mut buf).unwrap();

    assert_eq!(buf.to_vec(), data);
}

#[test]
fn write_reaches_inner_stream() {
    let sink = Rc::new(RefCell::new(Vec::new()));
    let mut stream = LoggedStream::new(
        RecordingWriter(Rc::clone(&sink)),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    stream.write_all(&[0xde, 0xad, 0xbe, 0xef]).unwrap();

    assert_eq!(*sink.borrow(), vec![0xde, 0xad, 0xbe, 0xef]);
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Read logging
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

#[test]
fn read_logs_read_record_with_formatted_content() {
    let mut stream = LoggedStream::new(
        Cursor::new(vec![0x0a, 0xff]),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    let mut buf = [0u8; 2];
    stream.read_exact(&mut buf).unwrap();

    let records = stream.get_log_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, EventKind::Read);
    assert_eq!(records[0].message, "0a:ff");
}

#[test]
fn read_uses_configured_formatter() {
    let mut stream = LoggedStream::new(
        Cursor::new(vec![10, 255]),
        DecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    let mut buf = [0u8; 2];
    stream.read_exact(&mut buf).unwrap();

    assert_eq!(stream.get_log_records()[0].message, "10:255");
}

#[test]
fn multiple_reads_log_in_order() {
    let mut stream = LoggedStream::new(
        Cursor::new(vec![0x01, 0x02, 0x03, 0x04]),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    let mut buf = [0u8; 2];
    stream.read_exact(&mut buf).unwrap();
    stream.read_exact(&mut buf).unwrap();

    let records = stream.get_log_records();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].message, "01:02");
    assert_eq!(records[1].message, "03:04");
}

#[tokio::test]
async fn async_read_logs_read_record() {
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;

    let (client, mut server) = tokio::io::duplex(64);
    server.write_all(&[0xaa, 0xbb]).await.unwrap();

    let mut stream = LoggedStream::new(
        client,
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    let mut buf = [0u8; 2];
    stream.read_exact(&mut buf).await.unwrap();

    assert_eq!(buf, [0xaa, 0xbb]);
    let records = stream.get_log_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, EventKind::Read);
    assert_eq!(records[0].message, "aa:bb");
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Write logging
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

#[test]
fn write_logs_write_record_with_formatted_content() {
    let mut stream = LoggedStream::new(
        Cursor::new(Vec::<u8>::new()),
        UppercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    stream.write_all(&[0x0a, 0xff]).unwrap();

    let records = stream.get_log_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, EventKind::Write);
    assert_eq!(records[0].message, "0A:FF");
}

#[test]
fn flush_does_not_log() {
    let mut stream = LoggedStream::new(
        Cursor::new(Vec::<u8>::new()),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    stream.flush().unwrap();

    assert!(stream.get_log_records().is_empty());
}

#[tokio::test]
async fn async_write_logs_write_record() {
    use tokio::io::AsyncWriteExt;

    let (client, _server) = tokio::io::duplex(64);
    let mut stream = LoggedStream::new(
        client,
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    stream.write_all(&[0x01, 0x02, 0x03, 0x04]).await.unwrap();

    let records = stream.get_log_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, EventKind::Write);
    assert_eq!(records[0].message, "01:02:03:04");
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Logger accessors & shared loggers
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

#[test]
fn memory_storage_get_and_clear() {
    let mut stream = LoggedStream::new(
        Cursor::new(vec![0x01, 0x02]),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(16),
    );

    let mut buf = [0u8; 2];
    stream.read_exact(&mut buf).unwrap();
    assert_eq!(stream.get_log_records().len(), 1);

    stream.clear_log_records();
    assert!(stream.get_log_records().is_empty());
}

#[test]
fn channel_logger_delivers_records() {
    let mut stream = LoggedStream::new(
        Cursor::new(vec![0x01, 0x02]),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        ChannelLogger::new(),
    );
    let receiver = stream.take_receiver_unchecked();

    let mut buf = [0u8; 2];
    stream.read_exact(&mut buf).unwrap();

    let record = receiver.recv().unwrap();
    assert_eq!(record.kind, EventKind::Read);
    assert_eq!(record.message, "01:02");
}

#[test]
fn streams_share_a_logger_in_an_arc_mutex() {
    const STREAMS: u8 = 8;
    const WRITES: u8 = 200;

    let logger = Arc::new(Mutex::new(MemoryStorageLogger::new(10_000)));
    let barrier = Arc::new(Barrier::new(usize::from(STREAMS)));
    let mut threads = Vec::new();
    for id in 0..STREAMS {
        let mut stream = LoggedStream::new(
            Cursor::new(Vec::<u8>::new()),
            LowercaseHexadecimalFormatter::new_default(),
            DefaultFilter,
            Arc::clone(&logger),
        );
        let barrier = Arc::clone(&barrier);
        threads.push(thread::spawn(move || {
            barrier.wait();
            for number in 0..WRITES {
                stream.write_all(&[id, number]).unwrap();
            }
        }));
    }
    for thread in threads {
        thread.join().unwrap();
    }

    // The logger outlives the streams and has every record of each, in the order the stream logged them:
    // a stream waits for a busy logger instead of losing the record.
    let records = logger.lock().unwrap().get_log_records();
    for id in 0..STREAMS {
        let prefix = format!("{id:02x}:");
        let logged = records
            .iter()
            .map(|record| record.message.as_str())
            .filter(|message| message.starts_with(&prefix))
            .collect::<Vec<&str>>();
        let written = (0..WRITES)
            .map(|number| format!("{prefix}{number:02x}"))
            .collect::<Vec<String>>();
        assert_eq!(logged, written);
    }
    let drops = records
        .iter()
        .filter(|record| record.kind == EventKind::Drop)
        .count();
    assert_eq!(drops, usize::from(STREAMS));
}

#[tokio::test]
async fn async_split_stream_logs_into_a_shared_logger() {
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;

    let logger = Arc::new(Mutex::new(MemoryStorageLogger::new(16)));
    let (client, mut server) = tokio::io::duplex(64);
    let (mut read_half, mut write_half) = tokio::io::split(LoggedStream::new(
        client,
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        Arc::clone(&logger),
    ));

    // Each half moves into a task of its own, and the stream is dropped with the second one.
    server.write_all(&[0xaa]).await.unwrap();
    let read = tokio::spawn(async move { read_half.read_u8().await });
    assert_eq!(read.await.unwrap().unwrap(), 0xaa);
    let write = tokio::spawn(async move { write_half.write_all(&[0xbb]).await });
    write.await.unwrap().unwrap();

    let records = logger.lock().unwrap().get_log_records();
    let logged = records
        .iter()
        .map(|record| (record.kind, record.message.as_str()))
        .collect::<Vec<(EventKind, &str)>>();
    assert_eq!(
        logged,
        [
            (EventKind::Read, "aa"),
            (EventKind::Write, "bb"),
            (EventKind::Drop, "Deallocated."),
        ]
    );
}

//////////////////////////////////////////////////////////////////////////////////////////////////////////////
// Trait assertions
//////////////////////////////////////////////////////////////////////////////////////////////////////////////

#[test]
fn send() {
    assert_send::<
        LoggedStream<
            Cursor<Vec<u8>>,
            LowercaseHexadecimalFormatter,
            DefaultFilter,
            MemoryStorageLogger,
        >,
    >();
}

#[test]
fn unpin() {
    assert_unpin::<
        LoggedStream<
            Cursor<Vec<u8>>,
            LowercaseHexadecimalFormatter,
            DefaultFilter,
            MemoryStorageLogger,
        >,
    >();
}

#[test]
fn debug() {
    let stream = LoggedStream::new(
        Cursor::new(Vec::<u8>::new()),
        LowercaseHexadecimalFormatter::new_default(),
        DefaultFilter,
        MemoryStorageLogger::new(4),
    );

    let debug = format!("{stream:?}");
    assert!(debug.contains("LoggedStream"));
    assert!(debug.contains("formatter"));
}
