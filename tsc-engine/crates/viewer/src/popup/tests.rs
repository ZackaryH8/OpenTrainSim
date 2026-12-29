use super::*;

#[test]
fn reads_the_words_of_a_message_file() {
    let html = "<HTML><BODY><TABLE><TR><TD><img src=\"../a.png\" alt=\"\" /></TD><TD>\r\n\
                <P>This is the <b>REVERSER </b>.</P>\r\n\t<P>Fish &amp; chips</P></TD></TR>";
    assert_eq!(paragraphs(html), ["This is the REVERSER.", "Fish & chips"]);
    assert_eq!(picture_source(html), Some("../a.png"));
    assert_eq!(paragraphs("one\ntwo"), ["one", "two"]);
}

#[test]
fn finds_the_files_of_a_message() {
    let folder = std::env::temp_dir().join(format!("popup-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("En")).unwrap();
    std::fs::write(folder.join("Reverser.PNG"), "").unwrap();
    std::fs::write(
        folder.join("En/Intro.html"),
        "<P><img src=\"../reverser.png\"></P><P>Hello</P>",
    )
    .unwrap();
    let words = Words {
        folder: folder.clone(),
        tables: vec![HashMap::from([(
            "0cd9c548-6ab5-428a-935f-3bb3fad9a5b7".into(),
            "Title".into(),
        )])],
    };
    let popup = words.popup("0CD9C548-6AB5-428A-935F-3BB3FAD9A5B7", "intro.html");
    let plain = words.popup("Plain", "Some words");
    // Where the file system ignores case, a found path keeps the case that was asked for, so
    // compare the files rather than the spelling.
    let picture = popup.picture.map(|p| p.canonicalize().unwrap());
    let expected = folder.join("Reverser.PNG").canonicalize().unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(popup.title, "Title");
    assert_eq!(popup.paragraphs, ["Hello"]);
    assert_eq!(picture, Some(expected));
    assert_eq!(plain.title, "Plain");
    assert_eq!(plain.paragraphs, ["Some words"]);
}

#[test]
fn wraps_at_words() {
    let width = |line: &str| line.len() as f32;
    assert_eq!(wrap("aa bb cc", 5.0, width), ["aa bb", "cc"]);
    assert_eq!(wrap("abcdefg h", 3.0, width), ["abcdefg", "h"]);
}

#[test]
fn only_one_waits_of_those_that_do_not_stop_the_game() {
    let popup = |text: &str, pause| Popup {
        paragraphs: vec![text.to_owned()],
        left: Some(10.0),
        pause,
        ..Popup::default()
    };
    let mut popups = Popups::default();
    popups.push(popup("intro", true));
    popups.push(popup("slow", false));
    popups.push(popup("slow down", false));
    assert!(popups.pausing());
    popups.advance(60.0);
    assert!(popups.pausing(), "a message that stops the game stays");
    assert_eq!(popups.close(), Some(None));
    assert_eq!(popups.queue.len(), 1);
    popups.advance(11.0);
    assert!(popups.queue.is_empty());
}

#[test]
fn unread_messages_are_shown_again_in_a_saved_game() {
    let mut popups = Popups::default();
    popups.push(Popup {
        title: "Stop".into(),
        paragraphs: vec!["One".into(), "Two".into()],
        picture: Some("a/b.png".into()),
        pause: true,
        event: Some("Closed".into()),
        ..Popup::default()
    });
    popups.push(Popup {
        paragraphs: vec!["Slow down".into()],
        left: Some(4.5),
        alert: true,
        ..Popup::default()
    });
    let mut loaded = Popups::default();
    let (before, after) = saves::transfer(&mut popups, &mut loaded, Popups::keep);
    assert_eq!(before, after);
    assert_eq!(loaded.queue.len(), 2);
    assert!(loaded.pausing());
    assert_eq!(loaded.queue[0].event.as_deref(), Some("Closed"));
    assert_eq!(loaded.queue[1].left, Some(4.5));
}

#[test]
fn a_short_alert_stays_until_its_repeat() {
    let warning = Popup {
        title: "Visual Alarms".into(),
        left: stays(0.5),
        alert: true,
        ..Popup::default()
    };
    let mut popups = Popups::default();
    popups.push(warning.clone());
    popups.advance(2.05);
    assert_eq!(popups.queue.len(), 1);
    popups.push(warning);
    popups.advance(2.2);
    assert!(popups.queue.is_empty());
    assert_eq!(stays(0.0), None);
}

#[test]
fn alerts_stack_but_not_the_same_one() {
    let popup = |text: &str, alert| Popup {
        paragraphs: vec![text.to_owned()],
        left: Some(5.0),
        alert,
        ..Popup::default()
    };
    let mut popups = Popups::default();
    popups.push(popup("door mode", true));
    popups.push(popup("thrash mode", true));
    popups.push(popup("intro", false));
    popups.push(popup("door mode", true));
    assert_eq!(popups.queue.len(), 3);
    // The key takes the message before the alerts, then the oldest alert.
    popups.close();
    popups.close();
    assert_eq!(popups.queue.len(), 1);
    assert_eq!(popups.queue[0].paragraphs, ["thrash mode"]);
    popups.advance(6.0);
    assert!(popups.queue.is_empty());
}
