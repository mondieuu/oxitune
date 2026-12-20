//! Windows 10 / 11 görev çubuğu küçük resim düğmeleri (durdur, önceki,
//! oynat/duraklat, sonraki). Görev çubuğundaki Oxitune simgesinin üzerine
//! gelince açılan önizlemede görünürler; pencereyi öne getirmeden çalmayı
//! denetlemeyi sağlar. `ITaskbarList3::ThumbBarAddButtons` kullanılır.

/// Küçük resim düğmelerinden gelen komutlar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbCmd {
    Stop,
    Prev,
    PlayPause,
    Next,
    /// Bildirim alanı simgesi: pencereyi geri getir.
    Show,
    /// Bildirim alanı menüsü: mini oynatıcıyı aç / kapat.
    Mini,
    /// Bildirim alanı menüsü: programdan çık.
    Quit,
}

/// Windows medya kartında (ses katmanı / hızlı ayarlar) gösterilen parça bilgisi.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Kapak resminin (PNG) yolu; yoksa kart kapaksız görünür.
    pub cover: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaState {
    Stopped,
    Paused,
    Playing,
}

/// Simgeler: `size` × `size` piksellik, `color` renginde, alfa kanallı BGRA
/// görüntüler. Şekiller birim kare üzerinde tanımlıdır ve 4×4 alt örnekleme
/// ile pürüzsüzleştirilir.
#[cfg_attr(not(windows), allow(dead_code))]
mod glyphs {
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Glyph {
        Stop,
        Prev,
        Play,
        Pause,
        Next,
    }

    type P = (f32, f32);

    fn in_rect(p: P, x0: f32, y0: f32, x1: f32, y1: f32) -> bool {
        p.0 >= x0 && p.0 <= x1 && p.1 >= y0 && p.1 <= y1
    }

    fn in_triangle(p: P, a: P, b: P, c: P) -> bool {
        let side = |p1: P, p2: P, p3: P| (p1.0 - p3.0) * (p2.1 - p3.1) - (p2.0 - p3.0) * (p1.1 - p3.1);
        let (d1, d2, d3) = (side(p, a, b), side(p, b, c), side(p, c, a));
        let negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
        let positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
        !(negative && positive)
    }

    fn inside(glyph: Glyph, p: P) -> bool {
        match glyph {
            Glyph::Stop => in_rect(p, 0.27, 0.27, 0.73, 0.73),
            Glyph::Play => in_triangle(p, (0.32, 0.20), (0.32, 0.80), (0.80, 0.50)),
            Glyph::Pause => in_rect(p, 0.26, 0.22, 0.43, 0.78) || in_rect(p, 0.57, 0.22, 0.74, 0.78),
            Glyph::Prev => {
                in_rect(p, 0.20, 0.22, 0.31, 0.78) || in_triangle(p, (0.80, 0.22), (0.80, 0.78), (0.36, 0.50))
            }
            Glyph::Next => {
                in_rect(p, 0.69, 0.22, 0.80, 0.78) || in_triangle(p, (0.20, 0.22), (0.20, 0.78), (0.64, 0.50))
            }
        }
    }

