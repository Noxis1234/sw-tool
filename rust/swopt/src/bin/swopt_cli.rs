// Testprogramm: liest eine Teilaufgabe (JSON) von stdin und meldet Zeit und Umfang.
use std::io::Read;
fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    let t = std::time::Instant::now();
    match swopt::run(&s) {
        Ok((v, _)) => { let mut i = 15; let ng = v[i] as usize; i += 1; let mut best: Vec<f64> = Vec::new(); let mut tn = 0.0;
            for _ in 0..ng { tn += v[i]; let nt = v[i + 1] as usize; i += 2; if nt > 0 { best.push(v[i]); } i += nt * 15; for _ in 0..9 { if v[i] == 0.0 { i += 1; } else { i += 18; } } }
            best.sort_by(|a, b| b.partial_cmp(a).unwrap()); best.truncate(5);
            eprintln!("Gruppen {}, Summe n {}, beste {:?}", ng, tn, best);
            eprintln!("gesamt {:?}, Suche {:.0} ms, geprüft {}, Knoten {}, passend {}", t.elapsed(), swopt::last_dfs_ms(), v[0], swopt::LAST_NODES.load(std::sync::atomic::Ordering::Relaxed), v[1]); }
        Err(e) => eprintln!("Fehler: {}", e),
    }
}
