//! What a capture does, without a window.
//!
//! Every coordinate here is a pixel of the frozen screen image, so the
//! numbers the size bar shows are the numbers the saved PNG has. The overlay
//! converts to and from its own points with the display's scale factor.

pub mod annot;
pub mod color;
pub mod expr;
pub mod geom;
pub mod naming;
pub mod pin;
pub mod selection;
pub mod source;

pub use geom::{Point, Rect, Size};
pub use selection::{Handle, Selection};
