//! The right colours for Math Maze's pictures and iPaint II's title.
//!
//! Math Maze stores four colours in each of its picture files and never uses
//! them: each of its programs sets one fixed four for everything, so a green
//! dragon that breathes red fire comes out grey and violet. Here its pictures
//! are drawn in their files' colours. Lettering shares a colour number with
//! the knight's red plume; it is told apart and drawn white. The program
//! `icon/mmcolour` does the same on a real ICON, by the same rules.
//!
//! iPaint II does use its title picture's colours, violet flowers on dark
//! grey. They are drawn green on black, as remembered from a school's ICON2s
//! (nothing in its files gives those).
//!
//! `Network::set_recolour` turns it all off. Only the drawn picture changes:
//! not the machine, its memory or its disk. A screen is recoloured only while
//! the four colour registers hold exactly what the program sets and the
//! program's file names are in memory.

/// The ICON's 16 colours, as drawn (number -> 12-bit RGB).
pub(crate) const COLOURS: [u16; 16] = [
    0x000, 0xA00, 0x090, 0xAB0, 0x00B, 0x909, 0x099, 0x999,
    0x333, 0xF00, 0x0F0, 0xFF0, 0x00F, 0xF0F, 0x0FF, 0xFFF,
];

fn rgb(n: u8) -> [u8; 3] {
    let c = COLOURS[(n & 15) as usize];
    [8, 4, 0].map(|s| ((c >> s) & 15) as u8 * 17)
}

/// Bytes a line; four dots a byte, the left one in the low bits.
const LINE: usize = 80;
const LINES: usize = 240;

/// A machine's 320 x 240 screen: its four colour numbers, frame buffer (80
/// bytes a line) and memory.
pub(crate) struct Screen<'a> {
    pub colours: [u8; 4],
    pub lines: &'a [u8],
    pub ram: &'a [u8],
}

const MATH_MAZE: &[u8] = b"/oess/mm.images/";
const IPAINT_2: &[u8] = b"/oess/ipt/ipt_cred1.ptg";

/// What Math Maze's castle programs and its maze program set.
const IN_CASTLE: [[u8; 4]; 2] = [[0xC, 0xF, 0x8, 0xD], [0xC, 0xF, 0x7, 0xD]];
const IN_MAZE: [u8; 4] = [0x0, 0x7, 0xC, 0xD];
const IPAINT_TITLE: [u8; 4] = [0x8, 0xE, 0xD, 0xB];

/// Math Maze's full-screen pictures, by one line (166) of each, and the
/// colours in their files.
const PICTURE_LINE: usize = 166;
const PICTURES: [(u64, [u8; 4]); 2] = [
    (0xB0E3_A912_1F7D_A9C5, [0xC, 0x7, 0x2, 0x4]), // the castle
    (0x6FE4_A110_C80F_EB59, [0x8, 0x9, 0x1, 0x0]), // the maze's entrance
];
/// Its characters' and monsters' files.
const CHARACTERS: [u8; 4] = [0x0, 0x9, 0x2, 0xF];
/// Words alone: the game's own white on blue, also for the menu's, which are
/// in colour 3 and still there when the castle program sets its colours.
const WORDS: [u8; 4] = [0xC, 0xF, 0x8, 0xF];
/// The maze's map, and words alone in the maze.
const MAP: [u8; 4] = [0x0, 0x7, 0x2, 0xF];
const WORDS_IN_MAZE: [u8; 4] = [0x0, 0xF, 0x2, 0xF];

/// Where lettering (runs of colour 1 between colour 0) is drawn white.
#[derive(Debug, Clone, Copy, PartialEq)]
enum White {
    Nowhere,
    Everywhere,
    /// A fight: the question, and the boxes and buttons with it.
    Boxes,
}

fn hash(line: &[u8]) -> u64 {
    line.iter().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01B3))
}

/// The program that sets these colours, by a name it keeps in memory.
fn program(colours: [u8; 4]) -> Option<&'static [u8]> {
    if IN_CASTLE.contains(&colours) || colours == IN_MAZE {
        Some(MATH_MAZE)
    } else if colours == IPAINT_TITLE {
        Some(IPAINT_2)
    } else {
        None
    }
}

