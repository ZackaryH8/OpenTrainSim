//! Keys and the mouse in the cab: what a key press or a drag does to the controls.

use super::*;

impl Drive {
    /// A key goes down: every mapper entry for it with these modifiers acts on its control.
    /// Holding a lever key sends the lever to its end; letting go ([`Self::key_up`]) lets it
    /// settle (spec: controls, rules 3 and 9).
    pub fn key(&mut self, key: KeyCode, modifiers: Modifiers) {
        self.press_or_release(key, modifiers, true);
    }

    /// A key comes up with these modifiers still held, which the entries for a release ask for as
    /// those for a press do (a Class 317's Shift+P springs back this way). The stop actions go
    /// out whatever the modifiers now are, so a lever never stays held because shift was let go
    /// first.
    pub fn key_up(&mut self, key: KeyCode, modifiers: Modifiers) {
        self.press_or_release(key, modifiers, false);
    }

    pub(super) fn press_or_release(&mut self, key: KeyCode, modifiers: Modifiers, pressed: bool) {
        let (Some(button), Some(mapper)) = (button_name(key), &self.desk.mapper) else {
            return;
        };
        let acts: Vec<_> = acting(mapper, &button, modifiers, pressed)
            .map(|entry| (entry.action, entry.control.clone()))
            .collect();
        for (action, control) in acts {
            // The player may not move a locked control, nor one with no lever at this level.
            if !self.vehicle.borrow().player_may_use(&control) {
                continue;
            }
            let mut controls = self.controls_mut();
            match action {
                Action::IncreaseStart => {
                    controls.hold(&control, 1.0);
                }
                Action::DecreaseStart => {
                    controls.hold(&control, -1.0);
                }
                Action::IncreaseStop | Action::DecreaseStop => controls.release(&control),
                Action::Toggle => controls.toggle(&control),
            }
        }
    }

    /// The left button goes down in the cab, at `at` (0 to 1 from the bottom left), pointing at
    /// `node` of the cab model. Whether the click was the cab's.
    pub fn cab_press(&mut self, node: Option<&str>, at: [f32; 2]) -> bool {
        self.desk
            .input
            .press(node, at, &mut self.vehicle.borrow_mut())
    }

    /// The node of the cab model that works a control.
    pub fn cab_node_of(&self, control: &str) -> Option<&str> {
        self.desk.input.node_of(control)
    }

    /// Whether `node` is one of the cab's inputs.
    pub fn cab_takes(&self, node: &str) -> bool {
        self.desk.input.takes(node)
    }

    /// The mouse moves to `at` while something in the cab is held.
    pub fn cab_drag(&mut self, at: [f32; 2]) {
        self.desk.input.drag(at, &mut self.vehicle.borrow_mut());
    }

    /// The left button comes up.
    pub fn cab_release(&mut self) {
        self.desk.input.release(&mut self.vehicle.borrow_mut());
    }

    /// Whether the mouse holds something in the cab.
    pub fn cab_grabbed(&self) -> bool {
        self.desk.input.grabbed()
    }

    /// Whether the mouse holds a lever in the cab, which moves with it.
    pub fn cab_dragging(&self) -> bool {
        self.desk.input.dragging()
    }

    /// The tooltip for `node` of the cab model.
    pub fn cab_hover(&self, node: &str) -> Option<&str> {
        self.desk.input.hover(node, &self.controls())
    }
}

/// The entries of `mapper` that act when `button` goes down or comes up with `modifiers` held.
pub(super) fn acting<'a>(
    mapper: &'a InputMapper,
    button: &'a str,
    modifiers: Modifiers,
    pressed: bool,
) -> impl Iterator<Item = &'a world::MapEntry> {
    mapper.entries.iter().filter(move |entry| {
        let stop = matches!(entry.action, Action::IncreaseStop | Action::DecreaseStop);
        entry.button == button
            && entry.on_press == pressed
            && (stop || entry.modifiers == modifiers)
    })
}

/// A key as the mapper files write it.
pub(super) fn button_name(key: KeyCode) -> Option<String> {
    let text = format!("{key:?}");
    if let Some(letter) = text.strip_prefix("Key") {
        return Some(format!("Key_{letter}"));
    }
    if let Some(digit) = text.strip_prefix("Digit") {
        return Some(format!("Key_{digit}"));
    }
    Some(
        match key {
            KeyCode::Period => "Key_Period",
            KeyCode::Comma => "Key_Comma",
            KeyCode::Quote => "Key_Apostophe",
            KeyCode::Semicolon => "Key_SemiColon",
            KeyCode::Slash => "Key_Slash",
            KeyCode::BracketLeft => "Key_Left_Bracket",
            KeyCode::BracketRight => "Key_Right_Bracket",
            KeyCode::Space => "Key_Space",
            KeyCode::Backspace => "Key_Backspace",
            KeyCode::Home => "Key_Home",
            KeyCode::End => "Key_End",
            KeyCode::Delete => "Key_Delete",
            KeyCode::PageUp => "Key_PageUp",
            KeyCode::PageDown => "Key_PageDown",
            KeyCode::Minus => "Key_Minus",
            KeyCode::Equal => "Key_Equals",
            KeyCode::NumpadAdd => "NumPad_Add",
            KeyCode::NumpadSubtract => "NumPad_Subtract",
            KeyCode::NumpadEnter => "NumPad_Enter",
            KeyCode::F7 => "Key_F7",
            KeyCode::F8 => "Key_F8",
            _ => return None,
        }
        .to_owned(),
    )
}

#[cfg(test)]
mod key_name_tests {
    use super::*;

    #[test]
    fn the_keys_beside_the_letters_have_the_mappers_names() {
        for (key, name) in [
            (KeyCode::End, "Key_End"),
            (KeyCode::Delete, "Key_Delete"),
            (KeyCode::PageDown, "Key_PageDown"),
            (KeyCode::NumpadAdd, "NumPad_Add"),
        ] {
            assert_eq!(button_name(key).as_deref(), Some(name));
        }
    }
}
