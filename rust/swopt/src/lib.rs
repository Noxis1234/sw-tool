//! Suchkern des Runen-Optimizers (Rust-Fassung von `swOptTask` aus Main.dc.html).
//!
//! Rechnet exakt wie die JavaScript-Fassung (gleiche Reihenfolge der Rechenschritte,
//! gleiche Sortierungen), damit beide Kerne dieselben Ergebnisse liefern.
//! Ein- und Ausgabe als JSON-Text; Runen werden als [Slot, Index in der Kandidatenliste] zurückgegeben.

#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
pub mod gpu;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::cell::Cell;
use std::hash::{BuildHasherDefault, Hasher};

/// schneller Hash für Zahlen-Schlüssel (statt SipHash)
#[derive(Default)]
struct Fx(u64);
impl Hasher for Fx {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, b: &[u8]) { for &x in b { self.0 = (self.0.rotate_left(5) ^ x as u64).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95); } }
    fn write_u64(&mut self, x: u64) {
        // splitmix64: mischt alle Bits (Float-Schlüssel haben viele Null-Bits am Ende)
        let mut z = (self.0 ^ x).wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        self.0 = z ^ (z >> 31);
    }
}
type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<Fx>>;

// ---------- Zeit und Zwischenstand (im Browser von JavaScript geliefert) ----------
#[cfg(target_arch = "wasm32")]
mod host {
    #[link(wasm_import_module = "env")]
    extern "C" {
        fn sw_now() -> f64;
        fn sw_prog(p: *const u8, n: usize);
    }
    pub fn now() -> f64 { unsafe { sw_now() } }
    pub fn prog(s: &str) { unsafe { sw_prog(s.as_ptr(), s.len()) } }
}
#[cfg(not(target_arch = "wasm32"))]
mod host {
    use std::cell::RefCell;
    pub fn now() -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
    }
    thread_local! { static PROG: RefCell<Option<Box<dyn Fn(&str)>>> = RefCell::new(None); }
    pub fn set_prog(cb: Option<Box<dyn Fn(&str)>>) { PROG.with(|p| *p.borrow_mut() = cb); }
    pub fn prog(s: &str) { PROG.with(|p| { if let Some(cb) = p.borrow().as_ref() { cb(s); } }); }
}
/// Nativ (nicht WebAssembly): Zwischenstand-Rückruf für den Thread setzen, der gleich `run` aufruft
#[cfg(not(target_arch = "wasm32"))]
pub fn set_prog(cb: Option<Box<dyn Fn(&str)>>) { host::set_prog(cb); }
/// Abbruch von außen (nativ): wird in der Suche zusammen mit der Zeitgrenze geprüft
pub static ABORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// ---------- Hilfen mit JavaScript-Verhalten ----------
fn num(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN, // undefined
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => match s.as_str() {
            "Inf" => f64::INFINITY,
            "-Inf" => f64::NEG_INFINITY,
            "NaN" => f64::NAN,
            x => x.trim().parse::<f64>().unwrap_or(f64::NAN),
        },
        Some(_) => f64::NAN,
    }
}
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => { let x = n.as_f64().unwrap_or(f64::NAN); x != 0.0 && !x.is_nan() }
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn arr8(v: Option<&Value>) -> [f64; 8] {
    let mut o = [f64::NAN; 8];
    if let Some(Value::Array(a)) = v { for j in 0..8 { o[j] = num(a.get(j)); } }
    o
}
/// Math.max/Math.min wie in JavaScript (NaN setzt sich durch)
fn jmax(a: f64, b: f64) -> f64 { if a.is_nan() || b.is_nan() { f64::NAN } else if a > b { a } else { b } }
fn jmin(a: f64, b: f64) -> f64 { if a.is_nan() || b.is_nan() { f64::NAN } else if a < b { a } else { b } }
/// Vergleich wie `x || y` in einer Sortierfunktion: 0 oder NaN -> zweites Kriterium
fn jcmp(diff: f64) -> Option<std::cmp::Ordering> {
    if diff == 0.0 || diff.is_nan() { None } else if diff < 0.0 { Some(std::cmp::Ordering::Less) } else { Some(std::cmp::Ordering::Greater) }
}

// ---------- Schaden / Effektivwerte ----------
struct Dmg { b: [f64; 4], bf: [f64; 4], a: [f64; 4], m: f64, c0: f64, ch: f64, cd: f64, cs: f64, fixed: bool, xd: f64, dp: f64, crit: bool, cdb: f64, cdo: f64, skups: f64, k: f64, hits: f64, modf: f64, need: f64 }
fn a4(v: Option<&Value>) -> [f64; 4] { let mut o = [f64::NAN; 4]; if let Some(Value::Array(a)) = v { for j in 0..4 { o[j] = num(a.get(j)); } } o }
impl Dmg {
    fn from(v: &Value) -> Dmg {
        let g = |k: &str| num(v.get(k));
        Dmg { b: a4(v.get("b")), bf: a4(v.get("bf")), a: a4(v.get("a")), m: g("m"), c0: g("c0"), ch: g("cH"), cd: g("cD"), cs: g("cS"), fixed: truthy(v.get("fixed")), xd: g("xd"), dp: g("dp"), crit: truthy(v.get("crit")), cdb: g("cdB"), cdo: g("cdO"), skups: g("skUps"), k: g("k"), hits: g("hits"), modf: g("modF"), need: g("need") }
    }
    fn dmg(&self, base: &[f64; 8], t: &[f64; 8]) -> f64 {
        let mut e = [0.0; 4];
        for j in 0..4 { e[j] = (t[j] + base[j] * self.b[j] / 100.0) * (1.0 + self.bf[j] / 100.0); }
        let bv = e[1] * self.m + self.c0 + self.ch * e[0] + self.cd * e[2] + self.cs * e[3];
        let hit = if self.fixed { bv * self.xd * self.dp } else {
            bv * self.xd * (1.0 + ((if self.crit { t[5] + self.cdb + self.cdo } else { 0.0 }) + self.skups) / 100.0) * self.k
        };
        (hit + self.a[0] * e[0] + self.a[1] * e[1] + self.a[2] * e[2] + self.a[3] * e[3]) * self.hits * self.modf
    }
}
fn sw_eff(t: &[f64; 8], crx: f64, w: &[f64; 6]) -> [f64; 2] {
    let d = (w[0] * t[0] + w[1] * t[1] + w[2] * t[2] + w[3] * t[3] + (w[4] * t[0] + w[5] * t[1]) * t[3]) * (1.0 + jmin(100.0, jmax(0.0, t[4] + crx)) / 100.0 * t[5] / 100.0);
    [d, t[0] * (1142.0 + 3.572 * t[2]) / 1000.0]
}
struct Em { d: f64, h: f64, dx: f64, hx: f64, cr: f64, w: [f64; 6] }
struct Rel { mj: f64, mp: f64, base_mode: bool, src: f64, x: f64, pct: f64, tgt: f64 }

// ---------- Ergebnisse ----------
type Runes = [(u8, u32); 6];
#[derive(Clone)]
struct Top { sc: f64, t: [f64; 8], runes: Runes }
#[derive(Clone)]
struct Ext { sc: f64, t: [f64; 8], runes: Runes, q: Option<f64> }
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
/// Aufgabe für die Karte: eine Belegung der ersten vier Slots
#[derive(Clone, Copy)]
struct Task { cur: [f64; 8], pk: [usize; 4], qs: f64 }
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
struct GS {
    job: gpu::Job, uni: gpu::Uni, ofs: [f64; 8], slack: [f64; ND + 1],
    sets: [Vec<usize>; 2], order: Vec<(usize, i32, Option<(i32, usize, f64)>)>, acts: FxMap<u64, usize>, sig: FxMap<u64, u32>, ixk: FxMap<u64, u32>, tab: Vec<u32>, inf: Vec<f32>, sis: Vec<([f64; 8], usize)>, amax: f64,
    pv: Vec<f32>, tk: Vec<Task>, fl: std::collections::VecDeque<(gpu::Flight, Vec<f32>, Vec<Task>)>,
    pmax: usize, target: usize, seen: usize,
    only: bool,   // nur zum Testen (SWOPT_GPU_ONLY): auf die Karte warten statt mitzurechnen
    off: bool,    // Karte ausgefallen oder Tabelle voll: die CPU rechnet allein weiter
}
struct Group { n: u64, top: Vec<Box<Top>>, ext: [Option<Box<Ext>>; 9] }
struct SetInfo { add: [f64; 8], add_l: f64, broken: bool, act: String, gi: Cell<usize> }

