//! Pixel budgets for downscaled previews.

/// The preview view is 194 by 100 points. Match its physical backing
/// resolution, without requesting multi-megapixel images on scaled screens.
#[derive(Clone, Copy)]
pub struct Resolution {
    width: usize,
    height: usize,
}

impl Resolution {
    /// Use a 1× to 2× backing scale for the preview area.
    pub fn for_display(scale: f64) -> Self {
        let factor = if scale.is_finite() {
            scale.clamp(1., 2.)
        } else {
            1.
        };
        Self {
            width: (194. * factor).ceil() as usize,
            height: (100. * factor).ceil() as usize,
        }
    }

    pub(super) fn accepts(self, width: usize, height: usize) -> bool {
        (1..=self.width).contains(&width) && (1..=self.height).contains(&height)
    }

    pub(super) fn fit(self, w: f64, h: f64) -> Option<(usize, usize)> {
        if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
            return None;
        }
        let scale = (self.width as f64 / w).min(self.height as f64 / h).min(1.0);
        Some((
            (w * scale).round().max(1.) as usize,
            (h * scale).round().max(1.) as usize,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_display_scale_and_window_without_upsampling() {
        let native = Resolution::for_display(1.);
        let retina = Resolution::for_display(2.);
        assert_eq!(native.fit(1920., 1080.), Some((178, 100)));
        assert_eq!(retina.fit(1920., 1080.), Some((356, 200)));
        assert_eq!(retina.fit(1080., 1920.), Some((113, 200)));
        assert_eq!(native.fit(120., 80.), Some((120, 80)));
        assert_eq!(native.fit(3500., 1000.), Some((194, 55)));
        assert_eq!(
            Resolution::for_display(5.).fit(3500., 1000.),
            Some((388, 111))
        );
        assert_eq!(
            Resolution::for_display(f64::NAN).fit(400., 400.),
            Some((100, 100))
        );
    }

    #[test]
    fn rejects_invalid_frames() {
        let native = Resolution::for_display(1.);
        for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(native.fit(value, 5.0), None);
            assert_eq!(native.fit(5.0, value), None);
        }
    }

    #[test]
    fn rejects_empty_or_oversized_captures() {
        let retina = Resolution::for_display(2.);
        assert!(retina.accepts(388, 200));
        assert!(retina.accepts(1, 1));
        for (width, height) in [(0, 100), (100, 0), (389, 200), (388, 201)] {
            assert!(!retina.accepts(width, height));
        }
    }
}
