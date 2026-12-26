// Hilfsprogramm für die Electron-Variante: derselbe Suchkern wie in der Rust/Tauri-Variante, aber als eigener Prozess.
// Electron schickt Aufträge über stdin und holt die Antworten über stdout (Binärformat, siehe unten).
//   Anfrage:  u8 Befehl · u32 Nummer · u32 Länge · Daten        (alles Little-Endian)
//     1 = neue Suche beginnt (Abbruch-Flag und Zwischenstände löschen)   2 = Abbrechen
//     3 = Zwischenstände abholen (Antwort: JSON {Teilaufgabe: Text})      4 = Teilaufgabe rechnen (Daten: u32 Teilaufgabe, dann Text)
//   Antwort:  u32 Nummer · u8 Status (0 = ok, 1 = Fehler mit Text) · u32 Länge · Daten
//   Antwort auf 4: u32 Anzahl Zahlen, u32 Länge Schlüsseltext, die Zahlen (f64), der Text
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
extern "C" { fn malloc_trim(pad: usize) -> i32; }
#[cfg(not(target_os = "linux"))]
unsafe fn malloc_trim(_: usize) -> i32 { 0 } // gibt es nur unter Linux

fn reply(out: &Mutex<std::io::Stdout>, id: u32, status: u8, data: &[u8]) {
    let mut f = Vec::with_capacity(9 + data.len());
    f.extend_from_slice(&id.to_le_bytes());
    f.push(status);
    f.extend_from_slice(&(data.len() as u32).to_le_bytes());
    f.extend_from_slice(data);
    let mut o = out.lock().unwrap();
    let _ = o.write_all(&f);
    let _ = o.flush();
}

// Einzelaufrufe (eigener Prozess, damit ein Absturz im Grafiktreiber die Suche nicht trifft):
//   --list <Schnittstelle>        JSON [[Kennung, Schnittstelle, Karte, nur Software], …]
//   --test <Kennung|cpu> <Threads> rechnet eine künstliche Aufgabe: JSON {ms, best:[…]}
/// Künstliche Suchaufgabe in üblicher Größe (feste Zufallszahlen, keine echten Runen)
fn sample(gpu: &str, seed: u64) -> String {
    let mut x = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut rnd = |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x % n };
    let sets = [1u64, 4, 5, 8, 13, 15, 2, 7, 3, 6, 10, 11, 14];
    let mut cand = Vec::new();
    for (d, n) in [16usize, 20, 40, 40, 60, 60].iter().enumerate() {
        let mut l = Vec::new();
        for _ in 0..*n {
            let mut c = [0u64; 8];
            for _ in 0..4 { let j = rnd(8) as usize; c[j] += match j { 0 => 400 + rnd(1800), 1 => 60 + rnd(250), 2 => 20 + rnd(90), 3 => 4 + rnd(22), _ => 4 + rnd(18) }; }
            match d { 0 => c[1] += 160, 1 => c[3] += 42, 2 => c[2] += 160, 3 => c[5] += 80, 4 => c[0] += 2448, _ => c[1] += 690 }
            l.push(serde_json::json!([sets[rnd(13) as usize], 0, c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]));
        }
        cand.push(l);
    }
    serde_json::json!({ "base": [9555, 1098, 406, 114, 15, 50, 15, 0], "extra": [0, 0, 0, 0, 0, 0, 0, 0], "mins": [0, 0, 0, 170, 0, 0, 0, 0],
        "maxs": vec![1e12; 8], "focus": [1, 5, 4], "fw": [2, 1, 0.8], "noBroken": false, "TWO": [1, 2, 4, 7, 15], "need": [],
        "SB": [[1, 2, 0, 1, 15], [2, 2, 2, 1, 15], [4, 2, 4, 0, 12], [5, 4, 5, 0, 40], [7, 2, 6, 0, 20], [8, 4, 1, 1, 35]],
        "keep": 400, "topK": 40, "thr": "-Inf", "crCap": 100, "cut": true, "rel": null, "dmg": null, "em": null, "limitMs": "Inf", "sub": null, "gpu": gpu, "cand": cand }).to_string()
}
// 32 ähnlich große Aufgaben (je etwa 0,3 bis 1,1 s Prozessorzeit), schwere zuerst
const SEEDS: [u64; 32] = [6, 29, 17, 8, 10, 4, 19, 33, 6, 29, 17, 8, 10, 4, 19, 33, 6, 29, 17, 8, 10, 4, 19, 33, 6, 29, 17, 8, 10, 4, 19, 33];
fn test(id: &str, n: usize) -> String {
    let g = if id == "cpu" { "" } else { id };
    #[cfg(feature = "gpu")]
    if !g.is_empty() { if let Err(e) = swopt::gpu::get(g) { return serde_json::json!({ "err": e }).to_string(); } }   // Aufbau der Karte zählt nicht mit
    #[cfg(not(feature = "gpu"))]
    if !g.is_empty() { return serde_json::json!({ "err": "ohne Grafikkarten-Unterstützung gebaut" }).to_string(); }
    let t = std::time::Instant::now();
    // Feste Aufgabenliste, die sich alle Threads teilen (wie bei einer echten Suche): keine wartet auf eine einzelne schwere Aufgabe
    let jobs: Arc<Vec<String>> = Arc::new((0..SEEDS.len()).map(|k| sample(g, SEEDS[k])).collect());
    let next = Arc::new(AtomicUsize::new(0));
    let hs: Vec<_> = (0..n.max(1)).map(|_| { let (jobs, next) = (jobs.clone(), next.clone()); std::thread::spawn(move || {
        let mut out = Vec::new();
        loop { let k = next.fetch_add(1, Ordering::SeqCst); if k >= jobs.len() { return out; } let r = swopt::run(&jobs[k]); out.push((k, r)); }
    }) }).collect();
    let mut rs = Vec::new();
    for h in hs { match h.join() { Ok(o) => rs.extend(o), _ => return serde_json::json!({ "err": "Rechenfehler" }).to_string() } }
    rs.sort_by_key(|x| x.0);
    let mut best = Vec::new();
    for (_, r) in rs {
        match r {
            Ok((v, _)) => { let mut b: Vec<f64> = Vec::new(); let mut i = 16; for _ in 0..v[15] as usize { let nt = v[i + 1] as usize; i += 2; if nt > 0 { b.push(v[i]); } i += nt * 15; for _ in 0..9 { i += if v[i] == 0.0 { 1 } else { 18 }; } }
                b.sort_by(|a, c| c.partial_cmp(a).unwrap()); best.extend(b.iter().take(20).map(|x| (x * 1e6).round() / 1e6)); }
            _ => return serde_json::json!({ "err": "Rechenfehler" }).to_string(),
        }
    }
    serde_json::json!({ "ms": t.elapsed().as_millis() as u64, "best": best }).to_string()
}

