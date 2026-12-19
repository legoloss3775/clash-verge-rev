use clash_verge_i18n::{set_locale, t};

#[test]
fn game_prompts_follow_the_selected_language() {
    set_locale("ru");
    assert_eq!(t!("notifications.gameDetected.bypass"), "Исключить");

    set_locale("en-US");
    assert_eq!(
        t!("notifications.gameDetected.question"),
        "Bypass the VPN for this game?"
    );
    assert_eq!(t!("notifications.gameDetected.bypass"), "Bypass VPN");
    assert_eq!(t!("notifications.gameDetected.later"), "Not now");
    assert_eq!(t!("notifications.gameDetected.ignore"), "Don't ask again");
}
