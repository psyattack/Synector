use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use synector_core::models::{Rule, Trigger};

/// A global hotkey event. `fired` is the position of the entry in `Rule::triggers`, so a rule
/// with several hotkeys keeps their hold and repeat modes apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyEvent {
    Trigger { rule_id: String, fired: usize },
    HoldStart { rule_id: String, fired: usize },
    HoldStop { rule_id: String, fired: usize },
}

#[derive(Clone, Debug)]
pub struct MonitoredHotkey {
    pub rule_id: String,
    /// Position of the hotkey entry inside `Rule::triggers`.
    pub fired: usize,
    pub vkeys: Vec<i32>,
    pub hold_mode: bool,
    pub repeat_while_held: bool,
    pub was_pressed: bool,
}

static MONITORED_HOTKEYS: Mutex<Vec<MonitoredHotkey>> = Mutex::new(Vec::new());
static HOTKEY_CVAR: std::sync::Condvar = std::sync::Condvar::new();
static LISTENER_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn is_hotkey_held(rule_id: &str, fired: usize) -> bool {
    if let Ok(lock) = MONITORED_HOTKEYS.lock() {
        if let Some(hk) = lock.iter().find(|h| h.rule_id == rule_id && h.fired == fired) {
            return hk.was_pressed;
        }
    }
    false
}

pub fn is_hotkey_repeat_held(rule_id: &str, fired: usize) -> bool {
    if let Ok(lock) = MONITORED_HOTKEYS.lock() {
        if let Some(hk) = lock.iter().find(|h| h.rule_id == rule_id && h.fired == fired) {
            return hk.was_pressed && hk.repeat_while_held;
        }
    }
    false
}

pub fn is_hotkey_combination_pressed(vkeys: &[i32]) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        combo_matches(vkeys, |vk| unsafe {
            (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
        })
    }
}

/// Matches one parsed key combination against the current key state. `VK_LWIN` stands for the
/// generic "Win" key, so pressing the right Windows key satisfies it as well.
fn combo_matches(vkeys: &[i32], mut is_down: impl FnMut(i32) -> bool) -> bool {
    const VK_LWIN: i32 = 0x5B;
    const VK_RWIN: i32 = 0x5C;

    !vkeys.is_empty()
        && vkeys.iter().all(|&vk| {
            if vk == VK_LWIN {
                is_down(VK_LWIN) || is_down(VK_RWIN)
            } else {
                is_down(vk)
            }
        })
}

#[derive(Clone)]
pub struct HotkeyHandle {
    _private: (),
}

impl HotkeyHandle {
    pub fn reload(&self, rules: &[Rule]) {
        let previous: Vec<MonitoredHotkey> = MONITORED_HOTKEYS
            .lock()
            .map(|lock| lock.clone())
            .unwrap_or_default();

        let mut list = Vec::new();
        for r in rules {
            if r.is_enabled {
                for (fired, trigger) in r.triggers.iter().enumerate() {
                    let Trigger::GlobalHotkey { key_combination, hold_mode, repeat_while_held } = trigger else {
                        continue;
                    };
                    if let Some(vkeys) = parse_hotkey_vkeys(key_combination) {
                        // A config reload must not re-arm a hotkey the user is still holding.
                        let was_pressed = previous
                            .iter()
                            .find(|old| {
                                old.rule_id == r.id && old.fired == fired && old.vkeys == vkeys
                            })
                            .map(|old| old.was_pressed)
                            .unwrap_or(false);
                        list.push(MonitoredHotkey {
                            rule_id: r.id.clone(),
                            fired,
                            vkeys,
                            hold_mode: *hold_mode,
                            repeat_while_held: *repeat_while_held,
                            was_pressed,
                        });
                    }
                }
            }
        }

        if let Ok(mut lock) = MONITORED_HOTKEYS.lock() {
            *lock = list;
            HOTKEY_CVAR.notify_all();
        }
    }
}

pub fn start_hotkey_listener(event_tx: tokio::sync::mpsc::UnboundedSender<HotkeyEvent>) -> HotkeyHandle {
    LISTENER_RUNNING.store(true, Ordering::SeqCst);

    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("global-hotkey-listener".into())
            .spawn(move || {
                run_hotkey_poll_loop(event_tx);
            })
            .expect("Failed to spawn global hotkey thread");
    }

    HotkeyHandle { _private: () }
}

