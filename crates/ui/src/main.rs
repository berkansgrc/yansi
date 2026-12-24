mod diagnostics;
mod session;
mod update_button;
use gtk::{gdk, gio, glib, prelude::*};
use gtk4 as gtk;
use pardus_cast_core::control::{ReceiverCommand, ReceiverEvent};
use pardus_cast_ui::Phase;
use session::Session;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

const IDLE_HINT: &str =
    "Yansıtmayı başlatın. Ardından Android tabletinizde kablosuz ekran menüsünü açın.";

struct Options {
    receiver: PathBuf,
    demo: bool,
}
fn options() -> Result<Options, String> {
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = executable.parent().ok_or("Uygulama dizini bulunamadı")?;
    let mut receiver = [
        "yansi-receiver",
        "yansi-receiver-linux-x86_64",
        "pardus-cast-receiver",
        "pardus-cast-receiver-linux-x86_64",
    ]
    .into_iter()
    .map(|file| dir.join(file))
    .find(|path| path.is_file())
    .unwrap_or_else(|| dir.join("yansi-receiver"));
    let mut demo = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => demo = true,
            "--receiver" => receiver = args.next().ok_or("--receiver dosya yolu gerekli")?.into(),
            _ => return Err(format!("Bilinmeyen seçenek: {arg}")),
        }
    }
    Ok(Options { receiver, demo })
}

struct State {
    phase: Phase,
    session: Option<Session>,
    demo_at: Option<Instant>,
    muted: bool,
    fullscreen: bool,
    board: String,
    counts: (u64, u64),
    closed: bool,
}

struct Widgets {
    window: gtk::ApplicationWindow,
    sidebar: gtk::Box,
    adapter: gtk::Entry,
    adapter_combo: gtk::ComboBoxText,
    adapter_hint: gtk::Label,
    refresh: gtk::Button,
    name: gtk::Entry,
    latency: gtk::SpinButton,
    start: gtk::Button,
    stop: gtk::Button,
    fullscreen: gtk::Button,
    mute: gtk::Button,
    status: gtk::Label,
    request: gtk::Box,
    request_title: gtk::Label,
    request_text: gtk::Label,
    accept: gtk::Button,
    reject: gtk::Button,
    stage: gtk::Stack,
    title: gtk::Label,
    description: gtk::Label,
    board: gtk::Label,
    picture: gtk::Picture,
    footer: gtk::Label,
    update: gtk::Button,
    diagnostics: gtk::Button,
}

fn label(text: &str, class: &str, x: f32) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(x);
    label.set_wrap(true);
    if class == "subtle" {
        label.set_max_width_chars(32);
    }
    label
}
fn button(text: &str, class: Option<&str>) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    if let Some(class) = class {
        button.add_css_class(class);
    }
    button
}
fn wifi_adapters() -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().join("phy80211").exists())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}
fn refresh_adapters(w: &Widgets, demo: bool) {
    let names = wifi_adapters();
    let previous = w.adapter.text().to_string();
    w.adapter_combo.remove_all();
    w.adapter_combo.append_text("Otomatik");
    for name in &names {
        w.adapter_combo.append_text(name);
    }
    if previous.is_empty() || previous == "Otomatik" || previous == "wlan-demo" {
        w.adapter_combo.set_active(Some(0));
    } else {
        w.adapter.set_text(&previous);
    }
    if demo {
        w.adapter_hint
            .set_text("Demo modu · fiziksel kart kullanılmaz.");
    } else if names.is_empty() {
        w.adapter_hint
            .set_text("Wi-Fi kartı henüz görülmedi. Adaptör takıp Yenile’ye dokunun.");
    } else {
        w.adapter_hint.set_text(&format!(
            "{} kart algılandı. Önce Wi-Fi kesilmeden bağlantı denenir.",
            names.len()
        ));
    }
}

