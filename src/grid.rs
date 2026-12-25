//! The hex grid: geometry, neighbours, matching, floating detection, collision.

use crate::config::*;
use macroquad::prelude::*;
use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cell {
    Empty,
    Color(u8),
    /// Can't be matched; only falls when cut loose (or hit by a bomb).
    Stone,
    /// A coloured bubble frozen in ice: doesn't match until a neighbouring pop
    /// thaws it into a normal bubble of its colour.
    Ice(u8),
    /// Goal bubble: can't be matched; freed by dropping it (or blasting it).
    Star,
    /// A coloured bubble that takes on its second colour after every shot.
    Chameleon(u8, u8),
    /// Explodes, clearing its neighbours, when anything next to it is destroyed.
    Bomb,
    /// Clears its whole row when anything next to it is destroyed.
    Bolt,
    /// A coloured bubble that turns to stone after this many more shots.
    Clock(u8, u8),
    /// A coloured bubble that repaints its neighbours when it's destroyed.
    Pot(u8),
}

const COLOURS: &str = "RGBYPO";
/// Clocks of those colours, in level layouts.
const CLOCKS: &str = "ACDEFH";
/// Paint pots of those colours.
const POTS: &str = "IJKLMN";
/// Saved games write a clock as one private-use character: colour and shots left.
const SAVED_CLOCK: u32 = 0xE000;

impl Cell {
    /// Reads a board letter, as listed in assets/levels.txt.
    pub fn from_char(ch: char) -> Option<Self> {
        let colour = |c: char| COLOURS.find(c).map(|k| k as u8);
        Some(match ch {
            '.' => Cell::Empty,
            '#' => Cell::Stone,
            '*' => Cell::Star,
            '@' => Cell::Bomb,
            '=' => Cell::Bolt,
            // Grid::turn_chameleons works out the colour they change to.
            c @ '1'..='6' => Cell::Chameleon(c as u8 - b'1', c as u8 - b'1'),
            c if CLOCKS.contains(c) => Cell::Clock(CLOCKS.find(c)? as u8, CLOCK_SHOTS),
            c if POTS.contains(c) => Cell::Pot(POTS.find(c)? as u8),
            c if c as u32 >= SAVED_CLOCK => {
                let n = c as u32 - SAVED_CLOCK;
                let (k, left) = (n / 16, (n % 16) as u8);
                if k >= MAX_COLORS as u32 || !(1..=CLOCK_SHOTS).contains(&left) {
                    return None;
                }
                Cell::Clock(k as u8, left)
            }
            c if c.is_ascii_lowercase() => Cell::Ice(colour(c.to_ascii_uppercase())?),
            c => Cell::Color(colour(c)?),
        })
    }

    pub fn to_char(self) -> char {
        let colour = |k: u8| COLOURS.as_bytes()[k as usize] as char;
        match self {
            Cell::Empty => '.',
            Cell::Stone => '#',
            Cell::Star => '*',
            Cell::Bomb => '@',
            Cell::Bolt => '=',
            Cell::Ice(k) => colour(k).to_ascii_lowercase(),
            Cell::Color(k) => colour(k),
            Cell::Chameleon(k, _) => (b'1' + k) as char,
            Cell::Pot(k) => POTS.as_bytes()[k as usize] as char,
            Cell::Clock(k, left) => char::from_u32(SAVED_CLOCK + k as u32 * 16 + left as u32).unwrap(),
        }
    }

    /// The colour this bubble matches with right now, if any.
    pub fn matches_as(self) -> Option<u8> {
        match self {
            Cell::Color(k) | Cell::Chameleon(k, _) | Cell::Clock(k, _) | Cell::Pot(k) => Some(k),
            _ => None,
        }
    }

    /// This bubble after being painted: an ordinary one of that colour, or
    /// still a pot if it was one.
    pub fn painted(self, k: u8) -> Cell {
        match self {
            Cell::Pot(_) => Cell::Pot(k),
            _ => Cell::Color(k),
        }
    }

