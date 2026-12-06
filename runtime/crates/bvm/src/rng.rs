//! BYOND's random number generator: MT19937 seeded with `init_genrand(seed)`, one 32-bit draw per
//! `rand()`/`prob()`/`pick()` step. Verified against DreamDaemon 516.1687 (`rng_*`, `rand_*` snippets):
//! `rand()` is `draw / 2^32` in single precision, `rand(a, b)` is `floor(unit * (b - a + 1)) + a`
//! (single precision, arguments truncated to integers), `prob(p)` is `unit * 100 < p`, and a
//! constant-weight `pick(...)` compares the low 16 bits of a draw against cumulative thresholds.

const N: usize = 624;
const M: usize = 397;

#[derive(Clone)]
pub(crate) struct Mt {
    state: Box<[u32; N]>,
    index: usize,
}

impl Mt {
    pub(crate) fn new(seed: u32) -> Mt {
        let mut state = Box::new([0u32; N]);
        state[0] = seed;
        for i in 1..N {
            state[i] = 1812433253u32.wrapping_mul(state[i - 1] ^ (state[i - 1] >> 30)).wrapping_add(i as u32);
        }
        Mt { state, index: N }
    }

    pub(crate) fn next_u32(&mut self) -> u32 {
        if self.index >= N {
            for k in 0..N {
                let y = (self.state[k] & 0x8000_0000) | (self.state[(k + 1) % N] & 0x7fff_ffff);
                let mut v = self.state[(k + M) % N] ^ (y >> 1);
                if y & 1 != 0 {
                    v ^= 0x9908_b0df;
                }
                self.state[k] = v;
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^= y >> 18;
        y
    }
}

/// The seed `rand_seed(x)` uses: the number truncated to a saturating 32-bit integer (text and null are 0).
pub(crate) fn seed_of(n: f32) -> u32 {
    (if n.is_nan() { 0 } else { n as i32 }) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_sequence() {
        // init_genrand(1): first outputs of the reference MT19937.
        let mut m = Mt::new(1);
        assert_eq!(m.next_u32(), 1791095845);
        assert_eq!(m.next_u32(), 4282876139);
        assert_eq!(m.next_u32(), 3093770124);
    }

    #[test]
    fn seeds_saturate() {
        assert_eq!(seed_of(4294967297.0), 2147483647);
        assert_eq!(seed_of(-1.0), 0xffff_ffff);
        assert_eq!(seed_of(1.9), 1);
    }
}