/// höchster Set-Bonus für 6 freie Runen (mit Immateriell höchstens großzügiger)
fn set_root(spa: &[i32], val: &[f64]) -> f64 {
    let mut fk = [0.0f64; 7];
    for c in 1..=6usize { fk[c] = fk[c - 1]; for q in 0..val.len() { let p = spa[q] as usize; if val[q] > 0.0 && p > 0 && p <= c { let g = fk[c - p] + val[q]; if g > fk[c] { fk[c] = g; } } } }
    fk[6]
}
#[allow(clippy::too_many_arguments)]
fn make_duals(w: &[f64; 8], w0: f64, fix: &[f64; 8], mins: &[f64; 8], maxs: &[f64; 8], cr_cap: f64, n: &[usize], v: &[Vec<f64>], cn: &[usize], ca: &[Vec<usize>], cb: &[Vec<usize>], spa: &[i32], sja: &[Vec<f64>], em: Option<&Em>) -> Vec<Dual> {
    // Bedingungen: (Wert, Vorzeichen, Grenze, höchstes Gewicht)
    let mut cs: Vec<(usize, f64, f64, f64)> = Vec::new();
    for j in 0..8 {
        if mins[j] > 0.0 { cs.push((j, 1.0, mins[j], f64::INFINITY)); }
        if maxs[j] < 1e12 { cs.push((j, -1.0, maxs[j], f64::INFINITY)); }
    }
    if cr_cap.is_finite() && w[4] > 0.0 { cs.push((4, -1.0, cr_cap, w[4])); }
    // E-DMG-Mindestwert S × (1 + c × D) >= d als gerade Bedingungen (immer erfüllt, wenn E-DMG reicht):
    // AM-GM: S/S0 + M/M0 >= 2 mit S0 × M0 = d; c × D <= c × Dlo + D - Dlo (c <= 1, D >= Dlo) und c × D <= Dmax × c
    let mut gs: Vec<([f64; 8], f64)> = Vec::new();
    if let Some(e) = em { if e.d > 0.0 && w.iter().all(|x| *x >= 0.0) {
        let dlo = fix[5].max(0.0) / 100.0;
        let mut dmx = fix[5]; for d in 0..6 { let mut b = 0.0f64; for i in 0..n[d] { b = b.max(v[d][i * 8 + 5]); } dmx += b; }
        let dmx = (dmx + set_root(spa, &sja[5])) / 100.0;
        // „× SPD“: mit der höchsten erreichbaren SPD nach oben abgeschätzt, damit die gerade Bedingung gültig bleibt
        let mut smx = fix[3]; for d in 0..6 { let mut b = 0.0f64; for i in 0..n[d] { b = b.max(v[d][i * 8 + 3]); } smx += b; }
        let smx = (smx + set_root(spa, &sja[3])).min(maxs[3]);
        let ew = [e.w[0] + e.w[4] * smx, e.w[1] + e.w[5] * smx, e.w[2], e.w[3]];
        // Aus einem Raster (Verhältnis ATK : Krit) die zwei schärfsten Bedingungen nehmen
        let mut best: Vec<(f64, [f64; 8], f64)> = Vec::new();
        for m0 in [1.4f64, 1.6, 1.8, 2.0, 2.2, 2.4, 2.6, 2.8, 3.1] { for mix in [1.0f64, 0.7, 0.4, 0.0] {
            let mut h = [0.0f64; 8];
            for j in 0..4 { h[j] = ew[j] * m0 * m0 / e.d; }
            let kc = mix * dlo + (1.0 - mix) * dmx;
            h[4] = kc / 100.0; h[5] += mix / 100.0;
            let g = 2.0 * m0 - 1.0 + mix * dlo - kc * e.cr / 100.0;
            let mut u = 0.0; for j in 0..8 { u += h[j] * fix[j]; }
            for d in 0..6 { let mut b = f64::NEG_INFINITY; for i in 0..n[d] { let mut y = 0.0; for j in 0..8 { y += h[j] * v[d][i * 8 + j]; } if y > b { b = y; } } u += b; }
            let sl: Vec<f64> = (0..spa.len()).map(|q| { let mut s = 0.0; for j in 0..8 { s += h[j] * sja[j][q]; } if s > 0.0 { s } else { 0.0 } }).collect();
            best.push(((u + set_root(spa, &sl)) / g.max(1e-9), h, g));
        } }
        best.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        for b in best.into_iter().take(2) { gs.push((b.1, b.2)); }
    } }
    let nc = cs.len();
    if (cs.is_empty() && gs.is_empty()) || n.iter().any(|&x| x == 0) { return Vec::new(); }
    let ns = spa.len();
    let mk = |l: &[f64]| -> ([f64; 8], f64) { let mut x = *w; let mut c = w0; for (q, k) in cs.iter().enumerate() { x[k.0] += k.1 * l[q]; c -= k.1 * l[q] * k.2; } for (q, g) in gs.iter().enumerate() { let y = l[nc + q]; for j in 0..8 { x[j] += y * g.0[j]; } c -= y * g.1; } (x, c) };
    let sl = |x: &[f64; 8]| -> Vec<f64> { (0..ns).map(|q| { let mut s = 0.0; for j in 0..8 { s += x[j] * sja[j][q]; } if s > 0.0 { s } else { 0.0 } }).collect() };
    let root = |l: &[f64]| -> f64 {
        let (x, c) = mk(l);
        let mut s = c; for j in 0..8 { s += x[j] * fix[j]; }
        for d in 0..6 { let mut b = f64::NEG_INFINITY; for i in 0..n[d] { let o = i * 8; let mut y = 0.0; for j in 0..8 { y += x[j] * v[d][o + j]; } if y > b { b = y; } } s += b; }
        s + set_root(spa, &sl(&x))
    };
    // Gewichte suchen, die die Obergrenze am kleinsten machen (jede Wahl ist gültig, bessere schneiden nur mehr ab)
    let mut l = vec![0.0f64; nc + gs.len()];
    let r0 = root(&l);
    if !r0.is_finite() { return Vec::new(); }
    let build = |x: [f64; 8], c: f64, feas: bool| -> Dual {
        let mut b = c; for j in 0..8 { b += x[j] * fix[j]; }
        let (mut lv, mut cl, mut suf) = (Vec::new(), Vec::new(), [0.0f64; 7]);
        for d in 0..6 {
            let a: Vec<f64> = (0..n[d]).map(|i| { let mut y = 0.0; for j in 0..8 { y += x[j] * v[d][i * 8 + j]; } y }).collect();
            cl.push((0..cn[d]).map(|ci| a[ca[d][ci]..cb[d][ci]].iter().cloned().fold(f64::NEG_INFINITY, f64::max)).collect::<Vec<f64>>());
            lv.push(a);
        }
        for d in (0..6).rev() { suf[d] = suf[d + 1] + lv[d].iter().cloned().fold(f64::NEG_INFINITY, f64::max); }
        Dual { w: x, base: b, lv, cl, suf, sla: sl(&x), feas }
    };
    for _ in 0..3 {
        for q in 0..l.len() {
            let mut hi = if q >= nc { r0.abs().max(1e-6) * 8.0 } else if cs[q].3.is_finite() { cs[q].3 } else { let k = cs[q].2.abs().max(1.0); (r0.abs().max(1e-6)) * 8.0 / k };
            let mut lo = 0.0;
            for _ in 0..24 {
                let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                l[q] = a; let fa = root(&l); l[q] = b; let fb = root(&l);
                if fa <= fb { hi = b; } else { lo = a; }
            }
            l[q] = (lo + hi) / 2.0;
        }
    }
    let mut out = Vec::new();
    for f in [1.0, 0.5, 2.0] {
        let lf: Vec<f64> = l.iter().enumerate().map(|(q, x)| if q < nc { (x * f).min(cs[q].3) } else { x * f }).collect();
        if lf.iter().all(|x| *x < 1e-12) { break; }
        let (x, c) = mk(&lf);
        out.push(build(x, c, false));
        if out.len() >= 3 { break; }
    }
    // reine Machbarkeit: unter 0 kann der Zweig den E-DMG-Mindestwert sicher nicht mehr erreichen (auch ohne Bestleistung)
    for g in gs.iter() { out.push(build(g.0, -g.1, true)); }
    out
}
/// Zusätzliche Obergrenze: Bewertung ≤ w·t + c für jede Zusammenstellung, die alle Mindest-/Höchstwerte einhält.
/// (Mindest-/Höchstwerte und der Kritraten-Deckel gehen gewichtet mit ein. Dadurch fallen Zweige weg, die nur entweder gut oder
/// schnell genug sein können. Verworfen wird nur, was sicher unter der Bestleistung liegt.)
struct Dual { w: [f64; 8], base: f64, lv: Vec<Vec<f64>>, cl: Vec<Vec<f64>>, suf: [f64; 7], sla: Vec<f64>, feas: bool }
const ND: usize = 5;
struct Ctx {
    duals: Vec<Dual>, dcur: [f64; ND], dsb: [[f64; ND]; 6],
    base: [f64; 8], mins: [f64; 8], maxs: [f64; 8], fix: [f64; 8], w: [f64; 8], w0: f64, fix_l: f64, cr_cap: f64,
    lin: bool, gen: bool, cut_on: bool, focus_n: usize,
    sb: BTreeMap<i64, (f64, usize, bool, f64)>, two: Vec<i64>, nd: BTreeMap<i64, f64>,
    rl: Option<Rel>, dmg: Option<Dmg>, em: Option<Em>, em_ub: bool, sbe: [[f64; 8]; 6],
    s_ids: Vec<i64>, ns: usize, pr: Vec<f64>, j25: isize, nd_i: Vec<isize>, nd_v: Vec<f64>,
    spa: Vec<i32>, sla: Vec<f64>, sja: Vec<Vec<f64>>,
    ord: [usize; 6],
    n: Vec<usize>, v: Vec<Vec<f64>>, lv: Vec<Vec<f64>>, rr: Vec<Vec<(u8, u32, f64)>>,
    cn: Vec<usize>, ca: Vec<Vec<usize>>, cb: Vec<Vec<usize>>, cs: Vec<Vec<usize>>, cmx: Vec<Vec<f64>>, cl: Vec<Vec<f64>>,
    suf_max: Vec<[f64; 8]>, suf_min: Vec<[f64; 8]>, suf_l: [f64; 7], prod_after: [f64; 7],
    has_max: bool, min_j: Vec<usize>,
    cnt: Vec<i32>, cur: [f64; 8], cur_l: f64, key_d: [f64; 7], pk: [usize; 6],
    cache: FxMap<u64, Rc<SetInfo>>, gkeys: Vec<String>, gidx: HashMap<String, usize>, groups: Vec<Group>,
    checked: u64, matched: u64, covered: f64, timed_out: bool,
    keep: usize, topk: usize, thr: f64, fails: [u64; 11], deadline: f64,
    sbj: [[f64; 8]; 6], sba: [[f64; 8]; 6], sbl: [f64; 6], nodes_n: u64, last_prog: f64,
    no_broken_flag: bool,
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
    gpu: Option<Box<GS>>,
}

impl Ctx {
    fn pieces(&self, k: i64) -> i64 { if self.two.contains(&k) { 2 } else { 4 } }
    fn lin_of(&self, v: &[f64; 8]) -> f64 { let mut s = 0.0; for j in 0..8 { s += self.w[j] * v[j]; } s }

    fn set_b(&self, r: i32, arr: &[f64]) -> f64 {
        let mut fk = [0.0f64; 8];
        let mut cap = r + if self.j25 >= 0 { self.cnt[self.j25 as usize] } else { 0 };
        if cap > 6 { cap = 6; }
        let cap = cap.max(0) as usize;
        let mut b0 = 0.0;
        for q2 in 0..self.ns {
            let v = arr[q2];
            if !(v > 0.0) { continue; }
            let p = self.spa[q2] as f64;
            let have = self.cnt[q2] as f64;
            let fl = (have / p).floor();
            b0 += v * fl;
            let mut c = cap;
            while c >= 1 {
                let mut best = fk[c];
                for x in 1..=c {
                    let g = v * (((have + x as f64) / p).floor() - fl);
                    if g > 0.0 && fk[c - x] + g > best { best = fk[c - x] + g; }
                }
                fk[c] = best;
                c -= 1;
            }
        }
        b0 + fk[cap]
    }

    fn set_info(&self) -> SetInfo {
        let mut ec: BTreeMap<i64, i64> = BTreeMap::new();
        let mut jk: i64 = 0;
        for q in 0..self.ns { if self.cnt[q] > 0 { if self.s_ids[q] == 25 { jk = self.cnt[q] as i64; } else { ec.insert(self.s_ids[q], self.cnt[q] as i64); } } }
        if jk > 0 {
            struct C { k: i64, ms: i64, w: i32, b: i32 }
            let mut cs: Vec<C> = Vec::new();
            for (&k, &v) in ec.iter() {
                let pc = self.pieces(k);
                let ms = (pc - (v % pc)) % pc;
                if ms > 0 { cs.push(C { k, ms, w: if self.nd.get(&k).map_or(false, |x| *x != 0.0 && !x.is_nan()) { 1 } else { 0 }, b: if self.sb.contains_key(&k) { 1 } else { 0 } }); }
            }
            cs.sort_by(|a, b| (b.w - a.w).cmp(&0).then((a.ms - b.ms).cmp(&0)).then((b.b - a.b).cmp(&0)));
            for c in cs.iter() { if jk <= 0 { break; } if jk >= c.ms { *ec.get_mut(&c.k).unwrap() += c.ms; jk -= c.ms; } }
            if jk > 0 { ec.insert(25, jk); }
        }
        let mut add = [0.0f64; 8];
        for (&k, &v) in ec.iter() {
            if let Some(&(p, j, pct, val)) = self.sb.get(&k) {
                let times = (v as f64 / p).floor();
                if times > 0.0 { add[j] += (if pct { self.base[j] * val / 100.0 } else { val }) * times; }
            }
        }
        let mut broken = false;
        for (&k, &v) in ec.iter() { if v % self.pieces(k) != 0 { broken = true; } }
        let mut parts: Vec<String> = Vec::new();
        for (&k, &v) in ec.iter() { let pc = self.pieces(k); if v >= pc { parts.push(format!("{}x{}", k, v / pc)); } }
        parts.sort();
        let act = if parts.is_empty() { "kein Set-Bonus".to_string() } else { parts.join("+") };
        SetInfo { add_l: self.lin_of(&add), add, broken, act, gi: Cell::new(usize::MAX) }
    }