    pub fn occupied(self) -> bool {
        self != Cell::Empty
    }
}

#[derive(Clone)]
pub struct Grid {
    pub cells: [[Cell; COLS]; ROWS],
    /// Flips every time a row is pushed in, so each row keeps its offset as it moves down.
    pub parity: usize,
}

impl Grid {
    pub fn empty() -> Self {
        Grid {
            cells: [[Cell::Empty; COLS]; ROWS],
            parity: 0,
        }
    }

    /// Builds a grid from text rows. Row 0 has 12 cells, row 1 has 11 (offset
    /// half a bubble right), and so on alternately. Spaces are ignored.
    ///   R G B Y P O = colours, r g b y p o = the same colours frozen in ice,
    ///   1 2 3 4 5 6 = chameleons starting as those colours,
    ///   A C D E F H = clocks of those colours, I J K L M N = paint pots,
    ///   * = star, @ = bomb, = = lightning, # = stone, . = empty
    pub fn from_layout(rows: &[&str]) -> Result<Self, String> {
        let mut g = Grid::empty();
        if rows.len() >= DEATH_ROW {
            return Err(format!("{} rows is too many (max {})", rows.len(), DEATH_ROW - 1));
        }
        for (r, line) in rows.iter().enumerate() {
            let chars: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
            if chars.len() != g.row_len(r) {
                return Err(format!(
                    "row {r} has {} cells, expected {}",
                    chars.len(),
                    g.row_len(r)
                ));
            }
            for (c, ch) in chars.into_iter().enumerate() {
                g.cells[r][c] = Cell::from_char(ch).ok_or_else(|| format!("unknown cell '{ch}' in row {r}"))?;
            }
        }
        g.turn_chameleons(false);
        Ok(g)
    }

    // ----- Geometry ----------------------------------------------------------

    pub fn shifted(&self, row: usize) -> bool {
        (row + self.parity) % 2 == 1
    }

    pub fn row_len(&self, row: usize) -> usize {
        if self.shifted(row) {
            COLS - 1
        } else {
            COLS
        }
    }

    pub fn cell_pos(&self, row: usize, col: usize) -> Vec2 {
        let offset = if self.shifted(row) { R } else { 0.0 };
        vec2(
            R + col as f32 * 2.0 * R + offset,
            TOP + R + row as f32 * ROW_H,
        )
    }

    pub fn all_cells(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (0..ROWS).flat_map(move |r| (0..self.row_len(r)).map(move |c| (r, c)))
    }

    pub fn neighbors(&self, row: usize, col: usize) -> Vec<(usize, usize)> {
        let offsets: [(isize, isize); 6] = if self.shifted(row) {
            [(0, -1), (0, 1), (-1, 0), (-1, 1), (1, 0), (1, 1)]
        } else {
            [(0, -1), (0, 1), (-1, -1), (-1, 0), (1, -1), (1, 0)]
        };
        offsets
            .iter()
            .filter_map(|&(dr, dc)| {
                let nr = row as isize + dr;
                let nc = col as isize + dc;
                if nr < 0 || nr >= ROWS as isize || nc < 0 {
                    return None;
                }
                let (nr, nc) = (nr as usize, nc as usize);
                (nc < self.row_len(nr)).then_some((nr, nc))
            })
            .collect()
    }

    // ----- Queries -----------------------------------------------------------

    /// Breadth-first fill from `starts` through cells that satisfy `pass`.
    pub fn flood(&self, starts: &[(usize, usize)], pass: impl Fn(Cell) -> bool) -> Vec<(usize, usize)> {
        let mut seen = [[false; COLS]; ROWS];
        let mut queue = VecDeque::new();
        for &(r, c) in starts {
            if !seen[r][c] && pass(self.cells[r][c]) {
                seen[r][c] = true;
                queue.push_back((r, c));
            }
        }
        let mut out = Vec::new();
        while let Some((r, c)) = queue.pop_front() {
            out.push((r, c));
            for (nr, nc) in self.neighbors(r, c) {
                if !seen[nr][nc] && pass(self.cells[nr][nc]) {
                    seen[nr][nc] = true;
                    queue.push_back((nr, nc));
                }
            }
        }
        out
    }

