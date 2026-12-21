fn main() {
    // `sqlx::migrate!` embeds this folder but cannot tell Cargo to watch it.
    println!("cargo:rerun-if-changed=migrations");
}
