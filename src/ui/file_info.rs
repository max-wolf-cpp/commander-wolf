use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

use crate::theme::Theme;
use crate::workspace::FileAttributes;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum SizeFormat {
    Column,
    Rate,
    Short,
    Status,
}

pub(super) fn format_size(bytes: u64, format: SizeFormat) -> String {
    // Promote a status value before rounding would take it to four digits.
    let limit = if format == SizeFormat::Status {
        999.5
    } else {
        1024.0
    };
    let mut value = bytes as f64;
    let mut prefix = "";
    for next in ["K", "M", "G", "T", "P", "E"] {
        if value < limit {
            break;
        }
        value /= 1024.0;
        prefix = next;
    }

    if prefix.is_empty() {
        return if format == SizeFormat::Short {
            format!("{bytes}B")
        } else {
            format!("{bytes} B")
        };
    }

    match format {
        SizeFormat::Column => format!("{value:.2} {prefix}iB"),
        SizeFormat::Rate => format!("{value:.1} {prefix}iB"),
        SizeFormat::Short if value < 99.95 => format!("{value:.1}{prefix}"),
        SizeFormat::Short => format!("{value:.0}{prefix}"),
        SizeFormat::Status => {
            let decimals = if value < 10.0 {
                2
            } else if value < 100.0 {
                1
            } else {
                0
            };
            let number = format!("{value:.decimals$}");
            let number = if decimals == 0 {
                number.as_str()
            } else {
                number.trim_end_matches('0').trim_end_matches('.')
            };
            format!("{number} {prefix}iB")
        }
    }
}

pub(super) fn attribute_spans(flags: FileAttributes, theme: &Theme) -> Vec<Span<'static>> {
    let enabled = Style::default()
        .fg(theme.dialog_warning)
        .add_modifier(Modifier::BOLD);
    let empty = Style::default().fg(theme.inactive_title);
    [
        (flags.read_only, "R"),
        (flags.hidden, "H"),
        (flags.system, "S"),
        (flags.archive, "A"),
    ]
    .into_iter()
    .map(|(set, letter)| {
        if set {
            Span::styled(letter, enabled)
        } else {
            Span::styled("-", empty)
        }
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_sizes_fit_three_digits_and_omit_fractional_zeroes() {
        for (bytes, expected) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "0.98 KiB"),
            (1024, "1 KiB"),
            (2191, "2.14 KiB"),
            (5325, "5.2 KiB"),
            (15928334, "15.2 MiB"),
            (700 << 20, "700 MiB"),
            (999 << 20, "999 MiB"),
            ((999 << 20) + (1 << 19), "0.98 GiB"),
            (1 << 40, "1 TiB"),
            (1 << 50, "1 PiB"),
            (u64::MAX, "16 EiB"),
        ] {
            assert_eq!(format_size(bytes, SizeFormat::Status), expected, "{bytes}");
        }
    }
}
