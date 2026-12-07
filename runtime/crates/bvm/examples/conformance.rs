//! `conformance build <out-dir> [corpus]` (corpus: `snippets`, the default, or `host`) | `run-bvm <conf.dmb> <out.txt>` | `diff <golden.txt> <ours.txt>`
use rustydream_bvm::conformance as c;
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("build") => {
            let corpus = a.get(2).map_or("snippets", String::as_str);
            let dmb = c::build(&c::conformance_dir().join(corpus), Path::new(&a[1])).unwrap_or_else(|e| panic!("{e}"));
            println!("{}", dmb.display());
        }
        Some("run-bvm") => {
            let lines = c::run_bvm(Path::new(&a[1])).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(&a[2], lines.join("\n") + "\n").unwrap();
        }
        Some("extract") => {
            // extract <dreamdaemon.log> <golden.txt>
            let log = std::fs::read_to_string(&a[1]).unwrap();
            let t = c::extract_transcript(&log).expect("no transcript in the log (world did not finish?)");
            std::fs::write(&a[2], t.join("\n") + "\n").unwrap();
        }
        Some("diff") => {
            let g = std::fs::read_to_string(&a[1]).unwrap();
            let o = std::fs::read_to_string(&a[2]).unwrap();
            let gl: Vec<String> = g.lines().map(str::to_string).collect();
            let ol: Vec<String> = o.lines().map(str::to_string).collect();
            let d = c::diff(&c::parse(&gl), &c::parse(&ol));
            for x in &d {
                println!("## {}\n  golden: {:?}\n  ours:   {:?}", x.name, x.golden, x.got);
            }
            println!("{} differ of {}", d.len(), c::parse(&gl).len());
        }
        _ => eprintln!("usage: conformance build|run-bvm|extract|diff ..."),
    }
}
