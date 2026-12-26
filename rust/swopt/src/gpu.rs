//! GPU-Hilfe für die Suche (nur nativ): Die Karte rechnet die letzten ZWEI Slots samt Set-Boni.
//! Eine Aufgabe („Vorspann“) ist eine Belegung der ersten vier Slots. Ein Paket läuft in zwei Schritten:
//!   1. „pairs“: alle Cluster-Paare (Slot 5 × Slot 6) gegen die Schranken prüfen, übrige Paare in eine Liste schreiben
//!   2. „combos“: je übrigem Paar alle Runen-Kombinationen (höchstens 8 × 8) bewerten, zählen und Interessantes melden
//! Die Karte filtert nur vor (f32, mit Sicherheitsrand): was die Rangliste oder Höchstwerte ändern könnte, rechnet die CPU exakt (f64) nach.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use wgpu::util::DeviceExt;

pub struct Gpu { device: wgpu::Device, queue: wgpu::Queue, p1: wgpu::ComputePipeline, p2: wgpu::ComputePipeline, pool: Mutex<Vec<Slot>>, bad: Arc<AtomicBool>, pub name: String }

static INST: OnceLock<wgpu::Instance> = OnceLock::new();
static CUR: Mutex<Option<(String, Arc<Gpu>)>> = Mutex::new(None);

fn inst() -> &'static wgpu::Instance { INST.get_or_init(|| {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
    // Zusatzprüfung indirekter Aufrufe aus: Ihr Hilfsprogramm wird schon beim Öffnen der Karte übersetzt, und wenn der Treiber es ablehnt,
    // meldet wgpu nur „Parent device is lost“ (OpenGL auf NVIDIA). Unsere Aufrufgröße ist durch TCAP begrenzt.
    d.flags.remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    wgpu::Instance::new(d)
}) }
/// Schnittstellen, über die gerechnet werden kann: Kürzel (Teil der gespeicherten Auswahl) und Anzeigename
const APIS: [(&str, &str, wgpu::Backends); 1] = [("vulkan", "Vulkan", wgpu::Backends::VULKAN)];
fn adapters(b: wgpu::Backends) -> Vec<wgpu::Adapter> { pollster::block_on(inst().enumerate_adapters(b)) }
fn usable(a: &wgpu::Adapter) -> bool { a.get_downlevel_capabilities().flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS | wgpu::DownlevelFlags::INDIRECT_EXECUTION) && a.limits().max_storage_buffers_per_shader_stage >= 7 }

/// Alle Schnittstellen einer Art, die rechnen können: (Kennung wie „vulkan:0“, Schnittstelle, Kartenname, nur Software?)
/// Einzeln je Schnittstelle aufrufbar, damit ein Absturz im Treiber der einen die andere nicht mitreißt.
pub fn list(api: &str) -> Vec<(String, String, String, bool)> {
    let mut out = Vec::new();
    for (k, label, b) in APIS.iter() {
        if *k != api { continue; }
        for (i, a) in adapters(*b).iter().enumerate() {
            if !usable(a) { continue; }
            let f = a.get_info();
            let soft = f.device_type == wgpu::DeviceType::Cpu || ["llvmpipe", "softpipe", "SwiftShader"].iter().any(|x| f.name.contains(x));
            out.push((format!("{}:{}", k, i), label.to_string(), f.name.clone(), soft));
        }
    }
    out
}

/// Vorspanne je Paket (höchstens), Cluster-Paare je Paket, gemeldete Kombinationen je Paket, Gruppen je Suchlauf
pub const PMAX: usize = 8192;
pub const TCAP: u32 = 1 << 20;
pub const OCAP: u32 = 1 << 18;
pub const GMAX: usize = 4096;
/// Zahlen je Datensatz: Rune, Cluster, Vorspann, Set-Bonus, Gruppe
pub const NR: usize = 12;
pub const NC: usize = 24;
pub const NP: usize = 16;
pub const NI: usize = 16;
pub const NG: usize = 12;
const CH: usize = 8;    // Kopf des Zählerpuffers: Paare, Aufrufgröße (3), Meldungen, geprüft, frei, frei
const CG: usize = 10;   // Zähler je Gruppe: passende, dann 9 laufende Höchstwerte
const OFIRST: u64 = 4096;   // so viele Meldungen kommen gleich mit, mehr werden nachgeholt