    fn rel_apply(&self, t: &mut [f64; 8]) {
        let rl = self.rl.as_ref().unwrap();
        if rl.mj >= 0.0 { let mj = rl.mj as usize; t[mj] += ((if rl.base_mode { self.base[mj] } else { t[mj] }) * rl.mp / 100.0).floor(); }
        if rl.src >= 0.0 && rl.x > 0.0 {
            let pcr = (t[rl.src as usize] / rl.x).floor() * rl.pct;
            let tg = rl.tgt as usize;
            t[tg] += (t[tg] * pcr / 100.0).floor();
        }
    }
    /// Kann dieser Zweig den Mindest-E-DMG/E-HP noch erreichen? t = Obergrenze je Wert
    #[inline(always)]
    fn em_ok(&self, t: &[f64; 8]) -> bool {
        match &self.em { Some(em) if self.em_ub => { let e = sw_eff(t, em.cr, &em.w); !(e[0] < em.d || e[1] < em.h) } _ => true }
    }
    fn score_of(&self, t: &[f64; 8], dv: f64) -> f64 {
        if let Some(d) = &self.dmg { if self.focus_n == 0 { return dv / d.need; } }
        let mut s = self.w0;
        for j in 0..8 { s += self.w[j] * t[j]; }
        if t[4] > self.cr_cap { s -= self.w[4] * (t[4] - self.cr_cap); }   // Kritrate über 100 % zählt nicht
        s
    }
    fn gen_ub(&self, rest: &[f64; 8], setv: &[f64; 8], mxv: Option<(&[f64], usize)>) -> f64 {
        let mut tu = [0.0; 8];
        for j in 0..8 { tu[j] = self.fix[j] + self.cur[j] + rest[j] + setv[j] + match mxv { Some((m, o)) => m[o + j], None => 0.0 }; }
        if self.rl.is_some() { self.rel_apply(&mut tu); }
        let dv = match &self.dmg { Some(d) => d.dmg(&self.base, &tu), None => 0.0 };
        self.score_of(&tu, dv)
    }
    fn up_thr(&mut self) {
        if self.groups.len() < self.topk { return; }
        let mut arr: Vec<f64> = self.groups.iter().filter_map(|g| g.top.first().map(|t| t.sc)).collect();   // auf dem GPU-Weg gibt es Gruppen (noch) ohne Treffer
        if arr.len() < self.topk { return; }
        arr.sort_by(|a, b| jcmp(b - a).unwrap_or(std::cmp::Ordering::Equal));
        if arr[self.topk - 1] > self.thr { self.thr = arr[self.topk - 1]; }
    }
    fn runes_at(&self, ii: usize) -> Runes {
        let mut rn: Runes = [(0, 0); 6];
        for d in 0..5 { let x = self.rr[d][self.pk[d]]; rn[self.ord[d]] = (x.0, x.1); }
        let x = self.rr[5][ii]; rn[self.ord[5]] = (x.0, x.1);
        rn
    }
    fn prog(&self) {
        let mut s = String::with_capacity(256);
        s.push_str(&format!("{{\"c\":{},\"m\":{},\"v\":{},\"f\":[", self.checked, self.matched, jn(self.covered)));
        for (i, f) in self.fails.iter().enumerate() { if i > 0 { s.push(','); } s.push_str(&f.to_string()); }
        s.push_str("],\"g\":[");
        for (i, k) in self.gkeys.iter().enumerate() { if i > 0 { s.push(','); } s.push_str(&js_str(k)); }
        s.push_str("],\"s\":[");
        let mut idx: Vec<usize> = (0..self.groups.len()).filter(|&i| !self.groups[i].top.is_empty()).collect();
        idx.sort_by(|&a, &b| jcmp(self.groups[b].top[0].sc - self.groups[a].top[0].sc).unwrap_or(std::cmp::Ordering::Equal));
        for (i, &gi) in idx.iter().take(self.topk).enumerate() {
            if i > 0 { s.push(','); }
            let g = &self.groups[gi];
            s.push_str(&format!("[{},{},[", js_str(&self.gkeys[gi]), g.n));
            if let Some(t) = g.top.first() { s.push_str(&top_json(t)); }
            s.push_str("]]");
        }
        s.push_str("]}");
        host::prog(&s);
    }

