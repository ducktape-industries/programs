//! Mermaid: the diagram a mermaid source draws, in the frame of the page that holds it. Without
//! the `drawing` feature only `frame` is built, the contract a page reads.
pub mod frame;

#[cfg(feature = "drawing")]
mod diagram;
#[cfg(feature = "drawing")]
mod drawn;
#[cfg(feature = "drawing")]
mod palette;
#[cfg(feature = "drawing")]
mod shapes;
