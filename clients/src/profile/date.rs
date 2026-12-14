use chrono::{DateTime, Datelike, Local};

pub(super) fn parts(ms: i64) -> (String, String) {
    let Some(utc) = DateTime::from_timestamp_millis(ms) else {
        return ("Unknown date".into(), String::new());
    };
    let local = utc.with_timezone(&Local);
    let date = local.date_naive();
    let today = Local::now().date_naive();
    let day = if date == today {
        "Today".into()
    } else if Some(date) == today.pred_opt() {
        "Yesterday".into()
    } else if date.year() == today.year() {
        date.format("%b %-d").to_string()
    } else {
        date.format("%b %-d, %Y").to_string()
    };
    (day, local.format("%-I:%M %p").to_string())
}

pub(crate) fn timestamp(ms: i64) -> String {
    let (day, time) = parts(ms);
    format!("{day} {time}")
}
