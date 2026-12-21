//! Dumps a FIT file's records as CSV: `cargo run -p race-core --example fit_csv -- file.fit`
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let fit = race_core::fit::parse_fit(&std::fs::read(path).unwrap()).expect("fit");
    eprintln!("{:?}", fit.info);
    println!("t,p,hr,dist,alt");
    let f = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    for r in fit.recs {
        println!("{},{},{},{},{}", f(r.t), f(r.p), f(r.hr), f(r.dist), f(r.alt));
    }
}
