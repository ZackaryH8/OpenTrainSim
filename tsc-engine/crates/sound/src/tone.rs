//! Shelving filters: what OpenAL Soft makes of an EFX low-pass, of the air between a source and the
//! listener, and of the reverb's own tone (spec: `sound.md`, "Effects").

/// The least gain a shelf is given (OpenAL Soft: -60 dB).
const LEAST: f32 = 0.001;

/// A second-order section, scaled so that the newest output counts once.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shelf {
    b: [f32; 3],
    a: [f32; 2],
}

impl Default for Shelf {
    /// Lets everything through.
    fn default() -> Self {
        Self {
            b: [1.0, 0.0, 0.0],
            a: [0.0; 2],
        }
    }
}

/// What a [`Shelf`] remembers of the frames before.
pub(crate) type Memory = [f32; 2];

impl Shelf {
    /// The Audio EQ Cookbook's high shelf of slope 1: nothing far below `turn` (a part of the
    /// sample rate), `mid` at it, and the square of `mid` far above.
    pub(crate) fn high(mid: f32, turn: f32) -> Self {
        Self::new(mid, turn, 1.0)
    }

    /// The same the other way round: it acts on what is below `turn`.
    pub(crate) fn low(mid: f32, turn: f32) -> Self {
        Self::new(mid, turn, -1.0)
    }

    /// A low shelf is a high one with the spectrum turned over: the odd coefficients and the
    /// cosine change sign.
    fn new(mid: f32, turn: f32, side: f32) -> Self {
        let g = mid.max(LEAST);
        let (sin, cos) = (std::f32::consts::TAU * turn).sin_cos();
        let cos = cos * side;
        let slope = (2.0 * g).sqrt() * sin;
        let (sum, difference) = (g + 1.0, g - 1.0);
        let scale = 1.0 / (sum - difference * cos + slope);
        Self {
            b: [
                g * (sum + difference * cos + slope) * scale,
                -2.0 * g * (difference + sum * cos) * scale * side,
                g * (sum + difference * cos - slope) * scale,
            ],
            a: [
                2.0 * (difference - sum * cos) * scale * side,
                (sum - difference * cos - slope) * scale,
            ],
        }
    }

    pub(crate) fn run(&self, memory: &mut Memory, x: f32) -> f32 {
        let y = self.b[0] * x + memory[0];
        memory[0] = self.b[1] * x - self.a[0] * y + memory[1];
        memory[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// What a sound loses on its way, at 5 kHz and at 250 Hz: 1 is nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tone {
    pub high: f32,
    pub low: f32,
}

impl Tone {
    pub(crate) const FLAT: Self = Self {
        high: 1.0,
        low: 1.0,
    };
}

/// Gives the two channels of a sound a [`Tone`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Toner {
    tuned: Option<(Tone, f32)>,
    shelves: [Shelf; 2],
    memory: [[Memory; 2]; 2],
}

impl Toner {
    pub(crate) fn process(&mut self, channel: usize, x: f32, tone: Tone, rate: f32) -> f32 {
        if self.tuned != Some((tone, rate)) {
            self.tuned = Some((tone, rate));
            self.shelves = [
                Shelf::high(tone.high, 5000.0 / rate),
                Shelf::low(tone.low, 250.0 / rate),
            ];
        }
        // A filter that has nothing to do is left out, and forgets.
        let mut y = x;
        let parts = self.shelves.iter().zip(&mut self.memory[channel]);
        for ((shelf, memory), mid) in parts.zip([tone.high, tone.low]) {
            if mid == 1.0 {
                *memory = [0.0; 2];
            } else {
                y = shelf.run(memory, y);
            }
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Loudness of a steady wave.
    fn level(frequency: f32, tone: Tone) -> f32 {
        let mut toner = Toner::default();
        let wave = |n: usize| (n as f32 * frequency / 48_000.0 * std::f32::consts::TAU).sin();
        let out = (0..19_200).map(|n| toner.process(0, wave(n), tone, 48_000.0));
        out.skip(9600).fold(0.0, |peak: f32, y| peak.max(y.abs()))
    }

    #[test]
    fn the_high_shelf_is_openal_softs() {
        // Against the measured response of the game's OpenAL64.dll.
        let tone = Tone {
            high: 0.1,
            low: 1.0,
        };
        assert!((level(20.0, tone) - 1.0).abs() < 5e-3);
        assert!((level(5000.0, tone) - 0.1).abs() < 3e-3);
        assert!(level(20_010.0, tone) < 0.013);
    }

    #[test]
    fn the_low_shelf_takes_the_bass_away() {
        let tone = Tone {
            high: 1.0,
            low: 0.5,
        };
        assert!((level(20.0, tone) - 0.25).abs() < 0.01);
        assert!((level(250.0, tone) - 0.5).abs() < 0.01);
        assert!((level(5000.0, tone) - 1.0).abs() < 0.01);
    }
}
