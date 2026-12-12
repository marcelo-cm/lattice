use clap::Command;

fn main() {
    Command::new("lattice")
        .version(env!("CARGO_PKG_VERSION"))
        .about("Explore how tracks connect across DJ sets.")
        .get_matches();
}
