//! Safe wrapper over `UiApi`: LVGL widgets provided by the OS. Get one with [`crate::Sys::ui`].
pub use sc_abi::{align, font};
use sc_abi::{UiApi, UiObj};

#[derive(Clone, Copy)]
pub struct Ui(&'static UiApi);

/// A widget. Valid until an ancestor is cleared or the app returns.
#[derive(Clone, Copy)]
pub struct Obj {
    api: &'static UiApi,
    raw: UiObj,
}

impl Ui {
    pub(crate) fn new(api: &UiApi) -> Ui {
        // SAFETY: the OS keeps the table alive for longer than any app run.
        Ui(unsafe { &*(api as *const UiApi) })
    }
    /// The app's full-screen root object.
    pub fn screen(&self) -> Obj {
        Obj { api: self.0, raw: (self.0.screen)() }
    }
    /// Clear the screen and draw the standard page: status bar, title, soft-key labels.
    pub fn page(&self, title: &str, left: &str, right: &str) -> Obj {
        let s = self.screen();
        s.clear();
        (self.0.page)(s.raw, title.as_ptr(), title.len(), left.as_ptr(), left.len(), right.as_ptr(), right.len());
        s
    }
}

impl Obj {
    pub fn clear(self) {
        (self.api.clear)(self.raw)
    }
    /// A new transparent rectangle inside this object.
    pub fn rect(self, x: i32, y: i32, w: i32, h: i32) -> Obj {
        Obj { api: self.api, raw: (self.api.rect)(self.raw, x, y, w, h) }
    }
    pub fn fill(self, rgb: u32, radius: i32) -> Obj {
        self.fill_opa(rgb, 255, radius)
    }
    pub fn fill_opa(self, rgb: u32, opa: u8, radius: i32) -> Obj {
        (self.api.fill)(self.raw, rgb, opa as u32, radius);
        self
    }
    pub fn gradient(self, rgb: u32) -> Obj {
        (self.api.gradient)(self.raw, rgb);
        self
    }
    pub fn border(self, rgb: u32, width: i32) -> Obj {
        (self.api.border)(self.raw, rgb, width);
        self
    }
    pub fn scrollable(self) -> Obj {
        (self.api.scrollable)(self.raw);
        self
    }
    pub fn scroll_to(self, y: i32, animated: bool) {
        (self.api.scroll_to)(self.raw, y, animated as u32)
    }
    /// `font` and `align` are constants from [`font`] and [`align`].
    pub fn label(self, x: i32, y: i32, w: i32, font: u32, rgb: u32, align: u32, text: &str) -> Obj {
        Obj { api: self.api, raw: (self.api.label)(self.raw, x, y, w, font, rgb, align, text.as_ptr(), text.len()) }
    }
    pub fn set_text(self, text: &str) {
        (self.api.set_text)(self.raw, text.as_ptr(), text.len())
    }
    pub fn ellipsis(self, h: i32) -> Obj {
        (self.api.ellipsis)(self.raw, h);
        self
    }
}