fn build_widgets(app: &gtk::Application, demo: bool) -> Widgets {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Yansı")
        .default_width(1220)
        .default_height(780)
        .build();
    window.set_size_request(760, 520);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 20);
    root.add_css_class("root");
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("header");
    let brand_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    brand_row.set_hexpand(true);
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mark.add_css_class("logo-mark");
    let image = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(include_bytes!(
        "../../../packaging/assets/yansi.svg"
    )))
    .ok()
    .and_then(|pixbuf| pixbuf.scale_simple(42, 42, gtk::gdk_pixbuf::InterpType::Bilinear))
    .map(|pixbuf| gtk::Image::from_pixbuf(Some(&pixbuf)))
    .unwrap_or_else(|| gtk::Image::from_icon_name("video-display-symbolic"));
    image.set_pixel_size(42);
    mark.append(&image);
    mark.set_valign(gtk::Align::Center);
    brand_row.append(&mark);
    let brand = gtk::Box::new(gtk::Orientation::Vertical, 1);
    brand.set_valign(gtk::Align::Center);
    let brand_title = label("Yansı", "brand", 0.0);
    let brand_sub = label(
        if demo {
            "DEMO · Ağ bağlantısı kapalı"
        } else {
            "Kablosuz ekran yansıtma"
        },
        "brand-accent",
        0.0,
    );
    brand.append(&brand_title);
    brand.append(&brand_sub);
    brand_row.append(&brand);
    header.append(&brand_row);
    let status = label("Kapalı", "status", 0.5);
    status.set_valign(gtk::Align::Center);
    status.set_wrap(false);
    header.append(&status);
    let fullscreen = button("Tam ekran", None);
    fullscreen.set_tooltip_text(Some("Pencereyi tam ekrana al veya geri dön"));
    header.append(&fullscreen);
    let mute = button("Sesi kapat", None);
    header.append(&mute);
    let stop = button("Yayını durdur", Some("danger"));
    header.append(&stop);
    root.append(&header);

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    content.set_vexpand(true);
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sidebar.set_size_request(300, -1);
    let settings = gtk::Box::new(gtk::Orientation::Vertical, 8);
    settings.append(&label("Tahta ayarları", "panel-title", 0.0));
    settings.append(&label(
        "Yansı uygun Wi-Fi kartını bulur ve bağlantıya hazırlar.",
        "subtle",
        0.0,
    ));
    sidebar.append(&settings);

    let adapter_combo = gtk::ComboBoxText::with_entry();
    let adapter = adapter_combo
        .child()
        .and_then(|child| child.downcast::<gtk::Entry>().ok())
        .expect("editable combo child");
    adapter.set_placeholder_text(Some("Otomatik veya kart adı"));
    adapter.set_max_length(15);
    let adapter_hint = label("", "subtle", 0.0);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    let adapter_caption = label("Wi-Fi adaptörü", "field-label", 0.0);
    adapter_caption.set_hexpand(true);
    row.append(&adapter_caption);
    let refresh = button("Yenile", None);
    refresh.set_size_request(82, 42);
    row.append(&refresh);
    sidebar.append(&row);
    sidebar.append(&adapter_combo);
    sidebar.append(&adapter_hint);
    sidebar.append(&label("Tahta adı", "field-label", 0.0));
    let name = gtk::Entry::builder()
        .text("Yansi-Tahta")
        .max_length(32)
        .build();
    sidebar.append(&name);
    sidebar.append(&label("Gecikme tamponu (ms)", "field-label", 0.0));
    let latency = gtk::SpinButton::with_range(20.0, 500.0, 20.0);
    latency.set_value(60.0);
    sidebar.append(&latency);
    let start = button("Yansıtmayı başlat", Some("primary"));
    start.set_size_request(-1, 60);
    let request = gtk::Box::new(gtk::Orientation::Vertical, 8);
    request.add_css_class("request");
    let request_title = label("", "request-title", 0.0);
    request.append(&request_title);
    let request_text = label("", "subtle", 0.0);
    request.append(&request_text);
    let decisions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let accept = button("Kabul et", Some("primary"));
    accept.set_hexpand(true);
    let reject = button("Reddet", None);
    reject.set_hexpand(true);
    decisions.append(&accept);
    decisions.append(&reject);
    request.append(&decisions);
    request.set_visible(false);
    let sidebar_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .child(&sidebar)
        .build();
    // Hide the entire scroll container when the window is full-screen during playback.
    let side_container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    side_container.add_css_class("panel");
    side_container.set_hexpand(false);
    side_container.set_size_request(330, -1);
    sidebar_scroll.set_hexpand(false);
    sidebar_scroll.set_min_content_width(310);
    sidebar_scroll.set_max_content_width(340);
    sidebar_scroll.set_propagate_natural_width(false);
    side_container.append(&sidebar_scroll);
    side_container.append(&start);
    sidebar_scroll.set_vexpand(true);
    content.append(&side_container);

    let stage = gtk::Stack::new();
    stage.add_css_class("stage");
    stage.set_hexpand(true);
    stage.set_vexpand(true);
    stage.set_transition_type(gtk::StackTransitionType::Crossfade);
    stage.set_transition_duration(150);
    let placeholder = gtk::Box::new(gtk::Orientation::Vertical, 20);
    placeholder.set_halign(gtk::Align::Center);
    placeholder.set_valign(gtk::Align::Center);
    placeholder.set_margin_start(26);
    placeholder.set_margin_end(26);
    let emblem = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    emblem.add_css_class("stage-emblem");
    emblem.set_halign(gtk::Align::Center);
    let tablet = gtk::Image::from_icon_name("tablet-symbolic");
    tablet.set_pixel_size(54);
    tablet.add_css_class("stage-icon");
    let arrow = gtk::Image::from_icon_name("go-next-symbolic");
    arrow.set_pixel_size(34);
    arrow.add_css_class("stage-arrow");
    let screen = gtk::Image::from_icon_name("video-display-symbolic");
    screen.set_pixel_size(66);
    screen.add_css_class("stage-icon");
    emblem.append(&tablet);
    emblem.append(&arrow);
    emblem.append(&screen);
    placeholder.append(&emblem);
    let title = label("Tablet ekranını yansıt", "stage-title", 0.5);
    title.set_justify(gtk::Justification::Center);
    placeholder.append(&title);
    let description = label(IDLE_HINT, "stage-body", 0.5);
    description.set_max_width_chars(42);
    description.set_justify(gtk::Justification::Center);
    placeholder.append(&description);
    let board = label("Yansi-Tahta", "device-name", 0.5);
    board.set_visible(false);
    placeholder.append(&board);
    placeholder.append(&request);
    stage.add_named(&placeholder, Some("placeholder"));
    let picture = gtk::Picture::new();
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::Contain);
    stage.add_named(&picture, Some("picture"));
    stage.set_visible_child_name("placeholder");
    content.append(&stage);
    root.append(&content);
    let footer = label(
        "Miracast · Wi-Fi Direct   |   Yerel kablosuz bağlantı",
        "footer",
        0.0,
    );
    let bottom = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    footer.set_hexpand(true);
    bottom.append(&footer);
    let diagnostics = button("Uyumluluk", None);
    diagnostics.set_visible(!demo);
    bottom.append(&diagnostics);
    let update = button("Güncellemeleri denetle", None);
    update.set_visible(!demo);
    bottom.append(&update);
    root.append(&bottom);
    window.set_child(Some(&root));
    Widgets {
        window,
        sidebar: side_container,
        adapter,
        adapter_combo,
        adapter_hint,
        refresh,
        name,
        latency,
        start,
        stop,
        fullscreen,
        mute,
        status,
        request,
        request_title,
        request_text,
        accept,
        reject,
        stage,
        title,
        description,
        board,
        picture,
        footer,
        update,
        diagnostics,
    }
}

