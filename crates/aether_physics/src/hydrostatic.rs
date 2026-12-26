//! Narrow Blender-style hydrostatic average-acceleration feedback.
//!
//! Callers run [`HydrostaticAcceleration::update`] immediately after the
//! velocity/collision update and before the next force evaluation. Positive
//! density enables feedback; this is not a full cloth solver and does not derive
//! acceleration from positions.

use aether_math::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct HydrostaticAcceleration {
    average: Vec3,
}

impl Default for HydrostaticAcceleration {
    fn default() -> Self {
        Self {
            average: Vec3::new(0.0, 0.0, 0.0),
        }
    }
}

impl HydrostaticAcceleration {
    pub fn current(&self) -> Vec3 {
        self.average
    }

    pub fn update(
        &mut self,
        pressure_enabled: bool,
        density: f64,
        dt: f64,
        old_vel: &[Vec3],
        new_vel: &[Vec3],
    ) -> Result<(), &'static str> {
        if !density.is_finite() {
            return Err("density must be finite");
        }
        if !dt.is_finite() || dt <= 0.0 {
            return Err("dt must be finite and positive");
        }
        if old_vel.is_empty() || old_vel.len() != new_vel.len() {
            return Err("velocity slices must be nonempty and have equal lengths");
        }
        if old_vel.iter().chain(new_vel.iter()).any(|v| !finite(v)) {
            return Err("velocities must be finite");
        }

        if !pressure_enabled || density <= 0.0 {
            self.average = Vec3::new(0.0, 0.0, 0.0);
            return Ok(());
        }

        let mut sum = [0.0; 3];
        for (old, new) in old_vel.iter().zip(new_vel.iter()) {
            let delta = [new.x - old.x, new.y - old.y, new.z - old.z];
            for axis in 0..3 {
                if !delta[axis].is_finite() {
                    return Err("velocity difference overflow");
                }
                sum[axis] += delta[axis];
                if !sum[axis].is_finite() {
                    return Err("velocity sum overflow");
                }
            }
        }

        let n = old_vel.len() as f64;
        let mean = [sum[0] / dt / n, sum[1] / dt / n, sum[2] / dt / n];
        if mean.iter().any(|v| !v.is_finite()) {
            return Err("mean acceleration overflow");
        }

        let old_weight = 0.25_f64.powf(dt);
        if !old_weight.is_finite() {
            return Err("smoothing weight overflow");
        }
        let new_weight = 1.0 - old_weight;
        let old_average = [self.average.x, self.average.y, self.average.z];
        let mut average = [0.0; 3];
        for axis in 0..3 {
            average[axis] = mean[axis] * new_weight + old_average[axis] * old_weight;
            if !average[axis].is_finite() {
                return Err("average acceleration overflow");
            }
        }

        self.average = Vec3::new(average[0], average[1], average[2]);
        Ok(())
    }
}

fn finite(v: &Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

#[cfg(test)]
mod tests {
    use super::HydrostaticAcceleration;
    use aether_math::Vec3;

    fn velocities() -> ([Vec3; 2], [Vec3; 2]) {
        (
            [Vec3::new(0.0, 0.0, 0.0); 2],
            [Vec3::new(2.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0)],
        )
    }

    #[test]
    fn smoothing_dt_one_and_half() {
        let (old, new) = velocities();
        let mut state = HydrostaticAcceleration::default();
        state.update(true, 1.0, 1.0, &old, &new).unwrap();
        assert!((state.current().x - 2.25).abs() < 1e-12);
        state.update(true, 1.0, 0.5, &old, &new).unwrap();
        assert!((state.current().x - 4.125).abs() < 1e-12);
    }

    #[test]
    fn nonpositive_density_resets() {
        let (old, new) = velocities();
        let mut state = HydrostaticAcceleration::default();
        state.update(true, 1.0, 1.0, &old, &new).unwrap();
        state.update(true, -0.01, 1.0, &old, &new).unwrap();
        let current = state.current();
        assert_eq!((current.x, current.y, current.z), (0.0, 0.0, 0.0));
    }

    #[test]
    fn bad_length_does_not_mutate() {
        let (old, new) = velocities();
        let mut state = HydrostaticAcceleration::default();
        state.update(true, 1.0, 1.0, &old, &new).unwrap();
        let before = state.current();
        assert!(state.update(true, 1.0, 1.0, &old, &new[..1]).is_err());
        let after = state.current();
        assert_eq!(
            (after.x, after.y, after.z),
            (before.x, before.y, before.z)
        );
    }
}