    fn group_of(&mut self, si: &SetInfo) -> usize {
        let mut gi = si.gi.get();
        if gi == usize::MAX {
            gi = match self.gidx.get(&si.act) {
                Some(&g) => g,
                None => {
                    let g = self.groups.len();
                    self.groups.push(Group { n: 0, top: Vec::new(), ext: Default::default() });
                    self.gkeys.push(si.act.clone());
                    self.gidx.insert(si.act.clone(), g);
                    g
                }
            };
            si.gi.set(gi);
        }
        gi
    }

}
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
impl Ctx {
    /// GPU-Weg: Vorspann (vier belegte Slots) vormerken. false = die CPU soll ihn selbst rechnen
    /// (Anlauf, Stichprobe für die Gründe ohne Treffer, oder die Karte ist noch voll beschäftigt).
    fn gpu_push(&mut self) -> bool {
        let mut gs = match self.gpu.take() { Some(g) => g, None => return false };
        gs.seen += 1;
        let r = if gs.off || self.timed_out || gs.seen <= GPU_WARM || (self.matched == 0 && gs.seen % 16 == 0) { false } else {
            if gs.tk.len() >= gs.target { self.gpu_pump(&mut gs); }
            if gs.off || gs.tk.len() >= gs.target { false } else { self.gpu_task(&mut gs) }
        };
        self.gpu = Some(gs);
        r
    }
    /// fertige Pakete abholen, volles Paket losschicken (höchstens zwei gleichzeitig unterwegs)
    fn gpu_pump(&mut self, gs: &mut Box<GS>) {
        while gs.fl.front().map_or(false, |f| gs.job.ready(&f.0)) || (gs.only && gs.fl.len() >= 2) { self.gpu_collect(gs); }
        if !gs.off && gs.fl.len() < 2 && !gs.tk.is_empty() {
            let (pv, tk) = (std::mem::take(&mut gs.pv), std::mem::take(&mut gs.tk));
            let f = self.gpu_submit(gs, &pv);
            gs.fl.push_back((f, pv, tk));
        }
    }
    /// Zeile der Set-Tabelle: welcher Bonus gilt zu den vier belegten Slots mit den Sets der letzten zwei (0 = nicht erlaubt)
    fn gpu_sig(&mut self, gs: &mut GS) -> Option<u32> {
        let k4 = self.key_d[4];
        if let Some(&x) = gs.sig.get(&k4.to_bits()) { return Some(x); }
        let ns = self.ns;
        let base = gs.tab.len();
        gs.tab.resize(base + ns * ns, 0);
        for &a in &gs.sets[0] {
            if a as isize == self.j25 && self.cnt[a] >= 1 { continue; }
            self.cnt[a] += 1;
            for &b in &gs.sets[1] {
                if b as isize == self.j25 && self.cnt[b] >= 1 { continue; }
                self.cnt[b] += 1;
                let mut miss = 0.0;
                for mi in 0..self.nd_i.len() { miss += jmax(0.0, self.nd_v[mi] - if self.nd_i[mi] >= 0 { self.cnt[self.nd_i[mi] as usize] as f64 } else { 0.0 }); }
                if self.j25 >= 0 { miss = jmax(0.0, miss - self.cnt[self.j25 as usize] as f64); }
                if !(miss > 0.0) {
                    let kb = (k4 * self.pr[a] * self.pr[b]).to_bits();
                    let ix = match gs.ixk.get(&kb) { Some(&x) => x, None => {
                        let (add, broken, gi) = self.set_quick(&gs.order, &mut gs.acts);
                        let ix = if self.no_broken_flag && broken { 0 } else {
                            let add_l = self.lin_of(&add);
                            for j in 0..8 { gs.inf.push(add[j] as f32); }
                            gs.inf.push(add_l as f32);
                            for k in 0..ND { gs.inf.push(self.duals.get(k).map_or(0.0, |u| { let mut x = 0.0; for j in 0..8 { x += u.w[j] * add[j]; } x }) as f32); }
                            gs.inf.push(gi as f32); gs.inf.push(0.0);
                            gs.sis.push((add, gi));
                            if add_l > gs.amax { gs.amax = add_l; }
                            gs.sis.len() as u32
                        };
                        gs.ixk.insert(kb, ix); ix
                    } };
                    gs.tab[base + a * ns + b] = ix;
                }
                self.cnt[b] -= 1;
            }
            self.cnt[a] -= 1;
        }
        if self.groups.len() > gpu::GMAX || gs.sis.len() >= 1 << 20 { return None; }
        let x = (base / (ns * ns)) as u32;
        gs.sig.insert(k4.to_bits(), x);
        Some(x)
    }
    /// wie `set_info` samt Gruppe, aber ohne Text je Zusammenstellung (gleiche Reihenfolge der Rechenschritte); mit Immateriell der volle Weg
    fn set_quick(&mut self, order: &[(usize, i32, Option<(i32, usize, f64)>)], acts: &mut FxMap<u64, usize>) -> ([f64; 8], bool, usize) {
        if self.j25 >= 0 && self.cnt[self.j25 as usize] > 0 { let x = self.set_info(); let gi = self.group_of(&x); return (x.add, x.broken, gi); }
        let (mut add, mut broken, mut act) = ([0.0f64; 8], false, 1.0f64);
        for &(q, pc, b) in order {
            let v = self.cnt[q];
            if v == 0 { continue; }
            if let Some((p, j, val)) = b { if v >= p { add[j] += val * (v / p) as f64; } }
            if v % pc != 0 { broken = true; }
            for _ in 0..v / pc { act *= self.pr[q]; }
        }
        let gi = match acts.get(&act.to_bits()) { Some(&g) => g, None => { let x = self.set_info(); let g = self.group_of(&x); acts.insert(act.to_bits(), g); g } };
        (add, broken, gi)
    }
    fn gpu_task(&mut self, gs: &mut Box<GS>) -> bool {
        let sig = match self.gpu_sig(gs) { Some(x) => x, None => { gs.off = true; return false; } };
        let mut t = Task { cur: self.cur, pk: [0; 4], qs: 0.0 };
        t.pk.copy_from_slice(&self.pk[..4]);
        for d in 0..4 { t.qs += self.rr[d][t.pk[d]].2; }
        for j in 0..8 { gs.pv.push((self.fix[j] + self.cur[j] - gs.ofs[j]) as f32); }
        gs.pv.push((self.w0 + self.fix_l + self.cur_l) as f32);
        for k in 0..ND { gs.pv.push(self.duals.get(k).map_or(0.0, |u| u.base + self.dcur[k]) as f32); }
        gs.pv.push(t.qs as f32); gs.pv.push(sig as f32);
        gs.tk.push(t);
        self.covered += self.prod_after[4];
        true
    }
    fn gpu_submit(&mut self, gs: &mut GS, pv: &[f32]) -> gpu::Flight {
        let mut grp = Vec::with_capacity(self.groups.len() * gpu::NG);
        for g in self.groups.iter() {
            for j in 0..8 { grp.push(match &g.ext[j] { None => -1e30, Some(e) => (e.t[j] - gs.ofs[j] + 0.003) as f32 }); }
            grp.push(match &g.ext[8] { None => -1e30, Some(e) => (e.q.unwrap_or(-1e30) + 0.003) as f32 });
            grp.push(if g.top.len() < self.keep { -1e30 } else { g.top[g.top.len() - 1].sc as f32 });
            grp.push(0.0); grp.push(0.0);
        }
        // Schwellen: um den Rundungsfehler von f32 nach unten versetzt, damit die Karte nie zu viel verwirft
        let lim = |t: f64, k: usize| (t - gs.slack[k]).max(-1e30) as f32;
        let thr = if self.cut_on { self.thr } else { f64::NEG_INFINITY };
        let mut u = gs.uni;
        u.f[6][0] = lim(thr, 0);
        for k in 0..ND { let v = match self.duals.get(k) { None => -1e30, Some(d) => lim(if d.feas { 0.0 } else { thr }, k + 1) }; if k < 3 { u.f[6][k + 1] = v; } else { u.f[7][k - 3] = v; } }
        u.f[7][2] = gs.amax as f32;
        u.n[0][0] = (pv.len() / gpu::NP) as u32;
        gs.job.submit(&u, pv, &gs.tab, &gs.inf, &grp)
    }
    fn gpu_collect(&mut self, gs: &mut Box<GS>) {
        if let Some((f, pv, tk)) = gs.fl.pop_front() { let o = gs.job.finish(f); self.gpu_result(gs, o, &pv, &tk); }
    }
    fn gpu_result(&mut self, gs: &mut Box<GS>, o: Option<gpu::Out>, pv: &[f32], tk: &[Task]) {
        let n = tk.len();
        let o = match o { Some(o) => o, None => { gs.off = true; for t in tk { self.gpu_cpu(t); } return; } };
        GPU_STAT[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        for (k, x) in [(1, n as u64), (2, o.pairs as u64), (3, o.checked as u64), (4, o.ncand as u64)] { GPU_STAT[k].fetch_add(x, std::sync::atomic::Ordering::Relaxed); }
        // Paketgröße nachführen: die Paarliste soll gut halb voll werden
        let fit = (gpu::TCAP as f64 * 0.6 / (o.pairs.max(1) as f64 / n as f64)) as usize;
        gs.target = fit.clamp(16, (gs.target * 2).min(gs.pmax));
        if o.pairs > gpu::TCAP || o.ncand > gpu::OCAP {
            // Liste übergelaufen: Paket teilen. Der erste Teil hebt die Meldegrenzen, danach melden die übrigen viel weniger
            GPU_STAT[5].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n <= 4 { for t in tk { self.gpu_cpu(t); } return; }
            let parts = if o.pairs > gpu::TCAP { let k = (o.pairs as usize * 5 / 4).div_ceil(gpu::TCAP as usize).clamp(2, n); n.div_ceil(k) } else { 0 };
            let mut a = 0;
            while a < n {
                if self.timed_out { return; }
                let e = if parts > 0 { (a + parts).min(n) } else if a == 0 { (n / 8).max(1) } else { n };
                let f = self.gpu_submit(gs, &pv[a * gpu::NP..e * gpu::NP]);
                let o = gs.job.finish(f);
                self.gpu_result(gs, o, &pv[a * gpu::NP..e * gpu::NP], &tk[a..e]);
                a = e;
            }
            return;
        }
        self.checked += o.checked as u64;
        for (gi, &c) in o.matched.iter().enumerate() { self.groups[gi].n += c as u64; self.matched += c as u64; }
        for c in o.cands.iter() { let (add, gi) = gs.sis[c[2] as usize]; self.pair_cand(&tk[c[0] as usize], (c[1] & 0xffff) as usize, (c[1] >> 16) as usize, &add, gi); }
        let nw = host::now();
        if nw > self.deadline || ABORT.load(std::sync::atomic::Ordering::Relaxed) { self.timed_out = true; }
        if nw - self.last_prog > 400.0 { self.last_prog = nw; self.prog(); }
    }
    /// einen vorgemerkten Vorspann doch auf der CPU rechnen (Zustand der laufenden Suche bleibt erhalten)
    fn gpu_cpu(&mut self, t: &Task) {
        let sv = (self.cur, self.cur_l, self.dcur, self.pk, self.key_d);
        let cnt = std::mem::replace(&mut self.cnt, vec![0; self.ns + 1]);
        let gpu = self.gpu.take();
        self.cur = [0.0; 8]; self.cur_l = 0.0; self.dcur = [0.0; ND]; self.key_d[4] = 1.0;
        for d in 0..4 {
            let ii = t.pk[d];
            for j in 0..8 { self.cur[j] += self.v[d][ii * 8 + j]; }
            self.cur_l += self.lv[d][ii];
            for k in 0..self.duals.len() { self.dcur[k] += self.duals[k].lv[d][ii]; }
            self.pk[d] = ii;
            let s = self.cs[d][(0..self.cn[d]).find(|&c| ii < self.cb[d][c]).unwrap()];
            self.cnt[s] += 1; self.key_d[4] *= self.pr[s];
        }
        self.covered -= self.prod_after[4];
        self.dfs(4);
        self.gpu = gpu;
        self.cnt = cnt;
        (self.cur, self.cur_l, self.dcur, self.pk, self.key_d) = sv;
    }
    /// Ende der Suche: Rest losschicken und alles abholen; solange die Karte beschäftigt ist, rechnet die CPU vom Rest mit
    fn gpu_finish(&mut self) {
        let mut gs = match self.gpu.take() { Some(g) => g, None => return };
        while !gs.tk.is_empty() || !gs.fl.is_empty() {
            if self.timed_out { gs.tk.clear(); while let Some(f) = gs.fl.pop_front() { let _ = gs.job.finish(f.0); } break; }
            if gs.off || (!gs.only && gs.tk.len() < 32) { for t in std::mem::take(&mut gs.tk) { self.gpu_cpu(&t); } }
            self.gpu_pump(&mut gs);
            if gs.tk.is_empty() { self.gpu_collect(&mut gs); }
            else if let Some(t) = gs.tk.pop() { gs.pv.truncate(gs.tk.len() * gpu::NP); self.gpu_cpu(&t); }
        }
    }
    /// genaue Prüfung (f64) einer Kombination, die die Karte gemeldet hat; gezählt ist sie dort schon
    fn pair_cand(&mut self, t: &Task, i5: usize, i6: usize, add: &[f64; 8], gi: usize) {
        let mut tt = [0.0f64; 8];
        for j in 0..8 { tt[j] = self.fix[j] + (t.cur[j] + self.v[4][i5 * 8 + j]) + add[j] + self.v[5][i6 * 8 + j]; }
        let mut bad = None;
        // Werte genau an der Grenze gelten als eingehalten (im CPU-Weg entscheidet dort das Rundungsrauschen um 1e-11)
        for j in 0..8 { if tt[j] < self.mins[j] - 1e-7 { bad = Some(j); break; } if tt[j] > self.maxs[j] + 1e-7 { bad = Some(8); break; } }
        if let (None, Some(em)) = (bad, &self.em) {
            let ed = sw_eff(&tt, em.cr, &em.w);
            if ed[0] < em.d || ed[1] < em.h || (em.dx > 0.0 && ed[0] > em.dx) || (em.hx > 0.0 && ed[1] > em.hx) { bad = Some(9); }
        }
        if let Some(j) = bad { self.fails[j] += 1; self.matched = self.matched.saturating_sub(1); self.groups[gi].n = self.groups[gi].n.saturating_sub(1); return; }
        let sc = self.score_of(&tt, 0.0);
        let qs = t.qs + self.rr[4][i5].2 + self.rr[5][i6].2;
        let keep = self.keep;
        let g = &self.groups[gi];
        let top = g.top.len() < keep || sc > g.top[g.top.len() - 1].sc;
        let exq = g.ext[8].as_ref().map_or(true, |e| qs > e.q.unwrap_or(f64::NAN));
        if !top && !exq && (0..8).all(|j| g.ext[j].as_ref().map_or(false, |e| !(tt[j] > e.t[j]))) { return; }
        let mut rn: Runes = [(0, 0); 6];
        for d in 0..6 { let x = self.rr[d][if d < 4 { t.pk[d] } else if d == 4 { i5 } else { i6 }]; rn[self.ord[d]] = (x.0, x.1); }
        let g = &mut self.groups[gi];
        for j in 0..8 { if g.ext[j].as_ref().map_or(true, |e| tt[j] > e.t[j]) { g.ext[j] = Some(Box::new(Ext { sc, t: tt, runes: rn, q: None })); } }
        if exq { g.ext[8] = Some(Box::new(Ext { sc, t: tt, runes: rn, q: Some(qs) })); }
        if top {
            let was_best = g.top.is_empty() || sc > g.top[0].sc;
            let lo = g.top.partition_point(|x| x.sc >= sc);
            g.top.insert(lo, Box::new(Top { sc, t: tt, runes: rn }));
            if g.top.len() > keep { g.top.truncate(keep); }
            if was_best && self.cut_on { self.up_thr(); }
        }
    }
}
/// Vorspanne, die immer die CPU rechnet, bevor Pakete an die Karte gehen: füllt Ranglisten und hebt die Schwelle
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
const GPU_WARM: usize = 32;
/// nur zum Messen: Pakete, Vorspanne, Paare, Kombinationen, Meldungen, Überläufe
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
pub static GPU_STAT: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];