    /// Connected same-colour group containing (row, col).
    pub fn group(&self, row: usize, col: usize) -> Vec<(usize, usize)> {
        match self.cells[row][col].matches_as() {
            Some(k) => self.flood(&[(row, col)], |x| x.matches_as() == Some(k)),
            None => Vec::new(),
        }
    }

    /// Occupied cells with no path to the ceiling.
    pub fn floating(&self) -> Vec<(usize, usize)> {
        let roots: Vec<_> = (0..self.row_len(0)).map(|c| (0, c)).collect();
        let mut anchored = [[false; COLS]; ROWS];
        for (r, c) in self.flood(&roots, Cell::occupied) {
            anchored[r][c] = true;
        }
        self.all_cells()
            .filter(|&(r, c)| self.cells[r][c].occupied() && !anchored[r][c])
            .collect()
    }

    pub fn cells_within(&self, centre: Vec2, radius: f32) -> Vec<(usize, usize)> {
        self.all_cells()
            .filter(|&(r, c)| self.cells[r][c].occupied() && self.cell_pos(r, c).distance(centre) <= radius)
            .collect()
    }

    /// Everything destroyed when `seed` is: bombs and lightning touching the
    /// destruction go off too, and set off others.
    pub fn chain(&self, seed: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
        let mut doomed = [[false; COLS]; ROWS];
        let mut order = Vec::new();
        let mut queue = seed;
        while let Some((r, c)) = queue.pop() {
            if doomed[r][c] || !self.cells[r][c].occupied() {
                continue;
            }
            doomed[r][c] = true;
            order.push((r, c));
            if self.cells[r][c] == Cell::Bomb {
                queue.extend(self.cells_within(self.cell_pos(r, c), BOARD_BOMB_RADIUS));
            }
            if self.cells[r][c] == Cell::Bolt {
                queue.extend((0..self.row_len(r)).map(|c| (r, c)));
            }
            for (nr, nc) in self.neighbors(r, c) {
                if matches!(self.cells[nr][nc], Cell::Bomb | Cell::Bolt) && !doomed[nr][nc] {
                    queue.push((nr, nc));
                }
            }
        }
        order
    }

    /// Paint pots among the destroyed bubbles give their colour to the coloured
    /// ones left around them. Returns those that changed.
    pub fn splash(&mut self, destroyed: &[(usize, usize)]) -> Vec<(usize, usize)> {
        let mut doomed = [[false; COLS]; ROWS];
        for &(r, c) in destroyed {
            doomed[r][c] = true;
        }
        let mut changed = Vec::new();
        for &(r, c) in destroyed {
            let Cell::Pot(k) = self.cells[r][c] else { continue };
            for (nr, nc) in self.neighbors(r, c) {
                let cell = self.cells[nr][nc];
                let thawing = matches!(cell, Cell::Ice(_));
                if !doomed[nr][nc] && (thawing || cell.matches_as().is_some_and(|old| old != k)) {
                    self.cells[nr][nc] = cell.painted(k);
                    if !changed.contains(&(nr, nc)) {
                        changed.push((nr, nc));
                    }
                }
            }
        }
        changed
    }

    pub fn colors_present(&self) -> Vec<u8> {
        let mut present = [false; MAX_COLORS];
        for (r, c) in self.all_cells() {
            if let Cell::Color(k) | Cell::Ice(k) | Cell::Chameleon(k, _) | Cell::Clock(k, _) | Cell::Pot(k) = self.cells[r][c] {
                present[k as usize] = true;
            }
        }
        (0..MAX_COLORS as u8).filter(|&k| present[k as usize]).collect()
    }

    /// Any coloured bubble left, frozen or not.
    pub fn has_colors(&self) -> bool {
        self.colored() > 0
    }

    /// How many coloured bubbles are left, frozen or not.
    pub fn colored(&self) -> usize {
        self.count(|c| matches!(c, Cell::Color(_) | Cell::Ice(_) | Cell::Chameleon(..) | Cell::Clock(..) | Cell::Pot(_)))
    }

