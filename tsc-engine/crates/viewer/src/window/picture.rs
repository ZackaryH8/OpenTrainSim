//! The HUD's button for a picture of the window.

use std::time::{SystemTime, UNIX_EPOCH};

use super::View;
use crate::loader::Result;
use crate::{picture_file, saved};

impl View {
    /// Draws what the window shows, `size` pixels, once more and keeps it in a file.
    pub(super) fn keep_picture(&mut self, size: (u32, u32)) {
        match self.draw_picture(size) {
            Ok(file) => println!("saved {file}"),
            Err(error) => eprintln!("the picture was not saved: {error}"),
        }
    }

    fn draw_picture(&mut self, size: (u32, u32)) -> Result<String> {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let file = saved::picture(seconds).ok_or("there is no home folder")?;
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let target = crate::screenshot::target(self.renderer.device(), self.config.format, size);
        let view = target.create_view(&Default::default());
        if !self.map_open() {
            self.content
                .draw(&mut self.renderer, &view, size, &self.camera, self.time);
        }
        self.overlay.draw(&self.renderer, &view, size);
        picture_file::save(
            self.renderer.device(),
            self.renderer.queue(),
            &target,
            &file,
        )?;
        Ok(file.display().to_string())
    }
}
