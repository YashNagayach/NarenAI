//! Upgrade boundary between legacy JSON preferences and the presentation marker.
use narenai_lib::{privacy::Privacy, settings};

#[test]
fn ordinary_settings_saves_do_not_clear_the_presentation_preference() {
    let dir = std::env::temp_dir().join(format!("narenai-privacy-upgrade-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(settings::path(&dir), r#"{"alwaysOnTop":false}"#).unwrap();
    assert!(!Privacy::load(&dir).status().enabled);

    std::fs::write(dir.join("presentation-privacy.enabled"), []).unwrap();
    let preferences = settings::load(&dir);
    settings::save(&dir, &preferences).unwrap();
    let status = serde_json::to_value(Privacy::load(&dir).status()).unwrap();
    assert_eq!(status["enabled"], true);
    assert_eq!(status["affinity"], "redactionOnly");
    std::fs::remove_dir_all(dir).unwrap();
}