const COMMON: &str = r#"
struct U { f: array<vec4<f32>,12>, n0: vec4<u32>, n1: vec4<u32>, n2: vec4<u32> }
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> st: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> pv: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> inf: array<vec4<f32>>;
fn eff(a: vec4<f32>, b: vec4<f32>) -> vec2<f32> {
    let x = a + u.f[4]; let y = b + u.f[5];
    let d = (dot(u.f[10], x) + (u.f[11].x * x.x + u.f[11].y * x.y) * x.w) * (1.0 + min(100.0, max(0.0, y.x + u.f[9].z)) * 0.01 * y.y * 0.01);
    return vec2<f32>(d, x.x * (1142.0 + 3.572 * x.z) * 0.001);
}
"#;
const PAIRS: &str = r#"
@group(0) @binding(4) var<storage, read> tab: array<u32>;
@group(0) @binding(5) var<storage, read_write> tri: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read_write> ctr: array<atomic<u32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let pi = gid.x / u.n0.y; let c5 = gid.x % u.n0.y;
    if (pi >= u.n0.x) { return; }
    let p2 = pv[pi * 4u + 2u]; let p3 = pv[pi * 4u + 3u];
    let o5 = u.n1.z + c5 * 6u;
    let a4 = st[o5 + 4u]; let a5 = st[o5 + 5u];
    let l5 = p2.x + a4.x;
    if (l5 + st[u.n1.w + 4u].x + u.f[7].z < u.f[6].x) { return; }
    let mx0 = pv[pi * 4u] + st[o5]; let mx1 = pv[pi * 4u + 1u] + st[o5 + 1u];
    let mn0 = pv[pi * 4u] + st[o5 + 2u]; let mn1 = pv[pi * 4u + 1u] + st[o5 + 3u];
    let d0 = p2 + a4; let d1 = p3.xy + a5.xy;
    let row = (u32(p3.w) * u.n0.w + u32(a5.z)) * u.n0.w;
    for (var c6 = 0u; c6 < u.n0.z; c6 = c6 + 1u) {
        let o6 = u.n1.w + c6 * 6u;
        let b4 = st[o6 + 4u];
        if (l5 + b4.x + u.f[7].z < u.f[6].x) { break; }   // Cluster sind absteigend sortiert
        let b5 = st[o6 + 5u];
        let ix = tab[row + u32(b5.z)];
        if (ix == 0u) { continue; }
        let si = (ix - 1u) * 4u;
        if (any(d0 + b4 + inf[si + 2u] < u.f[6])) { continue; }
        if (any(d1 + b5.xy + inf[si + 3u].xy < u.f[7].xy)) { continue; }
        let i0 = inf[si]; let i1 = inf[si + 1u];
        let t0 = mx0 + st[o6] + i0; let t1 = mx1 + st[o6 + 1u] + i1;
        if (any(t0 < u.f[0]) || any(t1 < u.f[1])) { continue; }
        if (any(mn0 + st[o6 + 2u] + i0 > u.f[2]) || any(mn1 + st[o6 + 3u] + i1 > u.f[3])) { continue; }
        if (u.f[9].w > 0.0) { let e = eff(t0, t1); if (e.x < u.f[8].z || e.y < u.f[8].w) { continue; } }
        let s = atomicAdd(&ctr[0], 1u);
        if (s < u.n2.x) {
            tri[s] = vec2<u32>(pi | (c5 << 16u), c6 | (ix << 12u));
            if ((s & 63u) == 0u) { atomicAdd(&ctr[1], 1u); }
        }
    }
}
"#;
const COMBOS: &str = r#"
@group(0) @binding(4) var<storage, read> tri: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read> grp: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read_write> ctr: array<atomic<u32>>;
@group(0) @binding(7) var<storage, read_write> out: array<u32>;
// f32 als u32 mit gleicher Reihenfolge (für atomicMax)
fn key(x: f32) -> u32 { let b = bitcast<u32>(x); return select(b | 0x80000000u, ~b, (b >> 31u) == 1u); }
fn unkey(k: u32) -> f32 { return bitcast<f32>(select(~k, k & 0x7fffffffu, (k >> 31u) == 1u)); }
// neuer Höchstwert, auch gegenüber dem, was dieses Paket schon gemeldet hat?
fn newmax(at: u32, x: f32) -> bool { let o = atomicMax(&ctr[at], key(x)); return x > unkey(o) + 0.003; }
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= u.n2.x || gid.x >= atomicLoad(&ctr[0])) { return; }
    let t = tri[gid.x];
    let pi = t.x & 0xffffu; let ix = t.y >> 12u;
    let o5 = u.n1.z + (t.x >> 16u) * 6u; let o6 = u.n1.w + (t.y & 0xfffu) * 6u;
    let e5 = u32(st[o5 + 5u].w); let e6 = u32(st[o6 + 5u].w);
    let a = e5 >> 4u; let b = a + (e5 & 15u); let c = e6 >> 4u; let d = c + (e6 & 15u);
    let si = (ix - 1u) * 4u;
    let i2 = inf[si + 2u]; let gi = u32(inf[si + 3u].z);
    let p0 = pv[pi * 4u] + inf[si]; let p1 = pv[pi * 4u + 1u] + inf[si + 1u];
    let pl = pv[pi * 4u + 2u].x + i2.x; let pq = pv[pi * 4u + 3u].z;
    let g0 = grp[gi * 3u]; let g1 = grp[gi * 3u + 1u]; let g2 = grp[gi * 3u + 2u];
    let cg = 8u + gi * 10u;
    let top6 = st[o6 + 4u].x;
    var matched = 0u; var seen = 0u;
    for (var i = a; i < b; i = i + 1u) {
        let v2 = st[u.n1.x + i * 3u + 2u];
        let l = pl + v2.x;
        if (l + top6 < u.f[6].x) { break; }   // Runen im Cluster sind absteigend sortiert
        let q0 = p0 + st[u.n1.x + i * 3u]; let q1 = p1 + st[u.n1.x + i * 3u + 1u];
        for (var k = c; k < d; k = k + 1u) {
            let w2 = st[u.n1.y + k * 3u + 2u];
            let l2 = l + w2.x;
            if (l2 < u.f[6].x) { break; }
            seen = seen + 1u;
            let t0 = q0 + st[u.n1.y + k * 3u]; let t1 = q1 + st[u.n1.y + k * 3u + 1u];
            if (any(t0 < u.f[0]) || any(t1 < u.f[1]) || any(t0 > u.f[2]) || any(t1 > u.f[3])) { continue; }
            if (u.f[9].w > 0.0) { let e = eff(t0, t1); if (e.x < u.f[8].z || e.y < u.f[8].w || e.x > u.f[9].x || e.y > u.f[9].y) { continue; } }
            matched = matched + 1u;
            let sc = l2 - u.f[8].x * max(0.0, t1.x - u.f[7].w);
            let q = pq + v2.y + w2.y;
            var cand = sc > g2.y - u.f[8].y;
            if (any(t0 > g0) || any(t1 > g1) || q > g2.x) {
                for (var j = 0u; j < 4u; j = j + 1u) {
                    if (t0[j] > g0[j]) { cand = newmax(cg + 1u + j, t0[j]) || cand; }
                    if (t1[j] > g1[j]) { cand = newmax(cg + 5u + j, t1[j]) || cand; }
                }
                if (q > g2.x) { cand = newmax(cg + 9u, q) || cand; }
            }
            if (cand) {
                let s = atomicAdd(&ctr[4], 1u);
                if (s < u.n2.y) { out[s * 3u] = pi; out[s * 3u + 1u] = i | (k << 16u); out[s * 3u + 2u] = ix - 1u; }
            }
        }
    }
    if (matched > 0u) { atomicAdd(&ctr[cg], matched); }
    if (seen > 0u) { atomicAdd(&ctr[5], seen); }
}
"#;