fn render(w: &Widgets, state: &State, demo: bool) {
    let active =
        state.session.is_some() || (demo && !matches!(state.phase, Phase::Idle | Phase::Error(_)));
    w.start.set_sensitive(!active);
    w.diagnostics.set_visible(!active && !demo);
    w.update.set_sensitive(!active);
    w.update.set_visible(!demo && !active);
    w.adapter_combo.set_sensitive(!active && !demo);
    w.name.set_sensitive(!active);
    w.latency.set_sensitive(!active);
    w.refresh.set_sensitive(!active && !demo);
    w.stop
        .set_sensitive(active && !matches!(state.phase, Phase::Stopping));
    w.stop
        .set_label(if matches!(state.phase, Phase::Streaming) {
            "Yayını durdur"
        } else {
            "Alıcıyı durdur"
        });
    w.mute
        .set_sensitive(active && !matches!(state.phase, Phase::Stopping));
    w.mute.set_label(if state.muted {
        "Sesi aç"
    } else {
        "Sesi kapat"
    });
    w.fullscreen.set_label(if state.fullscreen {
        "Pencereye dön"
    } else {
        "Tam ekran"
    });
    w.status.set_label(state.phase.label());
    w.status.remove_css_class("status-active");
    w.status.remove_css_class("status-error");
    w.status.remove_css_class("status-pending");
    if matches!(
        state.phase,
        Phase::Starting
            | Phase::Request { .. }
            | Phase::WifiConsent { .. }
            | Phase::Pairing
            | Phase::GroupReady
            | Phase::Connected
            | Phase::Receiving
            | Phase::Stopping
    ) {
        w.status.add_css_class("status-pending");
    }
    if matches!(state.phase, Phase::Ready | Phase::Streaming) {
        w.status.add_css_class("status-active");
    }
    if matches!(state.phase, Phase::Error(_)) {
        w.status.add_css_class("status-error");
    }
    w.title.set_label(state.phase.title());
    let description = match &state.phase {
        Phase::Idle => IDLE_HINT.into(),
        Phase::Starting => {
            "Wi-Fi kartı kontrol ediliyor ve hazırlanıyor. Açılan yönetici yetkilendirmesini tamamlayın."
                .into()
        }
        Phase::WifiConsent { .. } => "Eşzamanlı bağlantı kurulamadı. Devam ederseniz internet kesilebilir. Yansı oturum sonunda önceki ağa dönmeyi deneyecek. 60 saniye içinde onay vermezseniz bağlantınız korunur.".into(),
        Phase::Ready => {
            "Android tabletinizdeki cihaz listesinden bu tahtayı seçin.".into()
        }
        Phase::Request { .. } => {
            "Bağlantıyı başlatan cihazı kontrol edin. 20 saniye içinde Kabul et düğmesine dokunun."
                .into()
        }
        Phase::Pairing => "Wi-Fi Direct eşleşmesi kuruluyor.".into(),
        Phase::GroupReady => "Kablosuz grup kuruldu. Yerel IP adresi hazırlanıyor.".into(),
        Phase::Connected | Phase::Receiving => {
            "Bağlantı kuruldu. İlk video karesinin çözülmesi bekleniyor.".into()
        }
        Phase::Streaming => {
            if demo {
                "Demo yayını · gerçek tablet görüntüsü yok.".into()
            } else {
                "Tablet ekranı yansıtılıyor.".into()
            }
        }
        Phase::Stopping => "Oturum kapatılıyor ve önceki Wi-Fi ayarları geri yükleniyor.".into(),
        Phase::Error(error) => {
            format!("{error}\nWi-Fi kartı ve yetki durumunu kontrol edip yeniden deneyin.")
        }
    };
    w.description.set_label(&description);
    w.board.set_label(&state.board);
    w.board
        .set_visible(matches!(state.phase, Phase::Ready | Phase::Request { .. }));
    if let Phase::WifiConsent { interface } = &state.phase {
        w.request_title.set_label("Geçici Wi-Fi kesintisi");
        w.request_text
            .set_label(&format!("{interface} kartının ağ bağlantısı kesilecek."));
        w.accept.set_label("Wi-Fi’ı kes");
        w.reject.set_label("Vazgeç");
        w.request.set_visible(true);
    } else if let Phase::Request { peer, name } = &state.phase {
        w.request_title.set_label("Bağlanmak isteyen cihaz");
        w.accept.set_label("Kabul et");
        w.reject.set_label("Reddet");
        w.request_text.set_label(&format!(
            "{}\n{peer}",
            name.as_deref().unwrap_or("Kablosuz cihaz")
        ));
        w.request.set_visible(true);
    } else {
        w.request.set_visible(false);
    }
    if matches!(state.phase, Phase::Streaming) && !demo {
        w.stage.add_css_class("streaming");
        w.stage.set_visible_child_name("picture");
    } else {
        w.stage.remove_css_class("streaming");
        w.stage.set_visible_child_name("placeholder");
        if !matches!(state.phase, Phase::Stopping) {
            w.picture.set_paintable(None::<&gdk::Paintable>);
        }
    }
    w.sidebar
        .set_visible(!(state.fullscreen && matches!(state.phase, Phase::Streaming)));
    w.footer
        .set_label(if matches!(state.phase, Phase::Streaming) && !demo {
            if state.counts.1 > 0 {
                "Görüntü ve ses aktif · Miracast"
            } else {
                "Görüntü aktif · ses bekleniyor"
            }
        } else if demo {
            "Demo modu · ağ veya medya bağlantısı kurulmaz"
        } else {
            "Miracast · Wi-Fi Direct   |   Yerel kablosuz bağlantı"
        });
}

