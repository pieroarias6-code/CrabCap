use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};

pub const DEFAULT: u16 = 0x77;
pub fn supported(key: u16) -> bool {
    matches!(key,0x08|0x09|0x0d|0x13|0x14|0x20..=0x28|0x2c..=0x2e|0x30..=0x39|0x41..=0x5a|0x60..=0x6f|0x70..=0x87|0x90|0x91|0xba..=0xc0|0xdb..=0xdf|0xe2)
}
pub fn name(key: u16) -> String {
    match key {
        0x30..=0x39 | 0x41..=0x5a => return (key as u8 as char).to_string(),
        0x70..=0x87 => return format!("F{}", key - 0x6f),
        0x60..=0x69 => return format!("Num {}", key - 0x60),
        0x08 => "Retroceso",
        0x09 => "Tab",
        0x0d => "Enter",
        0x13 => "Pausa",
        0x14 => "Bloq Mayús",
        0x20 => "Espacio",
        0x21 => "Re Pág",
        0x22 => "Av Pág",
        0x23 => "Fin",
        0x24 => "Inicio",
        0x25 => "Izquierda",
        0x26 => "Arriba",
        0x27 => "Derecha",
        0x28 => "Abajo",
        0x2c => "Impr Pant",
        0x2d => "Insert",
        0x2e => "Supr",
        0x6a => "Num ×",
        0x6b => "Num +",
        0x6c => "Num ,",
        0x6d => "Num −",
        0x6e => "Num .",
        0x6f => "Num /",
        0x90 => "Bloq Num",
        0x91 => "Bloq Despl",
        _ => {
            let value = unsafe { MapVirtualKeyW(key as u32, MAPVK_VK_TO_CHAR) } & 0xffff;
            return char::from_u32(value)
                .filter(|c| !c.is_control())
                .map(|c| c.to_string())
                .unwrap_or_else(|| format!("Tecla {key}"));
        }
    }
    .into()
}
fn down(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key as i32) as u16 & 0x8000 != 0 }
}
fn modified() -> bool {
    [0x10, 0x11, 0x12, 0x5b, 0x5c].into_iter().any(down)
}

#[derive(Default)]
pub struct Shortcut {
    selecting: bool,
    held: Vec<u16>,
}
impl Shortcut {
    pub fn selecting(&self) -> bool {
        self.selecting
    }
    pub fn cancel(&mut self) {
        self.selecting = false;
        self.held.clear();
    }
    pub fn listen(&mut self) {
        self.held = (8..=226).filter(|&k| supported(k) && down(k)).collect();
        self.selecting = true;
    }
    pub fn read_choice(&mut self, ctx: &egui::Context) -> Option<u16> {
        if !self.selecting {
            return None;
        }
        if !ctx.input(|i| i.focused) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancel();
            return None;
        }
        self.held.retain(|&key| down(key));
        let pressed = (8..=226).find(|&k| supported(k) && !self.held.contains(&k) && down(k));
        if modified() || ctx.input(|i| !i.modifiers.is_none()) {
            if let Some(k) = pressed {
                self.held.push(k);
            }
            return None;
        }
        // Also handle a quick tap that began and ended between two UI frames.
        let key = pressed.or_else(|| {
            ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    let egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } = e
                    else {
                        return None;
                    };
                    if !modifiers.is_none() {
                        return None;
                    }
                    use egui::Key::*;
                    match key {
                        k if (A..=Z).contains(k) => Some(0x41 + (*key as u16 - A as u16)),
                        k if (Num0..=Num9).contains(k) => Some(0x30 + (*key as u16 - Num0 as u16)),
                        k if (F1..=F24).contains(k) => Some(0x70 + (*key as u16 - F1 as u16)),
                        Enter => Some(0x0d),
                        Space => Some(0x20),
                        Backspace => Some(8),
                        Tab => Some(9),
                        _ => None,
                    }
                })
            })
        });
        if key.is_some() {
            self.cancel();
        }
        key
    }
}
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey},
    WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY},
};

// This object and its message queue stay on the controller thread.
#[derive(Default)]
pub struct GlobalKey {
    current: u16,
    registered: bool,
    held: bool,
}
impl GlobalKey {
    const ID: i32 = 0x4d47;
    pub fn set(&mut self, key: u16) {
        if key == self.current {
            return;
        }
        if self.registered {
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), Self::ID);
            }
        }
        self.drain();
        self.current = key;
        self.held = key != 0 && down(key);
        // Keep ordinary keys available for typing and game controls.
        self.registered = (0x70..=0x87).contains(&key)
            && key != 0x7b
            && unsafe {
                RegisterHotKey(std::ptr::null_mut(), Self::ID, MOD_NOREPEAT, key as u32) != 0
            };
    }
    fn drain(&self) -> bool {
        let mut hit = false;
        let mut msg = MSG::default();
        while unsafe {
            PeekMessageW(
                &mut msg,
                std::ptr::null_mut(),
                WM_HOTKEY,
                WM_HOTKEY,
                PM_REMOVE,
            )
        } != 0
        {
            hit |= msg.wParam == Self::ID as usize
                && ((msg.lParam >> 16) & 0xffff) as u16 == self.current;
        }
        hit
    }
    pub fn pressed(&mut self) -> bool {
        if self.current == 0 {
            return false;
        }
        if self.registered {
            return self.drain();
        }
        let pressed = down(self.current);
        let edge = pressed && !self.held;
        self.held = pressed;
        edge && !modified()
    }
    pub fn polling(&self) -> bool {
        !self.registered && self.current != 0
    }
}
impl Drop for GlobalKey {
    fn drop(&mut self) {
        self.set(0);
    }
}