pub fn get(id: &str) -> Result<Arc<Gpu>, String> {
    let mut cur = CUR.lock().unwrap();
    if let Some((i, g)) = cur.as_ref() { if i == id { return if g.is_bad() { Err("Grafikkarte ausgefallen".to_string()) } else { Ok(g.clone()) }; } }
    let (k, i) = id.split_once(':').ok_or_else(|| "unbekannte Auswahl".to_string())?;
    let b = APIS.iter().find(|x| x.0 == k).ok_or_else(|| "unbekannte Schnittstelle".to_string())?.2;
    let ads = adapters(b);
    let ad = ads.get(i.parse::<usize>().unwrap_or(usize::MAX)).ok_or_else(|| "Grafikkarte nicht gefunden".to_string())?;
    if !usable(ad) { return Err("Grafikkarte kann nicht rechnen".to_string()); }
    let info = ad.get_info();
    let (device, queue) = pollster::block_on(ad.request_device(&wgpu::DeviceDescriptor { required_limits: ad.limits(), ..Default::default() })).map_err(|e| e.to_string())?;
    // Fehler der Karte beenden nicht das Programm: Weg sperren, die CPU rechnet weiter
    let bad = Arc::new(AtomicBool::new(false));
    let b2 = bad.clone();
    device.on_uncaptured_error(Arc::new(move |e| { eprintln!("Grafikkarte: {}", e); b2.store(true, Ordering::Relaxed); }));
    let mk = |src: &str| {
        let sm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(format!("{}{}", COMMON, src).into()) });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: None, layout: None, module: &sm, entry_point: Some("main"), compilation_options: Default::default(), cache: None })
    };
    let (p1, p2) = (mk(PAIRS), mk(COMBOS));
    if bad.load(Ordering::Relaxed) { return Err("Rechenprogramm für die Grafikkarte ließ sich nicht aufbauen".to_string()); }
    let g = Arc::new(Gpu { device, queue, p1, p2, pool: Mutex::new(Vec::new()), bad, name: info.name });
    *cur = Some((id.to_string(), g.clone()));
    Ok(g)
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] { unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) } }

