//! Real notification-area icon, shown only while the window is hidden because the user enabled
//! "keep playing in the background" (Windows only). Without that icon the app would become an
//! invisible process that blocks relaunching, so on other platforms closing always quits.

/// What the user asked for from the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum TrayRequest {
    Show,
    Quit,
}

/// Returns `true` when this platform can display a real tray icon.
pub const fn is_supported() -> bool {
    cfg!(target_os = "windows")
}

#[cfg(target_os = "windows")]
mod imp {
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
    use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    use super::TrayRequest;

    pub struct SystemTray {
        _icon: TrayIcon,
        open_id: MenuId,
        quit_id: MenuId,
    }

    impl std::fmt::Debug for SystemTray {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("SystemTray")
        }
    }

    impl SystemTray {
        pub fn create(open_label: &str, quit_label: &str) -> Option<Self> {
            const ICON_PNG: &[u8] = include_bytes!("../../../shell/icons/32x32.png");
            let rgba = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
                .ok()?
                .to_rgba8();
            let (w, h) = rgba.dimensions();
            let icon = tray_icon::Icon::from_rgba(rgba.into_raw(), w, h).ok()?;
            let open = MenuItem::new(open_label, true, None);
            let quit = MenuItem::new(quit_label, true, None);
            let menu = Menu::new();
            menu.append_items(&[&open, &quit]).ok()?;
            let tray = TrayIconBuilder::new()
                .with_tooltip("Seaow Music")
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .build()
                .ok()?;
            Some(Self {
                _icon: tray,
                open_id: open.id().clone(),
                quit_id: quit.id().clone(),
            })
        }

        pub fn poll(&self) -> Option<TrayRequest> {
            let mut request = None;
            while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => request = Some(TrayRequest::Show),
                    _ => {}
                }
            }
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if event.id == self.quit_id {
                    return Some(TrayRequest::Quit);
                }
                if event.id == self.open_id {
                    request = Some(TrayRequest::Show);
                }
            }
            request
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::TrayRequest;

    #[derive(Debug)]
    pub struct SystemTray;

    impl SystemTray {
        pub fn create(_open_label: &str, _quit_label: &str) -> Option<Self> {
            None
        }

        pub fn poll(&self) -> Option<TrayRequest> {
            None
        }
    }
}

pub use imp::SystemTray;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_is_only_offered_where_a_real_icon_exists() {
        assert_eq!(is_supported(), cfg!(target_os = "windows"));
        if !is_supported() {
            assert!(SystemTray::create("Ouvrir", "Quitter").is_none());
        }
    }
}
