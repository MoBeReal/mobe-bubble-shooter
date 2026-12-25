//! The daily challenge: one board a day, the same for everyone. The board and
//! every bubble dealt come from the date, so nothing needs a connection. Each
//! weekday has its own theme. A new day starts at midnight UTC.

use crate::config::MAX_COLORS;
use crate::dice::Dice;
use crate::grid::Cell;
use crate::levels::{Goal, Level};

const DAY: f64 = 86_400.0;

/// Days since 1 January 1970.
pub fn today() -> u32 {
    (macroquad::miniquad::date::now() / DAY) as u32
}

/// Whole hours until the next board, rounded up.
pub fn hours_left() -> u32 {
    let into = macroquad::miniquad::date::now() % DAY;
    ((DAY - into) / 3600.0).ceil() as u32
}

/// The numbers behind everything random on `day`.
pub fn dice(day: u32) -> Dice {
    Dice::new(0xDA11_0000_0000 + day as u64)
}

struct Theme {
    name: &'static str,
    colors: usize,
    rows: usize,
    /// How many cells in a hundred hold a special piece, and which.
    pieces: usize,
    piece: fn(u8) -> Cell,
    goal: Goal,
    /// From `cargo test --release daily_report -- --ignored --nocapture`.
    par: u32,
}

fn theme(day: u32) -> Theme {
    let plain = Theme { name: "", colors: 4, rows: 6, pieces: 0, piece: Cell::Color, goal: Goal::Clear, par: 14 };
    match (day + 3) % 7 {
        0 => Theme { name: "Messy Monday", pieces: 12, piece: Cell::Pot, par: 15, ..plain },
        1 => Theme { name: "Stony Tuesday", pieces: 9, piece: |_| Cell::Stone, par: 17, ..plain },
        2 => Theme { name: "Icy Wednesday", pieces: 25, piece: Cell::Ice, par: 17, ..plain },
        3 => Theme { name: "Explosive Thursday", colors: 5, rows: 7, pieces: 7, piece: |_| Cell::Bomb, ..plain },
        4 => Theme { name: "Colourful Friday", pieces: 20, piece: |k| Cell::Chameleon(k, k), par: 13, ..plain },
        5 => Theme { name: "Starry Saturday", colors: 5, pieces: 7, piece: |_| Cell::Star, goal: Goal::Stars, par: 10, ..plain },
        _ => Theme { name: "Stormy Sunday", colors: 5, rows: 7, pieces: 5, piece: |_| Cell::Bolt, par: 16, ..plain },
    }
}

pub fn level(day: u32) -> Level {
    let theme = theme(day);
    let dice = dice(day);
    // Today's colours, in a random order.
    let mut colors: Vec<u8> = (0..MAX_COLORS as u8).collect();
    for i in (1..colors.len()).rev() {
        colors.swap(i, dice.roll(i + 1));
    }
    colors.truncate(theme.colors);

    // Each half mirrors the other, and most cells copy a neighbour, so the
    // board is made of patches of colour instead of noise.
    let mut board: Vec<Vec<u8>> = Vec::new();
    let mut rows: Vec<String> = Vec::new();
    for r in 0..theme.rows {
        let len = if r % 2 == 0 { 12 } else { 11 };
        let mut row = vec![0; len];
        let mut cells = vec![Cell::Empty; len];
        for c in 0..len.div_ceil(2) {
            let above = board.last().map(|b: &Vec<u8>| b[c]);
            let left = (c > 0).then(|| row[c - 1]);
            let k = match (dice.roll(100), left, above) {
                (0..=34, Some(k), _) => k,
                (35..=64, _, Some(k)) => k,
                _ => colors[dice.roll(colors.len())],
            };
            // Never in the top row, where a star couldn't be cut loose.
            let piece = r > 0 && dice.roll(100) < theme.pieces;
            let cell = if piece { (theme.piece)(k) } else { Cell::Color(k) };
            row[c] = k;
            row[len - 1 - c] = k;
            cells[c] = cell;
            cells[len - 1 - c] = cell;
        }
        rows.push(cells.iter().map(|c| c.to_char()).collect());
        board.push(row);
    }
    // A star day needs at least one star.
    if theme.goal == Goal::Stars && !rows.iter().any(|r| r.contains('*')) {
        rows[3].replace_range(5..6, "*");
    }
    Level {
        world: 0,
        name: title(day),
        goal: theme.goal,
        misses: 6,
        shots: None,
        timer: 0.0,
        par: theme.par,
        tip: "The same board for everyone today. How few shots can you do it in?".into(),
        rows,
    }
}

/// "Colourful Friday  -  25 Dec"
pub fn title(day: u32) -> String {
    format!("{}  -  {}", theme(day).name, date(day))
}

/// A won daily challenge in one line, to send to a friend.
pub fn result_text(day: u32, shots: u32, stars: u8) -> String {
    let stars: String = (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect();
    let s = if shots == 1 { "" } else { "s" };
    format!("Bubble Shooter daily, {}, {}: {stars} in {shots} shot{s}", theme(day).name, date(day))
}

/// "25 Dec" for a number of days since 1970.
fn date(day: u32) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let leap = |y: u32| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let (mut left, mut year) = (day, 1970);
    while left >= 365 + leap(year) as u32 {
        left -= 365 + leap(year) as u32;
        year += 1;
    }
    let mut month = 0;
    loop {
        let days = match month {
            1 => 28 + leap(year) as u32,
            3 | 5 | 8 | 10 => 30,
            _ => 31,
        };
        if left < days {
            return format!("{} {}", left + 1, MONTHS[month]);
        }
        left -= days;
        month += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_weekdays_are_right() {
        assert_eq!(date(0), "1 Jan");
        assert_eq!(date(11_016), "29 Feb"); // 2000
        assert_eq!(date(20_812), "25 Dec"); // 2026, a Friday
        assert_eq!(theme(20_812).name, "Colourful Friday");
        assert_eq!(date(20_819), "1 Jan");
    }

    #[test]
    fn every_day_has_a_valid_board_that_never_changes() {
        for day in 20_000..21_500 {
            let l = level(day);
            l.check().unwrap_or_else(|e| panic!("day {day}: {e}"));
            assert_eq!(l.rows, level(day).rows);
        }
        assert_ne!(level(20_000).rows, level(20_007).rows);
    }

    #[test]
    fn a_result_fits_in_a_message() {
        assert_eq!(result_text(20_812, 9, 2), "Bubble Shooter daily, Colourful Friday, 25 Dec: ★★☆ in 9 shots");
    }
}