impl Ctx {
    /// Eine Rune, die die Schnellprüfung als „interessant“ eingestuft hat: genau wie im Standardweg verbuchen (nur ohne Schaden/Relativ/Effekt-Modus)
    fn leaf_pass(&mut self, ii: usize, tt: &[f64; 8], si: &SetInfo) {
        let sc = self.score_of(tt, 0.0);
        self.matched += 1;
        let gi = self.group_of(si);
        let mut qs = self.rr[5][ii].2;
        for d3 in 0..5 { qs += self.rr[d3][self.pk[d3]].2; }
        let keep = self.keep;
        let cut_on = self.cut_on;
        let mut rn: Option<Runes> = None;
        let mut was_best = false;
        {
            let g = &self.groups[gi];
            let mut need = false;
            for j in 0..8 { match &g.ext[j] { None => need = true, Some(ex) => if tt[j] > ex.t[j] { need = true } } }
            if match &g.ext[8] { None => true, Some(eq) => qs > eq.q.unwrap_or(f64::NAN) } { need = true; }
            if g.top.len() < keep || sc > g.top[g.top.len() - 1].sc { need = true; }
            if need { rn = Some(self.runes_at(ii)); }
        }
        let g = &mut self.groups[gi];
        g.n += 1;
        if let Some(rn) = rn {
            let tt = *tt;
            for j in 0..8 {
                let replace = match &g.ext[j] { None => true, Some(ex) => tt[j] > ex.t[j] };
                if replace { g.ext[j] = Some(Box::new(Ext { sc, t: tt, runes: rn, q: None })); }
            }
            let rq = match &g.ext[8] { None => true, Some(eq) => qs > eq.q.unwrap_or(f64::NAN) };
            if rq { g.ext[8] = Some(Box::new(Ext { sc, t: tt, runes: rn, q: Some(qs) })); }
            if g.top.len() < keep || sc > g.top[g.top.len() - 1].sc {
                was_best = g.top.is_empty() || sc > g.top[0].sc;
                let (mut lo, mut hi) = (0usize, g.top.len());
                while lo < hi { let mid = (lo + hi) >> 1; if g.top[mid].sc >= sc { lo = mid + 1; } else { hi = mid; } }
                g.top.insert(lo, Box::new(Top { sc, t: tt, runes: rn }));
                if g.top.len() > keep { g.top.truncate(keep); }
            }
        }
        if was_best && cut_on { self.up_thr(); }
    }

    /// Schwellen der Gruppe für die Schnellprüfung: was darunter liegt, ändert weder Rangliste noch Höchstwerte
    fn gate_of(&self, gi: usize) -> ([f64; 8], f64, f64) {
        let g = &self.groups[gi];
        let mut e = [f64::NEG_INFINITY; 8];
        for j in 0..8 { if let Some(x) = &g.ext[j] { e[j] = x.t[j]; } }
        let q = match &g.ext[8] { None => f64::NEG_INFINITY, Some(x) => x.q.unwrap_or(f64::NAN) };
        let gate = if g.top.len() < self.keep { f64::NEG_INFINITY } else { g.top[g.top.len() - 1].sc };
        (e, q, gate)
    }

    /// Schnellweg für den letzten Slot (ohne Schaden/Relativ/Effekt-Modus): gleiche Ergebnisse, aber die meisten Runen werden nur gezählt
    #[inline(always)]
    fn leaf_fast_impl<const AVX: bool>(&mut self, ci: usize, si: &SetInfo) {
        let a = self.ca[5][ci];
        let b = self.cb[5][ci];
        let v = std::mem::take(&mut self.v[5]);
        let lv = std::mem::take(&mut self.lv[5]);
        let (mins, maxs, w, w0, cr_cap) = (self.mins, self.maxs, self.w, self.w0, self.cr_cap);
        let mut pre = [0.0f64; 8];
        for j in 0..8 { pre[j] = self.fix[j] + self.cur[j] + si.add[j]; }
        let pre_l = self.w0 + self.fix_l + self.cur_l;
        let mut qa = [0.0f64; 5];
        for d3 in 0..5 { qa[d3] = self.rr[d3][self.pk[d3]].2; }
        let cut = self.cut_on && self.lin;
        let mut gi = si.gi.get();
        let (mut ext_t, mut ext_q, mut gate) = ([f64::NEG_INFINITY; 8], f64::NEG_INFINITY, f64::NEG_INFINITY);
        if gi != usize::MAX { let x = self.gate_of(gi); ext_t = x.0; ext_q = x.1; gate = x.2; }
        let mut fast_n = 0u64;
        let mut seen = 0u64;
        let mut ii = a;
        while ii < b {
            if cut && (pre_l + lv[ii]) + si.add_l < self.thr { self.covered += (b - ii) as f64; break; }
            seen += 1;
            if (seen & 4095) == 0 {
                self.checked += 4096; self.covered += 4096.0; seen -= 4096;
                let nw = host::now(); if nw - self.last_prog > 400.0 { self.last_prog = nw; self.prog(); }
            }
            let o = ii * 8;
            let mut tt = [0.0f64; 8];
            let (mut lo, mut hi, mut ex) = (0u32, 0u32, 0u32);
            let vs: &[f64] = &v[o..o + 8];
            let mut done = false;
            #[cfg(target_arch = "x86_64")]
            if AVX {
                // 8 Werte auf einmal (2 × 4 Zahlen): addieren und gegen Min/Max/Höchstwert vergleichen
                unsafe {
                    use std::arch::x86_64::*;
                    let t0 = _mm256_add_pd(_mm256_loadu_pd(pre.as_ptr()), _mm256_loadu_pd(vs.as_ptr()));
                    let t1 = _mm256_add_pd(_mm256_loadu_pd(pre.as_ptr().add(4)), _mm256_loadu_pd(vs.as_ptr().add(4)));
                    _mm256_storeu_pd(tt.as_mut_ptr(), t0); _mm256_storeu_pd(tt.as_mut_ptr().add(4), t1);
                    let mk = |a: __m256d, b: __m256d, c: __m256d, d: __m256d| (_mm256_movemask_pd(a) | (_mm256_movemask_pd(b) << 4), _mm256_movemask_pd(c) | (_mm256_movemask_pd(d) << 4));
                    let (l, _) = mk(_mm256_cmp_pd::<_CMP_LT_OQ>(t0, _mm256_loadu_pd(mins.as_ptr())), _mm256_cmp_pd::<_CMP_LT_OQ>(t1, _mm256_loadu_pd(mins.as_ptr().add(4))), t0, t1);
                    let (h, _) = mk(_mm256_cmp_pd::<_CMP_GT_OQ>(t0, _mm256_loadu_pd(maxs.as_ptr())), _mm256_cmp_pd::<_CMP_GT_OQ>(t1, _mm256_loadu_pd(maxs.as_ptr().add(4))), t0, t1);
                    let (e, _) = mk(_mm256_cmp_pd::<_CMP_GT_OQ>(t0, _mm256_loadu_pd(ext_t.as_ptr())), _mm256_cmp_pd::<_CMP_GT_OQ>(t1, _mm256_loadu_pd(ext_t.as_ptr().add(4))), t0, t1);
                    lo = l as u32; hi = h as u32; ex = e as u32;
                }
                done = true;
            }
            if !done {
                for j in 0..8 {
                    let t = pre[j] + vs[j];
                    tt[j] = t;
                    lo |= ((t < mins[j]) as u32) << j;
                    hi |= ((t > maxs[j]) as u32) << j;
                    ex |= ((t > ext_t[j]) as u32) << j;
                }
            }
            let bad = lo | hi;
            if bad != 0 {
                let j = bad.trailing_zeros() as usize;
                if (lo >> j) & 1 == 1 { self.fails[j] += 1; } else { self.fails[8] += 1; }
                ii += 1; continue;
            }
            if let Some(em) = &self.em {
                let ed = sw_eff(&tt, em.cr, &em.w);
                if ed[0] < em.d || ed[1] < em.h || (em.dx > 0.0 && ed[0] > em.dx) || (em.hx > 0.0 && ed[1] > em.hx) { self.fails[9] += 1; ii += 1; continue; }
            }
            if gi == usize::MAX {
                gi = self.group_of(si);
                let x = self.gate_of(gi); ext_t = x.0; ext_q = x.1; gate = x.2;
                for j in 0..8 { ex |= ((tt[j] > ext_t[j]) as u32) << j; }
            }
            let mut sc = w0;
            for j in 0..8 { sc += w[j] * tt[j]; }
            if tt[4] > cr_cap { sc -= w[4] * (tt[4] - cr_cap); }
            let mut qf = self.rr[5][ii].2;
            for d3 in 0..5 { qf += qa[d3]; }
            if ex == 0 && !(sc > gate) && !(qf > ext_q) { fast_n += 1; ii += 1; continue; }
            if fast_n > 0 { self.groups[gi].n += fast_n; self.matched += fast_n; fast_n = 0; }
            self.leaf_pass(ii, &tt, si);
            let x = self.gate_of(gi); ext_t = x.0; ext_q = x.1; gate = x.2;
            ii += 1;
        }
        if fast_n > 0 { self.groups[gi].n += fast_n; self.matched += fast_n; }
        self.checked += seen; self.covered += seen as f64;
        self.v[5] = v; self.lv[5] = lv;
    }
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn leaf_fast_avx2(&mut self, ci: usize, si: &SetInfo) { self.leaf_fast_impl::<true>(ci, si); }
    fn leaf_fast(&mut self, ci: usize, si: &SetInfo) {
        #[cfg(target_arch = "x86_64")]
        { if is_x86_feature_detected!("avx2") { unsafe { self.leaf_fast_avx2(ci, si); } return; } }
        self.leaf_fast_impl::<false>(ci, si);
    }

    fn leaf_cluster(&mut self, ci: usize, si: &SetInfo) {
        if self.rl.is_none() && self.dmg.is_none() { self.leaf_fast(ci, si); return; }
        let a = self.ca[5][ci];
        let b = self.cb[5][ci];
        let mut tt = [0.0f64; 8];
        let mut ii = a;
        while ii < b {
            if self.cut_on && self.lin && self.w0 + self.fix_l + self.cur_l + self.lv[5][ii] + si.add_l < self.thr { self.covered += (b - ii) as f64; return; }
            self.checked += 1; self.covered += 1.0;
            if (self.checked & 262143) == 0 { let nw = host::now(); if nw - self.last_prog > 400.0 { self.last_prog = nw; self.prog(); } }
            let o = ii * 8;
            let mut ok = true;
            for j in 0..8 { tt[j] = self.fix[j] + self.cur[j] + si.add[j] + self.v[5][o + j]; }
            if self.rl.is_some() { self.rel_apply(&mut tt); }
            for j in 0..8 {
                if tt[j] < self.mins[j] { self.fails[j] += 1; ok = false; break; }
                if tt[j] > self.maxs[j] { self.fails[8] += 1; ok = false; break; }
            }
            if !ok { ii += 1; continue; }
            if let Some(em) = &self.em {
                let ed = sw_eff(&tt, em.cr, &em.w);
                if ed[0] < em.d || ed[1] < em.h || (em.dx > 0.0 && ed[0] > em.dx) || (em.hx > 0.0 && ed[1] > em.hx) { self.fails[9] += 1; ii += 1; continue; }
            }
            let mut dv = 0.0;
            if let Some(d) = &self.dmg { dv = d.dmg(&self.base, &tt); if dv < d.need { self.fails[10] += 1; ii += 1; continue; } }
            let sc = self.score_of(&tt, dv);
            self.matched += 1;
            let gi = self.group_of(si);
            let mut qs = self.rr[5][ii].2;
            for d3 in 0..5 { qs += self.rr[d3][self.pk[d3]].2; }
            let keep = self.keep;
            let cut_on = self.cut_on;
            let mut rn: Option<Runes> = None;
            let mut was_best = false;
            {
                let g = &self.groups[gi];
                let mut need = false;
                for j in 0..8 { match &g.ext[j] { None => need = true, Some(ex) => if tt[j] > ex.t[j] { need = true } } }
                if match &g.ext[8] { None => true, Some(eq) => qs > eq.q.unwrap_or(f64::NAN) } { need = true; }
                if g.top.len() < keep || sc > g.top[g.top.len() - 1].sc { need = true; }
                if need { rn = Some(self.runes_at(ii)); }
            }
            let g = &mut self.groups[gi];
            g.n += 1;
            if let Some(rn) = rn {
                for j in 0..8 {
                    let replace = match &g.ext[j] { None => true, Some(ex) => tt[j] > ex.t[j] };
                    if replace { g.ext[j] = Some(Box::new(Ext { sc, t: tt, runes: rn, q: None })); }
                }
                let rq = match &g.ext[8] { None => true, Some(eq) => qs > eq.q.unwrap_or(f64::NAN) };
                if rq { g.ext[8] = Some(Box::new(Ext { sc, t: tt, runes: rn, q: Some(qs) })); }
                if g.top.len() < keep || sc > g.top[g.top.len() - 1].sc {
                    was_best = g.top.is_empty() || sc > g.top[0].sc;
                    let (mut lo, mut hi) = (0usize, g.top.len());
                    while lo < hi { let mid = (lo + hi) >> 1; if g.top[mid].sc >= sc { lo = mid + 1; } else { hi = mid; } }
                    g.top.insert(lo, Box::new(Top { sc, t: tt, runes: rn }));
                    if g.top.len() > keep { g.top.truncate(keep); }
                }
            }
            if was_best && cut_on { self.up_thr(); }
            ii += 1;
        }
    }

