//! Direct Rust translation of upstream `lxde/pcmanfm` `src/tab-page.h` / `src/tab-page.c`
//! (`FmStatusTextType`, `FmTabPage`) extended with Split View (`F3`).

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{Orientation, Paned};

use crate::ui::file_pane::FilePane;

/// Upstream `typedef enum FmStatusTextType` in `src/tab-page.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum FmStatusTextType {
    Normal = 0,
    SelectedFiles = 1,
    FsInfo = 2,
}

pub struct FmTabPage {
    pub paned: Paned,
    pub left: Rc<FilePane>,
    pub right: Rc<FilePane>,
    pub split_view: Rc<RefCell<bool>>,
    pub active_is_left: Rc<RefCell<bool>>,
    #[allow(dead_code)]
    pub status_text: RefCell<[String; 3]>,
    #[allow(dead_code)]
    pub own_config: RefCell<bool>,
}

impl FmTabPage {
    pub fn new(
        left: Rc<FilePane>,
        right: Rc<FilePane>,
        active_is_left: Rc<RefCell<bool>>,
    ) -> Rc<Self> {
        let paned = Paned::new(Orientation::Horizontal);
        paned.set_vexpand(true);
        paned.set_hexpand(true);
        paned.set_start_child(Some(&left.root));

        Rc::new(Self {
            paned,
            left,
            right,
            split_view: Rc::new(RefCell::new(false)),
            active_is_left,
            status_text: RefCell::new([String::new(), String::new(), String::new()]),
            own_config: RefCell::new(false),
        })
    }

    pub fn active_pane(&self) -> Rc<FilePane> {
        if *self.active_is_left.borrow() {
            self.left.clone()
        } else {
            self.right.clone()
        }
    }

    #[allow(dead_code)]
    pub fn set_status_text(&self, kind: FmStatusTextType, text: String) {
        self.status_text.borrow_mut()[kind as usize] = text;
    }

    #[allow(dead_code)]
    pub fn get_status_text(&self, kind: FmStatusTextType) -> String {
        self.status_text.borrow()[kind as usize].clone()
    }

    pub fn toggle_split(&self) {
        let next = !*self.split_view.borrow();
        *self.split_view.borrow_mut() = next;
        if next {
            self.paned.set_end_child(Some(&self.right.root));
        } else {
            self.paned.set_end_child(None::<&gtk4::Widget>);
            *self.active_is_left.borrow_mut() = true;
        }
    }

    /// Upstream `fm_tab_page_get_title()`.
    pub fn title(&self, max_chars: usize) -> String {
        let pane = self.active_pane();
        let st = pane.state.borrow();
        if st.is_home {
            return "Home".to_string();
        }
        let p: PathBuf = st.path.clone();
        drop(st);
        let raw = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "/".to_string());
        if raw.chars().count() > max_chars && max_chars > 3 {
            let cut: String = raw.chars().take(max_chars - 1).collect();
            format!("{}…", cut)
        } else {
            raw
        }
    }
}
