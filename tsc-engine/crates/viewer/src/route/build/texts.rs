//! Has the models of the trains near by loaded, and writes on them what scripts want.

use super::*;
use crate::garage;
use crate::lettering::UNWRITTEN;

impl Train {
    /// Applies script text to the vehicles' own number materials and named text children, of the
    /// driven train and of those by `eye`, and the `second` of the day on the cab's clocks.
    pub(in crate::route) fn update_text_models(
        &mut self,
        renderer: &mut Renderer,
        eye: DVec3,
        second: u32,
    ) {
        self.write_texts(eye);
        let Some(drive) = &self.drive else { return };
        let seen = drive.seen_cab().vehicle;
        let texts = drive.texts(None, seen);
        let children = drive.children(None, seen);
        for part in &mut self.cab_parts {
            if !part.hands.is_empty() {
                crate::scenery::set_hands(part.model.nodes(), &mut part.pose, &part.hands, second);
            }
            // Without characters to write with, the model stays as it is.
            let mute = part.primary.is_empty() && part.secondary.is_empty();
            let wanted = if let Some(seconds) = part.clock {
                let [primary, secondary] = crate::scenery::clock_texts(second);
                [Some(primary), seconds.then_some(secondary)]
            } else {
                let own = script::child_key(children.as_deref(), &part.child, &part.name);
                [0, 1].map(|set| {
                    let written = texts.iter().find_map(|((name, at), text)| {
                        (*at == set && name.eq_ignore_ascii_case(&own)).then(|| text.clone())
                    });
                    written.or_else(|| (!mute).then(|| UNWRITTEN.to_owned()))
                })
            };
            if part.texts == wanted {
                continue;
            }
            let sets = [(&wanted[0], &part.primary), (&wanted[1], &part.secondary)];
            let written: Vec<_> = sets
                .iter()
                .enumerate()
                .filter_map(|(set, (text, digits))| {
                    Some(Text {
                        text: text.as_deref()?,
                        secondary: set == 1,
                        digits,
                    })
                })
                .collect();
            let model = garage::write(renderer.uploader(), &part.path, &part.blank, &written);
            part.model = Arc::new(model);
            part.texts = wanted;
        }
        self.place_cars();
    }

    /// Writes what scripts want on the driven train and on those near enough to read.
    fn write_texts(&mut self, eye: DVec3) {
        /// Letters further off than this cannot be read, metres.
        const LEGIBLE: f64 = 400.0;
        let Some(drive) = &self.drive else { return };
        let others = self.others.iter_mut().enumerate();
        let near = others.filter(|(_, other)| other.awake && other.is_near(eye, LEGIBLE));
        let near = near.map(|(index, other)| (Some(index), other));
        for (train, stock) in std::iter::once((None, &mut self.stock)).chain(near) {
            for (vehicle, car) in stock.cars.iter_mut().enumerate() {
                let children = drive.children(train, vehicle);
                car.write(
                    &drive.texts(train, vehicle),
                    children.as_deref(),
                    &self.garage,
                );
            }
        }
    }

    /// Has the models of the driven train and of those that can be seen from `eye` on the GPU, and
    /// lets the others go, sooner if `tight`. With `wait`, all are there afterwards.
    pub(in crate::route) fn load_models(
        &mut self,
        renderer: &mut Renderer,
        eye: DVec3,
        distance: f64,
        (wait, tight): (bool, bool),
    ) {
        /// Metres before a train comes into sight that its models are asked for, and beyond which
        /// its lettering is let go.
        const AHEAD: f64 = 500.0;
        const BEHIND: f64 = 1000.0;
        for car in &self.stock.cars {
            car.want(&self.garage);
        }
        for other in &mut self.others {
            if other.is_near(eye, distance + AHEAD) {
                other.cars.iter().for_each(|car| car.want(&self.garage));
            } else if !other.is_near(eye, distance + BEHIND) {
                other.cars.iter_mut().for_each(TrainCar::forget_text);
            }
        }
        if wait {
            // The lettering that is going to be written has to be there as well.
            self.write_texts(eye);
        }
        self.garage.update(renderer, wait, tight);
    }

    /// Has what lacks something the GPU had no room for loaded again.
    pub(in crate::route) fn forget_broken(&mut self) {
        let others = self.others.iter_mut();
        for stock in std::iter::once(&mut self.stock).chain(others) {
            stock.cars.iter_mut().for_each(TrainCar::forget_text);
        }
        self.garage.forget_broken();
    }
}

impl TrainCar {
    /// Applies the text its scripts gave it, as far as its models are there.
    fn write(
        &mut self,
        texts: &HashMap<(String, i32), String>,
        children: Option<&[script::Child]>,
        garage: &Garage,
    ) {
        let root = texts.get(&(String::new(), 0));
        let text = root.map_or(UNWRITTEN, String::as_str);
        if let Some(model) = &self.model
            && !self.root_digits.is_empty()
            && self.root_text.as_deref() != Some(text)
            && let Some(lettered) = garage.write(model, &[primary(text, &self.root_digits)])
        {
            self.lettered = Some(lettered);
            self.root_text = Some(text.to_owned());
        }
        for child in &mut self.text_models {
            // The lights and the like have no text.
            let (Some(model), false) = (&child.model, child.plain) else {
                continue;
            };
            let name = script::child_key(children, &[child.index], &child.name);
            let text = text_of(&name, texts).map_or(UNWRITTEN, String::as_str);
            garage.want(model);
            if child.text.as_deref() != Some(text)
                && let Some(lettered) = garage.write(model, &[primary(text, &child.digits)])
            {
                child.lettered = Some(lettered);
                child.text = Some(text.to_owned());
            }
        }
    }

    /// Asks for the models it is drawn with, apart from its lettering.
    fn want(&self, garage: &Garage) {
        let children = self.text_models.iter().filter(|child| child.plain);
        let models = children.filter_map(|child| child.model.as_ref());
        models.chain(&self.model).for_each(|of| garage.want(of));
    }

    /// Lets go of its lettering, which is written again when it can next be read.
    fn forget_text(&mut self) {
        (self.lettered, self.root_text) = (None, None);
        for child in &mut self.text_models {
            (child.lettered, child.text) = (None, None);
        }
    }
}

fn primary<'a>(text: &'a str, digits: &'a HashMap<String, String>) -> Text<'a> {
    Text {
        text,
        secondary: false,
        digits,
    }
}

/// The primary text of the child with this name.
fn text_of<'a>(name: &str, texts: &'a HashMap<(String, i32), String>) -> Option<&'a String> {
    texts.get(&(name.to_owned(), 0)).or_else(|| {
        texts.iter().find_map(|((of, set), text)| {
            (*set == 0 && of.eq_ignore_ascii_case(name)).then_some(text)
        })
    })
}
