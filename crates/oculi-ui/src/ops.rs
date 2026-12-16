//! What a view asks of its window that GPUI does not offer, answered by the
//! app's platform layer: the frame in global points, clicks passing
//! through, the system shadow.

use std::rc::Rc;

use gpui::{App, Global, Window};

/// A window frame: left, top, width, height in global points, top-left origin.
pub type Frame = [f32; 4];

pub trait WindowOps {
    fn frame(&self, window: &Window) -> Option<Frame>;
    fn set_frame(&self, window: &Window, frame: Frame);
    /// The display the window is on, in the same space as its frame.
    fn screen(&self, window: &Window) -> Option<Frame>;
    fn set_passthrough(&self, window: &Window, on: bool);
    fn set_shadow(&self, window: &Window, on: bool);
}

/// The app's [`WindowOps`], as a GPUI global.
#[derive(Clone)]
pub struct Ops(pub Rc<dyn WindowOps>);

impl Global for Ops {}

impl Ops {
    pub fn get(cx: &App) -> Option<Rc<dyn WindowOps>> {
        cx.try_global::<Ops>().map(|o| o.0.clone())
    }
}