fn dot(line: &[u8], x: usize) -> u8 {
    line[x / 4] >> (x % 4 * 2) & 3
}

/// Dots of colour 2, more than the pointer has: pictures have them, words not.
fn has_picture(lines: &[u8]) -> bool {
    lines.iter().map(|b| (b >> 1 & !b & 0x55).count_ones()).sum::<u32>() > 72
}

/// The maze's map: both sides of its frame.
fn is_map(lines: &[u8]) -> bool {
    [20, 80, 140, 200].iter().all(|y| {
        let l = &lines[y * LINE..][..LINE];
        l[3] == 0 && l[4] & 3 == 3 && l[61] & 0xF0 == 0xF0 && l[62] == 0
    })
}

/// A fight: the frame round the question.
fn is_fight(lines: &[u8]) -> bool {
    [21, 83, 145, 207].iter().all(|y| lines[y * LINE + 45] & 0x40 != 0 && lines[y * LINE + 79] & 0x40 != 0)
        && [19, 208].iter().all(|y| lines[y * LINE + 60] & 0x55 == 0x55)
}

/// In a fight, the first byte of line `y` that holds only words: 0 in the
/// answer's box and a hint's (to byte 43), the result's (to 34) and the
/// buttons below, else the question's.
fn words_from(l: &[u8], y: usize) -> usize {
    let side = l[0] & 0xFD == 1;
    let edge = l[0] & 0x55 == 0x55;
    let narrow = l[34] & 0xFD == 1 && l[38] == 0;
    let boxed = side && (l[43] & 0x7F == 0x40 || narrow) || edge && (l[43] & 0x55 == 0x55 || narrow);
    if y > 208 || boxed { 0 } else { 45 }
}

/// The colours to draw `s` with, if it is one of these screens. `known` is
/// what the last look at this machine found (memory is not searched again).
fn colours(s: &Screen, known: &mut Option<[u8; 4]>) -> Option<([u8; 4], White)> {
    let name = program(s.colours)?;
    let lines = s.lines.get(..LINE * LINES)?;
    if *known != Some(s.colours) {
        *known = None;
        if !s.ram.windows(name.len()).any(|w| w == name) {
            return None;
        }
        *known = Some(s.colours);
    }
    if name == IPAINT_2 {
        return Some(([0x0, 0xE, 0x2, 0xB], White::Nowhere));
    }
    let line = hash(&lines[PICTURE_LINE * LINE..][..LINE]);
    if let Some((_, c)) = PICTURES.iter().find(|(h, _)| line == *h) {
        return Some((*c, White::Nowhere));
    }
    let maze = s.colours == IN_MAZE;
    if maze && is_map(lines) {
        Some((MAP, White::Nowhere))
    } else if has_picture(lines) {
        let white = match maze {
            false => White::Everywhere,
            true if is_fight(lines) => White::Boxes,
            true => White::Nowhere,
        };
        Some((CHARACTERS, white))
    } else if maze {
        Some((WORDS_IN_MAZE, White::Nowhere))
    } else {
        Some((WORDS, White::Nowhere))
    }
}

