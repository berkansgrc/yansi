use gtk4::{glib, prelude::*, Button, Label, ScrolledWindow, Window};
use pardus_cast_core::{Report, Status};
use pardus_cast_doctor::{
    collect::{collect, SystemHost},
    command::SystemRunner,
    repair::Plan,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[derive(Clone)]
struct Panel {
    window: Window,
    heading: Label,
    notes: Label,
    results: Label,
    scroll: ScrolledWindow,
    repair: Button,
    retry: Button,
    close: Button,
    plan: Rc<RefCell<Plan>>,
}

impl Panel {
    fn scan(&self, approved: Option<Plan>) {
        let repairing = approved.is_some();
        self.retry.set_sensitive(false);
        self.repair.set_sensitive(false);
        self.close.set_sensitive(!repairing);
        self.window.set_deletable(!repairing);
        self.heading.set_label(if repairing {
            "Onarım ve yeniden denetim sürüyor…"
        } else {
            "Tahta denetleniyor…"
        });
        self.notes.set_label(if repairing {
            "Yönetici onayı istenebilir. İşlem tamamlanana kadar bekleyin."
        } else {
            "Wi-Fi Direct, sistem paketleri, görüntü ve ses denetleniyor."
        });
        self.results.set_label("");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let host = SystemHost {
                runner: SystemRunner {
                    timeout: Duration::from_millis(2500),
                },
            };
            let messages = approved.map(|p| p.apply(&host)).unwrap_or_default();
            let report = collect(&host, std::env::consts::OS, std::env::consts::ARCH);
            let _ = tx.send((messages, report));
        });
        let panel = self.clone();
        glib::timeout_add_local(Duration::from_millis(120), move || {
            if !panel.window.is_visible() {
                return glib::ControlFlow::Break;
            }
            let response = rx.try_recv();
            if matches!(response, Err(std::sync::mpsc::TryRecvError::Empty)) {
                return glib::ControlFlow::Continue;
            }
            panel.retry.set_sensitive(true);
            panel.close.set_sensitive(true);
            panel.window.set_deletable(true);
            match response {
                Ok((messages, report)) => panel.display(report, messages, repairing),
                Err(_) => {
                    panel.heading.set_label("Denetim tamamlanamadı");
                    panel.notes.set_label("Yeniden deneyin.");
                }
            }
            glib::ControlFlow::Break
        });
    }
    fn display(&self, mut report: Report, mut notes: Vec<String>, repairing: bool) {
        let plan = Plan::from_report(&report);
        let steps = plan.steps();
        let passed = report
            .checks
            .iter()
            .filter(|c| c.status == Status::Pass)
            .count();
        let failed = report
            .checks
            .iter()
            .filter(|c| c.required && c.status == Status::Fail)
            .count();
        self.heading.set_label(&format!(
            "{} · {passed}/{} kontrol geçti",
            report.assessment.label(),
            report.checks.len()
        ));
        if repairing && notes.is_empty() {
            notes.push(
                if steps.is_empty() {
                    "Yeniden tarandı. Önerilen onarım kalmadı."
                } else {
                    "Yeniden tarandı. Bazı sorunlar devam ediyor."
                }
                .into(),
            );
        }
        if steps.is_empty() {
            notes.push(
                if failed > 0 {
                    "Kalan engeller için aşağıdaki önerileri izleyin."
                } else {
                    "Otomatik işlem gerektiren bir sorun saptanmadı."
                }
                .into(),
            );
        } else {
            notes.push(format!(
                "Onaylarsanız yapılacak işlemler\n• {}",
                steps.join("\n• ")
            ));
        }
        self.notes.set_label(&notes.join("\n"));
        self.repair.set_visible(!steps.is_empty());
        self.repair.set_sensitive(!steps.is_empty());
        self.plan.replace(plan);
        report.checks.sort_by_key(|c| match (c.status, c.required) {
            (Status::Fail, true) => 0,
            (Status::Unknown | Status::Warning, true) => 1,
            (Status::Pass, _) => 3,
            _ => 2,
        });
        let mut text = String::new();
        for check in report.checks {
            let status = if !check.required && check.status != Status::Pass {
                "BİLGİ"
            } else {
                check.status.label()
            };
            text.push_str(&format!("{status}   {}\n{}\n", check.title, check.detail));
            if check.status != Status::Pass && !check.next_step.is_empty() {
                text.push_str(&format!("→ {}\n", check.next_step));
            }
            text.push('\n');
        }
        self.results.set_label(&text);
        self.scroll.vadjustment().set_value(0.);
    }
}

pub fn open(parent: &gtk4::ApplicationWindow) {
    let window = Window::builder()
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(740)
        .default_height(600)
        .title("Yansı · Uyumluluk denetimi")
        .build();
    let root = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
    root.add_css_class("root");
    let heading = super::label("", "panel-title", 0.);
    let notes = super::label("", "field-label", 0.);
    let results = super::label("", "diagnostic-results", 0.);
    results.set_selectable(true);
    results.set_valign(gtk4::Align::Start);
    results.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    let scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&results)
        .build();
    scroll.add_css_class("panel");
    root.append(&heading);
    root.append(&notes);
    root.append(&scroll);
    let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    let retry = super::button("Yeniden tara", None);
    let repair = super::button("Otomatik onar", Some("primary"));
    let close = super::button("Kapat", None);
    repair.set_visible(false);
    retry.set_hexpand(true);
    row.append(&retry);
    row.append(&repair);
    row.append(&close);
    root.append(&row);
    window.set_child(Some(&root));
    let panel = Rc::new(Panel {
        window,
        heading,
        notes,
        results,
        scroll,
        repair,
        retry,
        close,
        plan: Default::default(),
    });
    let weak = Rc::downgrade(&panel);
    panel.retry.connect_clicked(move |_| {
        if let Some(panel) = weak.upgrade() {
            panel.scan(None);
        }
    });
    let weak = Rc::downgrade(&panel);
    panel.repair.connect_clicked(move |_| {
        if let Some(panel) = weak.upgrade() {
            let plan = panel.plan.borrow().clone();
            panel.scan(Some(plan));
        }
    });
    let window = panel.window.downgrade();
    panel.close.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            window.close();
        }
    });
    // Keep the panel alive while open and release the last strong reference on close.
    let keep = RefCell::new(Some(panel.clone()));
    panel.window.connect_hide(move |_| {
        keep.take();
    });
    panel.window.present();
    panel.scan(None);
}