/// Puffersatz für ein Paket; wird zwischen den Suchläufen weiterbenutzt
struct Slot { u: wgpu::Buffer, pv: wgpu::Buffer, tri: wgpu::Buffer, grp: wgpu::Buffer, ctr: wgpu::Buffer, ind: wgpu::Buffer, out: wgpu::Buffer, rd: wgpu::Buffer }
/// Paket, das gerade auf der Karte rechnet
pub struct Flight { s: Slot, ng: usize, done: Arc<AtomicU8>, t: std::time::Instant }
/// Feste und wachsende Daten eines Suchlaufs auf der Karte
pub struct Job { g: Arc<Gpu>, st: wgpu::Buffer, tab: (wgpu::Buffer, usize), inf: (wgpu::Buffer, usize) }
pub struct Out { pub pairs: u32, pub checked: u32, pub ncand: u32, pub matched: Vec<u32>, pub cands: Vec<[u32; 3]> }
/// Zahlenwerte für beide Rechenprogramme, Aufbau siehe `gpu_submit` in lib.rs
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Uni { pub f: [[f32; 4]; 12], pub n: [[u32; 4]; 3] }

const ST: wgpu::BufferUsages = wgpu::BufferUsages::STORAGE.union(wgpu::BufferUsages::COPY_DST);
impl Gpu {
    fn buf(&self, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer { self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size as u64, usage, mapped_at_creation: false }) }
    fn slot(&self) -> Slot {
        if let Some(s) = self.pool.lock().unwrap().pop() { return s; }
        use wgpu::BufferUsages as B;
        let nctr = (CH + CG * GMAX) * 4;
        Slot { u: self.buf(std::mem::size_of::<Uni>(), B::UNIFORM | B::COPY_DST), pv: self.buf(PMAX * NP * 4, ST), tri: self.buf(TCAP as usize * 8, B::STORAGE), grp: self.buf(GMAX * NG * 4, ST),
            ctr: self.buf(nctr, ST | B::COPY_SRC), ind: self.buf(12, B::INDIRECT | B::COPY_DST), out: self.buf(OCAP as usize * 12, B::STORAGE | B::COPY_SRC), rd: self.buf(nctr + OCAP as usize * 12, B::MAP_READ | B::COPY_DST) }
    }
    pub fn is_bad(&self) -> bool { self.bad.load(Ordering::Relaxed) }
}
fn cbytes(ng: usize) -> u64 { ((CH + CG * ng) * 4) as u64 }
fn key(x: f32) -> u32 { let b = x.to_bits(); if b >> 31 == 1 { !b } else { b | 0x8000_0000 } }