#[cfg(windows)]
fn run_hotkey_poll_loop(event_tx: tokio::sync::mpsc::UnboundedSender<HotkeyEvent>) {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    while LISTENER_RUNNING.load(Ordering::SeqCst) {
        let mut to_send = Vec::new();
        let is_empty = {
            if let Ok(mut lock) = MONITORED_HOTKEYS.lock() {
                // If there are no hotkeys to monitor, wait on Condvar instead of spinning at 8ms!
                // A blocking wait (not a timed one) means an idle daemon does not wake this
                // thread at all; `reload` notifies while holding the lock, so no wake-up is lost.
                while lock.is_empty() && LISTENER_RUNNING.load(Ordering::SeqCst) {
                    match HOTKEY_CVAR.wait(lock) {
                        Ok(guard) => lock = guard,
                        Err(poisoned) => {
                            lock = poisoned.into_inner();
                            break;
                        }
                    }
                }

                if !LISTENER_RUNNING.load(Ordering::SeqCst) {
                    break;
                }

                for hotkey in lock.iter_mut() {
                    let is_down = combo_matches(&hotkey.vkeys, |vk| unsafe {
                        (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
                    });

                    if hotkey.hold_mode {
                        if !hotkey.was_pressed && is_down {
                            hotkey.was_pressed = true;
                            to_send.push(HotkeyEvent::HoldStart {
                                rule_id: hotkey.rule_id.clone(),
                                fired: hotkey.fired,
                            });
                        } else if hotkey.was_pressed && !is_down {
                            hotkey.was_pressed = false;
                            to_send.push(HotkeyEvent::HoldStop {
                                rule_id: hotkey.rule_id.clone(),
                                fired: hotkey.fired,
                            });
                        }
                    } else {
                        if !hotkey.was_pressed && is_down {
                            hotkey.was_pressed = true;
                            to_send.push(HotkeyEvent::Trigger {
                                rule_id: hotkey.rule_id.clone(),
                                fired: hotkey.fired,
                            });
                        } else if hotkey.was_pressed && !is_down {
                            hotkey.was_pressed = false;
                        }
                    }
                }
                lock.is_empty()
            } else {
                true
            }
        };

        for ev in to_send {
            let _ = event_tx.send(ev);
        }

        if !is_empty {
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    }
}

pub fn parse_hotkey_vkeys(combo: &str) -> Option<Vec<i32>> {
    let clean = combo.replace(['{', '}'], "");
    let parts: Vec<&str> = clean.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }

    let mut vkeys = Vec::new();
    for part in parts {
        let upper = part.to_uppercase();
        let vk = match upper.as_str() {
            "CTRL" | "CONTROL" | "LCTRL" | "RCTRL" => 0x11, // VK_CONTROL
            "ALT" | "MENU" | "LALT" | "RALT" => 0x12,       // VK_MENU
            "SHIFT" | "LSHIFT" | "RSHIFT" => 0x10,          // VK_SHIFT
            "WIN" | "WINDOWS" | "LWIN" => 0x5B,             // VK_LWIN (generic Win key)
            "RWIN" => 0x5C,                                 // VK_RWIN

            // Mouse buttons (full hardware mouse button support!)
            "LBUTTON" | "LMB" | "MOUSE1" | "LEFTCLICK" => 0x01,   // VK_LBUTTON
            "RBUTTON" | "RMB" | "MOUSE2" | "RIGHTCLICK" => 0x02,  // VK_RBUTTON
            "MBUTTON" | "MMB" | "MOUSE3" | "MIDDLECLICK" => 0x04, // VK_MBUTTON
            "M4" | "MOUSE4" | "XBUTTON1" | "MB4" | "SIDE1" => 0x05, // VK_XBUTTON1
            "M5" | "MOUSE5" | "XBUTTON2" | "MB5" | "SIDE2" => 0x06, // VK_XBUTTON2

            // Navigation & keys
            "ENTER" | "RETURN" => 0x0D,
            "ESC" | "ESCAPE" => 0x1B,
            "TAB" => 0x09,
            "SPACE" | "SPACEBAR" => 0x20,
            "BACK" | "BACKSPACE" => 0x08,
            "DEL" | "DELETE" => 0x2E,
            "INS" | "INSERT" => 0x2D,
            "HOME" => 0x24,
            "END" => 0x23,
            "PAGEUP" | "PGUP" | "PRIOR" => 0x21,
            "PAGEDOWN" | "PGDN" | "NEXT" => 0x22,
            "UP" | "ARROWUP" => 0x26,
            "DOWN" | "ARROWDOWN" => 0x28,
            "LEFT" | "ARROWLEFT" => 0x25,
            "RIGHT" | "ARROWRIGHT" => 0x27,
            "CAPS" | "CAPSLOCK" => 0x14,
            "PRTSC" | "PRINTSCREEN" => 0x2C,
            "PAUSE" => 0x13,
            "F1" => 0x70,
            "F2" => 0x71,
            "F3" => 0x72,
            "F4" => 0x73,
            "F5" => 0x74,
            "F6" => 0x75,
            "F7" => 0x76,
            "F8" => 0x77,
            "F9" => 0x78,
            "F10" => 0x79,
            "F11" => 0x7A,
            "F12" => 0x7B,
            s if s.len() == 1 => {
                let ch = s.chars().next().unwrap();
                if ch.is_ascii_alphanumeric() {
                    ch.to_ascii_uppercase() as i32
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        if !vkeys.contains(&vk) {
            vkeys.push(vk);
        }
    }

    if vkeys.is_empty() {
        None
    } else {
        Some(vkeys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serialises tests that replace the process-wide monitored-hotkey list.
    static HOTKEY_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn test_parse_hotkey_vkeys_keyboard_and_mouse() {
        let vkeys_ctrl_m4 = parse_hotkey_vkeys("Ctrl+M4").expect("Valid combo");
        assert_eq!(vkeys_ctrl_m4, vec![0x11, 0x05]);

        let vkeys_m5 = parse_hotkey_vkeys("M5").expect("Valid combo");
        assert_eq!(vkeys_m5, vec![0x06]);

        let vkeys_shift_f12 = parse_hotkey_vkeys("Shift+F12").expect("Valid combo");
        assert_eq!(vkeys_shift_f12, vec![0x10, 0x7B]);

        let vkeys_alt_rmb = parse_hotkey_vkeys("Alt+RMB").expect("Valid combo");
        assert_eq!(vkeys_alt_rmb, vec![0x12, 0x02]);
    }

    #[test]
    fn test_hotkey_combo_matches_either_win_key() {
        let win = parse_hotkey_vkeys("Win+Shift").expect("Valid combo");
        assert_eq!(win, vec![0x5B, 0x10]);
        assert!(combo_matches(&win, |vk| vk == 0x5B || vk == 0x10));
        assert!(combo_matches(&win, |vk| vk == 0x5C || vk == 0x10));
        assert!(!combo_matches(&win, |vk| vk == 0x10));

        let rwin = parse_hotkey_vkeys("RWIN+Shift").expect("Valid combo");
        assert_eq!(rwin, vec![0x5C, 0x10]);
        assert!(combo_matches(&rwin, |vk| vk == 0x5C || vk == 0x10));
        assert!(!combo_matches(&rwin, |vk| vk == 0x5B || vk == 0x10));
    }

    #[test]
    fn test_reload_preserves_pressed_state_for_unchanged_hotkey() {
        let _guard = HOTKEY_TEST_LOCK.lock().unwrap();
        let handle = HotkeyHandle { _private: () };
        let mut rule = Rule {
            id: "held_rule".to_string(),
            is_enabled: true,
            triggers: vec![Trigger::GlobalHotkey {
                key_combination: "M4".to_string(),
                hold_mode: true,
                repeat_while_held: false,
            }],
            ..Default::default()
        };

        handle.reload(&[rule.clone()]);
        if let Ok(mut lock) = MONITORED_HOTKEYS.lock() {
            if let Some(hk) = lock.iter_mut().find(|h| h.rule_id == "held_rule") {
                hk.was_pressed = true;
            }
        }
        assert!(is_hotkey_held("held_rule", 0));

        // Same rule id and key combination: the held state must survive a config reload.
        handle.reload(&[rule.clone()]);
        assert!(
            is_hotkey_held("held_rule", 0),
            "reload must not re-arm a hotkey that is still held"
        );

        // A changed key combination is a different hotkey and starts released.
        rule.triggers = vec![Trigger::GlobalHotkey {
            key_combination: "M5".to_string(),
            hold_mode: true,
            repeat_while_held: false,
        }];
        handle.reload(&[rule]);
        assert!(!is_hotkey_held("held_rule", 0));
    }

    #[test]
    fn test_monitored_hotkey_hold_loop_and_is_held() {
        let _guard = HOTKEY_TEST_LOCK.lock().unwrap();
        let handle = HotkeyHandle { _private: () };
        let rule = Rule {
            id: "test_loop_rule".to_string(),
            is_enabled: true,
            triggers: vec![Trigger::GlobalHotkey {
                key_combination: "M4".to_string(),
                hold_mode: true,
                repeat_while_held: true,
            }],
            ..Default::default()
        };

        handle.reload(&[rule]);

        assert!(!is_hotkey_held("test_loop_rule", 0));

        // Simulate press in monitored list
        if let Ok(mut lock) = MONITORED_HOTKEYS.lock() {
            if let Some(hk) = lock.iter_mut().find(|h| h.rule_id == "test_loop_rule") {
                assert!(hk.hold_mode);
                assert!(hk.repeat_while_held);
                hk.was_pressed = true;
            }
        }

        assert!(is_hotkey_held("test_loop_rule", 0));
    }
}