    fn dfs(&mut self, d: usize) {
        let last = d == 5;
        let nc = self.cn[d];
        let s_mx = self.suf_max[d + 1];
        let s_mn = self.suf_min[d + 1];
        let s_l = self.suf_l[d + 1];
        let pa = self.prod_after[d + 1];
        for ci in 0..nc {
            if self.timed_out { return; }
            let s = self.cs[d][ci];
            let a = self.ca[d][ci];
            let b = self.cb[d][ci];
            let sz = (b - a) as f64;
            if s as isize == self.j25 && self.cnt[s] >= 1 { self.covered += sz * pa; continue; }
            self.cnt[s] += 1;
            let key = self.key_d[d] * self.pr[s];
            let mut ok = true;
            if !self.nd_i.is_empty() {
                let mut miss = 0.0;
                for mi in 0..self.nd_i.len() {
                    let have = if self.nd_i[mi] >= 0 { self.cnt[self.nd_i[mi] as usize] as f64 } else { 0.0 };
                    miss += jmax(0.0, self.nd_v[mi] - have);
                }
                if self.j25 >= 0 { miss = jmax(0.0, miss - self.cnt[self.j25 as usize] as f64); }
                if miss > (5 - d as i64) as f64 { ok = false; }
            }
            let mut si: Option<Rc<SetInfo>> = None;
            let mut add = [0.0f64; 8];
            if ok && last {
                let kb = key.to_bits();
                let x = match self.cache.get(&kb) { Some(x) => x.clone(), None => { let x = Rc::new(self.set_info()); self.cache.insert(kb, x.clone()); x } };
                if self.no_broken_flag && x.broken { ok = false; } else { add = x.add; }
                si = Some(x);
            }
            if ok && !last {
                for mi in 0..self.min_j.len() { let x = self.set_b(5 - d as i32, &self.sja[self.min_j[mi]]); self.sbj[d][mi] = x; }
                let x = if self.cut_on && self.lin { self.set_b(5 - d as i32, &self.sla) } else { 0.0 };
                self.sbl[d] = x;
                if self.cut_on && self.gen { for j in 0..8 { let x = self.set_b(5 - d as i32, &self.sja[j]); self.sba[d][j] = x; } }
            }
            if ok {
                for mi in 0..self.min_j.len() {
                    let j = self.min_j[mi];
                    if self.fix[j] + self.cur[j] + self.cmx[d][ci * 8 + j] + s_mx[j] + (if last { add[j] } else { self.sbj[d][mi] }) < self.mins[j] { ok = false; break; }
                }
            }
            if ok && self.cut_on && self.lin && self.w0 + self.fix_l + self.cur_l + self.cl[d][ci] + s_l + (if last { si.as_ref().unwrap().add_l } else { self.sbl[d] }) < self.thr { ok = false; }
            if ok && !self.duals.is_empty() {
                let lim = self.thr - 1e-9;
                for k in 0..self.duals.len() {
                    let sb = if last { let w = &self.duals[k].w; let mut x = 0.0; for j in 0..8 { x += w[j] * add[j]; } x } else { let x = self.set_b(5 - d as i32, &self.duals[k].sla); self.dsb[d][k] = x; x };
                    let u = &self.duals[k];
                    if u.base + self.dcur[k] + u.cl[d][ci] + u.suf[d + 1] + sb < (if u.feas { -1e-9 } else { lim }) { ok = false; break; }
                }
            }
            if ok && self.em_ub {
                if last { self.sbe[d] = add; } else { for j in 0..6 { let x = self.set_b(5 - d as i32, &self.sja[j]); self.sbe[d][j] = x; } }
                let mut u = [0.0f64; 8];
                for j in 0..6 { u[j] = self.fix[j] + self.cur[j] + self.cmx[d][ci * 8 + j] + s_mx[j] + self.sbe[d][j]; }
                if !self.em_ok(&u) { ok = false; }
            }
            if ok && self.cut_on && self.gen {
                let setv = if last { add } else { self.sba[d] };
                if self.gen_ub(&s_mx, &setv, Some((&self.cmx[d], ci * 8))) < self.thr { ok = false; }
            }
            if !ok { self.cnt[s] -= 1; self.covered += sz * pa; continue; }
            if last { let x = si.unwrap(); self.leaf_cluster(ci, &x); self.cnt[s] -= 1; continue; }
            self.key_d[d + 1] = key;
            let mut ii = a;
            while ii < b {
                let o = ii * 8;
                self.nodes_n += 1;
                if (self.nodes_n & 4095) == 0 {
                    let now = host::now();
                    if now > self.deadline || ABORT.load(std::sync::atomic::Ordering::Relaxed) { self.timed_out = true; break; }
                    if now - self.last_prog > 400.0 { self.last_prog = now; self.prog(); }
                }
                for j in 0..8 { self.cur[j] += self.v[d][o + j]; }
                self.cur_l += self.lv[d][ii];
                self.pk[d] = ii;
                let mut ok2 = true;
                for mi in 0..self.min_j.len() { let j = self.min_j[mi]; if self.fix[j] + self.cur[j] + s_mx[j] + self.sbj[d][mi] < self.mins[j] { ok2 = false; break; } }
                if ok2 && self.em_ub {
                    let mut u = [0.0f64; 8];
                    for j in 0..6 { u[j] = self.fix[j] + self.cur[j] + s_mx[j] + self.sbe[d][j]; }
                    if !self.em_ok(&u) { ok2 = false; }
                }
                if ok2 && self.has_max { for j in 0..8 { if self.fix[j] + self.cur[j] + s_mn[j] > self.maxs[j] { ok2 = false; break; } } }
                if ok2 && self.cut_on {
                    if self.lin {
                        if self.w0 + self.fix_l + self.cur_l + s_l + self.sbl[d] < self.thr {
                            self.covered += (b - ii) as f64 * pa;
                            for j in 0..8 { self.cur[j] -= self.v[d][o + j]; }
                            self.cur_l -= self.lv[d][ii];
                            break;
                        }
                    } else {
                        let setv = self.sba[d];
                        if self.gen_ub(&s_mx, &setv, None) < self.thr { ok2 = false; }
                    }
                }
                if ok2 && !self.duals.is_empty() {
                    let lim = self.thr - 1e-9;
                    for k in 0..self.duals.len() { let u = &self.duals[k]; if u.base + self.dcur[k] + u.lv[d][ii] + u.suf[d + 1] + self.dsb[d][k] < (if u.feas { -1e-9 } else { lim }) { ok2 = false; break; } }
                }
                if ok2 {
                    let sv = self.dcur;
                    for k in 0..self.duals.len() { self.dcur[k] += self.duals[k].lv[d][ii]; }
                    #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
                    let on_gpu = d == 3 && self.gpu.is_some() && self.gpu_push();
                    #[cfg(not(all(feature = "gpu", not(target_arch = "wasm32"))))]
                    let on_gpu = false;
                    if !on_gpu { self.dfs(d + 1); }
                    self.dcur = sv;
                } else { self.covered += pa; }
                for j in 0..8 { self.cur[j] -= self.v[d][o + j]; }
                self.cur_l -= self.lv[d][ii];
                ii += 1;
            }
            self.cnt[s] -= 1;
        }
    }
}

fn jn(x: f64) -> String {
    if x.is_nan() { "null".into() } else if x == f64::INFINITY { "1e999".into() } else if x == f64::NEG_INFINITY { "-1e999".into() } else { format!("{}", x) }
}
fn js_str(s: &str) -> String { serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()) }
fn runes_json(r: &Runes) -> String {
    let mut s = String::from("[");
    for (i, x) in r.iter().enumerate() { if i > 0 { s.push(','); } s.push_str(&format!("[{},{}]", x.0, x.1)); }
    s.push(']');
    s
}
fn t_json(t: &[f64; 8]) -> String { let v: Vec<String> = t.iter().map(|x| jn(*x)).collect(); format!("[{}]", v.join(",")) }
fn top_json(t: &Top) -> String { format!("{{\"sc\":{},\"t\":{},\"r\":{}}}", jn(t.sc), t_json(&t.t), runes_json(&t.runes)) }