impl Job {
    pub fn new(g: Arc<Gpu>, st: &[f32]) -> Job {
        let stb = g.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytes(st), usage: wgpu::BufferUsages::STORAGE });
        let (tab, inf) = ((g.buf(4096, ST), 0), (g.buf(4096, ST), 0));
        Job { g, st: stb, tab, inf }
    }
    pub fn is_bad(&self) -> bool { self.g.is_bad() }
    /// Tabelle nachführen: nur Neues am Ende hochladen, bei Platzmangel größer neu anlegen
    fn grow<T: Copy>(g: &Gpu, b: &mut (wgpu::Buffer, usize), d: &[T]) {
        let d = bytes(d);
        if d.len() as u64 > b.0.size() { *b = (g.buf(d.len() * 2, ST), 0); }
        if d.len() > b.1 { g.queue.write_buffer(&b.0, b.1 as u64, &d[b.1..]); b.1 = d.len(); }
    }
    /// Paket losschicken. pv: NP Zahlen je Vorspann; tab: Set-Tabelle; inf: NI Zahlen je Set-Bonus; grp: NG Zahlen je Gruppe
    pub fn submit(&mut self, u: &Uni, pv: &[f32], tab: &[u32], inf: &[f32], grp: &[f32]) -> Flight {
        let g = self.g.clone();
        Job::grow(&g, &mut self.tab, tab);
        Job::grow(&g, &mut self.inf, inf);
        let s = g.slot();
        let ng = grp.len() / NG;
        let mut ctr = vec![0u32; CH + CG * ng];
        ctr[2] = 1; ctr[3] = 1;
        // Meldegrenzen (grp) liegen um den Sicherheitsrand über den Höchstwerten, die laufenden Höchstwerte starten dort
        for i in 0..ng { for j in 0..9 { ctr[CH + CG * i + 1 + j] = key(grp[i * NG + j] - 0.003); } }
        g.queue.write_buffer(&s.u, 0, bytes(std::slice::from_ref(u)));
        g.queue.write_buffer(&s.pv, 0, bytes(pv));
        g.queue.write_buffer(&s.grp, 0, bytes(grp));
        g.queue.write_buffer(&s.ctr, 0, bytes(&ctr));
        let bind = |p: &wgpu::ComputePipeline, l: &[&wgpu::Buffer]| {
            let e: Vec<_> = l.iter().enumerate().map(|(i, b)| wgpu::BindGroupEntry { binding: i as u32, resource: b.as_entire_binding() }).collect();
            g.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &p.get_bind_group_layout(0), entries: &e })
        };
        let b1 = bind(&g.p1, &[&s.u, &self.st, &s.pv, &self.inf.0, &self.tab.0, &s.tri, &s.ctr]);
        let b2 = bind(&g.p2, &[&s.u, &self.st, &s.pv, &self.inf.0, &s.tri, &s.grp, &s.ctr, &s.out]);
        let mut enc = g.device.create_command_encoder(&Default::default());
        { let mut p = enc.begin_compute_pass(&Default::default()); p.set_pipeline(&g.p1); p.set_bind_group(0, &b1, &[]); p.dispatch_workgroups((u.n[0][0] * u.n[0][1]).div_ceil(64), 1, 1); }
        enc.copy_buffer_to_buffer(&s.ctr, 4, &s.ind, 0, 12);
        { let mut p = enc.begin_compute_pass(&Default::default()); p.set_pipeline(&g.p2); p.set_bind_group(0, &b2, &[]); p.dispatch_workgroups_indirect(&s.ind, 0); }
        let cb = cbytes(ng);
        enc.copy_buffer_to_buffer(&s.ctr, 0, &s.rd, 0, cb);
        enc.copy_buffer_to_buffer(&s.out, 0, &s.rd, cb, OFIRST * 12);
        g.queue.submit(Some(enc.finish()));
        let done = Job::map(&s.rd, cb + OFIRST * 12);
        Flight { s, ng, done, t: std::time::Instant::now() }
    }
    fn map(b: &wgpu::Buffer, n: u64) -> Arc<AtomicU8> {
        let done = Arc::new(AtomicU8::new(0));
        let d = done.clone();
        b.slice(..n).map_async(wgpu::MapMode::Read, move |r| d.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
        done
    }
    /// 0 = rechnet noch, 1 = fertig, 2 = Fehler (oder die Karte antwortet nicht mehr). Wartet nie und hält keine Sperre über die Rechenzeit.
    fn state(&self, done: &AtomicU8, t: &std::time::Instant) -> u8 {
        let s = done.load(Ordering::Acquire);
        if s != 0 { return s; }
        if self.g.device.poll(wgpu::PollType::Poll).is_err() { self.g.bad.store(true, Ordering::Relaxed); return 2; }
        let s = done.load(Ordering::Acquire);
        if s == 0 && t.elapsed().as_secs() >= 60 { self.g.bad.store(true, Ordering::Relaxed); return 2; }
        s
    }
    pub fn ready(&self, f: &Flight) -> bool { self.state(&f.done, &f.t) != 0 }
    fn wait(&self, done: &AtomicU8, t: &std::time::Instant) -> bool {
        loop { match self.state(done, t) { 0 => std::thread::sleep(std::time::Duration::from_micros(100)), x => return x == 1 && !self.g.is_bad() } }
    }
    /// Ergebnis abholen (wartet, falls nötig); None = Karte ausgefallen
    pub fn finish(&self, f: Flight) -> Option<Out> {
        if !self.wait(&f.done, &f.t) { return None; }
        let cb = cbytes(f.ng);
        let rd = |a: u64, n: u64| -> Option<Vec<u32>> { let d = f.s.rd.slice(a..a + n).get_mapped_range().ok()?; Some(d.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()) };
        let c = rd(0, cb)?;
        let ncand = c[4];
        let ok = c[0] <= TCAP && ncand <= OCAP;
        let n1 = if ok { (ncand as u64).min(OFIRST) } else { 0 };
        let mut o = if n1 > 0 { rd(cb, n1 * 12)? } else { Vec::new() };
        f.s.rd.unmap();
        if ok && ncand as u64 > OFIRST {
            let n = (ncand as u64 - OFIRST) * 12;
            let mut enc = self.g.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(&f.s.out, OFIRST * 12, &f.s.rd, 0, n);
            self.g.queue.submit(Some(enc.finish()));
            let done = Job::map(&f.s.rd, n);
            if !self.wait(&done, &std::time::Instant::now()) { return None; }
            o.extend(rd(0, n)?);
            f.s.rd.unmap();
        }
        let r = Out { pairs: c[0], checked: c[5], ncand, matched: (0..f.ng).map(|i| c[CH + CG * i]).collect(), cands: o.chunks_exact(3).map(|x| [x[0], x[1], x[2]]).collect() };
        self.g.pool.lock().unwrap().push(f.s);
        Some(r)
    }
}
