use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy)]
pub(crate) enum TimeFormat {
    Full,
    DateAndSeconds,
    DateAndMinutes,
    Date,
}

pub(crate) fn format_utc(time: SystemTime, format: TimeFormat) -> Option<String> {
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let days = i64::try_from(seconds / 86_400).ok()?;
    let (year, month, day) = civil_from_days(days);
    let hour = seconds / 3600 % 24;
    let minute = seconds / 60 % 60;

    Some(match format {
        TimeFormat::Full => {
            let second = seconds % 60;
            format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC")
        }
        TimeFormat::DateAndSeconds => format!(
            "{day:02}.{month:02}.{:02} {hour:02}:{minute:02}:{:02}",
            year % 100,
            seconds % 60
        ),
        TimeFormat::DateAndMinutes => format!(
            "{day:02}.{month:02}.{:02} {hour:02}:{minute:02}",
            year % 100
        ),
        TimeFormat::Date => format!("{day:02}.{month:02}.{:02}", year % 100),
    })
}

fn civil_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    let days = days_since_epoch + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let mut year = year_of_era + era * 400;
    year += i64::from(month <= 2);

    (year, month, day)
}