fn valid_settings(interface: &str, name: &str) -> bool {
    !interface.is_empty()
        && interface.len() <= 15
        && interface != "."
        && interface != ".."
        && interface
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        && !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b))
}

fn activate(app: &gtk::Application, options: Rc<Options>) {
    let display = gdk::Display::default().expect("GTK display");
    let css = gtk::CssProvider::new();
    css.load_from_data(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(
        &display,
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let w = Rc::new(build_widgets(app, options.demo));
    let state = Rc::new(RefCell::new(State {
        phase: Phase::Idle,
        session: None,
        demo_at: None,
        muted: false,
        fullscreen: false,
        board: "Yansi-Tahta".into(),
        counts: (0, 0),
        closed: false,
    }));
    if !options.demo {
        update_button::connect(&w.update);
        let weak = Rc::downgrade(&w);
        w.diagnostics.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                diagnostics::open(&w.window);
            }
        });
    }
    refresh_adapters(&w, options.demo);
    render(&w, &state.borrow(), options.demo);
    {
        let w = w.clone();
        let demo = options.demo;
        w.refresh
            .clone()
            .connect_clicked(move |_| refresh_adapters(&w, demo));
    }
    {
        let w = w.clone();
        let state = state.clone();
        let options = options.clone();
        w.start.clone().connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            if s.session.is_some() || !matches!(s.phase, Phase::Idle | Phase::Error(_)) { return; }
            let selected = w.adapter.text();
            let interface = if selected.trim() == "Otomatik" { "auto".to_owned() } else { selected.trim().to_owned() };
            let name = w.name.text().trim().to_owned();
            if !valid_settings(&interface, &name) {
                s.phase = Phase::Error("Geçerli bir Wi-Fi adaptörü ve yalnızca harf, sayı, boşluk, - veya _ içeren tahta adı girin.".into());
            } else {
                s.board = name.clone(); s.counts = (0,0); s.muted = false; s.phase = Phase::Starting;
                if options.demo {
                    s.phase.apply(ReceiverEvent::Ready { name });
                    s.demo_at = Some(Instant::now() + Duration::from_secs(2));
                } else {
                    match Session::start(&options.receiver, &interface, &name, w.latency.value() as u32) {
                        Ok(session) => s.session = Some(session),
                        Err(e) => s.phase = Phase::Error(e.to_string()),
                    }
                }
            }
            render(&w, &s, options.demo);
        });
    }
    {
        let w = w.clone();
        let state = state.clone();
        let demo = options.demo;
        w.stop.clone().connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            s.demo_at = None;
            if let Some(session) = s.session.as_mut() {
                let _ = session.command(ReceiverCommand::Stop);
                s.phase = Phase::Stopping;
            } else {
                s.phase = Phase::Idle;
            }
            render(&w, &s, demo);
        });
    }
    for accepted in [true, false] {
        let w = w.clone();
        let state = state.clone();
        let demo = options.demo;
        let action = if accepted {
            w.accept.clone()
        } else {
            w.reject.clone()
        };
        action.connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            if let Phase::WifiConsent { interface } = &s.phase {
                let command = if accepted {
                    ReceiverCommand::DisconnectWifi {
                        interface: interface.clone(),
                    }
                } else {
                    ReceiverCommand::Stop
                };
                if let Some(session) = s.session.as_mut() {
                    s.phase = match session.command(command) {
                        Ok(()) if accepted => Phase::Starting,
                        Ok(()) => Phase::Stopping,
                        Err(err) => {
                            session.abort();
                            Phase::Error(err.to_string())
                        }
                    };
                }
                render(&w, &s, demo);
                return;
            }
            let Phase::Request { peer, .. } = &s.phase else {
                return;
            };
            let command = if accepted {
                ReceiverCommand::Accept { peer: peer.clone() }
            } else {
                ReceiverCommand::Reject { peer: peer.clone() }
            };
            if let Some(session) = s.session.as_mut() {
                if let Err(error) = session.command(command) {
                    let _ = session.command(ReceiverCommand::Stop);
                    s.phase = Phase::Error(error.to_string());
                } else if accepted {
                    s.phase = Phase::Pairing;
                } else {
                    s.phase = Phase::Ready;
                }
            } else if demo {
                s.phase = if accepted {
                    Phase::Streaming
                } else {
                    Phase::Ready
                };
            }
            render(&w, &s, demo);
        });
    }
    {
        let w = w.clone();
        let state = state.clone();
        let demo = options.demo;
        w.mute.clone().connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            s.muted = !s.muted;
            if let Some(session) = &s.session {
                session.set_muted(s.muted);
            }
            render(&w, &s, demo);
        });
    }
    {
        let w = w.clone();
        let state = state.clone();
        let demo = options.demo;
        w.fullscreen.clone().connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            s.fullscreen = !s.fullscreen;
            if s.fullscreen {
                w.window.fullscreen();
            } else {
                w.window.unfullscreen();
            }
            render(&w, &s, demo);
        });
    }
    {
        let w = w.clone();
        let state = state.clone();
        let demo = options.demo;
        let keys = gtk::EventControllerKey::new();
        let window = w.window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape && state.borrow().fullscreen {
                let mut s = state.borrow_mut();
                s.fullscreen = false;
                w.window.unfullscreen();
                render(&w, &s, demo);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
    }
    {
        let state = state.clone();
        w.window.connect_close_request(move |_| {
            let mut s = state.borrow_mut();
            s.closed = true;
            if let Some(mut session) = s.session.take() {
                let _ = session.command(ReceiverCommand::Stop);
            }
            glib::Propagation::Proceed
        });
    }
    {
        let w = w.clone();
        let state = state.clone();
        let demo = options.demo;
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let mut s = state.borrow_mut();
            if s.closed {
                return glib::ControlFlow::Break;
            }
            let mut update = false;
            if demo && s.demo_at.is_some_and(|deadline| Instant::now() >= deadline) {
                s.demo_at = None;
                s.phase.apply(ReceiverEvent::Request {
                    peer: "00:11:22:33:44:55".into(),
                    name: Some("Örnek Android tablet".into()),
                });
                update = true;
            }
            if let Some(session) = s.session.as_mut() {
                match session.poll() {
                    Ok(tick) => {
                        for event in tick.events {
                            if let ReceiverEvent::Concurrent { interface } = &event {
                                w.adapter_hint
                                    .set_text(&format!("{interface} · Wi-Fi ve yansıtma birlikte"));
                            } else if matches!(&event, ReceiverEvent::WifiConsent { .. }) {
                                w.adapter_hint
                                    .set_text("Geçici kesinti için onay bekleniyor.");
                            }
                            if let ReceiverEvent::AdapterSelected { interface } = &event {
                                w.adapter_hint
                                    .set_text(&format!("Hazırlanan Wi-Fi kartı: {interface}"));
                            }
                            s.phase.apply(event);
                            update = true;
                        }
                        if let Some(frame) = tick.frame {
                            if matches!(
                                s.phase,
                                Phase::Connected | Phase::Receiving | Phase::Streaming
                            ) {
                                let bytes = glib::Bytes::from_owned(frame.rgba);
                                let texture = gdk::MemoryTexture::new(
                                    frame.width,
                                    frame.height,
                                    gdk::MemoryFormat::R8g8b8a8,
                                    &bytes,
                                    frame.stride,
                                );
                                w.picture.set_paintable(Some(&texture));
                                let was_streaming = matches!(s.phase, Phase::Streaming);
                                s.phase.frame();
                                update |= !was_streaming;
                            }
                        }
                        update |= (s.counts.1 == 0) != (tick.audio == 0);
                        s.counts = (tick.video, tick.audio);
                        if tick.ended {
                            s.session.take();
                            refresh_adapters(&w, demo);
                            if !matches!(s.phase, Phase::Error(_)) {
                                s.phase = Phase::Idle;
                            }
                            update = true;
                        }
                    }
                    Err(error) => {
                        session.abort();
                        s.phase = Phase::Error(error.to_string());
                        update = true;
                    }
                }
            }
            if update {
                render(&w, &s, demo);
            }
            glib::ControlFlow::Continue
        });
    }
    w.window.present();
    w.start.grab_focus();
    w.name.select_region(0, 0);
}

fn main() -> glib::ExitCode {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("Yansı — GTK4 arayüzü\nKullanım: yansi [--receiver DOSYA] [--demo]\nNormal masaüstü kullanıcısı olarak çalıştırın.");
        return glib::ExitCode::SUCCESS;
    }
    let options = match options() {
        Ok(options) => Rc::new(options),
        Err(error) => {
            eprintln!("{error}");
            return glib::ExitCode::FAILURE;
        }
    };
    if unsafe { libc::geteuid() } == 0 && !options.demo {
        eprintln!("GTK arayüzünü normal masaüstü kullanıcısıyla açın.");
        return glib::ExitCode::FAILURE;
    }
    let app = gtk::Application::new(Some("org.yansi.Cast"), gio::ApplicationFlags::NON_UNIQUE);
    app.connect_activate(move |app| activate(app, options.clone()));
    app.run_with_args(&["yansi"])
}
