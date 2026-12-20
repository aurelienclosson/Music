fn main() {
    println!("cargo:rerun-if-env-changed=SEAOW_LASTFM_API_KEY");
    println!("cargo:rerun-if-env-changed=SEAOW_LASTFM_API_SECRET");
}