    pub fn count(&self, pred: impl Fn(Cell) -> bool) -> usize {
        self.all_cells().filter(|&(r, c)| pred(self.cells[r][c])).count()
    }

    pub fn reached_death_row(&self) -> bool {
        (DEATH_ROW..ROWS).any(|r| self.cells[r].iter().any(|c| c.occupied()))
    }

    /// True if a bubble centred at `pos` should stop here. Only checks rows
    /// near `pos`, since nothing further away can be touching it.
    pub fn hits(&self, pos: Vec2) -> bool {
        if pos.y <= TOP + R {
            return true;
        }
        let rf = (pos.y - TOP - R) / ROW_H;
        let lo = (rf - 1.5).floor().max(0.0) as usize;
        let hi = ((rf + 1.5).ceil().max(0.0) as usize).min(ROWS - 1);
        let reach = 2.0 * R * HIT_FACTOR;
        for r in lo..=hi {
            for c in 0..self.row_len(r) {
                if self.cells[r][c].occupied() && self.cell_pos(r, c).distance(pos) < reach {
                    return true;
                }
            }
        }
        false
    }

    /// Nearest empty cell to `pos` that touches the ceiling or another bubble.
    pub fn snap_cell(&self, pos: Vec2) -> Option<(usize, usize)> {
        let mut best: Option<(usize, usize, f32)> = None;
        for (r, c) in self.all_cells() {
            if self.cells[r][c].occupied() {
                continue;
            }
            let attached = r == 0
                || self
                    .neighbors(r, c)
                    .iter()
                    .any(|&(nr, nc)| self.cells[nr][nc].occupied());
            if !attached {
                continue;
            }
            let d = self.cell_pos(r, c).distance(pos);
            if best.is_none_or(|b| d < b.2) {
                best = Some((r, c, d));
            }
        }
        best.map(|(r, c, _)| (r, c))
    }

    // ----- Chameleons ---------------------------------------------------------

    /// Turns every chameleon to its next colour (if `change`), then works out
    /// the one after. They go round the colours of the ordinary bubbles on the
    /// board, and stop changing when there is no other colour left.
    pub fn turn_chameleons(&mut self, change: bool) {
        let mut around = [false; MAX_COLORS];
        for (r, c) in self.all_cells() {
            if let Cell::Color(k) | Cell::Ice(k) | Cell::Pot(k) = self.cells[r][c] {
                around[k as usize] = true;
            }
        }
        let after = |k: u8| {
            let n = MAX_COLORS as u8;
            (1..n).map(|i| (k + i) % n).find(|&k| around[k as usize]).unwrap_or(k)
        };
        for cell in self.cells.iter_mut().flatten() {
            if let Cell::Chameleon(now, _) = *cell {
                let now = if change { after(now) } else { now };
                *cell = Cell::Chameleon(now, after(now));
            }
        }
    }

    /// Counts every clock down by one shot. Returns those that turned to stone.
    pub fn run_clocks(&mut self) -> Vec<(usize, usize)> {
        let mut stopped = Vec::new();
        for r in 0..ROWS {
            for c in 0..COLS {
                if let Cell::Clock(k, left) = self.cells[r][c] {
                    self.cells[r][c] = if left > 1 { Cell::Clock(k, left - 1) } else { Cell::Stone };
                    if left <= 1 {
                        stopped.push((r, c));
                    }
                }
            }
        }
        stopped
    }

    // ----- Mutation ----------------------------------------------------------

    /// Pushes everything down one row and fills a new top row.
    pub fn push_row(&mut self, mut fill: impl FnMut() -> Cell) {
        for r in (1..ROWS).rev() {
            self.cells[r] = self.cells[r - 1];
        }
        self.cells[0] = [Cell::Empty; COLS];
        self.parity ^= 1;
        for c in 0..self.row_len(0) {
            self.cells[0][c] = fill();
        }
    }
}
