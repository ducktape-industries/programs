//! A canvas as whoever draws on it has it, a person at the view or an agent through the program:
//! what stands in it (`document`, `fields`) and the file it is kept in (`file`), its frames as Grida's
//! scenes (`read`), laid out and measured (`layout`, `letters`), and what is done to it in Grida's
//! editor told as what it changes in the document (`changes`).
pub mod changes;
pub mod document;
pub mod fields;
pub mod file;
pub mod layout;
pub mod letters;
pub mod read;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
mod turned;

/// A box of the canvas: its left and top edge, its width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub at: [f32; 2],
    pub size: [f32; 2],
}

impl Area {
    /// The least box round both.
    pub fn with(self, other: Area) -> Area {
        let at = std::array::from_fn(|axis| self.at[axis].min(other.at[axis]));
        let size = std::array::from_fn(|axis| {
            let end = (self.at[axis] + self.size[axis]).max(other.at[axis] + other.size[axis]);
            end - at[axis]
        });
        Area { at, size }
    }
}