    /// BGRA, satır sırası yukarıdan aşağıya.
    pub fn render(glyph: Glyph, size: usize, rgb: [u8; 3]) -> Vec<u8> {
        const SUB: usize = 4;
        let mut out = Vec::with_capacity(size * size * 4);
        for y in 0..size {
            for x in 0..size {
                let mut covered = 0;
                for sy in 0..SUB {
                    for sx in 0..SUB {
                        let p = (
                            (x as f32 + (sx as f32 + 0.5) / SUB as f32) / size as f32,
                            (y as f32 + (sy as f32 + 0.5) / SUB as f32) / size as f32,
                        );
                        covered += inside(glyph, p) as usize;
                    }
                }
                let alpha = (covered * 255 / (SUB * SUB)) as u8;
                out.extend_from_slice(&[rgb[2], rgb[1], rgb[0], alpha]);
            }
        }
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn alpha_at(buf: &[u8], size: usize, x: usize, y: usize) -> u8 {
            buf[(y * size + x) * 4 + 3]
        }

        #[test]
        fn glyphs_are_drawn_where_expected() {
            let n = 32;
            let stop = render(Glyph::Stop, n, [255; 3]);
            assert_eq!(stop.len(), n * n * 4);
            assert_eq!(alpha_at(&stop, n, 16, 16), 255);
            assert_eq!(alpha_at(&stop, n, 1, 1), 0);

            // Oynat: üçgenin tabanı solda, ucu sağda.
            let play = render(Glyph::Play, n, [255; 3]);
            assert_eq!(alpha_at(&play, n, 12, 16), 255);
            assert_eq!(alpha_at(&play, n, 12, 3), 0);
            assert_eq!(alpha_at(&play, n, 28, 4), 0);

            // Duraklat: iki çubuk, ortası boş.
            let pause = render(Glyph::Pause, n, [255; 3]);
            assert_eq!(alpha_at(&pause, n, 10, 16), 255);
            assert_eq!(alpha_at(&pause, n, 22, 16), 255);
            assert_eq!(alpha_at(&pause, n, 16, 16), 0);

            // Önceki ve sonraki birbirinin aynası.
            let (prev, next) = (render(Glyph::Prev, n, [255; 3]), render(Glyph::Next, n, [255; 3]));
            for y in 0..n {
                for x in 0..n {
                    let (a, b) = (alpha_at(&prev, n, x, y), alpha_at(&next, n, n - 1 - x, y));
                    assert!((a as i32 - b as i32).abs() <= 1, "({x},{y}) {a} ≠ {b}");
                }
            }
        }

        #[test]
        fn color_channels_are_bgra() {
            let bytes = render(Glyph::Stop, 8, [10, 20, 30]);
            let centre = (4 * 8 + 4) * 4;
            assert_eq!(&bytes[centre..centre + 4], &[30, 20, 10, 255]);
        }
    }
}

#[cfg(windows)]
pub use imp::Taskbar;
#[cfg(not(windows))]
pub use stub::Taskbar;

#[cfg(not(windows))]
mod stub {
    use super::{MediaInfo, MediaState, ThumbCmd};

    pub struct Taskbar;

    impl Taskbar {
        pub fn install(_cc: &eframe::CreationContext<'_>) -> Option<Taskbar> {
            None
        }
        pub fn poll(&mut self) -> Vec<ThumbCmd> {
            Vec::new()
        }
        pub fn set_playing(&mut self, _playing: bool) {}
        pub fn refresh_language(&mut self) {}
        pub fn set_media_keys(&mut self, _enabled: bool) {}
        pub fn set_media(&mut self, _info: Option<MediaInfo>) {}
        pub fn set_media_state(&mut self, _state: MediaState) {}
        pub fn set_tray(&mut self, _visible: bool) {}
        pub fn set_taskbar_button(&mut self, _visible: bool) {}
        pub fn take_error(&mut self) -> Option<String> {
            None
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};

