//! Shared UTC timestamp formatting for audit-report headers, sync-status lines, and
//! audit-output filenames.

use time::macros::format_description;
use time::OffsetDateTime;

const DISPLAY: &[time::format_description::BorrowedFormatItem] =
    format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
const FILE_STAMP: &[time::format_description::BorrowedFormatItem] =
    format_description!("[year]-[month]-[day]_[hour][minute][second]");

/// `2026-12-10 13:45:00 UTC` — for report and sync-status headers.
pub(crate) fn now_display() -> String {
    format!(
        "{} UTC",
        OffsetDateTime::now_utc()
            .format(DISPLAY)
            .expect("static format description is always valid")
    )
}

/// `2026-12-10_134500` — for audit output filenames.
pub(crate) fn now_file_stamp() -> String {
    OffsetDateTime::now_utc()
        .format(FILE_STAMP)
        .expect("static format description is always valid")
}
