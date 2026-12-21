use gtk4::{gio, glib, prelude::*, Button};
use pardus_cast_ui::update::{self, Package};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

struct Updates {
    pending: Option<Package>,
    busy: bool,
    next: Instant,
}

fn start(button: &Button, updates: &Rc<RefCell<Updates>>, manual: bool) {
    if updates.borrow().busy || !button.is_sensitive() {
        return;
    }
    updates.borrow_mut().busy = true;
    if updates.borrow().pending.is_none() {
        button.set_label("Denetleniyor…");
    }
    let dir = glib::user_cache_dir();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(update::check(&dir));
    });
    let weak = button.downgrade();
    let updates = updates.clone();
    glib::timeout_add_local(Duration::from_millis(250), move || {
        let Some(button) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
            Err(_) => Err("Denetim tamamlanamadı"),
        };
        let mut u = updates.borrow_mut();
        u.busy = false;
        u.next = Instant::now() + Duration::from_secs(if result.is_ok() { 21600 } else { 1800 });
        match result {
            Ok(Some(pkg)) => {
                button.set_label(&format!("Güncelle · {}", pkg.version));
                button.set_tooltip_text(Some(
                    "Doğrulanmış paketi açın. Kurulumdan sonra Yansı’yı yeniden açın.",
                ));
                button.add_css_class("primary");
                u.pending = Some(pkg);
            }
            Ok(None) => {
                button.remove_css_class("primary");
                u.pending = None;
                button.set_label(if manual {
                    "Güncel · Yeniden denetle"
                } else {
                    "Güncellemeleri denetle"
                });
                button.set_tooltip_text(Some("Yeni sürümler otomatik denetlenir"));
            }
            Err(error) => {
                if u.pending.is_none() {
                    button.set_label(if manual {
                        "Denetim başarısız · Tekrar dene"
                    } else {
                        "Güncellemeleri denetle"
                    });
                }
                button.set_tooltip_text(Some(error));
            }
        }
        glib::ControlFlow::Break
    });
}

pub fn connect(button: &Button) {
    let updates = Rc::new(RefCell::new(Updates {
        pending: None,
        busy: false,
        next: Instant::now(),
    }));
    let state = updates.clone();
    button.connect_clicked(move |b| {
        let mut u = state.borrow_mut();
        if u.busy {
            return;
        }
        if let Some(pkg) = &u.pending {
            if pkg.verify().is_err() {
                u.pending = None;
                b.remove_css_class("primary");
                b.set_label("Paket geçersiz · Tekrar dene");
                return;
            }
            let file = gio::File::for_path(&pkg.path);
            let opened = if let Some(app) =
                gio::DesktopAppInfo::new("tr.org.pardus.package-installer.desktop")
            {
                app.launch(&[file], None::<&gio::AppLaunchContext>)
            } else {
                gio::AppInfo::launch_default_for_uri(&file.uri(), None::<&gio::AppLaunchContext>)
            };
            if opened.is_err() {
                b.set_label("Kurucu açılamadı");
                b.set_tooltip_text(pkg.path.to_str());
            } else {
                b.set_label("Kurulumdan sonra yeniden açın");
                u.pending = None;
                b.remove_css_class("primary");
            }
            return;
        }
        drop(u);
        start(b, &state, true);
    });
    start(button, &updates, false);
    let weak = button.downgrade();
    glib::timeout_add_local(Duration::from_secs(60), move || {
        let Some(button) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if button.root().is_none() {
            return glib::ControlFlow::Break;
        }
        if Instant::now() >= updates.borrow().next {
            start(&button, &updates, false);
        }
        glib::ControlFlow::Continue
    });
}