/// Eine Teilaufgabe rechnen. Eingabe/Ausgabe: JSON-Text (Format siehe swopt.js).
pub fn run(input: &str) -> Result<(Vec<f64>, String), String> {
    let inp: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let base = arr8(inp.get("base"));
    let extra = arr8(inp.get("extra"));
    let mins = arr8(inp.get("mins"));
    let maxs = arr8(inp.get("maxs"));
    let focus: Vec<usize> = inp.get("focus").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| num(Some(x)) as usize).collect()).unwrap_or_default();
    let fw = inp.get("fw");
    let no_broken = truthy(inp.get("noBroken"));
    // SB: [[Set, Teile, Wert-Index, Prozent?, Höhe], …]
    let mut sb: BTreeMap<i64, (f64, usize, bool, f64)> = BTreeMap::new();
    if let Some(Value::Array(a)) = inp.get("SB") { for e in a { let g = |i: usize| e.get(i); sb.insert(num(g(0)) as i64, (num(g(1)), num(g(2)) as usize, truthy(g(3)), num(g(4)))); } }
    let two: Vec<i64> = inp.get("TWO").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| num(Some(x)) as i64).collect()).unwrap_or_default();
    let mut nd: BTreeMap<i64, f64> = BTreeMap::new();
    if let Some(Value::Array(a)) = inp.get("need") { for e in a { nd.insert(num(e.get(0)) as i64, num(e.get(1))); } }
    // Kandidaten: je Slot Liste aus [Set, q, 8 Werte]
    let mut cand: Vec<Vec<(i64, f64, [f64; 8])>> = Vec::new();
    if let Some(Value::Array(a)) = inp.get("cand") {
        for l in a {
            let mut v = Vec::new();
            if let Some(Value::Array(ls)) = Some(l) { for c in ls { let mut x = [0.0; 8]; for j in 0..8 { x[j] = num(c.get(2 + j)); } v.push((num(c.get(0)) as i64, num(c.get(1)), x)); } }
            cand.push(v);
        }
    }
    while cand.len() < 6 { cand.push(Vec::new()); }
    // Teilaufgabe weiter aufteilen (nur nativer Kern): "sub": [Slot, Rest, Teiler] behält in diesem Slot nur jede Teiler-te Rune.
    // Die Ergebnisse verweisen weiter auf die Position in der vollen Liste (oi), damit die Seite die Runen wie bisher findet.
    let mut oi: Vec<Vec<u32>> = cand.iter().map(|l| (0..l.len() as u32).collect()).collect();
    if let Some(Value::Array(sv)) = inp.get("sub") {
        let (ss, sa, sk) = (num(sv.get(0)) as usize, num(sv.get(1)) as usize, num(sv.get(2)) as usize);
        if ss < 6 && sk > 1 {
            let (mut nc, mut no) = (Vec::new(), Vec::new());
            for (ix, c) in cand[ss].iter().enumerate() { if ix % sk == sa { nc.push(*c); no.push(ix as u32); } }
            cand[ss] = nc; oi[ss] = no;
        }
    }
    let rl = match inp.get("rel") { Some(v) if truthy(Some(v)) => Some(Rel { mj: num(v.get("mj")), mp: num(v.get("mp")), base_mode: truthy(v.get("baseMode")), src: num(v.get("src")), x: num(v.get("X")), pct: num(v.get("pct")), tgt: num(v.get("tgt")) }), _ => None };
    let dmg = match inp.get("dmg") { Some(v) if truthy(Some(v)) => Some(Dmg::from(v)), _ => None };
    let em = match inp.get("em") { Some(v) if truthy(Some(v)) => Some(Em { d: num(v.get("d")), h: num(v.get("h")), dx: num(v.get("dx")), hx: num(v.get("hx")), cr: match v.get("cr") { Some(x) if x.is_number() => num(Some(x)), _ => 0.0 }, w: { let w = a4(v.get("w")); let x = |j: usize| match v.get("w").and_then(|a| a.get(j)) { Some(y) if y.is_number() => num(Some(y)), _ => 0.0 }; if w.iter().all(|x| x.is_finite()) { [w[0], w[1], w[2], w[3], x(4), x(5)] } else { [0.0, 1.0, 0.0, 0.0, 0.0, 0.0] } } }), _ => None };

    let sc_c = [15000.0, 1500.0, 1000.0, 100.0, 100.0, 100.0, 100.0, 100.0];
    let mut fix = [0.0; 8];
    for j in 0..8 { fix[j] = base[j] + extra[j]; }
    let mut w = [0.0f64; 8];
    let mut w0 = 0.0;
    let mut mode = 0; // 0 none, 1 lin, 2 gen
    if !focus.is_empty() {
        for (q, &f) in focus.iter().enumerate() {
            let fwq = match fw { Some(v) if truthy(Some(v)) => num(v.get(q)), _ => 1.0 };
            w[f] += fwq / sc_c[f];
        }
        mode = 1;
    } else if dmg.is_some() { mode = 2; } else {
        for j in 0..8 { if mins[j] > 0.0 { w[j] += 1.0 / mins[j]; w0 -= 1.0; mode = 1; } }
    }
    if mode == 1 && rl.is_some() { mode = 2; }
    let mut cut_on = truthy(inp.get("cut")) && mode != 0;
    for j in 0..8 { if w[j] < 0.0 { cut_on = false; } }
    let lin_of = |v: &[f64; 8]| { let mut s = 0.0; for j in 0..8 { s += w[j] * v[j]; } s };
    let fix_l = lin_of(&fix);
    // nur bei Fokus-Bewertung: ab hier bringt mehr Kritrate nichts mehr (100 % minus Lead/Turm); die Obergrenzen bleiben ohne Deckel gültig (nie zu klein)
    let cr_cap = if focus.is_empty() { f64::INFINITY } else { match inp.get("crCap") { Some(v) if v.is_number() => num(Some(v)), _ => f64::INFINITY } };

    let primes = [2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 29.0, 31.0, 37.0, 41.0, 43.0, 47.0, 53.0, 59.0, 61.0, 67.0, 71.0, 73.0, 79.0, 83.0, 89.0, 97.0, 101.0, 103.0, 107.0, 109.0, 113.0];
    let mut s_idx: HashMap<i64, usize> = HashMap::new();
    let mut s_ids: Vec<i64> = Vec::new();
    for l in cand.iter() { for c in l { if !s_idx.contains_key(&c.0) { s_idx.insert(c.0, s_ids.len()); s_ids.push(c.0); } } }
    let ns = s_ids.len();
    let pr: Vec<f64> = (0..ns).map(|q| if q < primes.len() { primes[q] } else { 127.0 }).collect();
    let j25 = s_idx.get(&25).map(|&x| x as isize).unwrap_or(-1);
    let mut nd_i = Vec::new();
    let mut nd_v = Vec::new();
    for (&k, &v) in nd.iter() { nd_i.push(s_idx.get(&k).map(|&x| x as isize).unwrap_or(-1)); nd_v.push(v); }
    let mut spa = vec![0i32; ns];
    let mut sla = vec![0.0f64; ns];
    let mut sja = vec![vec![0.0f64; ns]; 8];
    for (qq, k) in s_ids.iter().enumerate() {
        if let Some(&(p, j, pct, val)) = sb.get(k) {
            let v = if pct { base[j] * val / 100.0 } else { val };
            spa[qq] = p as i32; sja[j][qq] = v; sla[qq] = w[j] * v;
        }
    }
    // Slots ordnen: kleinster zuerst
    let mut ord = [0usize, 1, 2, 3, 4, 5];
    ord.sort_by(|&a, &b| (cand[a].len() as i64 - cand[b].len() as i64).cmp(&0).then((a as i64 - b as i64).cmp(&0)));
    let clsz = 8;
    let mut n_v = Vec::new(); let mut v_v = Vec::new(); let mut lv_v = Vec::new(); let mut rr_v = Vec::new();
    let mut cn_v = Vec::new(); let mut ca_v = Vec::new(); let mut cb_v = Vec::new(); let mut cs_v = Vec::new(); let mut cmx_v = Vec::new(); let mut cl_v = Vec::new();
    let lin = mode == 1;
    for d in 0..6 {
        let slot = ord[d];
        let src = &cand[slot];
        let mut by_set: BTreeMap<i64, Vec<(usize, f64)>> = BTreeMap::new();
        for (ix, c) in src.iter().enumerate() { let mut s = 0.0; for j in 0..8 { s += w[j] * c.2[j]; } by_set.entry(c.0).or_default().push((ix, s)); }
        struct Cl { set: usize, mem: Vec<(usize, f64)>, top: f64, first: usize }
        let mut cl: Vec<Cl> = Vec::new();
        for (k, arr) in by_set.iter_mut() {
            if lin { arr.sort_by(|a, b| jcmp(b.1 - a.1).unwrap_or_else(|| a.0.cmp(&b.0))); }
            let mut a = 0;
            while a < arr.len() { let e = (a + clsz).min(arr.len()); cl.push(Cl { set: s_idx[k], mem: arr[a..e].to_vec(), top: 0.0, first: 0 }); a += clsz; }
        }
        for x in cl.iter_mut() {
            let mut t = f64::NEG_INFINITY; let mut nanv = false;
            for y in x.mem.iter() { if y.1.is_nan() { nanv = true; } else if y.1 > t { t = y.1; } }
            x.top = if nanv { f64::NAN } else { t };
            x.first = x.mem.iter().map(|y| y.0).min().unwrap_or(0);
        }
        if lin { cl.sort_by(|a, b| jcmp(b.top - a.top).unwrap_or_else(|| a.first.cmp(&b.first))); } else { cl.sort_by(|a, b| a.first.cmp(&b.first)); }
        let n = src.len();
        let mut vd = vec![0.0f64; n * 8]; let mut ld = vec![0.0f64; n]; let mut rd = vec![(0u8, 0u32, 0.0f64); n];
        let nc = cl.len();
        let (mut aa, mut bb, mut ss) = (vec![0usize; nc], vec![0usize; nc], vec![0usize; nc]);
        let mut mx = vec![-1e300f64; nc * 8]; let mut ml = vec![-1e300f64; nc];
        let mut p = 0;
        for (ci, x) in cl.iter().enumerate() {
            aa[ci] = p; ss[ci] = x.set;
            for y in x.mem.iter() {
                let c = &src[y.0];
                for j in 0..8 { vd[p * 8 + j] = c.2[j]; if c.2[j] > mx[ci * 8 + j] { mx[ci * 8 + j] = c.2[j]; } }
                ld[p] = y.1; if y.1 > ml[ci] { ml[ci] = y.1; }
                rd[p] = (slot as u8, oi[slot][y.0], c.1);
                p += 1;
            }
            bb[ci] = p;
        }
        n_v.push(n); v_v.push(vd); lv_v.push(ld); rr_v.push(rd); cn_v.push(nc); ca_v.push(aa); cb_v.push(bb); cs_v.push(ss); cmx_v.push(mx); cl_v.push(ml);
    }
    let mut suf_max = vec![[0.0f64; 8]; 7];
    let mut suf_min = vec![[0.0f64; 8]; 7];
    let mut suf_l = [0.0f64; 7];
    let mut prod_after = [0.0f64; 7];
    prod_after[6] = 1.0;
    for d in (0..6).rev() {
        let mut bl = -1e300f64;
        for j in 0..8 {
            let (mut mx, mut mn) = (-1e300f64, 1e300f64);
            for i in 0..n_v[d] { let vv = v_v[d][i * 8 + j]; if vv > mx { mx = vv; } if vv < mn { mn = vv; } }
            suf_max[d][j] = suf_max[d + 1][j] + if n_v[d] > 0 { mx } else { 0.0 };
            suf_min[d][j] = suf_min[d + 1][j] + if n_v[d] > 0 { mn } else { 0.0 };
        }
        for i in 0..n_v[d] { if lv_v[d][i] > bl { bl = lv_v[d][i]; } }
        suf_l[d] = suf_l[d + 1] + if n_v[d] > 0 { bl } else { 0.0 };
        prod_after[d] = prod_after[d + 1] * n_v[d] as f64;
    }
    let has_max = maxs.iter().any(|&m| m < 1e12);
    let mut min_j = Vec::new();
    for j in (if rl.is_some() { 4 } else { 0 })..8 { if mins[j] > 0.0 { min_j.push(j); } }
    let keep = { let k = num(inp.get("keep")); if truthy(inp.get("keep")) { k as usize } else { 5 } };
    let topk = { let k = num(inp.get("topK")); if truthy(inp.get("topK")) { k as usize } else { 40 } };
    let thr = match inp.get("thr") { None | Some(Value::Null) => f64::NEG_INFINITY, v => num(v) };
    let lim = num(inp.get("limitMs"));
    let deadline = if lim.is_finite() { host::now() + lim } else { f64::INFINITY };

    let duals = if lin && cut_on && rl.is_none() { make_duals(&w, w0, &fix, &mins, &maxs, cr_cap, &n_v, &v_v, &cn_v, &ca_v, &cb_v, &spa, &sja, em.as_ref()) } else { Vec::new() };
    #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
    let gpu_st: Option<Box<GS>> = {
        let want = inp.get("gpu").and_then(|v| v.as_str()).unwrap_or("");
        let big = n_v[4].max(n_v[5]) > 32768 || n_v[4] == 0 || n_v[5] == 0;
        let fin = (4..6).all(|d| v_v[d].iter().all(|x| x.is_finite()) && rr_v[d].iter().all(|x| x.2.is_finite()));
        if !want.is_empty() && lin && rl.is_none() && dmg.is_none() && !big && fin {
            gpu::get(want).ok().map(|g| {
                // Werte auf der Karte relativ zur Mitte des Bereichs: kleinere Zahlen, weniger Rundungsfehler in f32
                let mut ofs = [0.0f64; 8];
                for j in 0..8 { ofs[j] = (fix[j] + suf_max[0][j] / 2.0).round(); }
                let du = |k: usize, d: usize, i: usize, c: bool| duals.get(k).map_or(0.0, |u: &Dual| if c { u.cl[d][i] } else { u.lv[d][i] }) as f32;
                let mut st: Vec<f32> = Vec::new();
                let mut uni = gpu::Uni::default();
                for (q, d) in [4usize, 5].iter().enumerate() {
                    uni.n[1][q] = (st.len() / 4) as u32;
                    for i in 0..n_v[*d] { for j in 0..8 { st.push(v_v[*d][i * 8 + j] as f32); } st.push(lv_v[*d][i] as f32); st.push(rr_v[*d][i].2 as f32); st.push(0.0); st.push(0.0); }
                }
                for (q, d) in [4usize, 5].iter().enumerate() {
                    let d = *d;
                    uni.n[1][2 + q] = (st.len() / 4) as u32;
                    for c in 0..cn_v[d] {
                        for j in 0..8 { st.push(cmx_v[d][c * 8 + j] as f32); }
                        for j in 0..8 { st.push((ca_v[d][c]..cb_v[d][c]).map(|i| v_v[d][i * 8 + j]).fold(f64::INFINITY, f64::min) as f32); }
                        st.push(cl_v[d][c] as f32);
                        for k in 0..ND { st.push(du(k, d, c, true)); }
                        st.push(cs_v[d][c] as f32); st.push((ca_v[d][c] * 16 + cb_v[d][c] - ca_v[d][c]) as f32);
                    }
                }
                for j in 0..8 {
                    uni.f[j / 4][j % 4] = if mins[j] > 0.0 { mins[j] - ofs[j] - 0.005 } else { -1e30 } as f32;
                    uni.f[2 + j / 4][j % 4] = (maxs[j].min(1e30) - ofs[j] + 0.005) as f32;
                    uni.f[4 + j / 4][j % 4] = ofs[j] as f32;
                }
                uni.f[7][3] = (cr_cap.min(1e30) - ofs[4]) as f32;
                // größter möglicher Betrag der Bewertung mal Rechengenauigkeit = Sicherheitsrand
                let mag = |c: f64, lv: &dyn Fn(usize) -> f64, set: f64| { let mut m = c.abs() + set; for d in 0..6 { m += lv(d); } m * 1e-6 + 1e-9 };
                let amax = |x: &[f64]| x.iter().fold(0.0f64, |a, b| a.max(b.abs()));
                let mut slack = [0.0f64; ND + 1];
                slack[0] = mag(w0.abs() + fix_l.abs(), &|d| amax(&lv_v[d]), 3.0 * amax(&sla));
                for (k, u) in duals.iter().enumerate() {
                    let s: Vec<f64> = (0..ns).map(|q| (0..8).map(|j| u.w[j] * sja[j][q]).sum()).collect();
                    slack[k + 1] = mag(u.base, &|d| amax(&u.lv[d]), 3.0 * amax(&s));
                }
                uni.f[8] = [w[4] as f32, (slack[0] * 4.0) as f32, 0.0, 0.0];
                if let Some(e) = &em {
                    let lo = |x: f64| if x > 0.0 { x * (1.0 - 1e-5) } else { -1e30 } as f32;
                    let hi = |x: f64| if x > 0.0 { x * (1.0 + 1e-5) } else { 1e30 } as f32;
                    uni.f[8][2] = lo(e.d); uni.f[8][3] = lo(e.h);
                    uni.f[9] = [hi(e.dx), hi(e.hx), e.cr as f32, 1.0];
                    for j in 0..6 { uni.f[10 + j / 4][j % 4] = e.w[j] as f32; }
                }
                let sets = [4usize, 5].map(|d| { let mut x = cs_v[d].clone(); x.sort(); x.dedup(); x });
                // Sets nach Kennung sortiert: (Index, Teile je Bonus, Bonus)
                let mut order: Vec<_> = (0..ns).map(|q| { let k = s_ids[q]; (q, if two.contains(&k) { 2 } else { 4 }, sb.get(&k).map(|&(p, j, pct, val)| (p as i32, j, if pct { base[j] * val / 100.0 } else { val }))) }).collect();
                order.sort_by_key(|x| s_ids[x.0]);
                uni.n[0] = [0, cn_v[4] as u32, cn_v[5] as u32, ns as u32];
                uni.n[2] = [gpu::TCAP, gpu::OCAP, 0, 0];
                let pmax = gpu::PMAX.min(4_000_000 / cn_v[4]);
                Box::new(GS { job: gpu::Job::new(g, &st), uni, ofs, slack, sets, order, acts: FxMap::default(), sig: FxMap::default(), ixk: FxMap::default(), tab: Vec::new(), inf: Vec::new(), sis: Vec::new(), amax: 0.0,
                    pv: Vec::new(), tk: Vec::new(), fl: Default::default(), pmax, target: pmax.min(64), seen: 0, only: std::env::var_os("SWOPT_GPU_ONLY").is_some(), off: false })
            })
        } else { None }
    };
    let mut ctx = Ctx {
        duals, dcur: [0.0; ND], dsb: [[0.0; ND]; 6],
        base, mins, maxs, fix, w, w0, fix_l, cr_cap, lin, gen: mode == 2, cut_on, focus_n: focus.len(),
        sb, two, nd, em_ub: rl.is_none() && em.as_ref().map_or(false, |e| e.d > 0.0 || e.h > 0.0), sbe: [[0.0; 8]; 6], rl, dmg, em,
        s_ids, ns, pr, j25, nd_i, nd_v, spa, sla, sja, ord,
        n: n_v, v: v_v, lv: lv_v, rr: rr_v, cn: cn_v, ca: ca_v, cb: cb_v, cs: cs_v, cmx: cmx_v, cl: cl_v,
        suf_max, suf_min, suf_l, prod_after, has_max, min_j,
        cnt: vec![0; ns + 1], cur: [0.0; 8], cur_l: 0.0, key_d: [0.0; 7], pk: [0; 6],
        cache: FxMap::default(), gkeys: Vec::new(), gidx: HashMap::new(), groups: Vec::new(),
        checked: 0, matched: 0, covered: 0.0, timed_out: false,
        keep, topk, thr, fails: [0; 11], deadline,
        sbj: [[0.0; 8]; 6], sba: [[0.0; 8]; 6], sbl: [0.0; 6], nodes_n: 0, last_prog: host::now(),
        no_broken_flag: no_broken,
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
        gpu: gpu_st,
    };
    ctx.key_d[0] = 1.0;
    let t_a = host::now();
    ctx.dfs(0);
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
    ctx.gpu_finish();
    LAST_DFS_BITS.store((host::now() - t_a).to_bits(), std::sync::atomic::Ordering::Relaxed);
    LAST_NODES.store(ctx.nodes_n as u64, std::sync::atomic::Ordering::Relaxed);
    ctx.prog();
    // Ausgabe als Zahlenfeld (schnell, ohne Text): Kopf, dann je Gruppe n, Anzahl, Tops, 9 Extras
    let rc = |r: &Runes, v: &mut Vec<f64>| { for x in r.iter() { v.push(x.0 as f64 * 65536.0 + x.1 as f64); } };
    let mut v: Vec<f64> = Vec::with_capacity(1 << 16);
    v.push(ctx.checked as f64); v.push(ctx.matched as f64); v.push(ctx.covered); v.push(if ctx.timed_out { 1.0 } else { 0.0 });
    for f in ctx.fails.iter() { v.push(*f as f64); }
    let used: Vec<usize> = (0..ctx.groups.len()).filter(|&i| !ctx.groups[i].top.is_empty()).collect();   // Gruppen ohne Treffer (nur GPU-Weg) weglassen
    v.push(used.len() as f64);
    for g in used.iter().map(|&i| &ctx.groups[i]) {
        v.push(g.n as f64); v.push(g.top.len() as f64);
        for t in g.top.iter() { v.push(t.sc); v.extend_from_slice(&t.t); rc(&t.runes, &mut v); }
        for e in g.ext.iter() {
            match e {
                None => v.push(0.0),
                Some(e) => { v.push(1.0); v.push(e.sc); match e.q { Some(q) => { v.push(1.0); v.push(q); } None => { v.push(0.0); v.push(0.0); } } v.extend_from_slice(&e.t); rc(&e.runes, &mut v); }
            }
        }
    }
    Ok((v, used.iter().map(|&i| ctx.gkeys[i].as_str()).collect::<Vec<_>>().join("\n")))
}