/// Redraw `rgba` (640 x 240, drawn from `s`) if it is one of these screens.
pub(crate) fn redraw(rgba: &mut [u8], s: &Screen, known: &mut Option<[u8; 4]>) {
    let Some((to, white)) = colours(s, known) else { return };
    let (from, to) = (s.colours.map(rgb), to.map(rgb));
    for (y, (row, line)) in rgba.chunks_exact_mut(640 * 4).zip(s.lines.chunks_exact(LINE)).enumerate() {
        let words = match white {
            White::Nowhere => 320,
            White::Everywhere => 0,
            White::Boxes => words_from(line, y) * 4,
        };
        let mut x = 0;
        while x < 320 {
            let d = dot(line, x);
            let end = (x + 1..320).find(|e| dot(line, *e) != d).unwrap_or(320);
            let alone = (x == 0 || dot(line, x - 1) == 0) && (end == 320 || dot(line, end) == 0);
            let letter = d == 1 && x >= words && (alone || y > 208);
            let (f, t) = (from[d as usize], to[if letter { 3 } else { d as usize }]);
            for px in row[x * 8..end * 8].as_chunks_mut::<4>().0 {
                if px[..3] == f {
                    px[..3].copy_from_slice(&t);
                }
            }
            x = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(lines: &mut [u8], x: usize, y: usize, d: u8) {
        lines[y * LINE + x / 4] |= d << (x % 4 * 2);
    }

    /// What `redraw` makes of a screen: the colour number at each of `at`.
    fn drawn(c: [u8; 4], lines: &[u8], ram: &[u8], at: &[(usize, usize)]) -> Vec<u8> {
        let mut rgba: Vec<u8> = lines.iter().flat_map(|b| (0..4).map(move |i| b >> (i * 2) & 3)).flat_map(|d| [rgb(c[d as usize]); 2]).flat_map(|[r, g, b]| [r, g, b, 255]).collect();
        redraw(&mut rgba, &Screen { colours: c, lines, ram }, &mut None);
        at.iter().map(|(x, y)| { let i = (y * 640 + x * 2) * 4; (0..16).find(|n| rgba[i..i + 3] == rgb(*n)).unwrap() }).collect()
    }

    fn game() -> Vec<u8> {
        [vec![0; 1000], MATH_MAZE.to_vec(), vec![0; 100], IPAINT_2.to_vec()].concat()
    }

    /// A picture: green, with a red part that touches it, at lines 60-79.
    fn picture() -> Vec<u8> {
        let mut l = vec![0; LINE * LINES];
        for y in 60..80 {
            (100..120).for_each(|x| set(&mut l, x, y, 2));
            (120..125).for_each(|x| set(&mut l, x, y, 1));
        }
        l
    }

    #[test]
    fn only_the_programs_own_screens_change() {
        let (lines, at) = (picture(), [(0, 0), (110, 70), (122, 70)]);
        for c in IN_CASTLE.into_iter().chain([IN_MAZE]) {
            assert_eq!(drawn(c, &lines, &game(), &at), [0x0, 0x2, 0x9]);
            assert_eq!(drawn(c, &lines, &[0; 4096], &at), [c[0], c[2], c[1]], "without the program");
        }
        // Math Maze's menu and iPaint II's other screens: left alone.
        for c in [[0xC, 0xF, 0xF, 0xF], [0x4, 0xA, 0x9, 0xB]] {
            assert_eq!(drawn(c, &lines, &game(), &at), [c[0], c[2], c[1]]);
        }
        assert_eq!(drawn(IPAINT_TITLE, &lines, &game(), &at), [0x0, 0x2, 0xE]);
    }

    #[test]
    fn words_are_white_beside_a_picture() {
        let mut lines = picture();
        (20..24).for_each(|x| set(&mut lines, x, 10, 1));
        assert_eq!(drawn(IN_CASTLE[0], &lines, &game(), &[(21, 10), (122, 70)]), [0xF, 0x9]);
        // In the maze only a fight's boxes are known to hold words.
        assert_eq!(drawn(IN_MAZE, &lines, &game(), &[(21, 10)]), [0x9]);
        for y in 19..=208 {
            [183, 319].iter().for_each(|x| set(&mut lines, *x, y, 1));
            if y == 19 || y == 208 {
                (184..319).for_each(|x| set(&mut lines, x, y, 1));
            }
        }
        (200..204).for_each(|x| set(&mut lines, x, 100, 1));
        (30..33).for_each(|x| set(&mut lines, x, 100, 1)); // a monster's fire
        assert_eq!(drawn(IN_MAZE, &lines, &game(), &[(201, 100), (183, 50), (31, 100), (122, 70)]), [0xF, 0xF, 0x9, 0x9]);
    }

    #[test]
    fn words_alone() {
        let mut lines = vec![0; LINE * LINES];
        (20..24).for_each(|x| set(&mut lines, x, 10, 1));
        assert_eq!(drawn(IN_CASTLE[0], &lines, &game(), &[(0, 0), (21, 10)]), [0xC, 0xF]);
        assert_eq!(drawn(IN_MAZE, &lines, &game(), &[(0, 0), (21, 10)]), [0x0, 0xF]);
    }
}
