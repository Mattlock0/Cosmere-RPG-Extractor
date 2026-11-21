pub mod parser;

use clap::Parser;

#[derive(Parser)]
#[command(version, about = "A CLI assistant for Plotweaver GMs", long_about = None)]
struct Args {
    #[arg(short, long)]
    name: String,
}

fn main() {
    println!("Hello, world!");

    let args = Args::parse();
    println!("Passed {} into name", args.name)
}