    use oxitune_core::{tr, trf};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::core::{factory, w, HSTRING};
    use windows::Foundation::{TypedEventHandler, Uri};
    use windows::Media::{
        MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls, SystemMediaTransportControlsButton,
        SystemMediaTransportControlsButtonPressedEventArgs,
    };
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
    use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE,
        VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
    };
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, Shell_NotifyIconW, TaskbarList,
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, THBF_ENABLED, THBN_CLICKED, THB_FLAGS,
        THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIcon, CreatePopupMenu, DestroyMenu, GetCursorPos, RegisterWindowMessageW, SetForegroundWindow,
        TrackPopupMenu, HICON, MF_SEPARATOR, MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND,
        WM_HOTKEY, WM_LBUTTONUP, WM_NCDESTROY, WM_RBUTTONUP,
    };

    use super::glyphs::{self, Glyph};
    use super::{MediaInfo, MediaState, ThumbCmd};

    const ID_STOP: u32 = 1;
    const ID_PREV: u32 = 2;
    const ID_PLAY_PAUSE: u32 = 3;
    const ID_NEXT: u32 = 4;
    /// Genel medya tuşları: (kısayol kimliği, sanal tuş kodu, komut).
    const HOTKEYS: [(i32, u32, ThumbCmd); 4] = [
        (0xB001, VK_MEDIA_PLAY_PAUSE.0 as u32, ThumbCmd::PlayPause),
        (0xB002, VK_MEDIA_NEXT_TRACK.0 as u32, ThumbCmd::Next),
        (0xB003, VK_MEDIA_PREV_TRACK.0 as u32, ThumbCmd::Prev),
        (0xB004, VK_MEDIA_STOP.0 as u32, ThumbCmd::Stop),
    ];
    const SUBCLASS_ID: usize = 0x0F17_E5C0;
    /// Bildirim alanı simgesinin pencereye gönderdiği ileti ve simgenin kimliği.
    const TRAY_MSG: u32 = WM_APP + 0x51;
    const TRAY_ID: u32 = 1;
    /// Bildirim alanı menüsü: (kimlik, komut).
    const TRAY_MENU: [(usize, ThumbCmd); 6] = [
        (1, ThumbCmd::PlayPause),
        (2, ThumbCmd::Next),
        (3, ThumbCmd::Prev),
        (4, ThumbCmd::Mini),
        (5, ThumbCmd::Show),
        (6, ThumbCmd::Quit),
    ];

    /// Pencere iş parçacığının dışından erişilen paylaşımlı durum.
    struct Shared {
        commands: Mutex<Sender<ThumbCmd>>,
        errors: Mutex<Vec<String>>,
        ctx: eframe::egui::Context,
    }

    struct Icons {
        stop: HICON,
        prev: HICON,
        play: HICON,
        pause: HICON,
        next: HICON,
    }

    struct Controls {
        list: ITaskbarList3,
        hwnd: HWND,
    }

    static SHARED: OnceLock<Shared> = OnceLock::new();
    static BUTTON_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    /// Medya kartının düğme olayları başka bir iş parçacığında gelir; çalma
    /// durumu bu yüzden atomik olarak tutulur.
    static MEDIA_PLAYING: AtomicBool = AtomicBool::new(false);

    thread_local! {
        // COM nesneleri ve simgeler yalnızca arayüz iş parçacığında kullanılır.
        static CONTROLS: RefCell<Option<Controls>> = const { RefCell::new(None) };
        static ICONS: RefCell<Option<Icons>> = const { RefCell::new(None) };
        static PLAYING: Cell<bool> = const { Cell::new(false) };
        static SMTC: RefCell<Option<SystemMediaTransportControls>> = const { RefCell::new(None) };
    }

    pub struct Taskbar {
        commands: Receiver<ThumbCmd>,
        last_playing: bool,
        hwnd: HWND,
        media_keys: bool,
        media_state: Option<MediaState>,
        tray: Option<HICON>,
        button_hidden: bool,
    }

    impl Taskbar {
        /// Pencereye düğmeleri ekler. Görev çubuğu düğmesi henüz oluşmadıysa
        /// Windows'un gönderdiği `TaskbarButtonCreated` iletisi beklenir;
        /// Explorer yeniden başlarsa düğmeler aynı yolla yeniden eklenir.
        pub fn install(cc: &eframe::CreationContext<'_>) -> Option<Taskbar> {
            let RawWindowHandle::Win32(handle) = cc.window_handle().ok()?.as_raw() else {
                return None;
            };
            let hwnd = HWND(handle.hwnd.get() as *mut c_void);
            let (tx, rx) = mpsc::channel();
            SHARED
                .set(Shared {
                    commands: Mutex::new(tx),
                    errors: Mutex::new(Vec::new()),
                    ctx: cc.egui_ctx.clone(),
                })
                .ok()?;

            unsafe {
                // winit sürükle-bırak için zaten başlatmış olabilir; hata yok sayılır.
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                BUTTON_CREATED_MSG.store(RegisterWindowMessageW(w!("TaskbarButtonCreated")), Ordering::Relaxed);
                if !SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0).as_bool() {
                    report(tr("Could not hook the window for the taskbar buttons", "Görev çubuğu düğmeleri için pencere izlenemedi"));
                    return None;
                }
                // Görev çubuğu düğmesi zaten varsa ileti bir daha gelmez.
                add_buttons(hwnd, false);
            }
            // Windows 10/11 medya kartı (şarkı adı, kapak, atla/duraklat düğmeleri).
            if let Err(e) = init_media_controls(hwnd) {
                report(&trf!("Could not start the Windows media card: {e}", "Windows medya kartı başlatılamadı: {e}"));
            }
            Some(Taskbar { commands: rx, last_playing: false, hwnd, media_keys: false, media_state: None, tray: None, button_hidden: false })
        }

        pub fn poll(&mut self) -> Vec<ThumbCmd> {
            self.commands.try_iter().collect()
        }

        /// Klavyedeki medya tuşlarını (oynat/duraklat, sonraki, önceki, durdur)
        /// genel kısayol olarak kaydeder ya da bırakır. Genel kısayol olduğu
        /// için pencere odakta değilken de çalışır. Başka bir uygulama tuşları
        /// önceden kaydettiyse kayıt başarısız olur ve durum çubuğunda bildirilir.
        pub fn set_media_keys(&mut self, enabled: bool) {
            if enabled == self.media_keys {
                return;
            }
            if enabled {
                let failed = HOTKEYS
                    .iter()
                    .filter(|(id, vk, _)| unsafe { RegisterHotKey(self.hwnd, *id, MOD_NOREPEAT, *vk) }.is_err())
                    .count();
                if failed == HOTKEYS.len() {
                    report(tr(
                        "Could not register the media keys; another app may be using them",
                        "Medya tuşları kaydedilemedi; başka bir uygulama kullanıyor olabilir",
                    ));
                    return;
                }
                if failed > 0 {
                    report(tr("Some media keys could not be registered", "Bazı medya tuşları kaydedilemedi"));
                }
                self.media_keys = true;
            } else {
                for (id, _, _) in HOTKEYS {
                    let _ = unsafe { UnregisterHotKey(self.hwnd, id) };
                }
                self.media_keys = false;
            }
        }

        fn tray_data(&self, icon: HICON) -> NOTIFYICONDATAW {
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_ID,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: TRAY_MSG,
                hIcon: icon,
                ..Default::default()
            };
            for (slot, unit) in data.szTip.iter_mut().zip("Oxitune".encode_utf16()) {
                *slot = unit;
            }
            data
        }

        /// Bildirim alanı (sistem tepsisi) simgesini gösterir ya da kaldırır.
        /// Sol tık pencereyi geri getirir, sağ tık menüyü açar.
        pub fn set_tray(&mut self, visible: bool) {
            if visible == self.tray.is_some() {
                return;
            }
            match self.tray.take() {
                Some(icon) => unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &self.tray_data(icon));
                },
                None => {
                    let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96) as usize;
                    let size = (16 * dpi).div_ceil(96).clamp(16, 64);
                    // Logo RGBA üretilir; simge BGRA ister.
                    let mut pixels = crate::logo::render_rgba(size);
                    pixels.chunks_exact_mut(4).for_each(|px| px.swap(0, 2));
                    let mask = vec![0u8; size.div_ceil(16) * 2 * size];
                    let icon = unsafe { CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()) };
                    let Ok(icon) = icon else { return };
                    if unsafe { Shell_NotifyIconW(NIM_ADD, &self.tray_data(icon)) }.as_bool() {
                        self.tray = Some(icon);
                    } else {
                        report(tr("Could not add the tray icon", "Bildirim alanı simgesi eklenemedi"));
                    }
                }
            }
        }

        /// Pencerenin görev çubuğundaki düğmesini gizler ya da geri getirir
        /// (pencere bildirim alanına küçültüldüğünde).
        pub fn set_taskbar_button(&mut self, visible: bool) {
            if visible != self.button_hidden {
                return;
            }
            let hwnd = self.hwnd;
            let done = CONTROLS.with(|c| {
                c.borrow().as_ref().is_some_and(|controls| unsafe {
                    if visible { controls.list.AddTab(hwnd) } else { controls.list.DeleteTab(hwnd) }.is_ok()
                })
            });
            if done {
                self.button_hidden = !visible;
            }
        }

        /// Medya kartındaki parça bilgisini günceller; `None` kartı temizler.
        pub fn set_media(&mut self, info: Option<MediaInfo>) {
            let _ = update_media(info.as_ref());
        }

        /// Medya kartının çalma durumunu (oynuyor / duraklatıldı / durdu) bildirir.
        pub fn set_media_state(&mut self, state: MediaState) {
            if self.media_state == Some(state) {
                return;
            }
            self.media_state = Some(state);
            MEDIA_PLAYING.store(state == MediaState::Playing, Ordering::Relaxed);
            let status = match state {
                MediaState::Playing => MediaPlaybackStatus::Playing,
                MediaState::Paused => MediaPlaybackStatus::Paused,
                MediaState::Stopped => MediaPlaybackStatus::Stopped,
            };
            SMTC.with(|smtc| {
                if let Some(smtc) = smtc.borrow().as_ref() {
                    let _ = smtc.SetPlaybackStatus(status);
                }
            });
        }

        /// Dil değiştiğinde düğme ipuçlarını günceller.
        pub fn refresh_language(&mut self) {
            update_all_buttons();
        }

        /// Oynat/duraklat düğmesinin simgesini çalma durumuna uydurur.
        pub fn set_playing(&mut self, playing: bool) {
            if playing == self.last_playing {
                return;
            }
            self.last_playing = playing;
            PLAYING.with(|p| p.set(playing));
            update_play_button();
        }

        pub fn take_error(&mut self) -> Option<String> {
            SHARED.get().and_then(|s| lock(&s.errors).pop())
        }
    }

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn report(message: &str) {
        if let Some(shared) = SHARED.get() {
            lock(&shared.errors).push(message.to_string());
            shared.ctx.request_repaint();
        }
    }

    fn system_uses_light_theme() -> bool {
        let mut data: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut data as *mut u32 as *mut c_void),
                Some(&mut size),
            )
        };
        status == ERROR_SUCCESS && data == 1
    }

    fn make_icon(glyph: Glyph, size: usize, rgb: [u8; 3]) -> Result<HICON, String> {
        let pixels = glyphs::render(glyph, size, rgb);
        // Renkli bitmap alfa kanalı taşıdığı için AND maskesi yok sayılır.
        let mask = vec![0u8; size.div_ceil(16) * 2 * size];
        unsafe { CreateIcon(None, size as i32, size as i32, 1, 32, mask.as_ptr(), pixels.as_ptr()) }
            .map_err(|e| trf!("Could not create the icon: {e}", "Simge oluşturulamadı: {e}"))
    }

    fn load_icons(hwnd: HWND) -> Result<(), String> {
        if ICONS.with(|i| i.borrow().is_some()) {
            return Ok(());
        }
        // Küçük simge ölçüsü (16 px) ekran ölçeğine göre büyütülür.
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as usize;
        let size = (16 * dpi).div_ceil(96).clamp(16, 64);
        // Koyu görev çubuğunda beyaz, açık temada siyah.
        let rgb = if system_uses_light_theme() { [0, 0, 0] } else { [255, 255, 255] };
        let icons = Icons {
            stop: make_icon(Glyph::Stop, size, rgb)?,
            prev: make_icon(Glyph::Prev, size, rgb)?,
            play: make_icon(Glyph::Play, size, rgb)?,
            pause: make_icon(Glyph::Pause, size, rgb)?,
            next: make_icon(Glyph::Next, size, rgb)?,
        };
        ICONS.with(|i| *i.borrow_mut() = Some(icons));
        Ok(())
    }

    fn button(id: u32, icon: HICON, tip: &str) -> THUMBBUTTON {
        let mut tip_buf = [0u16; 260];
        for (slot, unit) in tip_buf.iter_mut().zip(tip.encode_utf16().take(259)) {
            *slot = unit;
        }
        THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            iBitmap: 0,
            hIcon: icon,
            szTip: tip_buf,
            dwFlags: THBF_ENABLED,
        }
    }

    fn play_pause_button(icons: &Icons) -> THUMBBUTTON {
        if PLAYING.with(Cell::get) {
            button(ID_PLAY_PAUSE, icons.pause, tr("Pause", "Duraklat"))
        } else {
            button(ID_PLAY_PAUSE, icons.play, tr("Play", "Oynat"))
        }
    }

    /// Dört düğmenin güncel (dile ve çalma durumuna uygun) tanımları.
    fn all_buttons(icons: &Icons) -> [THUMBBUTTON; 4] {
        [
            button(ID_STOP, icons.stop, tr("Stop", "Durdur")),
            button(ID_PREV, icons.prev, tr("Previous", "Önceki")),
            play_pause_button(icons),
            button(ID_NEXT, icons.next, tr("Next", "Sonraki")),
        ]
    }

    /// Dil değişince düğme ipuçlarını yeniler.
    fn update_all_buttons() {
        CONTROLS.with(|controls| {
            let controls = controls.borrow();
            let Some(controls) = controls.as_ref() else { return };
            ICONS.with(|icons| {
                if let Some(icons) = icons.borrow().as_ref() {
                    let _ = unsafe { controls.list.ThumbBarUpdateButtons(controls.hwnd, &all_buttons(icons)) };
                }
            });
        });
    }

    /// Düğmeleri (yeniden) ekler. `quiet`: başarısızlığı kullanıcıya bildirme
    /// (görev çubuğu düğmesi henüz yokken ilk deneme bu yüzden sessizdir).
    unsafe fn add_buttons(hwnd: HWND, quiet: bool) {
        if let Err(e) = load_icons(hwnd) {
            report(&e);
            return;
        }
        let result = (|| -> windows::core::Result<()> {
            let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
            list.HrInit()?;
            let buttons = ICONS.with(|icons| {
                let icons = icons.borrow();
                let icons = icons.as_ref().expect("simgeler yüklendi");
                all_buttons(icons)
            });
            list.ThumbBarAddButtons(hwnd, &buttons)?;
            CONTROLS.with(|c| *c.borrow_mut() = Some(Controls { list, hwnd }));
            Ok(())
        })();
        if let Err(e) = result {
            if !quiet && CONTROLS.with(|c| c.borrow().is_none()) {
                report(&trf!("Could not add the taskbar buttons: {e}", "Görev çubuğu düğmeleri eklenemedi: {e}"));
            }
        }
    }

    fn update_play_button() {
        CONTROLS.with(|controls| {
            let controls = controls.borrow();
            let Some(controls) = controls.as_ref() else { return };
            ICONS.with(|icons| {
                if let Some(icons) = icons.borrow().as_ref() {
                    let button = [play_pause_button(icons)];
                    // Başarısızsa bir sonraki durum değişikliğinde yeniden denenir.
                    let _ = unsafe { controls.list.ThumbBarUpdateButtons(controls.hwnd, &button) };
                }
            });
        });
    }

    /// Windows medya taşıma denetimlerini (SMTC) pencereye bağlar. Kart,
    /// klavye medya tuşları ve Bluetooth kulaklık düğmeleri bu yoldan da gelir.
    fn init_media_controls(hwnd: HWND) -> windows::core::Result<()> {
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let smtc: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };
        smtc.SetIsEnabled(true)?;
        smtc.SetIsPlayEnabled(true)?;
        smtc.SetIsPauseEnabled(true)?;
        smtc.SetIsStopEnabled(true)?;
        smtc.SetIsNextEnabled(true)?;
        smtc.SetIsPreviousEnabled(true)?;
        smtc.SetPlaybackStatus(MediaPlaybackStatus::Stopped)?;

        let handler = TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(|_, args| {
            let Some(args) = args else { return Ok(()) };
            let playing = MEDIA_PLAYING.load(Ordering::Relaxed);
            let command = match args.Button()? {
                SystemMediaTransportControlsButton::Play => (!playing).then_some(ThumbCmd::PlayPause),
                SystemMediaTransportControlsButton::Pause => playing.then_some(ThumbCmd::PlayPause),
                SystemMediaTransportControlsButton::Stop => Some(ThumbCmd::Stop),
                SystemMediaTransportControlsButton::Next => Some(ThumbCmd::Next),
                SystemMediaTransportControlsButton::Previous => Some(ThumbCmd::Prev),
                _ => None,
            };
            if let (Some(command), Some(shared)) = (command, SHARED.get()) {
                let _ = lock(&shared.commands).send(command);
                shared.ctx.request_repaint();
            }
            Ok(())
        });
        smtc.ButtonPressed(&handler)?;
        SMTC.with(|slot| *slot.borrow_mut() = Some(smtc));
        Ok(())
    }

    fn file_uri(path: &std::path::Path) -> String {
        format!("file:///{}", path.to_string_lossy().replace('\\', "/").replace(' ', "%20"))
    }

    fn update_media(info: Option<&MediaInfo>) -> windows::core::Result<()> {
        SMTC.with(|slot| -> windows::core::Result<()> {
            let slot = slot.borrow();
            let Some(smtc) = slot.as_ref() else { return Ok(()) };
            let updater = smtc.DisplayUpdater()?;
            updater.ClearAll()?;
            if let Some(info) = info {
                updater.SetType(MediaPlaybackType::Music)?;
                let music = updater.MusicProperties()?;
                music.SetTitle(&HSTRING::from(info.title.as_str()))?;
                music.SetArtist(&HSTRING::from(info.artist.as_str()))?;
                music.SetAlbumTitle(&HSTRING::from(info.album.as_str()))?;
                if let Some(cover) = &info.cover {
                    let uri = Uri::CreateUri(&HSTRING::from(file_uri(cover)))?;
                    updater.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&uri)?)?;
                }
            }
            updater.Update()
        })
    }

    /// Bildirim alanı simgesinin sağ tık menüsünü açar; seçilen komutu döndürür.
    unsafe fn tray_menu(hwnd: HWND) -> Option<ThumbCmd> {
        let menu = CreatePopupMenu().ok()?;
        let labels = [
            tr("Play / Pause", "Çal / Duraklat"),
            tr("Next", "Sonraki"),
            tr("Previous", "Önceki"),
            tr("Mini player", "Mini oynatıcı"),
            tr("Show Oxitune", "Oxitune'u göster"),
            tr("Exit", "Çıkış"),
        ];
        for ((id, _), label) in TRAY_MENU.iter().zip(labels) {
            if *id == 4 || *id == 6 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let _ = AppendMenuW(menu, MF_STRING, *id, &HSTRING::from(label));
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Menü, dışına tıklanınca kapansın diye pencere öne alınmalıdır.
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, 0, hwnd, None);
        let _ = DestroyMenu(menu);
        TRAY_MENU.iter().find(|(id, _)| *id as i32 == picked.0).map(|(_, command)| *command)
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _data: usize,
    ) -> LRESULT {
        let button_created = BUTTON_CREATED_MSG.load(Ordering::Relaxed);
        if button_created != 0 && msg == button_created {
            // Yeni görev çubuğu düğmesi (ilk açılış ya da Explorer yeniden başladı).
            CONTROLS.with(|c| *c.borrow_mut() = None);
            add_buttons(hwnd, false);
        } else if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xFFFF) as u32 == THBN_CLICKED {
            let command = match (wparam.0 & 0xFFFF) as u32 {
                ID_STOP => Some(ThumbCmd::Stop),
                ID_PREV => Some(ThumbCmd::Prev),
                ID_PLAY_PAUSE => Some(ThumbCmd::PlayPause),
                ID_NEXT => Some(ThumbCmd::Next),
                _ => None,
            };
            if let (Some(command), Some(shared)) = (command, SHARED.get()) {
                let _ = lock(&shared.commands).send(command);
                shared.ctx.request_repaint();
                return LRESULT(0);
            }
        } else if msg == WM_HOTKEY {
            let command = HOTKEYS.iter().find(|(id, _, _)| *id as usize == wparam.0).map(|(_, _, c)| *c);
            if let (Some(command), Some(shared)) = (command, SHARED.get()) {
                let _ = lock(&shared.commands).send(command);
                shared.ctx.request_repaint();
                return LRESULT(0);
            }
        } else if msg == TRAY_MSG {
            let command = match lparam.0 as u32 {
                WM_LBUTTONUP => Some(ThumbCmd::Show),
                WM_RBUTTONUP => tray_menu(hwnd),
                _ => None,
            };
            if let (Some(command), Some(shared)) = (command, SHARED.get()) {
                let _ = lock(&shared.commands).send(command);
                shared.ctx.request_repaint();
            }
            return LRESULT(0);
        } else if msg == WM_NCDESTROY {
            // Simge, pencere kapandıktan sonra bildirim alanında asılı kalmasın.
            let data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ID,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), id);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }
}
