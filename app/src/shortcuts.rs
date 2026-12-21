//! The three menu commands available even while another app is frontmost.
use global_hotkey::{GlobalHotKeyManager, hotkey::HotKey};
use gpui::{App, Global, Keystroke, OperatingSystem::Mac};
use std::fs;
use tray_icon::menu::MenuItem;

pub const DEFAULTS: [&str; 3] = ["alt-c", "alt-shift-v", "alt-h"];
const TITLES: [&str; 3] = ["Capture", "Pin from Clipboard", "Hide or Show All Pins"];

pub struct Shortcuts {
    manager: Option<GlobalHotKeyManager>,
    keys: [String; 3],
    registered: [Option<HotKey>; 3],
    pub items: [MenuItem; 3],
}
impl Global for Shortcuts {}

fn binding(key: &Keystroke) -> Result<HotKey, String> {
    let m = key.modifiers;
    if !(m.alt || m.platform || m.control) || m.function {
        return Err("Include Option, Command or Control.".into());
    }
    let mut hotkey = key.unparse(Mac);
    let prefix = hotkey.len() - key.key.len();
    hotkey.replace_range(..prefix, &hotkey[..prefix].replace('-', "+"));
    hotkey.parse().map_err(|_| "Choose another key.".into())
}

impl Shortcuts {
    pub fn load() -> Self {
        let mut keys = fs::read(crate::instance::support_dir().join("shortcuts.json"))
            .ok()
            .and_then(|data| serde_json::from_slice::<[String; 3]>(&data).ok())
            .unwrap_or_else(|| DEFAULTS.map(String::from));
        if keys[1] == "alt-v" && !keys.iter().any(|k| k == DEFAULTS[1]) {
            keys[1] = DEFAULTS[1].into();
            if let Ok(json) = serde_json::to_vec(&keys) {
                let _ = fs::write(crate::instance::support_dir().join("shortcuts.json"), json);
            }
        }
        let manager = GlobalHotKeyManager::new().inspect_err(|e| tracing::error!(%e)).ok();
        let items = ["capture", "pin-clipboard", "toggle-pins"]
            .map(|id| MenuItem::with_id(id, "", true, None));
        let mut this = Self { manager, keys, registered: [None; 3], items };
        for i in 0..3 {
            if let Some(manager) = &this.manager
                && let Ok(key) = Keystroke::parse_with_os(&this.keys[i], Mac)
                && let Ok(hotkey) = binding(&key)
                && !this.registered.contains(&Some(hotkey))
                && manager
                    .register(hotkey)
                    .inspect_err(|e| tracing::warn!(%e, "shortcut unavailable"))
                    .is_ok()
            {
                this.registered[i] = Some(hotkey);
            }
            this.update_menu(i);
        }
        this
    }

    pub fn label(&self, i: usize) -> String {
        let Ok(key) = Keystroke::parse_with_os(&self.keys[i], Mac) else { return "Not set".into() };
        let label = key.display(Mac).to_string();
        if self.registered[i].is_some() { label } else { format!("{label} (unavailable)") }
    }

    fn update_menu(&self, i: usize) {
        self.items[i].set_text(format!("{}\t{}", TITLES[i], self.label(i)));
    }

    pub fn index(&self, id: u32) -> Option<usize> {
        self.registered.iter().position(|key| key.is_some_and(|key| key.id() == id))
    }

    pub fn change(i: usize, key: &Keystroke, cx: &mut App) -> Result<String, String> {
        let this = cx.global_mut::<Self>();
        let manager = this.manager.as_ref().ok_or("Global shortcuts are unavailable.")?;
        let next = binding(key)?;
        if let Some(other) = this.index(next.id()) {
            return if other == i {
                Ok(this.label(i))
            } else {
                Err(format!("Already used by {}.", TITLES[other]))
            };
        }
        // Keep the working binding until both registration and saving succeed.
        manager.register(next).map_err(|_| "Shortcut unavailable. Try another combination.")?;
        let mut keys = this.keys.clone();
        keys[i] = key.unparse(Mac);
        let folder = crate::instance::support_dir();
        let temp = folder.join("shortcuts.json.tmp");
        let saved = fs::create_dir_all(&folder)
            .and_then(|()| fs::write(&temp, serde_json::to_vec(&keys)?))
            .and_then(|()| fs::rename(&temp, folder.join("shortcuts.json")));
        if let Err(error) = saved {
            let _ = manager.unregister(next);
            return Err(format!("Cannot save shortcut: {error}"));
        }
        if let Some(old) = this.registered[i].replace(next)
            && let Err(error) = manager.unregister(old)
        {
            tracing::warn!(%error, "cannot release previous shortcut");
        }
        this.keys = keys;
        this.update_menu(i);
        Ok(this.label(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use global_hotkey::hotkey::{Code, Modifiers};

    #[test]
    fn defaults_and_recorded_combinations_round_trip() {
        for (source, code) in DEFAULTS.into_iter().zip([Code::KeyC, Code::KeyV, Code::KeyH]) {
            let key = Keystroke::parse_with_os(source, Mac).unwrap();
            let mods =
                if code == Code::KeyV { Modifiers::ALT | Modifiers::SHIFT } else { Modifiers::ALT };
            assert_eq!(binding(&key).unwrap(), HotKey::new(Some(mods), code));
        }
        let key = Keystroke::parse_with_os("cmd-shift-j", Mac).unwrap();
        let restored = Keystroke::parse_with_os(&key.unparse(Mac), Mac).unwrap();
        assert_eq!(
            binding(&restored).unwrap(),
            HotKey::new(Some(Modifiers::META | Modifiers::SHIFT), Code::KeyJ)
        );
        assert!(binding(&Keystroke::parse("j").unwrap()).is_err());
        assert!(binding(&Keystroke::parse("shift-j").unwrap()).is_err());
    }
}
