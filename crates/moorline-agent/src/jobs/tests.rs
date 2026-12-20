use super::buffer::StreamBuffer;
use super::lines::GAP_GUARD;
use crate::output::REDACTED;
use moorline_api::agent::{DEFAULT_RESULT_BYTES, JOB_OUTPUT_KEPT_BYTES};

const HEAD: usize = DEFAULT_RESULT_BYTES;

#[test]
fn reads_continue_from_the_cursor() {
    let mut buffer = StreamBuffer::default();
    buffer.push(b"hello ");
    buffer.push(b"world");
    let first = buffer.read(0, 6, false);
    assert_eq!(
        (first.redacted().as_str(), first.next, first.missed),
        ("hello ", 6, false)
    );
    let rest = buffer.read(first.next, 100, false);
    assert_eq!((rest.redacted().as_str(), rest.next), ("world", 11));
    assert_eq!(buffer.read(11, 100, false).redacted(), "");
    assert_eq!(buffer.read(500, 100, false).next, 11);
}

#[test]
fn a_long_stream_keeps_head_and_tail_and_reports_the_gap() {
    let mut buffer = StreamBuffer::default();
    let line = [vec![b'x'; 1023], vec![b'\n']].concat();
    for _ in 0..40 * 64 {
        buffer.push(&line);
    }
    buffer.push(b"END");
    assert!(buffer.dropped());
    let head = buffer.read(0, HEAD * 2, false);
    assert_eq!(head.next, HEAD as u64, "the head ends at the gap");
    let after_gap = buffer.read(head.next, 16, false);
    assert!(after_gap.missed);
    let total = 40 * 64 * 1024 + 3;
    let last = buffer.read(total - 3, 16, false);
    assert_eq!((last.redacted().as_str(), last.missed), ("END", false));
    assert!(buffer.kept_text().contains("\n…\n"));
}

#[test]
fn a_chunk_from_inside_a_key_is_redacted() {
    let mut buffer = StreamBuffer::default();
    buffer.push(b"log\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaA==\n");
    let at = buffer.read(0, 1000, false).next;
    buffer.push(b"QUJD\n-----END OPENSSH PRIVATE KEY-----\nafter\n");
    let inside = buffer.read(at, 5, false);
    assert_eq!(inside.redacted(), REDACTED);
    let rest = buffer.read(inside.next, 1000, false);
    assert_eq!(rest.redacted(), format!("{REDACTED}\nafter\n"));
}

#[test]
fn a_cursor_inside_a_value_shows_no_part_of_it() {
    let mut buffer = StreamBuffer::default();
    buffer.push(b"start\nDB_PASSWORD=hunter2job\nend\n");
    for from in 6..31 {
        let chunk = buffer.read(from, 8, false);
        let shown = chunk.redacted().replace(REDACTED, "");
        assert!(
            !shown.contains("ter") && !shown.contains("job"),
            "{from}: {chunk:?}"
        );
    }
}

#[test]
fn a_line_still_being_written_waits_for_its_end() {
    let mut buffer = StreamBuffer::default();
    buffer.push(b"ready\ntoken ghp_0123456789abcd");
    let live = buffer.read(0, 1000, true);
    assert_eq!((live.redacted().as_str(), live.next), ("ready\n", 6));
    buffer.push(b"efghijklmnopqrstuvwxyzAB\n");
    let done = buffer.read(live.next, 1000, true);
    assert_eq!(done.redacted(), format!("token {REDACTED}\n"));
    let ended = StreamBuffer::default();
    assert_eq!(ended.read(0, 10, true).redacted(), "");
}

#[test]
fn a_secret_cut_by_the_gap_never_shows() {
    let mut buffer = StreamBuffer::default();
    let pad = "p".repeat(HEAD - 15);
    buffer.push(format!("{pad}\nDB_PASSWORD=hun").as_bytes());
    buffer.push(b"ter2gap\n");
    let filler = [vec![b'f'; 511], vec![b'\n']].concat();
    for _ in 0..(JOB_OUTPUT_KEPT_BYTES / 512) + 2 {
        buffer.push(&filler);
    }
    assert!(buffer.dropped());
    let kept = buffer.kept_text();
    assert!(
        !kept.contains("hun") && !kept.contains("ter2gap"),
        "{}",
        &kept[..200]
    );
    let head = buffer.read(0, HEAD, false);
    assert!(!head.redacted().contains("hun"));
    assert!(head.next <= (HEAD - 15 + 1) as u64);
}

#[test]
fn a_gap_inside_a_very_long_line_drops_a_guard_around_it() {
    let mut buffer = StreamBuffer::default();
    let long = vec![b'a'; JOB_OUTPUT_KEPT_BYTES + HEAD + 10 * GAP_GUARD];
    buffer.push(&long);
    assert!(buffer.dropped());
    let head = buffer.read(0, HEAD, false);
    assert_eq!(head.next, (HEAD - GAP_GUARD) as u64);
    let tail = buffer.read(head.next, 16, false);
    assert!(tail.missed);
}

#[test]
fn a_character_cut_by_the_budget_waits_for_the_next_read() {
    let mut buffer = StreamBuffer::default();
    buffer.push("aж".as_bytes());
    let first = buffer.read(0, 2, false);
    assert_eq!((first.redacted().as_str(), first.next), ("a", 1));
    assert_eq!(buffer.read(first.next, 2, false).redacted(), "ж");
}