pub static LAST_NODES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static LAST_DFS_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn last_dfs_ms() -> f64 { f64::from_bits(LAST_DFS_BITS.load(std::sync::atomic::Ordering::Relaxed)) }
// ---------- WebAssembly-Schnittstelle ----------
static mut OUTF: Vec<f64> = Vec::new();
static mut OUTK: Vec<u8> = Vec::new();

#[no_mangle]
pub extern "C" fn sw_alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}
#[no_mangle]
pub unsafe extern "C" fn sw_free(p: *mut u8, n: usize) { drop(Vec::from_raw_parts(p, 0, n.max(1))); }
/// rechnet; Rückgabe: Anzahl Zahlen in sw_out_f (0 = Fehler, Text dann in sw_out_k)
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn sw_run(p: *const u8, n: usize) -> usize {
    let inp = std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap_or("");
    match run(inp) {
        Ok((v, k)) => { OUTF = v; OUTK = k.into_bytes(); OUTF.len() }
        Err(e) => { OUTF = Vec::new(); OUTK = e.into_bytes(); 0 }
    }
}
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn sw_out_f() -> *const f64 { OUTF.as_ptr() }
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn sw_out_k() -> *const u8 { OUTK.as_ptr() }
#[no_mangle]
#[allow(static_mut_refs)]
pub unsafe extern "C" fn sw_out_kn() -> usize { OUTK.len() }
