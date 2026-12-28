//! Estimate retained storage before cloning a termwiz surface.

// third-party imports
use termwiz::{
    cell::Cell,
    color::ColorAttribute,
    surface::{Line, Surface},
};

// local imports
use super::{Error, Frame};

// Estimate termwiz 0.23's private heap-backed attributes: three colors,
// a link pointer and an image vector. Replay attaches no links or images.
const ATTRIBUTE_BLOCK: u64 = size_of::<([ColorAttribute; 3], usize, Vec<usize>)>() as u64;

pub(super) struct Budget {
    pub cells: usize,
    pub bytes: u64,
}

impl Budget {
    pub fn reserve(&mut self, frames: &mut Vec<Frame>, surface: &Surface) -> Result<(), Error> {
        // Erased trailing blanks still occupy grid columns even when termwiz
        // prunes their storage. Only the byte estimate uses the stored length.
        let (cols, rows) = surface.dimensions();
        self.cells = self
            .cells
            .checked_sub(cols * rows)
            .ok_or(Error::TooManyFrames)?;
        // Surface also clones the current drawing attributes. Their state
        // is private, so reserve one block even when all cells are blank.
        self.debit(ATTRIBUTE_BLOCK)?;
        for line in surface.screen_lines() {
            self.debit(size_of::<Line>() as u64 + line.len() as u64 * size_of::<Cell>() as u64)?;
            for cell in line.visible_cells() {
                // termwiz 0.23 stores up to seven bytes inline for widths 0..=2.
                // Larger graphemes own a byte vector and a width on the heap.
                let len = cell.str().len();
                if len >= size_of::<u64>() || cell.width() > 2 {
                    self.debit(size_of::<(Vec<u8>, usize)>() as u64 + len as u64)?;
                }

                // termwiz clones true-color attributes into every occupied column.
                let attrs = cell.attrs();
                if true_color(attrs.foreground()) || true_color(attrs.background()) {
                    self.debit(ATTRIBUTE_BLOCK * cell.width().max(1) as u64)?;
                }
            }
        }
        // Pay for the entire frame vector when it grows, including spare slots.
        // Double capacity when possible, but allow an exact fit on tight budgets.
        let capacity = frames.capacity();
        if frames.len() == capacity {
            let slot = size_of::<Frame>() as u64;
            let additional = (capacity.max(1) as u64).min(self.bytes / slot);
            if additional == 0 {
                return Err(Error::TooManyFrames);
            }
            frames.reserve_exact(additional as usize);
            self.debit((frames.capacity() - capacity) as u64 * slot)?;
        }
        Ok(())
    }

    fn debit(&mut self, bytes: u64) -> Result<(), Error> {
        self.bytes = self.bytes.checked_sub(bytes).ok_or(Error::TooManyFrames)?;
        Ok(())
    }
}

fn true_color(color: ColorAttribute) -> bool {
    !matches!(
        color,
        ColorAttribute::Default | ColorAttribute::PaletteIndex(_)
    )
}
