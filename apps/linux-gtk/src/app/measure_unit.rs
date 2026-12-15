//! The unit on-screen lengths are shown in: rulers, the pointer readout, the
//! page size and the grid fields (issue #853), and the measurement, spacing
//! and Edit PDF size readouts (issue #855). Pure. Only what is shown
//! changes: stored lengths keep millimetres or points, so a remembered value
//! means the same thing in every unit.

use super::rulers::POINTS_PER_MM;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MeasureUnit {
    #[default]
    Mm,
    Cm,
    In,
    Pt,
}

/// Where a ruler writes a number, and how many ticks lie between two numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RulerStep {
    pub(crate) major: f64,
    pub(crate) divisions: i64,
}

/// The fewest logical pixels between two ruler numbers.
const LABEL_ROOM_PX: f64 = 48.0;

impl MeasureUnit {
    pub(crate) const ALL: [Self; 4] = [Self::Mm, Self::Cm, Self::In, Self::Pt];

    /// The symbol after a number, and the name in the session-state file.
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::In => "in",
            Self::Pt => "pt",
        }
    }

    /// The unit a symbol names; `None` for anything else.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.symbol() == text)
    }

    /// The radio button's message.
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Mm => "editor-unit-mm",
            Self::Cm => "editor-unit-cm",
            Self::In => "editor-unit-in",
            Self::Pt => "editor-unit-pt",
        }
    }

    pub(crate) fn points_per_unit(self) -> f64 {
        match self {
            Self::Mm => POINTS_PER_MM,
            Self::Cm => 10.0 * POINTS_PER_MM,
            Self::In => 72.0,
            Self::Pt => 1.0,
        }
    }

    /// `points` in this unit.
    pub(crate) fn of_points(self, points: f64) -> f64 {
        points / self.points_per_unit()
    }

    pub(crate) fn to_points(self, value: f64) -> f64 {
        value * self.points_per_unit()
    }

    /// `mm` millimetres in this unit.
    pub(crate) fn of_mm(self, mm: f64) -> f64 {
        self.of_points(mm * POINTS_PER_MM)
    }

    pub(crate) fn to_mm(self, value: f64) -> f64 {
        self.to_points(value) / POINTS_PER_MM
    }

    /// The live pointer readout: about a tenth of a millimetre or finer.
    pub(crate) fn coordinate_decimals(self) -> usize {
        match self {
            Self::Mm | Self::Pt => 1,
            Self::Cm | Self::In => 2,
        }
    }

    /// The symbol after an area.
    pub(crate) fn area_symbol(self) -> &'static str {
        match self {
            Self::Mm => "mm²",
            Self::Cm => "cm²",
            Self::In => "in²",
            Self::Pt => "pt²",
        }
    }

    /// Areas: a tenth of a square millimetre, as before units could be
    /// chosen; a hundredth of the larger units; whole square points.
    pub(crate) fn area_decimals(self) -> usize {
        match self {
            Self::Mm => 1,
            Self::Cm | Self::In => 2,
            Self::Pt => 0,
        }
    }

    /// The page size: whole millimetres, as before units could be chosen.
    pub(crate) fn size_decimals(self) -> usize {
        match self {
            Self::Mm | Self::Pt => 0,
            Self::Cm => 1,
            Self::In => 2,
        }
    }

    /// The grid fields: whole millimetres, as before units could be chosen.
    pub(crate) fn input_digits(self) -> u32 {
        match self {
            Self::Mm | Self::Pt => 0,
            Self::Cm => 1,
            Self::In => 2,
        }
    }

    /// A step with room for its numbers: 1/2/5 decades, and halves down to a
    /// quarter for inches, which are divided in eighths below two inches.
    pub(crate) fn ruler_step(self, pixels_per_unit: f64) -> RulerStep {
        let (floor, candidates): (f64, &[f64]) = match self {
            Self::In => (0.25, &[0.25, 0.5, 1.0]),
            Self::Cm => (0.1, &[]),
            Self::Mm | Self::Pt => (1.0, &[]),
        };
        let minimum = (LABEL_ROOM_PX / pixels_per_unit).max(floor);
        let major = candidates
            .iter()
            .copied()
            .find(|step| *step >= minimum)
            .unwrap_or_else(|| {
                let decade = 10.0_f64.powf(minimum.log10().floor());
                [1.0, 2.0, 5.0, 10.0]
                    .into_iter()
                    .map(|factor| factor * decade)
                    .find(|step| *step >= minimum * (1.0 - 1e-9))
                    .unwrap_or(minimum)
            });
        let divisions = if self == Self::In && major <= 1.0 {
            8
        } else {
            10
        };
        RulerStep { major, divisions }
    }
}

