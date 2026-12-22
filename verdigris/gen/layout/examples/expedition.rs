use serde_json::json;
use std::{env, fs, path::PathBuf, time::Instant};
fn main() {
    let out = PathBuf::from(env::args().nth(1).unwrap());
    let n = env::args().nth(2).unwrap().parse::<u32>().unwrap();
    fs::create_dir_all(&out).unwrap();
    let start = Instant::now();
    let mut errors = 0;
    let mut total = 0;
    let stacks = env::args().nth(3).as_deref() == Some("decks");
    for purpose in ["yard", "clinic", "listening"] {
        for credits in if stacks {
            vec![1, 2, 3]
        } else {
            vec![70, 100, 135, 190, 260, 300]
        } {
            for seed in 1..=n {
                let decks = if stacks { 2 + seed % 2 } else { 1 };
                if stacks && credits > decks {
                    continue;
                }
                let (base, deck) = if stacks {
                    (1 + (seed - 1 + 7919 * (credits - 1)) % 16000000, credits)
                } else {
                    (seed, 1)
                };
                let funds = if stacks {
                    [135, 110, 160][(deck - 1) as usize]
                } else {
                    credits
                };
                total += 1;
                let input = json!({"width":160,"height":160,"seed":base.to_string(),"catalog_hash":"review","settings":{"expedition":1,"purpose":purpose,"credits":funds,"decks":decks,"deck":deck,"profile":seed}});
                match vg_layout::station_layout::generate_catalog_plan(&input.to_string()) {
                    Ok(plan) => {
                        fs::write(out.join(format!("{purpose}-{credits}-{seed}.json")), plan)
                            .unwrap();
                    }
                    Err(e) => {
                        errors += 1;
                        if errors < 15 {
                            eprintln!("{purpose}-{credits}-{seed}: {e}")
                        }
                    }
                }
            }
        }
    }
    println!(
        "{} plans in {:?} with {errors} failures",
        total,
        start.elapsed()
    );
    assert_eq!(errors, 0);
}
