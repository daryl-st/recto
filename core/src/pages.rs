//! Books with fixed pages: comics and PDF. They share the library, positions,
//! search and annotations with other books, but not the layout engine.

use crate::Result;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

/// Size in the document's own units; only the proportions matter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

/// What a page looks like.
#[derive(Debug, Clone, PartialEq)]
pub enum PageContent {
    /// An encoded image, available as a resource.
    Image(String),
    /// Has to be drawn with [`Pages::render`].
    Drawn,
}

/// A part of a page at some zoom. The whole page would be `scale` times its
/// size; the part starts at `left`, `top` and fills the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub scale: f32,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
}

/// Where each character of a page's text is, in page units. There is one box
/// for each UTF-16 unit of the page's chapter text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageText {
    /// Left, top, right and bottom of every character.
    pub boxes: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageLink {
    /// Left, top, right, bottom in page units.
    pub area: [f32; 4],
    /// An address, or something for `resolve_link`.
    pub target: String,
}

/// Stops a drawing from another thread, as a page can take very long.
#[derive(Default)]
#[repr(C, align(8))]
pub struct Stopper {
    stop: AtomicI32,
    /// Room for MuPDF to note its progress, which is not used.
    _progress: [AtomicI32; 15],
}

impl Stopper {
    pub fn stop(&self) {
        self.stop.store(1, Ordering::Relaxed);
    }

    /// Runs a task that is stopped once the time is over.
    pub fn after<T>(time: Duration, task: impl FnOnce(&Stopper) -> T) -> T {
        let stopper = Stopper::default();
        std::thread::scope(|scope| {
            let (finished, wait) = mpsc::channel::<()>();
            let stopper = &stopper;
            scope.spawn(move || {
                if wait.recv_timeout(time) == Err(mpsc::RecvTimeoutError::Timeout) {
                    stopper.stop();
                }
            });
            // Moved in, so that it also ends the wait if the task panics.
            let _finished = finished;
            task(stopper)
        })
    }
}

pub trait Pages {
    /// Whether pages follow each other from right to left, as in manga.
    fn is_right_to_left(&self) -> bool {
        false
    }

    fn size(&mut self, page: usize) -> Result<PageSize>;

    fn content(&self, page: usize) -> PageContent;

    /// Draws into `target`, four bytes for each pixel: red, green, blue, alpha.
    fn render(&mut self, _page: usize, _view: Viewport, _target: &mut [u8], _stopper: &Stopper) -> Result<()> {
        Err(crate::Error::Unsupported)
    }

    fn text(&mut self, _page: usize) -> Result<PageText> {
        Ok(PageText::default())
    }

    fn links(&mut self, _page: usize) -> Result<Vec<PageLink>> {
        Ok(Vec::new())
    }
}
