//! Made-up values from a fixed seed.

/// SplitMix64: small, fast and good enough for made-up data.
pub(super) struct Rng(pub(super) u64);

impl Rng {
    pub(super) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);

        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);

        z ^ (z >> 31)
    }

    /// In [0, 1).
    pub(super) fn random(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub(super) fn chance(&mut self, p: f64) -> bool {
        self.random() < p
    }

    pub(super) fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }

    /// In [a, b].
    pub(super) fn int(&mut self, a: i64, b: i64) -> i64 {
        a + (self.next() % (b - a + 1) as u64) as i64
    }

    pub(super) fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.next() as usize % xs.len()]
    }

    pub(super) fn hash(&mut self) -> String {
        format!("{:016x}{:016x}{:08x}", self.next(), self.next(), self.next() as u32)
    }
}

/// A run-to-run spread like the real TypeScript report's, to 6 decimals.
pub(super) fn spread(rng: &mut Rng) -> f64 {
    (rng.uniform(0.0, 4e-6) * 1e6).round() / 1e6
}

/// Moves `v` by -2% to +2.5% a tenth of the time, as instruction counts move in steps.
pub(super) fn drift(rng: &mut Rng, v: i64) -> i64 {
    if rng.chance(0.1) { 10.max((v as f64 * rng.uniform(0.98, 1.025)) as i64) } else { v }
}
