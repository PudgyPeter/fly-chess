//! The fly: fixed FlyWire wiring run as a rate network, read out by a small trainable decoder.
use rayon::prelude::*;

pub const LANES: usize = 16;
pub const FEATURES: usize = 769;
const STEPS: usize = 10;
const LR: f32 = 0.002; // faster rates made the fly worse on the exam (see `--study`)
type Lane = [f32; LANES];

static DATA: &[u8] = include_bytes!("../data/fly.bin");

pub struct Brain {
    n: usize,
    indptr: Vec<u32>,
    col: Vec<u32>,
    weight: Vec<f32>,
    sensors: Vec<(u32, u32, f32)>, // neuron, board feature, strength
    out: Vec<u32>,
    pub show: Vec<u32>,
    pub dots: Vec<[f32; 2]>,
    mu: Vec<f32>,
    sd: Vec<f32>,
    original: Vec<f32>,
    pub original_b: f32,
}

/// What the learner can change.
#[derive(Clone)]
pub struct Decoder {
    pub w: Vec<f32>,
    pub b: f32,
    pub learned: u64,
    pub games: u64,
}

struct Reader(&'static [u8]);
impl Reader {
    fn u(&mut self, n: usize) -> Vec<u32> {
        let (a, rest) = self.0.split_at(n * 4);
        self.0 = rest;
        a.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
    }
    fn f(&mut self, n: usize) -> Vec<f32> {
        self.u(n).into_iter().map(f32::from_bits).collect()
    }
}

impl Brain {
    pub fn load() -> Brain {
        let mut r = Reader(DATA);
        let h = r.u(5);
        let (n, nnz, ns, nout, nshow) = (h[0] as usize, h[1] as usize, h[2] as usize, h[3] as usize, h[4] as usize);
        let indptr = r.u(n + 1);
        let col = r.u(nnz);
        let weight = r.f(nnz);
        let (rows, feats) = (r.u(ns), r.u(ns));
        let strength = r.f(ns);
        let out = r.u(nout);
        let show = r.u(nshow);
        let dots = r.f(nshow * 2).chunks(2).map(|c| [c[0], c[1]]).collect();
        let original = r.f(nout);
        let mu = r.f(nout);
        let sd = r.f(nout);
        let original_b = r.f(1)[0];
        let sensors = (0..ns).map(|i| (rows[i], feats[i], strength[i])).collect();
        Brain { n, indptr, col, weight, sensors, out, show, dots, mu, sd, original, original_b }
    }

    pub fn fresh_decoder(&self) -> Decoder {
        Decoder { w: self.original.clone(), b: self.original_b, learned: 0, games: 0 }
    }

    pub fn outputs(&self) -> usize {
        self.out.len()
    }

    /// Runs the network on each position. Returns the standardised output-neuron activity
    /// of every position, and the activity of the displayed neurons.
    pub fn read(&self, boards: &[[f32; FEATURES]]) -> (Vec<Vec<f32>>, Vec<Vec<f32>>) {
        let (mut z, mut shown) = (Vec::new(), Vec::new());
        for chunk in boards.chunks(LANES) {
            let mut input = vec![[0.0f32; LANES]; self.n];
            for &(neuron, feature, s) in &self.sensors {
                for (k, board) in chunk.iter().enumerate() {
                    input[neuron as usize][k] += s * board[feature as usize];
                }
            }
            let mut x = vec![[0.0f32; LANES]; self.n];
            let mut next = x.clone();
            for _ in 0..STEPS {
                next.par_chunks_mut(2048).enumerate().for_each(|(i, block)| self.step(i * 2048, block, &x, &input));
                std::mem::swap(&mut x, &mut next);
            }
            for k in 0..chunk.len() {
                z.push(
                    self.out
                        .iter()
                        .enumerate()
                        .map(|(j, &o)| if self.sd[j] > 0.0 { (x[o as usize][k] - self.mu[j]) / self.sd[j] } else { 0.0 })
                        .collect(),
                );
                shown.push(self.show.iter().map(|&s| x[s as usize][k]).collect());
            }
        }
        (z, shown)
    }

    fn step(&self, first: usize, block: &mut [Lane], x: &[Lane], input: &[Lane]) {
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: the required CPU features were just detected.
            return unsafe { self.step_avx2(first, block, x, input) };
        }
        self.step_plain(first, block, x, input)
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    unsafe fn step_avx2(&self, first: usize, block: &mut [Lane], x: &[Lane], input: &[Lane]) {
        self.step_plain(first, block, x, input)
    }

    #[inline(always)]
    fn step_plain(&self, first: usize, block: &mut [Lane], x: &[Lane], input: &[Lane]) {
        for (offset, target) in block.iter_mut().enumerate() {
            let row = first + offset;
            let mut h = input[row];
            let edges = self.indptr[row] as usize..self.indptr[row + 1] as usize;
            for (&c, &w) in self.col[edges.clone()].iter().zip(&self.weight[edges]) {
                let source = &x[c as usize];
                for k in 0..LANES {
                    h[k] += w * source[k];
                }
            }
            for k in 0..LANES {
                // rectified tanh (Pade approximation, accurate to about 1e-4), then a leaky update
                let v = h[k].max(0.0).min(4.97);
                let q = v * v;
                let t = v * (135135.0 + q * (17325.0 + q * (378.0 + q))) / (135135.0 + q * (62370.0 + q * (3150.0 + q * 28.0)));
                // leaky update from the previous step
                target[k] = 0.5 * x[row][k] + 0.5 * t.min(1.0);
            }
        }
    }
}

impl Decoder {
    pub fn value(&self, z: &[f32]) -> f32 {
        self.w.iter().zip(z).map(|(w, z)| w * z).sum::<f32>() + self.b
    }

    /// Compare the candidate moves with each other and nudge towards the teacher's preferences.
    pub fn learn(&mut self, z: &[Vec<f32>], targets: &[f32]) {
        let n = z.len() as f32;
        let mean_t = targets.iter().sum::<f32>() / n;
        let mut mean_z = vec![0.0f32; self.w.len()];
        for row in z {
            mean_z.iter_mut().zip(row).for_each(|(m, v)| *m += v / n);
        }
        for (row, &t) in z.iter().zip(targets) {
            let c: Vec<f32> = row.iter().zip(&mean_z).map(|(a, b)| a - b).collect();
            let prediction: f32 = self.w.iter().zip(&c).map(|(w, z)| w * z).sum();
            let step = LR * (t - mean_t - prediction) / (c.iter().map(|v| v * v).sum::<f32>() + 10.0);
            self.w.iter_mut().zip(&c).for_each(|(w, z)| *w += step * z);
        }
        self.learned += z.len() as u64;
    }
}