/// The fewest decimals (at most three) that write `value` exactly.
pub(crate) fn label_decimals(value: f64) -> usize {
    (0..3)
        .find(|decimals| {
            let scaled = value * 10_f64.powi(*decimals as i32);
            (scaled - scaled.round()).abs() < 1e-6
        })
        .unwrap_or(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_round_trip_through_points_and_millimetres() {
        for unit in MeasureUnit::ALL {
            for value in [0.0, 0.25, 1.0, 12.7, 210.0] {
                assert!((unit.of_points(unit.to_points(value)) - value).abs() < 1e-9);
                assert!((unit.of_mm(unit.to_mm(value)) - value).abs() < 1e-9);
            }
        }
        assert!((MeasureUnit::In.to_mm(1.0) - 25.4).abs() < 1e-9);
        assert!((MeasureUnit::Cm.of_mm(25.4) - 2.54).abs() < 1e-9);
        assert!((MeasureUnit::Pt.of_mm(25.4) - 72.0).abs() < 1e-9);
        assert!((MeasureUnit::Mm.of_points(72.0) - 25.4).abs() < 1e-9);
    }

    #[test]
    fn a_symbol_reads_back_and_anything_else_is_none() {
        for unit in MeasureUnit::ALL {
            assert_eq!(MeasureUnit::parse(unit.symbol()), Some(unit));
        }
        assert_eq!(MeasureUnit::default(), MeasureUnit::Mm);
        for text in ["", "MM", "inch", "px", " mm"] {
            assert_eq!(MeasureUnit::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn millimetre_steps_are_the_ones_the_ruler_always_used() {
        for (factor, expected) in [(0.1, 200.0), (1.0, 20.0), (2.0, 10.0), (8.0, 5.0)] {
            let step = MeasureUnit::Mm.ruler_step(factor * POINTS_PER_MM);
            assert_eq!(
                step,
                RulerStep {
                    major: expected,
                    divisions: 10
                }
            );
        }
        assert_eq!(MeasureUnit::Mm.ruler_step(1_000.0).major, 1.0);
    }

    #[test]
    fn each_unit_picks_a_readable_step_for_the_zoom() {
        let step = |unit: MeasureUnit, zoom: f64| {
            let step = unit.ruler_step(zoom * unit.points_per_unit());
            (step.major, step.divisions)
        };
        assert_eq!(step(MeasureUnit::Cm, 1.0), (2.0, 10));
        assert_eq!(step(MeasureUnit::Cm, 4.0), (0.5, 10));
        assert_eq!(step(MeasureUnit::Cm, 20.0), (0.1, 10));
        assert_eq!(step(MeasureUnit::In, 1.0), (1.0, 8));
        assert_eq!(step(MeasureUnit::In, 2.0), (0.5, 8));
        assert_eq!(step(MeasureUnit::In, 8.0), (0.25, 8));
        assert_eq!(step(MeasureUnit::In, 0.5), (2.0, 10));
        assert_eq!(step(MeasureUnit::In, 0.1), (10.0, 10));
        assert_eq!(step(MeasureUnit::Pt, 1.0), (50.0, 10));
        assert_eq!(step(MeasureUnit::Pt, 4.0), (20.0, 10));
        assert_eq!(step(MeasureUnit::Pt, 100.0), (1.0, 10));
    }

    #[test]
    fn precision_suits_each_unit() {
        let digits = |unit: MeasureUnit| {
            (
                unit.coordinate_decimals(),
                unit.size_decimals(),
                unit.input_digits(),
            )
        };
        assert_eq!(digits(MeasureUnit::Mm), (1, 0, 0));
        assert_eq!(digits(MeasureUnit::Cm), (2, 1, 1));
        assert_eq!(digits(MeasureUnit::In), (2, 2, 2));
        assert_eq!(digits(MeasureUnit::Pt), (1, 0, 0));
        assert_eq!(label_decimals(20.0), 0);
        assert_eq!(label_decimals(0.5), 1);
        assert_eq!(label_decimals(1.25), 2);
        assert_eq!(label_decimals(0.3), 1);
    }

    /// Issue #855: areas read in the squared unit.
    #[test]
    fn areas_use_the_squared_unit_at_a_readable_precision() {
        let area = |unit: MeasureUnit| (unit.area_symbol(), unit.area_decimals());
        assert_eq!(area(MeasureUnit::Mm), ("mm²", 1));
        assert_eq!(area(MeasureUnit::Cm), ("cm²", 2));
        assert_eq!(area(MeasureUnit::In), ("in²", 2));
        assert_eq!(area(MeasureUnit::Pt), ("pt²", 0));
    }
}
