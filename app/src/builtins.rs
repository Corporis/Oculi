//! The plugins Oculi is built with. The only file that names them;
//! `scripts/check.py` holds that.

use oculi_plugin::Plugin;
use oculi_plugin_ocr::{Ocr, System};

pub fn plugins() -> Vec<Box<dyn Plugin>> {
    vec![Box::new(Ocr { system: system_ocr() })]
}

#[cfg(target_os = "macos")]
fn system_ocr() -> Option<System> {
    Some(System { name: "macOS", read: crate::platform::read_text })
}

#[cfg(not(target_os = "macos"))]
fn system_ocr() -> Option<System> {
    None
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_action_has_a_place_of_its_own() {
        let plugins = plugins();
        let actions: Vec<_> = plugins.iter().flat_map(|p| p.actions()).collect();
        let ids: HashSet<_> = actions.iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), actions.len());
        assert!(ids.iter().all(|id| !oculi_ui::SLOTS.iter().any(|s| s.id == *id)));
        let mut keys = HashSet::new();
        for action in actions {
            assert!(!action.icon.is_empty());
            if let Some(shortcut) = action.shortcut {
                let key = gpui::Keystroke::parse(shortcut).unwrap();
                assert!(!matches!(key.key.as_str(), "enter" | "escape"));
                assert!(keys.insert(key.unparse(gpui::OperatingSystem::Mac)));
            }
        }
        assert_eq!(plugins.iter().map(|p| p.id()).collect::<HashSet<_>>().len(), plugins.len());
    }

    #[test]
    fn every_model_can_be_kept_and_checked() {
        let safe = |s: &str, more: &str| {
            s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(c))
                && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        };
        for model in plugins().iter().flat_map(|p| p.actions()).filter_map(|a| a.model) {
            assert!(safe(model.id, "-."), "{}", model.id);
            for file in model.files {
                assert!(safe(file.name, "-._"), "{}", file.name);
                assert!(file.sha256.len() == 64 && safe(file.sha256, ""), "{}", file.name);
                assert!(!file.urls.is_empty(), "{}", file.name);
                assert!(file.urls.iter().all(|u| u.starts_with("https://")), "{}", file.name);
            }
        }
    }
}