fn main() {
    let arg: Vec<String> = std::env::args().collect();
    if arg.len() > 2 && arg[1] == "--list" {
        #[cfg(feature = "gpu")]
        println!("{}", serde_json::to_string(&swopt::gpu::list(&arg[2]).iter().map(|x| serde_json::json!([x.0, x.1, x.2, x.3])).collect::<Vec<_>>()).unwrap());
        #[cfg(not(feature = "gpu"))]
        println!("[]");
        return;
    }
    if arg.len() > 3 && arg[1] == "--test" { println!("{}", test(&arg[2], arg[3].parse().unwrap_or(1))); return; }
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let prog: Arc<Mutex<HashMap<u32, String>>> = Arc::new(Mutex::new(HashMap::new()));
    let active = Arc::new(AtomicUsize::new(0));
    let mut inp = std::io::stdin().lock();
    loop {
        let mut h = [0u8; 9];
        if inp.read_exact(&mut h).is_err() { break; }   // Electron beendet: Programm ebenfalls beenden
        let op = h[0];
        let id = u32::from_le_bytes([h[1], h[2], h[3], h[4]]);
        let len = u32::from_le_bytes([h[5], h[6], h[7], h[8]]) as usize;
        let mut data = vec![0u8; len];
        if inp.read_exact(&mut data).is_err() { break; }
        match op {
            1 => { swopt::ABORT.store(false, Ordering::Relaxed); prog.lock().unwrap().clear(); reply(&out, id, 0, b""); }
            2 => { swopt::ABORT.store(true, Ordering::Relaxed); reply(&out, id, 0, b""); }
            3 => {
                let mut m = serde_json::Map::new();
                for (k, v) in prog.lock().unwrap().drain() { m.insert(k.to_string(), serde_json::Value::String(v)); }
                reply(&out, id, 0, serde_json::Value::Object(m).to_string().as_bytes());
            }
            4 if len >= 4 => {
                let (out, prog, active) = (out.clone(), prog.clone(), active.clone());
                active.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let job = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                    let text = String::from_utf8_lossy(&data[4..]).into_owned();
                    if let Ok(dir) = std::env::var("SWOPT_DUMP") { let _ = std::fs::write(format!("{}/job_{}_{}.json", dir, std::process::id(), id), &text); }   // nur zum Testen: Aufträge aufzeichnen
                    let p2 = prog.clone();
                    swopt::set_prog(Some(Box::new(move |s: &str| { p2.lock().unwrap().insert(job, s.to_string()); })));
                    let r = swopt::run(&text);
                    swopt::set_prog(None);
                    drop(text); drop(data);
                    // Letzte Teilaufgabe fertig: freigegebenen Speicher an das System zurückgeben
                    if active.fetch_sub(1, Ordering::SeqCst) == 1 { unsafe { malloc_trim(0); } }
                    match r {
                        Ok((v, k)) => {
                            let kb = k.as_bytes();
                            let mut o = Vec::with_capacity(8 + v.len() * 8 + kb.len());
                            o.extend_from_slice(&(v.len() as u32).to_le_bytes());
                            o.extend_from_slice(&(kb.len() as u32).to_le_bytes());
                            for x in &v { o.extend_from_slice(&x.to_le_bytes()); }
                            o.extend_from_slice(kb);
                            reply(&out, id, 0, &o);
                        }
                        Err(e) => reply(&out, id, 1, e.as_bytes()),
                    }
                });
            }
            _ => reply(&out, id, 1, b"unbekannter Befehl"),
        }
    }
    std::process::exit(0);
}
